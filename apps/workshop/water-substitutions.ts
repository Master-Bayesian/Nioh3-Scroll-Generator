// Inspect one additional, physically available item while preserving all
// three displayed modifier coordinates. A tie need not be a damage tie.
import type { WaterItem, WaterPool } from "../../packages/contracts/loadout";
import { bonusSets } from "./loadout-model";
import {
  candidatePools, createScorer, modifiersFromVec, positions, type Result,
} from "./water-search";

type Transition = { kind: "available"; value: Result } | { kind: "unavailable" };
export type Preview =
  | { kind: "original" }
  | { kind: "comparing"; origin: Result; value: Result };

const zeroVec = [0, 0, 0, 0, 0, 0, 0, 0, 0];

function hasReduction(row: WaterItem) {
  return row.lines.some(line => line.group === 0x38ba || line.id === 39430 || line.id === 21460);
}

function contributes(slot: number, row: WaterItem) {
  return slot !== 0 && slot !== 2 && !(slot >= 3 && slot <= 9 && !(row.mask & (1 << slot)));
}

export function substitutionOptions(pool: WaterPool, current: Result) {
  const { score, totalsFor, rowVecs, markers } = createScorer(pool);
  const pools = candidatePools(pool);
  const occupied = new Set(positions.map(slot => current.picks[slot]));
  const baseTotal = totalsFor(current.picks).total;
  const rows = pool.rows;
  const reduces = rows.map(hasReduction);
  const options = new Map<number, number[]>();
  const verified = new Map<number, Map<number, Result>>();
  const trialVec = [0, 0, 0, 0, 0, 0, 0, 0, 0];

  function sameSetContribution(slot: number, oldId: number, newId: number) {
    if (slot >= 22) return true;
    if (reduces[oldId] !== reduces[newId]) return false;
    if (slot === 10) return true;
    const oldRow = rows[oldId], newRow = rows[newId];
    const oldMarker = oldRow.level > 0 ? markers[oldId] : undefined;
    const newMarker = newRow.level > 0 ? markers[newId] : undefined;
    if (oldMarker === undefined && newMarker === undefined) return true;
    if (oldMarker !== newMarker) return false;
    const oldLevel = Math.min(oldRow.level, 200);
    const newLevel = Math.min(newRow.level, 200);
    if (oldLevel !== newLevel) return false;
    if (bonusSets[oldMarker!].kind === "grace") return true;
    return oldRow.item === newRow.item && oldRow.enhanced === newRow.enhanced;
  }

  function evaluate(slot: number, id: number): Result | null {
    const oldId = current.picks[slot];
    if (slot === 1 || oldId == null || occupied.has(id)) return null;
    if (sameSetContribution(slot, oldId, id)) {
      const oldVec = contributes(slot, rows[oldId]) ? rowVecs[oldId] : zeroVec;
      const newVec = contributes(slot, rows[id]) ? rowVecs[id] : zeroVec;
      for (let i = 0; i < 9; i++) trialVec[i] = baseTotal[i] - oldVec[i] + newVec[i];
      const mod = modifiersFromVec(trialVec);
      if (mod.arts !== current.arts || mod.melee !== current.melee || mod.factor !== current.factor) {
        return null;
      }
    }
    const picks = current.picks.slice();
    picks[slot] = id;
    const next = score(picks);
    if (next.arts !== current.arts || next.melee !== current.melee || next.factor !== current.factor) {
      return null;
    }
    return next;
  }

  let count = 0;
  for (const [bit, slot] of positions.entries()) {
    if (slot === 1 || current.picks[slot] === null) continue;
    const ids: number[] = [];
    let slotCache: Map<number, Result> | undefined;
    for (const id of pools[bit]) {
      const next = evaluate(slot, id);
      if (!next) continue;
      ids.push(id);
      if (!slotCache) {
        slotCache = new Map();
        verified.set(slot, slotCache);
      }
      slotCache.set(id, next);
    }
    if (!ids.length) continue;
    options.set(slot, ids);
    count += ids.length;
  }
  return {
    count,
    forSlot: (slot: number): readonly number[] => options.get(slot) ?? [],
    // Use this preview's newly evaluated list, not a stale DOM selection.
    select(slot: number, id: number): Transition {
      const cached = verified.get(slot)?.get(id);
      // Result contains mutable arrays. Each caller owns an independent preview.
      return cached ? { kind: "available", value: structuredClone(cached) } : { kind: "unavailable" };
    },
  };
}
