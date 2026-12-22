import React, { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { localize, useUiLocale } from "./presentation";
import { ScrollEffectLabel, scrollEffectJourney, scrollEffectMetadata, scrollEffectName, scrollEffectRarity } from "./scroll-effect-labels";

/** The effect id that marks an empty slot. */
export const EMPTY_EFFECT = 0xffffffff;
export interface PickerCandidate {
  id: number;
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

/**
 * Effect picker: opening it always lists every candidate; only text typed after
 * opening filters the list, so the current effect never hides the others.
 */
export function EffectPicker<C extends PickerCandidate>({ value, star, candidates, heldId, label, scrollEffects = false, showIds = false, onPick, accessibleName, placeholder = "（空）", unlockHint }: {
  value: string;
  /** The saved star marker of the current effect, when it is unchanged. */
  star?: boolean;
  candidates: C[];
  heldId?: number;
  label: (candidate: C) => string;
  scrollEffects?: boolean;
  showIds?: boolean;
  onPick: (candidate: C | PickerCandidate) => void;
  accessibleName: string;
  placeholder?: string;
  unlockHint?: (query: string, shownCount: number) => React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const [placement, setPlacement] = useState<EffectPickerPlacement>({ upward: false, maxHeight: 360 });
  const locale = useUiLocale();
  const listId = useId();
  const box = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const current = parseEffectId(value);
  const currentLabel =
    current === null
      ? value
      : current === EMPTY_EFFECT
        ? ""
        : label({ ...(candidates.find(candidate => candidate.id === current) ?? { id: current }), ...(star === undefined ? {} : { star }) } as C);
  const shown = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const list = needle
      ? candidates.filter(candidate => {
        const name = label(candidate);
        const localized = scrollEffects ? scrollEffectName({ id: candidate.id, name }) : localize(name);
        return (name + " " + localized + " " + hex(candidate.id)).toLowerCase().includes(needle);
      })
      : candidates;
    return visiblePickerOptions(candidates, list, heldId);
  }, [candidates, heldId, filter, label, locale, scrollEffects]);
  const metadata = open && scrollEffects
    ? scrollEffectMetadata(shown.map(candidate => ({ id: candidate.id, name: label(candidate) })), showIds)
    : undefined;
  const displayedName = current !== null && scrollEffects && current !== EMPTY_EFFECT
    ? scrollEffectName({ id: current, name: currentLabel })
    : localize(currentLabel);
  const options: (C | PickerCandidate)[] = [{ id: EMPTY_EFFECT }, ...shown];
  const activeOption = open && activeIndex !== null ? options[activeIndex] : undefined;
  const optionId = (index: number) => listId + "-option-" + index;

  function close() {
    setOpen(false);
    setActiveIndex(null);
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
      setOpen(false);
      setActiveIndex(null);
      return;
    }
    setPlacement(prev => (prev.upward === next.upward && prev.maxHeight === next.maxHeight ? prev : next));
  }

  function reveal() {
    if (open) return;
    setFilter("");
    setOpen(true);
  }

  function pick(candidate: C | PickerCandidate) {
    if (candidate.disabledReason) return;
    onPick(candidate);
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
  }, [open, activeIndex]);
  return (
    <div className="effect-picker" ref={box}>
      <input
        role="combobox"
        aria-label={current === null || current === EMPTY_EFFECT ? accessibleName : `${accessibleName} ${displayedName}${showIds ? " " + hex(current) : ""}`}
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
          setActiveIndex(null);
          setOpen(true);
        }}
        onKeyDown={event => {
          if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            const last = options.length - 1;
            const forward = event.key === "ArrowDown";
            if (!open) {
              setFilter("");
              setOpen(true);
              setActiveIndex(forward ? 0 : Math.min(candidates.length, 400));
              return;
            }
            setActiveIndex(index => forward
              ? Math.min((index ?? -1) + 1, last)
              : Math.max((index ?? last + 1) - 1, 0));
          }
          if (event.key === "Escape" && open) {
            event.preventDefault();
            event.stopPropagation();
            close();
          }
          const candidate = activeOption ?? shown[0];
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
          {options.map((candidate, index) => {
            const option = { id: candidate.id, name: index === 0 ? "（空）" : label(candidate as C) };
            const detail = metadata?.get(candidate.id);
            const name = scrollEffects ? scrollEffectName(option) : localize(option.name);
            const rarity = scrollEffects ? scrollEffectRarity(candidate.id) : undefined;
            const journey = detail && scrollEffectJourney(candidate.id);
            const accessibleLabel = [
              name, journey, showIds ? hex(candidate.id) : undefined, rarity && localize(rarity.label),
            ].filter(Boolean).join(" ");
            return (
              <li key={index === 0 ? "empty" : candidate.id} role="presentation" className={candidate.disabledReason ? "effect-picker-option-unavailable" : undefined}>
                <button
                  id={optionId(index)}
                  type="button"
                  role="option"
                  tabIndex={-1}
                  aria-disabled={candidate.disabledReason ? true : undefined}
                  aria-describedby={candidate.disabledReason ? optionId(index) + '-reason' : undefined}
                  title={candidate.disabledReason ? localize(candidate.disabledReason) : undefined}
                  aria-label={index === 0 ? undefined : accessibleLabel}
                  aria-selected={activeIndex === null ? candidate.id === current : activeIndex === index}
                  className={[
                    activeIndex === index ? "keyboard-active" : candidate.id === current ? "current" : "",
                    candidate.disabledReason ? "is-unavailable" : "",
                  ].filter(Boolean).join(" ") || undefined}
                  onMouseDown={event => event.preventDefault()}
                  onClick={() => pick(candidate)}
                >
                  {scrollEffects && index !== 0 ? <ScrollEffectLabel effect={option} metadata={detail} /> : option.name}
                </button>
                {candidate.disabledReason && (
                  <div className="option-restriction-row">
                    <small className="option-restriction" id={optionId(index) + '-reason'}>{localize(candidate.disabledReason)}</small>
                    {candidate.disabledAction && (
                      <button
                        type="button"
                        className="tier-quick-chip option-restriction-action"
                        onMouseDown={event => event.preventDefault()}
                        onClick={event => {
                          event.stopPropagation();
                          candidate.disabledAction?.onClick();
                          close();
                        }}
                      >
                        {localize(candidate.disabledAction.label)}
                      </button>
                    )}
                  </div>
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
