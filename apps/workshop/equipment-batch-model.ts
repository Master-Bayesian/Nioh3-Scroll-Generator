import type { Action, Container, Policy, Receipt, Item, Review, Selection } from "../../packages/contracts/equipment-batch";

export type Trait = "set_bonus_plus" | "hell" | "enhanced_skill" | "has_star" | "defiled";
export type Filter = {
  query: string; kind: string; rarities: number[]; traits: Trait[]; locked: string; favorite: string;
  equipped: string; legality: string; graceId: number | null; setId: number | null;
  includeStarEffects: number[]; excludeStarEffects: number[];
  minLevel: string; maxLevel: string; minPlus: string; maxPlus: string;
};
export const emptyFilter: Filter = {
  query: "", kind: "", rarities: [], traits: [], locked: "", favorite: "", equipped: "", legality: "",
  graceId: null, setId: null, includeStarEffects: [], excludeStarEffects: [],
  minLevel: "", maxLevel: "", minPlus: "", maxPlus: "",
};
export type Stage =
  | { state: "browsing" | "loading" | "applying" }
  | { state: "reviewed" | "confirmed"; selection: Selection; review: Review }
  | { state: "verified" | "rejected" | "uncertain"; message: string };
export function inverted(f: Filter) {
  return !!((f.minLevel && f.maxLevel && +f.minLevel > +f.maxLevel) || (f.minPlus && f.maxPlus && +f.minPlus > +f.maxPlus));
}
export function matches(row: Item, f: Filter, text: (item: Item) => string) {
  const starIds = row.effects.filter(e => e.star).map(e => e.effect_id);
  return (!f.kind || f.kind === row.class) && (!f.rarities.length || f.rarities.includes(row.rarity))
    && (f.graceId === null || row.grace_id === f.graceId)
    && (f.setId === null || row.set_id === f.setId)
    && (!f.includeStarEffects.length || f.includeStarEffects.some(id => starIds.includes(id)))
    && (!f.excludeStarEffects.length || f.excludeStarEffects.every(id => !starIds.includes(id)))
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

export function defaultPolicy(container: Container, action: Action): Policy {
  return { exclude_equipped: container === "bag", exclude_favorites: action === "unlock" };
}

export function identityOptions(items: Item[], key: "grace_id" | "set_id", lookup: (id: number) => string | undefined) {
  const ids = [...new Set(items.map(row => row[key]).filter(id => id !== null))];
  const entries = ids.map(id => ({ id, name: lookup(id) }));
  return entries.map(({ id, name }) => ({
    id, label: name && !entries.some(o => o.id !== id && o.name === name) ? name : (name ? name + " " : "") + "[#" + id + "]",
  }));
}

export function starEffectOptions(items: readonly Item[], catalogName: (id: number) => string | undefined) {
  const counts = new Map<number, number>();
  for (const row of items) {
    const seen = new Set<number>();
    for (const effect of row.effects) {
      if (!effect.star || seen.has(effect.effect_id)) continue;
      seen.add(effect.effect_id);
      counts.set(effect.effect_id, (counts.get(effect.effect_id) ?? 0) + 1);
    }
  }
  const entries = [...counts.entries()].map(([id, count]) => ({ id, count, name: catalogName(id) }));
  return entries
    .map(({ id, count, name }) => ({
      id,
      count,
      label: name && !entries.some(o => o.id !== id && o.name === name)
        ? name
        : (name ? name + " " : "") + "[#" + id + "]",
    }))
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
}

type Terminal = Extract<Stage, { message: string }>;
export async function applyOnce(operationId: string, eligible: number,
  apply: () => Promise<unknown>, status: () => Promise<unknown>,
  describe: (error: unknown) => string, workerRejected: () => boolean): Promise<Terminal> {
  function receipt(value: unknown): Terminal | undefined {
    if (!value || typeof value !== "object" || !("equipment_batch" in value)) return;
    const r = value.equipment_batch as Partial<Receipt> | null;
    if (r?.operation_id !== operationId || typeof r.verified_unlocked !== "number" ||
      (r.state !== "verified" && r.state !== "rejected" && r.state !== "uncertain")) return;
    return { state: r.state, message: r.state === "rejected" && r.failure_code
      ? describe(r.failure_code) : r.verified_unlocked + " / " + eligible };
  }
  try {
    const result = receipt(await apply());
    if (result) return result;
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    const lostJob = reason.includes("Unknown operation job") || reason.includes("failed before recording an outcome");
    if (!lostJob && (workerRejected() || /^(?:Error: )?(?:EQUIPMENT_BATCH_[A-Z_]+|EQUIPMENT_UNLOCK_BACKUP_SOURCE_REQUIRED|CHECKPOINT_[A-Z_]+|OPERATION_REJECTED)\b/.test(reason))) {
      return { state: "rejected", message: describe(error) };
    }
  }
  try {
    return receipt(await status()) ?? { state: "uncertain", message: "" };
  } catch {
    return { state: "uncertain", message: "" };
  }
}
