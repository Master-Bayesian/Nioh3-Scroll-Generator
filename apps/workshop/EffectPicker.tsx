import React, { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { resourceEpoch, installedEffects, installedLevelCurve, installedRollWindows } from "../tauri/pc30001-data";
import { collisionIndex, formatEffectLabel, foldPayloadDuplicates } from "./effect-disambiguation";
import { localize, localizeFormat, useUiLocale } from "./presentation";
import { clearRecentEffects, recentIn, rememberEffect, useRecentEffects } from "./recent-effects";
import { ScrollEffectLabel, scrollEffectJourney, scrollEffectName, scrollEffectRarity } from "./scroll-effect-labels";

/** The effect id that marks an empty slot. */
export const EMPTY_EFFECT = 0xffffffff;
export interface PickerCandidate {
  id: number;
  min?: number;
  max?: number;
  star?: boolean;
  disabledReason?: string;
  disabledAction?: { label: string; onClick: () => void };
}
export function visiblePickerOptions<C extends PickerCandidate>(candidates: C[], filtered: C[], heldId?: number) {
  if (heldId !== undefined && Number.isInteger(heldId) && heldId !== EMPTY_EFFECT &&
      !candidates.some(candidate => candidate.id === heldId && !candidate.disabledReason)) {
    return [{ id: heldId } as C, ...filtered.filter(candidate => candidate.id !== heldId).slice(0, 399)];
  }
  return filtered.slice(0, 400);
}

export function restoreHeldSlot<T extends { id: string }>(slots: readonly T[], index: number, id: number, inScope: Set<string>) {
  const held = slots[index];
  return held && id === Number(held.id) && id !== EMPTY_EFFECT && !inScope.has(held.id) ? { ...held } : null;
}

export function hex(value: number) {
  return "0x" + value.toString(16).toUpperCase().padStart(4, "0");
}
/** An effect field accepts `0xA166`, `41318`, or a picker entry that starts with either. */
export function parseEffectId(text: string): number | null {
  const token = text.trim().split(/\s+/)[0] ?? "";
  if (!token) return EMPTY_EFFECT;
  const value = /^0x[0-9a-f]+$/i.test(token) ? Number.parseInt(token, 16) : /^\d+$/.test(token) ? Number(token) : NaN;
  return Number.isInteger(value) && value >= 0 && value <= EMPTY_EFFECT ? value : null;
}

export interface EffectPickerPlacement {
  upward: boolean;
  maxHeight: number;
}

export interface VerticalBounds {
  top: number;
  bottom: number;
}

export function intersectVerticalBounds(rects: readonly (VerticalBounds | null | undefined)[]): VerticalBounds | null {
  let top = -Infinity;
  let bottom = Infinity;
  let found = false;
  for (const rect of rects) {
    if (!rect) continue;
    found = true;
    if (rect.top > top) top = rect.top;
    if (rect.bottom < bottom) bottom = rect.bottom;
  }
  return found ? { top, bottom } : null;
}

const CLIPPING_OVERFLOW = new Set(["auto", "scroll", "hidden", "clip"]);

function measureEffectPickerParentRect(el: HTMLElement): VerticalBounds | null {
  const inputRect = el.getBoundingClientRect();
  const scrollParent = el.closest(".character-side, .editor-work, main");
  const bounds: VerticalBounds[] = [];
  if (scrollParent) {
    const rect = scrollParent.getBoundingClientRect();
    bounds.push({ top: rect.top, bottom: rect.bottom });
  }
  for (let node = el.parentElement; node; node = node.parentElement) {
    const style = window.getComputedStyle(node);
    if (CLIPPING_OVERFLOW.has(style.overflowY)) {
      const rect = node.getBoundingClientRect();
      const top = rect.top + node.clientTop;
      const bottom = node.clientHeight > 0 ? top + node.clientHeight : rect.bottom;
      bounds.push({ top, bottom });
    }
    if (node instanceof HTMLDetailsElement && node.open) {
      const rect = node.getBoundingClientRect();
      const summary = node.querySelector(":scope > summary");
      const summaryRect = summary ? summary.getBoundingClientRect() : null;
      const body = node.querySelector(":scope > .editor-section-body");
      const bodyRect = body ? body.getBoundingClientRect() : null;
      const sectionTop = summaryRect && summaryRect.bottom <= inputRect.top + 1
        ? Math.max(rect.top, summaryRect.bottom)
        : rect.top;
      const sectionBottom = bodyRect ? Math.min(rect.bottom, bodyRect.bottom) : rect.bottom;
      bounds.push({ top: sectionTop, bottom: sectionBottom });
    }
  }
  return intersectVerticalBounds(bounds);
}

export function computeEffectPickerPlacement({
  inputRect,
  parentRect,
  dockTop,
  viewportHeight,
}: {
  inputRect: { top: number; bottom: number; width?: number; height?: number };
  parentRect?: VerticalBounds | null;
  dockTop?: number;
  viewportHeight: number;
}): { placement: EffectPickerPlacement; outOfBounds: boolean } {
  const hasSize = (inputRect.width ?? 1) > 0 || (inputRect.height ?? 1) > 0;
  if (!hasSize) {
    return { placement: { upward: false, maxHeight: 360 }, outOfBounds: false };
  }
  const effectiveDockTop = dockTop ?? Infinity;
  const topBound = Math.max(8, parentRect ? parentRect.top + 8 : 8);
  const bottomBound = Math.min(
    viewportHeight - 8,
    effectiveDockTop - 6,
    parentRect ? parentRect.bottom - 8 : viewportHeight - 8,
  );
  const outOfBounds = inputRect.bottom <= topBound || inputRect.top >= bottomBound;
  const spaceBelow = Math.max(0, bottomBound - inputRect.bottom - 4);
  const spaceAbove = Math.max(0, inputRect.top - topBound - 4);
  const upward = spaceBelow < 220 && spaceAbove > spaceBelow;
  const available = upward ? spaceAbove : spaceBelow;
  return {
    placement: {
      upward,
      maxHeight: Math.min(360, Math.max(0, Math.floor(available))),
    },
    outOfBounds,
  };
}

export interface EffectPickerValueContext {
  level?: number;
  rarity?: number;
  appliedId?: number;
  familiar?: boolean;
  accessory?: boolean;
}

const indexes = new WeakMap<readonly PickerCandidate[], Map<string,ReturnType<typeof collisionIndex<PickerCandidate>>>>();

export function pickerScope<C extends PickerCandidate>(candidates: C[], label: (candidate:C)=>string,
  locale: ReturnType<typeof useUiLocale>, scroll = false) {
  let cached = indexes.get(candidates);
  if (!cached) { cached = new Map(); indexes.set(candidates,cached); }
  const key = [resourceEpoch,locale,scroll].join(":");
  let index = cached.get(key);
  if (!index) {
    index = collisionIndex<PickerCandidate>(candidates, candidate =>
      installedEffects.get(candidate.id)?.names[locale] ?? localize(label(candidate as C)).replace(/^✦\s*/,"").replace(/\s+0x[0-9A-F]+$/i,""));
    cached.set(key,index);
  }
  return index;
}

export function pickerLabel<C extends PickerCandidate>(candidate:C, label:(candidate:C)=>string,
  scope:ReturnType<typeof pickerScope>, showIds:boolean, valueContext?:EffectPickerValueContext,
  scroll = false, metadata?:string, overrides?:ReadonlyMap<number,C>) {
  const name = scroll ? scrollEffectName({id:candidate.id,name:label(candidate)}) : localize(label(candidate));
  const entry = scope.resolve(candidate.id,{
    ...(scroll ? {familiar:false,accessory:false,alwaysShowJourney:true} : {}),
    ...valueContext, rollWindows:installedRollWindows, levelCurve:installedLevelCurve,
    showIds, translate:localize, getMeta:id=>installedEffects.get(id),
  },overrides);
  const fallback = showIds && !entry && !name.includes(hex(candidate.id)) ? hex(candidate.id) : undefined;
  return formatEffectLabel(name,entry,metadata ?? fallback,scroll);
}

/**
 * Effect picker: opening it always lists every candidate; only text typed after
 * opening filters the list, so the current effect never hides the others.
 * Until text is typed, recently used affixes that fit this slot come first and
 * are not repeated below.
 */
export function EffectPicker<C extends PickerCandidate>({
  value,
  star,
  candidates: scopeRows,
  indexedScope,
  availability,
  overrides,
  provideCandidates,
  heldId,
  label,
  scrollEffects = false,
  showIds = false,
  valueContext,
  disabled = false,
  metadata,
  onPick,
  accessibleName,
  placeholder = "（空）",
  unlockHint,
}: {
  value: string;
  /** The saved star marker of the current effect, when it is unchanged. */
  star?: boolean;
  candidates: C[];
  indexedScope?: ReturnType<typeof pickerScope>;
  availability?: ReadonlyMap<number, number>;
  overrides?: ReadonlyMap<number,C>;
  provideCandidates?: () => C[];
  heldId?: number;
  label: (candidate: C) => string;
  scrollEffects?: boolean;
  showIds?: boolean;
  disabled?: boolean;
  metadata?: ReadonlyMap<number,string>;
  valueContext?: EffectPickerValueContext;
  onPick: (candidate: C | PickerCandidate) => void;
  accessibleName: string;
  placeholder?: string;
  unlockHint?: (query: string, shownCount: number) => React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const openDirection = useRef<"first"|"last"|null>(null);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [expandedGroups, setExpandedGroups] = useState<Set<string>>(() => new Set());
  const [placement, setPlacement] = useState<EffectPickerPlacement>({ upward: false, maxHeight: 360 });
  const locale = useUiLocale();
  const listId = useId();
  const box = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const current = parseEffectId(value);
  const recentKind = scrollEffects ? "scroll" : "equipment";
  const recentIds = useRecentEffects(recentKind);
  const scope = useMemo(() => indexedScope ?? (open ? pickerScope(scopeRows,label,locale,scrollEffects) : undefined),
    [indexedScope,open,scopeRows,label,locale,scrollEffects]);
  const candidates = useMemo(() => open && provideCandidates ? provideCandidates() : scopeRows, [open,scopeRows,provideCandidates]);
  const describe = (candidate:C) => {
    const display = scope ? pickerLabel(candidate,label,scope,showIds,valueContext,scrollEffects,metadata?.get(candidate.id),overrides)
      : formatEffectLabel(localize(label(candidate)));
    const count = availability?.get(candidate.id);
    return count === undefined ? display : {...display,text:display.text+" · "+count,
      details:[display.details,String(count)].filter(Boolean).join(" · ")};
  };
  const currentLabel =
    current === null
      ? value
      : current === EMPTY_EFFECT
        ? ""
        : describe({ ...(overrides?.get(current) ?? scope?.byId.get(current) ?? { id: current }), ...(star === undefined ? {} : { star }) } as C).text;
  const currentRarity = current !== null && current !== EMPTY_EFFECT ? scrollEffectRarity(current) : undefined;
  const shown = useMemo(() => {
    if (!open) return [];
    const needle = filter.trim().toLowerCase();
    const list = needle
      ? candidates.filter(candidate => {
        const name = label(candidate);
        const localized = scrollEffects ? scrollEffectName({ id: candidate.id, name }) : localize(name);
        return (name + " " + localized + " " + hex(candidate.id)).toLowerCase().includes(needle);
      })
      : candidates;
    return visiblePickerOptions(candidates, list, heldId);
  }, [open, candidates, heldId, filter, label, locale, scrollEffects]);

  const recent = useMemo(() => open && !filter.trim() ? recentIn(recentIds, candidates) : [], [open, filter, recentIds, candidates]);

  const foldedGroups = useMemo(() => {
    if (!open) return [];
    const above = new Set(recent.map(candidate => candidate.id));
    const preferred = current !== null && current !== EMPTY_EFFECT ? current : heldId;
    return foldPayloadDuplicates(
      above.size ? shown.filter(candidate => !above.has(candidate.id)) : shown,
      (candidate) => {
        const installed = installedEffects.get(candidate.id);
        return installed?.names[locale] ?? (scrollEffects ? scrollEffectName({ id: candidate.id, name: label(candidate) }) : localize(label(candidate)));
      },
      (id) => installedEffects.get(id)?.payload_group ?? null,
      preferred,
    );
  }, [open, shown, recent, current, heldId, locale, scrollEffects, label]);

  const displayedName = useMemo(() => current === null ? currentLabel : localize(currentLabel), [current,currentLabel,locale]);
  const flatVisibleCandidates = useMemo(() => {
    if (!open) return [];
    const out: (C | PickerCandidate)[] = [{ id: EMPTY_EFFECT }, ...recent];
    for (const group of foldedGroups) {
      out.push(group.primary);
      if (group.variants.length > 0 && group.payloadGroup !== null) {
        const groupKey = `${group.payloadGroup}:${group.primary.id}`;
        if (expandedGroups.has(groupKey)) {
          out.push(...group.variants);
        }
      }
    }
    return out;
  }, [open, recent, foldedGroups, expandedGroups]);

  const options = flatVisibleCandidates;
  useLayoutEffect(() => {
    if (open && openDirection.current && options.length) {
      setActiveId(options[openDirection.current === "first" ? 0 : options.length - 1].id);
      openDirection.current = null;
    }
  }, [open,options]);
  const resolved = open ? options.findIndex(option => option.id === activeId) : -1;
  const activeIndex = resolved < 0 ? null : resolved;
  const activeOption = open && activeIndex !== null ? options[activeIndex] : undefined;
  function toggle(group: typeof foldedGroups[number], expand: boolean) {
    const key = group.payloadGroup + ":" + group.primary.id;
    const next = new Set(expandedGroups);
    if (expand) next.add(key);
    else {
      next.delete(key);
      if (group.variants.some(item => item.id === activeId)) setActiveId(group.primary.id);
    }
    setExpandedGroups(next);
  }
  const optionId = (index: number) => listId + "-option-" + index;

  function close() {
    setOpen(false);
    setFilter("");
    setExpandedGroups(new Set());
    setActiveId(null);
  }

  function computePlacement(closeIfOutOfBounds = false) {
    const el = box.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const scrollParent = el.closest(".character-side, .editor-work, main");
    const parentRect = measureEffectPickerParentRect(el);
    const dock = scrollParent?.querySelector(".equipment-dock");
    const dockTop = dock ? dock.getBoundingClientRect().top : undefined;
    const { placement: next, outOfBounds } = computeEffectPickerPlacement({
      inputRect: rect,
      parentRect,
      dockTop,
      viewportHeight: window.innerHeight,
    });
    if (closeIfOutOfBounds && outOfBounds) {
      close();
      return;
    }
    setPlacement(prev => (prev.upward === next.upward && prev.maxHeight === next.maxHeight ? prev : next));
  }

  function reveal() {
    if (open || disabled) return;
    setFilter("");
    setExpandedGroups(new Set());
    setOpen(true);
  }

  function pick(candidate: C | PickerCandidate) {
    if (disabled || candidate.disabledReason) return;
    onPick(candidate);
    rememberEffect(recentKind, candidate.id);
    close();
  }

  useLayoutEffect(() => {
    if (!open) return;
    computePlacement(false);
    let rafId: number | null = null;
    const schedule = () => {
      if (rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        computePlacement(true);
      });
    };
    const onScroll = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && listRef.current?.contains(target)) return;
      schedule();
    };
    const onResize = () => {
      schedule();
    };
    const ancestorDetails: HTMLDetailsElement[] = [];
    for (let node = box.current?.parentElement ?? null; node; node = node.parentElement) {
      if (node instanceof HTMLDetailsElement) {
        node.addEventListener("toggle", schedule);
        ancestorDetails.push(node);
      }
    }
    window.addEventListener("scroll", onScroll, { capture: true, passive: true });
    window.addEventListener("resize", onResize, { passive: true });
    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      for (const details of ancestorDetails) {
        details.removeEventListener("toggle", schedule);
      }
      window.removeEventListener("scroll", onScroll, { capture: true });
      window.removeEventListener("resize", onResize);
    };
  }, [open]);

  useEffect(() => {
    if (open && activeIndex !== null) {
      box.current?.querySelectorAll('[role="option"]')[activeIndex]?.scrollIntoView({ block: "nearest" });
    }
  }, [open, activeIndex, activeId, expandedGroups]);

  useEffect(() => { if (disabled && open) close(); }, [disabled,open]);

  function renderOptionButton(candidate: C | PickerCandidate, flatIndex: number, isVariant = false) {
    const isEmpty = flatIndex === 0 && candidate.id === EMPTY_EFFECT;
    const option = { id: candidate.id, name: isEmpty ? "（空）" : label(candidate as C) };
    const rarity = !isEmpty ? scrollEffectRarity(candidate.id) : undefined;
    const display = isEmpty ? {primary:option.name,details:"",text:option.name} : describe(candidate as C);
    const extraMeta = display.details;
    const journey = !isEmpty && scrollEffectJourney(candidate.id);
    const accessibleLabel = [
      display.text,
      journey && !display.text.includes(localize(journey)) && localize(journey),
      rarity && localize(rarity.label),
    ].filter(Boolean).join(" ");

    return (
      <button
        id={optionId(flatIndex)}
        type="button"
        role="option"
        tabIndex={-1}
        aria-disabled={candidate.disabledReason ? true : undefined}
        aria-describedby={candidate.disabledReason ? optionId(flatIndex) + "-reason" : undefined}
        title={candidate.disabledReason ? localize(candidate.disabledReason) : undefined}
        aria-label={isEmpty ? undefined : accessibleLabel}
        aria-selected={activeIndex === null ? candidate.id === current : activeIndex === flatIndex}
        data-effect-id={isEmpty ? undefined : String(candidate.id)}
        className={[
          activeIndex === flatIndex ? "keyboard-active" : candidate.id === current ? "current" : "",
          candidate.disabledReason ? "is-unavailable" : "",
          isVariant ? "is-payload-variant" : "",
        ].filter(Boolean).join(" ") || undefined}
        onMouseDown={event => event.preventDefault()}
        onClick={() => pick(candidate)}
      >
        {scrollEffects && !isEmpty ? (
          <ScrollEffectLabel effect={option} metadata={extraMeta} />
        ) : !isEmpty ? (
          <span className="effect-picker-option-label">
            <span
              className="affix-rarity-ink"
              data-affix-tier={rarity ? String(rarity.tier) : undefined}
            >
              {rarity && <span className="scroll-effect-rarity" data-color={rarity.color}
                role="img" title={localize(rarity.label)} aria-label={localize(rarity.label)} />}
              {display.primary}
            </span>
            {extraMeta && <small className="effect-picker-option-meta">{extraMeta}</small>}
          </span>
        ) : option.name}
      </button>
    );
  }

  let cursorIndex = 0;

  return (
    <div className="effect-picker" ref={box}>
      <input
        role="combobox"
        disabled={disabled}
        className={currentRarity ? "affix-rarity-ink" : undefined}
        data-affix-tier={currentRarity ? String(currentRarity.tier) : undefined}
        title={displayedName || undefined}
        aria-label={current === null || current === EMPTY_EFFECT ? accessibleName : accessibleName + " " + displayedName}
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-activedescendant={activeOption && activeIndex !== null ? optionId(activeIndex) : undefined}
        value={open ? filter : displayedName}
        placeholder={open ? "输入名称筛选" : placeholder}
        onFocus={reveal}
        onClick={reveal}
        onBlur={close}
        onChange={event => {
          setFilter(event.target.value);
          setActiveId(null);
          setOpen(true);
        }}
        onKeyDown={event => {
          if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            const last = options.length - 1;
            const forward = event.key === "ArrowDown";
            if (!open) { openDirection.current = forward ? "first" : "last"; reveal(); return; }
            const index = forward ? Math.min((activeIndex ?? -1) + 1, last)
              : Math.max((activeIndex ?? last + 1) - 1, 0);
            setActiveId(options[index].id);
          }
          if (open && activeOption && (event.key === "ArrowRight" || event.key === "ArrowLeft")) {
            const group = foldedGroups.find(g => g.variants.length &&
              (g.primary.id === activeId || g.variants.some(v => v.id === activeId)));
            if (group) {
              event.preventDefault();
              toggle(group, event.key === "ArrowRight");
            }
          }
          if (event.key === "Escape" && open) {
            event.preventDefault();
            event.stopPropagation();
            close();
          }
          const candidate = activeId === null ? recent[0] ?? foldedGroups[0]?.primary : activeOption;
          if (event.key === "Enter" && open && candidate) {
            event.preventDefault();
            pick(candidate);
          }
        }}
      />
      {open && (
        <ul
          ref={listRef}
          id={listId}
          className={"effect-picker-list" + (scrollEffects ? " scroll-effect-options" : "") + (placement.upward ? " is-upward" : "")}
          style={{ maxHeight: placement.maxHeight }}
          role="listbox"
          aria-label={accessibleName}
        >
          {(() => {
            const emptyIdx = cursorIndex++;
            return (
              <li key="empty" role="presentation">
                {renderOptionButton({ id: EMPTY_EFFECT }, emptyIdx)}
              </li>
            );
          })()}
          {recent.length > 0 && (
            <li className="effect-picker-recent-head" role="presentation">
              <span>最近用过</span>
              <button type="button" className="effect-variant-toggle" data-action="clear-recent-effects"
                onMouseDown={event => event.preventDefault()}
                onClick={() => { setActiveId(null); clearRecentEffects(recentKind); }}>清空记录</button>
            </li>
          )}
          {recent.map(candidate => {
            const index = cursorIndex++;
            return <li key={"recent-" + candidate.id} role="presentation" data-recent>{renderOptionButton(candidate, index)}</li>;
          })}
          {recent.length > 0 && foldedGroups.length > 0 && (
            <li className="effect-picker-recent-head" role="presentation"><span>其他词条</span></li>
          )}
          {foldedGroups.map(group => {
            const primary = group.primary;
            const primaryIdx = cursorIndex++;
            const groupKey = group.payloadGroup !== null ? `${group.payloadGroup}:${primary.id}` : "";
            const hasVariants = group.variants.length > 0 && groupKey !== "";
            const isExpanded = hasVariants && expandedGroups.has(groupKey);
            return (
              <li key={primary.id} role="presentation" className={primary.disabledReason ? "effect-picker-option-unavailable" : undefined}>
                <div className="effect-picker-option-main">
                  {renderOptionButton(primary, primaryIdx)}
                  {hasVariants && (
                    <button
                      type="button"
                      className="effect-variant-toggle"
                      data-payload-group={group.payloadGroup}
                      aria-expanded={isExpanded}
                      onMouseDown={event => event.preventDefault()}
                      onClick={event => {
                        event.stopPropagation();
                        toggle(group, !isExpanded);
                      }}
                    >
                      {isExpanded
                        ? localize("收起变体")
                        : localizeFormat("+{count} 同数据变体", { count: group.variants.length })}
                    </button>
                  )}
                </div>
                {primary.disabledReason && (
                  <div className="option-restriction-row">
                    <small className="option-restriction" id={optionId(primaryIdx) + "-reason"}>{localize(primary.disabledReason)}</small>
                    {primary.disabledAction && (
                      <button
                        type="button"
                        className="tier-quick-chip option-restriction-action"
                        onMouseDown={event => event.preventDefault()}
                        onClick={event => {
                          event.stopPropagation();
                          primary.disabledAction?.onClick();
                          close();
                        }}
                      >
                        {localize(primary.disabledAction.label)}
                      </button>
                    )}
                  </div>
                )}
                {isExpanded && (
                  <ul className="effect-variant-list" role="presentation">
                    {group.variants.map(variant => {
                      const variantIdx = cursorIndex++;
                      return (
                        <li key={variant.id} role="presentation" className={variant.disabledReason ? "effect-picker-option-unavailable" : undefined}>
                          {renderOptionButton(variant, variantIdx, true)}
                          {variant.disabledReason && <small className="option-restriction" id={optionId(variantIdx) + "-reason"}>{localize(variant.disabledReason)}</small>}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </li>
            );
          })}
          {shown.length === 0 && <li className="effect-picker-empty" role="presentation">没有匹配的词条</li>}
          {filter.trim() && unlockHint?.(filter, shown.length)}
        </ul>
      )}
    </div>
  );
}
