import type { WaterItem, WaterPool, WaterReport } from "../../packages/contracts/loadout";
import { collectSets, setMarker } from "./loadout-model";

export const positions = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 22, 23];
export const goals = ["均衡", "伤害词条优先", "节省精力优先"] as const;
export type Goal = (typeof goals)[number];
type Picks = (number | null)[];
type Totals = Map<number, number>;
const f = Math.fround;
const names = new Map([
  [0xaf2c, "武技伤害"], [0xeb7a, "近距离攻击伤害"], [0x30a6, "近距离攻击减耗"],
  [0xbe59, "近战减耗"], [0x0fb2, "减耗"], [0x0bf9, "武技减耗"],
  [0x5592, "耗精增加"], [0x4298, "耗精降低"], [0xe947, "普通武技减耗"],
]);

export function describe(item: WaterItem) {
  return item.lines.flatMap(line => {
    const name = names.get(line.group);
    if (name) return [name + " " + line.value / 10 + "%"];
    return line.group === 0x38ba ? ["套装需求 −1"] : [];
  }).join(" · ");
}

function gear(item: WaterItem, slot: number) {
  return {
    kind: slot >= 22 ? "soul_core" as const : slot === 10 || slot === 21 ? "scroll" as const : "equipment" as const,
    fields: { level: item.level, set_bonus_plus: item.enhanced },
    item_id: item.item,
    effects: item.lines.map(line => ({effect_id: line.group === 0x38ba ? 39430 : line.id})),
  };
}
export function marker(item: WaterItem, slot: number) {
  return setMarker(gear(item, slot));
}

// Ordinary paid high stance. Keep agility and the example budget separate.
export function modifiers(totals: Totals) {
  const v = (key: number) => f((totals.get(key) ?? 0) / 1000);
  let factor = f(1 - f(v(0x30a6) + v(0xbe59)));
  for (const key of [0x0fb2, 0x0bf9, 0x5592, 0x4298, 0xe947]) {
    factor = f(factor * f(1 + (key === 0x5592 ? 1 : -1) * v(key)));
  }
  return { factor: Math.max(f(0.1), factor), arts: totals.get(0xaf2c) ?? 0, melee: totals.get(0xeb7a) ?? 0 };
}

export function contacts(factor: number, budget = 1237) {
  let remaining = budget;
  let phase = 0;
  const rate = f(factor * f(0.95));
  while (remaining > 0) {
    const cost = phase === 0 ? 200 : phase % 2 ? 70 : 80;
    remaining = f(remaining - f(rate * cost));
    phase++;
  }
  return 2 * (phase + 1);
}

function add(totals: Totals, key: number, value: number) {
  if (names.has(key)) totals.set(key, (totals.get(key) ?? 0) + value);
}

export type Result = ReturnType<typeof modifiers> & {
  picks: Picks; sets: ReturnType<typeof collectSets>; changes: number; reinforcement: number; levels: number;
};
export type Comparison = {
  actual: Result; baseline: Result; choices: Record<Goal, Result>;
  pools: number[][]; evaluations: number; hand: number | null; covered?: string;
};
const effects = new Map<number, string>();

function rank(a: Result, goal: Goal) {
  const bonus = a.arts + a.melee;
  switch (goal) {
    case "均衡": return (1000 + bonus) / a.factor;
    case "伤害词条优先": return bonus;
    case "节省精力优先": return -a.factor;
  }
}
function prefer(a: Result, b: Result, goal: Goal) {
  return (rank(a,goal) - rank(b,goal) || rank(a,"均衡") - rank(b,"均衡")
    || a.reinforcement - b.reinforcement || b.changes - a.changes || a.levels - b.levels) > 0;
}

export function candidatePools(pool: WaterPool) {
  const reserved = new Set(pool.current.slice(24));
  return positions.map((slot, bit) => pool.rows.flatMap((row, index) =>
    (row.mask & (1 << bit)) && !(slot >= 22 && reserved.has(index)) ? [index] : []));
}

