import React, { useEffect, useId, useMemo, useRef, useState } from "react";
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

/**
 * Effect picker: opening it always lists every candidate; only text typed after
 * opening filters the list, so the current effect never hides the others.
 */
export function EffectPicker<C extends PickerCandidate>({ value, star, candidates, label, scrollEffects = false, onPick, accessibleName, placeholder = "（空）", unlockHint }: {
  value: string;
  /** The saved star marker of the current effect, when it is unchanged. */
  star?: boolean;
  candidates: C[];
  label: (candidate: C) => string;
  scrollEffects?: boolean;
  onPick: (candidate: C | PickerCandidate) => void;
  accessibleName: string;
  placeholder?: string;
  unlockHint?: (query: string, shownCount: number) => React.ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const [placement, setPlacement] = useState<{ upward: boolean; maxHeight: number }>({ upward: false, maxHeight: 360 });
  const locale = useUiLocale();
  const listId = useId();
  const box = useRef<HTMLDivElement>(null);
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
    return list.slice(0, 400);
  }, [candidates, filter, label, locale, scrollEffects]);
  const metadata = open && scrollEffects
    ? scrollEffectMetadata(shown.map(candidate => ({ id: candidate.id, name: label(candidate) })))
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

  function computePlacement() {
    const el = box.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const scrollParent = el.closest(".character-side, .editor-work, main");
    const parentRect = scrollParent?.getBoundingClientRect();
    const dock = scrollParent?.querySelector(".equipment-dock");
    const dockTop = dock ? dock.getBoundingClientRect().top : Infinity;
    const topBound = Math.max(8, parentRect ? parentRect.top + 8 : 8);
    const bottomBound = Math.min(window.innerHeight - 8, dockTop - 6, parentRect ? parentRect.bottom - 8 : window.innerHeight - 8);
    const spaceBelow = Math.max(0, bottomBound - rect.bottom - 4);
    const spaceAbove = Math.max(0, rect.top - topBound - 4);
    const upward = spaceBelow < 220 && spaceAbove > spaceBelow;
    const available = upward ? spaceAbove : spaceBelow;
    setPlacement({
      upward,
      maxHeight: Math.max(120, Math.min(360, Math.floor(available))),
    });
  }

  function reveal() {
    if (open) return;
    computePlacement();
    setFilter("");
    setOpen(true);
  }

  function pick(candidate: C | PickerCandidate) {
    if (candidate.disabledReason) return;
    onPick(candidate);
    close();
  }

  useEffect(() => {
    if (open && activeIndex !== null) {
      box.current?.querySelectorAll('[role="option"]')[activeIndex]?.scrollIntoView({ block: "nearest" });
    }
  }, [open, activeIndex]);
  return (
    <div className="effect-picker" ref={box}>
      <input
        role="combobox"
        aria-label={current === null || current === EMPTY_EFFECT ? accessibleName : `${accessibleName} ${displayedName} ${hex(current)}`}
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
              name, journey, hex(candidate.id), rarity && localize(rarity.label),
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
