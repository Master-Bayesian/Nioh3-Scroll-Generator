import React from "react";
import { localizeFormat } from "./presentation";
import { scrollEffectMetadata } from "./scroll-effect-labels";

/** A name accepts every same-named effect; an exact target accepts only the chosen one. */
export type ForecastTarget =
  | { kind: "name"; id: number; ids: readonly number[] }
  | { kind: "exact"; id: number };

export function acceptedIds(target: ForecastTarget): number[] {
  switch (target.kind) {
    case "name": return [...target.ids];
    case "exact": return [target.id];
  }
}

/** Same-named effects differ by value range and journey. Unique names have no detail. */
export function effectVariants(ids: Iterable<number>, name: (id: number) => string, level: number, rarity: number) {
  return scrollEffectMetadata([...new Set(ids)].map(id => ({ id, name: name(id) })), false, level, rarity);
}

export function targetDetail(target: ForecastTarget, variants: ReadonlyMap<number, string>) {
  if (target.kind === "exact") return variants.get(target.id);
  return target.ids.length > 1 ? localizeFormat("{count} 种都算", { count: target.ids.length }) : undefined;
}

export function ForecastChoice({ name, ids, primaryId, variants, disabled, open, onOpen, onPick, children }: {
  name: string;
  ids: readonly number[];
  primaryId: number;
  variants: ReadonlyMap<number, string>;
  disabled?: boolean;
  open: boolean;
  onOpen: (open: boolean) => void;
  onPick: (target: ForecastTarget) => void;
  children: React.ReactNode;
}) {
  const several = ids.length > 1;
  return <div className="af-target-choice" data-open={several && open || undefined}>
    <button type="button" className="af-target-option" title={name} disabled={disabled}
      onClick={() => onPick({ kind: "name", id: primaryId, ids })}>
      {children}
    </button>
    {several && !disabled && <button type="button" className="af-target-expand" aria-expanded={open}
      aria-label={localizeFormat("只要某一种{name}", { name })} title="只选其中一种"
      onClick={() => onOpen(!open)}>
      {localizeFormat("{count} 种", { count: ids.length })} <span aria-hidden="true">{open ? "▴" : "▾"}</span>
    </button>}
    {several && open && !disabled && <div className="af-target-variants" role="group" aria-label={name}>
      {[...ids].sort((a, b) => (variants.get(b) ?? "").localeCompare(variants.get(a) ?? "", undefined, { numeric: true }))
        .map(id => <button type="button" key={id} className="af-target-variant"
          onClick={() => onPick({ kind: "exact", id })}>
          {variants.get(id) ?? name}
        </button>)}
    </div>}
  </div>;
}