// This evaluator also scores the small exhaustive reference populations. It
// deliberately uses the original UI set collector and the full chosen rows.
export function createScorer({rows, current}: WaterPool) {
  const gearRows = rows.map(item => gear(item, 0));
  const markers = gearRows.map(setMarker);
  const perRow = rows.map(row => row.lines.filter(line => names.has(line.group)));
  const fixed = new Map<number, number>();
  for (const id of current.slice(24)) {
    if (id !== null) for (const line of perRow[id]) add(fixed,line.group,line.value);
  }
  const ninja = collectSets(current.slice(11,22).flatMap((id,i) =>
    id === null ? [] : [gear(rows[id],11+i)]), effects);
  for (const set of ninja) for (const reward of set.rewards) {
    if (reward.cross_style) add(fixed,reward.reward_group_id,reward.value);
  }
  let evaluations = 0;
  function score(picks: Picks): Result {
    evaluations++;
    const total = new Map(fixed);
    const bank = [];
    let changes = 0, levels = 0;
    for (const slot of positions) {
      const id = picks[slot];
      if (id !== current[slot]) changes++;
      if (id === null) continue;
      const row = rows[id];
      if (slot < 10) bank.push(gearRows[id]);
      if (slot === 10) bank.push(gear(row,slot));
      levels += row.level + row.plus;
      if (slot === 0 || slot === 2 || (slot >= 3 && slot <= 9 && !(row.mask & (1 << slot)))) continue;
      for (const line of perRow[id]) add(total,line.group,line.value);
    }
    const sets = collectSets(bank,effects);
    for (const set of sets) for (const reward of set.rewards) add(total, reward.reward_group_id, reward.value);
    const dual = picks[1] === null ? null : rows[picks[1]];
    return {picks, sets, changes, levels, reinforcement:dual ? dual.plus * 65536 + dual.level : 0,...modifiers(total)};
  }
  return {score, markers, get evaluations() { return evaluations; }};
}

function invalid(): never {
  throw Error("INVALID_WATER_RESULT");
}

// Independently check the size of the stated domain. Items must fill an
// eligible position whenever there is a physical copy left to do so.
function perHandCount(pools: number[][]) {
  let count = BigInt(Math.max(1, pools[0].length - 1));
  for (const i of [2, 3, 4, 5, 6, 7, 10]) count *= BigInt(Math.max(1, pools[i].length));
  for (const i of [8, 11]) {
    const n = pools[i].length;
    if (n !== pools[i + 1].length || pools[i].some((id, j) => pools[i+1][j] !== id)) invalid();
    count *= BigInt(n === 0 ? 1 : n === 1 ? 2 : n * (n - 1));
  }
  return count;
}

function checkedChoices(
  report: WaterReport, current: Picks, pools: number[][], swords: number[],
  score: (picks: Picks) => Result,
) {
  const count = perHandCount(pools);
  if (report.hands.length !== swords.length ||
      (count * BigInt(swords.length)).toString() !== report.covered) invalid();
  const winners = new Map<Goal, Result>();
  for (const [index, hand] of report.hands.entries()) {
    if (hand.weapon !== swords[index] || hand.count !== count.toString() ||
        hand.goals.length !== goals.length || !pools[0].includes(hand.weapon)) invalid();
    if (!pools[1].includes(hand.weapon)) continue;
    for (const witness of hand.goals) {
      const ids = witness.picks;
      if (ids.length !== positions.length || ids[1] !== hand.weapon) invalid();
      const used = new Set<number>();
      const picks = current.slice();
      for (const [bit, slot] of positions.entries()) {
        const id = ids[bit];
        if (id === null) {
          if (pools[bit].some(v => !ids.includes(v))) invalid();
        } else {
          if (used.has(id) || !pools[bit].includes(id)) invalid();
          used.add(id);
        }
        picks[slot] = id;
      }
      const value = score(picks);
      const bits = new Uint32Array(new Float32Array([value.factor]).buffer)[0];
      if (!Number.isFinite(value.factor) || bits !== witness.factor_bits ||
          value.arts + value.melee !== witness.bonus) invalid();
      for (const goal of goals) {
        const prev = winners.get(goal);
        if (!prev || prefer(value, prev, goal)) winners.set(goal, value);
      }
    }
  }
  return {
    均衡: winners.get("均衡") ?? invalid(),
    伤害词条优先: winners.get("伤害词条优先") ?? invalid(),
    节省精力优先: winners.get("节省精力优先") ?? invalid(),
  };
}

