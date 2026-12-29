// Inspect one additional, physically available item while preserving all
// three displayed modifier coordinates. A tie need not be a damage tie.
import type { WaterPool } from "../../packages/contracts/loadout";
import { candidatePools, createScorer, positions, type Result } from "./water-search";

type Transition = { kind: "available"; value: Result } | { kind: "unavailable" };
export type Preview =
  | { kind: "original" }
  | { kind: "comparing"; origin: Result; value: Result };

export function substitutionOptions(pool: WaterPool, current: Result) {
  const { score } = createScorer(pool);
  const pools = candidatePools(pool);
  const occupied = new Set(positions.map(slot => current.picks[slot]));
  const options = new Map<number, number[]>();

  function check(slot: number, id: number): Transition {
    if (slot === 1 || current.picks[slot] == null || occupied.has(id)) return {kind:"unavailable"};
    const picks = current.picks.slice();
    picks[slot] = id;
    const next = score(picks);
    if (next.arts !== current.arts || next.melee !== current.melee || next.factor !== current.factor) {
      return {kind:"unavailable"};
    }
    return {kind:"available", value:next};
  }

  let count = 0;
  for (const [bit,slot] of positions.entries()) {
    if (slot === 1 || current.picks[slot] === null) continue;
    const ids = pools[bit].filter(id => check(slot,id).kind === "available");
    if (!ids.length) continue;
    options.set(slot,ids);
    count += ids.length;
  }
  return {
    count,
    forSlot: (slot: number): readonly number[] => options.get(slot) ?? [],
    // Use this preview's newly evaluated list, not a stale DOM selection.
    select(slot: number, id: number): Transition {
      return options.get(slot)?.includes(id) ? check(slot,id) : {kind:"unavailable"};
    },
  };
}
