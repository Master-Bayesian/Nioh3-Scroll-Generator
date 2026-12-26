import type { SaveInventory } from "../../packages/contracts/protected-responses";

export type DeleteTarget = { slot: number; seed: number; locked: boolean };
export type DeleteSelection = {
  identity: string;
  slots: [number, ...number[]];
  targets: DeleteTarget[];
};
type SaveReview = { planId: string; snapshotId: string; confirmed: boolean };
export type ScrollReview =
  | {kind: "preview"}
  | {kind: "live"; operation: {operation_id: string; plan_digest: string}}
  | ({kind: "edit"} & SaveReview)
  | ({kind: "delete"; selection: DeleteSelection} & SaveReview);

export function deletionSelection(source: SaveInventory, checked: readonly number[], current: number | undefined): DeleteSelection {
  const slots = checked.length ? [...checked].sort((a,b) => a-b) : current == null ? [] : [current];
  if (!slots.length || new Set(slots).size !== slots.length) throw Error("SAVE_VIEW_STALE");
  const entries = new Map(source.entries.map(entry => [entry.slot_index, entry]));
  const records = slots.map(slot => {
    const entry = entries.get(slot);
    if (!entry) throw Error("SAVE_VIEW_STALE");
    return entry;
  });
  const targets = records.map(entry => ({
    slot: entry.slot_index, seed: entry.header.seed, locked: !!entry.locked,
  }));
  // Older snapshots can omit record_hex. The exact snapshot and projected
  // record still distinguish two copies of a scroll with the same seed.
  const identity = JSON.stringify([source.save_id, source.snapshot_id, source.source_sha256, targets,
    records.map(entry => entry.record_hex ?? [entry.header, entry.effects])]);
  return {identity, slots: [slots[0], ...slots.slice(1)], targets};
}
