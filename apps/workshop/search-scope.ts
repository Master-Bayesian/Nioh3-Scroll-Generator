import type { Query } from "./model";
import type { Pool } from "./installed-catalog";

/** The settings that decide which conditions a scroll can have at all. */
export type Scope = Required<Pick<Query, "ng" | "rarity">> & { calamityExtra: boolean };
export type PoolLookup = (scope: Scope) => Pool | undefined;
export type ConditionKind = "effects" | "graces" | "enemies" | "rules";
export type Elsewhere<K extends ConditionKind = ConditionKind> = {
  kind: K;
  name: string;
  item: Pool[K][number];
  scope: Scope;
};

const journeys = [1, 2, 3, 4, 5];
const rarities = [3, 4, 5];
const sameScope = (a: Scope, b: Scope) =>
  a.ng === b.ng && a.rarity === b.rarity && a.calamityExtra === b.calamityExtra;

/**
 * Every other scope, the smallest change first: the journey alone, then the
 * rarity alone, then both. Deep Shura comes after the normal tier.
 */
export function otherScopes(current: Scope): Scope[] {
  const cost = (s: Scope) =>
    (s.rarity === current.rarity ? 0 : s.ng === current.ng ? 100 : 200) +
    Math.abs(s.ng - current.ng) * 10 +
    Math.abs(s.rarity - current.rarity) * 2 +
    Number(s.calamityExtra !== current.calamityExtra);
  return journeys
    .flatMap((ng) =>
      rarities.flatMap((rarity) =>
        (ng === 5 ? [false, true] : [false]).map((calamityExtra) => ({ ng, rarity, calamityExtra })),
      ),
    )
    .filter((scope) => !sameScope(scope, current))
    .sort((a, b) => cost(a) - cost(b));
}

/**
 * Conditions the current scope cannot offer, each with the nearest scope that
 * can. Entries are matched by name: a higher tier of an effect that is already
 * listed is not a missing condition.
 */
export function conditionsElsewhere<K extends ConditionKind>(
  kind: K,
  current: Scope,
  lookup: PoolLookup,
): Elsewhere<K>[] {
  const here = lookup(current);
  if (!here) return [];
  const known = new Set(here[kind].map((item) => item.name));
  const missing: Elsewhere<K>[] = [];
  for (const scope of otherScopes(current)) {
    for (const item of lookup(scope)?.[kind] ?? []) {
      if (known.has(item.name)) continue;
      known.add(item.name);
      missing.push({ kind, name: item.name, item: item as Pool[K][number], scope });
    }
  }
  return missing;
}

/** Names of the conditions that a scope change would drop from the query. */
export function droppedConditions(before: Query, after: Query, graceName: (id: string) => string | undefined): string[] {
  const gone = <T extends { id: string; name: string }>(a: T[], b: T[]) =>
    a.filter((item) => !b.some((kept) => kept.id === item.id)).map((item) => item.name);
  return [
    ...gone(before.effects, after.effects),
    ...before.graces.filter((id) => !after.graces.includes(id)).map((id) => graceName(id) ?? id),
    ...gone(before.enemies, after.enemies),
    ...gone(before.rules, after.rules),
    ...(before.terrains.length > after.terrains.length ? ["地形影响"] : []),
  ];
}

export type Relaxation = { label: string; subject?: string; query: Query };

/** One-step loosenings of a query, for a search that found nothing. */
export function relaxations(q: Query, graceName: (id: string) => string | undefined): Relaxation[] {
  const steps: Relaxation[] = [];
  if (q.effects.some((effect) => effect.roll > 0))
    steps.push({ label: "不限数值", query: { ...q, effects: q.effects.map((effect) => ({ ...effect, roll: 0 })) } });
  if (!q.unrestricted && q.effects.length)
    steps.push({ label: "不限定第一条词条", query: { ...q, unrestricted: true } });
  if (q.requireStarEffect)
    steps.push({ label: "不要求星号词条", query: { ...q, requireStarEffect: undefined } });
  if (q.capacities.length) steps.push({ label: "不限挑战次数", query: { ...q, capacities: [] } });
  if (q.terrains.length) steps.push({ label: "不限地形影响", query: { ...q, terrains: [] } });
  if (q.graces.length)
    steps.push({
      label: "去掉恩宠",
      subject: q.graces.length === 1 ? graceName(q.graces[0]) : undefined,
      query: { ...q, graces: [] },
    });
  for (const rule of q.rules)
    steps.push({ label: "去掉规则", subject: rule.name, query: { ...q, rules: q.rules.filter((r) => r !== rule) } });
  for (const enemy of q.enemies)
    steps.push({ label: "去掉敌人", subject: enemy.name, query: { ...q, enemies: q.enemies.filter((e) => e !== enemy) } });
  // Removing a primary would silently promote the next effect, so only the
  // other effects are offered one by one.
  for (const effect of q.effects.slice(q.unrestricted ? 0 : q.primaryCount))
    steps.push({ label: "去掉词条", subject: effect.name, query: { ...q, effects: q.effects.filter((e) => e !== effect) } });
  return steps;
}