export async function search(pool: WaterPool, weapon: number | null, stopped: () => boolean): Promise<Comparison | null> {
  const {rows, current} = pool;
  const pools = candidatePools(pool);
  const swords = pools[1];
  if (weapon !== null) pools[1] = swords.filter(i => i === weapon);
  if (!pools[1].length) throw Error("NO_DUAL");
  if (stopped()) return null;
  const evaluator = createScorer(pool);
  const {score, markers} = evaluator;
  // Normalize the held dual to position 2 without duplicating a physical copy.
  const hand = [1,0].find(i => current[i] !== null && (rows[current[i]!].mask & 2)) ?? null;
  const actualPicks = current.slice();
  if (hand === 0) [actualPicks[0],actualPicks[1]] = [actualPicks[1],actualPicks[0]];
  const actual = score(actualPicks);
  const strongest = pools[1].slice().sort((a,b) => rows[b].plus - rows[a].plus || rows[b].level - rows[a].level)[0];
  const initial = actualPicks.slice();
  const selected = weapon ?? (hand === null ? strongest : actualPicks[1]!);
  if (initial[0] === selected) initial[0] = initial[1];
  initial[1] = selected;
  const baseline = score(initial);
  switch (pool.native?.mode) {
    case "complete": {
      const report = pool.native.report;
      const choices = checkedChoices(report, current, pools, swords, score);
      const covered = weapon === null ? report.covered : perHandCount(pools).toString();
      return {actual, baseline, choices, pools, hand, evaluations: report.evaluated, covered};
    }
    case "no_dual": return invalid();
    case "bounded":
    case undefined: break;
    default: return invalid();
  }
  // The bounded fallback visits every eligible row in retained neighborhoods.
  const markersInPool = new Set<number>();
  const hints = rows.map(row => {
    const total = new Map<number,number>();
    for (const line of row.lines) add(total,line.group,line.value);
    const m = modifiers(total);
    return (1000 + m.arts + m.melee) / m.factor;
  });
  for (const [bit, candidates] of pools.entries()) {
    if (bit < 10) for (const id of candidates) if (markers[id]) markersInPool.add(markers[id]!);
    candidates.sort((a,b) => (bit === 0 || bit === 2 ? 0 : hints[b]-hints[a])
      || rows[b].plus-rows[a].plus || rows[b].level-rows[a].level);
  }
  const seeds: Result[] = [];
  for (const target of [undefined, ...markersInPool]) {
    const picks = current.slice();
    const used = new Set<number>();
    for (const bit of [1,0,2,3,4,5,6,7,8,9,10,11,12]) {
      const available = (id: number) => !used.has(id);
      const same = target && bit < 10 ? pools[bit].find(i => markers[i] === target && available(i)) : undefined;
      const id = same ?? pools[bit].find(available) ?? null;
      picks[positions[bit]] = id;
      if (id !== null) used.add(id);
    }
    seeds.push(score(picks));
  }
  const valid = (picks: Picks) => positions.every((s,bit) => {
    const id = picks[s];
    return id === null ? !pools[bit].some(i => !positions.some(t => picks[t] === i)) : pools[bit].includes(id);
  });
  if (valid(initial)) seeds.push(baseline);
  const choices: Record<Goal, Result> = {均衡:seeds[0], 伤害词条优先:seeds[0], 节省精力优先:seeds[0]};
  function consider(result: Result) {
    for (const goal of goals) {
      if (prefer(result,choices[goal],goal)) choices[goal] = result;
    }
  }
  for (const seed of seeds) consider(seed);
  for (const goal of goals) {
    seeds.sort((a,b) => Number(prefer(b,a,goal)) - Number(prefer(a,b,goal)));
    for (let best of new Set([choices[goal], ...seeds.slice(0, 3)])) {
      for (let pass = 0; pass < 3; pass++) {
        const before = best;
        for (const [bit, slot] of positions.entries()) {
          for (const id of pools[bit]) {
            const occupied = positions.findIndex(s => best.picks[s] === id);
            if (occupied === bit) continue;
            const previous = best.picks[slot];
            if (occupied >= 0 && (previous === null || !pools[occupied].includes(previous))) continue;
            const picks = best.picks.slice();
            if (occupied >= 0) picks[positions[occupied]] = previous;
            picks[slot] = id;
            const result = score(picks);
            consider(result);
            if (prefer(result, best, goal)) best = result;
          }
        }
        await new Promise(resolve => setTimeout(resolve, 0));
        if (stopped()) return null;
        if (before === best) break;
      }
    }
  }
  return {actual, baseline, choices, pools, evaluations: evaluator.evaluations, hand};
}
