import type { Item, Review, Selection } from "../../packages/contracts/equipment-batch";

export type Trait = "set_bonus_plus" | "hell" | "enhanced_skill" | "has_star" | "defiled";
export type Filter = {
  query: string; kind: string; rarities: number[]; traits: Trait[]; locked: string; favorite: string;
  equipped: string; legality: string; grace_id: string; set_id: string;
  minLevel: string; maxLevel: string; minPlus: string; maxPlus: string;
};
export const emptyFilter: Filter = {
  query: "", kind: "", rarities: [], traits: [], locked: "", favorite: "", equipped: "", legality: "",
  grace_id: "", set_id: "", minLevel: "", maxLevel: "", minPlus: "", maxPlus: "",
};
export type Stage =
  | { state: "browsing" | "loading" | "applying" }
  | { state: "reviewed" | "confirmed"; selection: Selection; review: Review }
  | { state: "verified" | "rejected" | "uncertain"; message: string };
export function inverted(f: Filter) {
  return !!((f.minLevel && f.maxLevel && +f.minLevel > +f.maxLevel) || (f.minPlus && f.maxPlus && +f.minPlus > +f.maxPlus));
}
export function matches(row: Item, f: Filter, text: (item: Item) => string) {
  return (!f.kind || f.kind === row.class) && (!f.rarities.length || f.rarities.includes(row.rarity))
    && f.traits.every(t => t === "enhanced_skill" ? row[t] > 0 && row[t] !== 65535 : row[t])
    && (["locked", "favorite", "equipped", "legality"] as const).every(k => !f[k] || String(row[k]) === f[k])
    && (!f.minLevel || row.level >= +f.minLevel) && (!f.maxLevel || row.level <= +f.maxLevel)
    && (!f.minPlus || row.plus >= +f.minPlus) && (!f.maxPlus || row.plus <= +f.maxPlus)
    && (!f.query.trim() || text(row).toLowerCase().includes(f.query.trim().toLowerCase()));
}
export function toggle<T>(values: T[], key: T) {
  return values.includes(key) ? values.filter(v => v !== key) : [...values, key];
}
export function selectRows(current: Set<number>, rows: Item[], invert: boolean) {
  const next = new Set(current);
  for (const row of rows) {
    if (invert && next.has(row.slot)) next.delete(row.slot);
    else next.add(row.slot);
  }
  return next;
}
