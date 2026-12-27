import type { SaveSessionState } from "./save-session";

// One desktop session and its immutable, verified inventory own display evidence.
// Mutation authorization always goes through SaveSession and the protected host.
let revision = 0;
export function invalidateSessionReads() {
  revision++;
}

export function sessionOwner(state: SaveSessionState, epoch: number) {
  const { selected, inventory } = state;
  if (
    !selected ||
    !inventory ||
    selected.save_id !== inventory.save_id ||
    selected.account_id !== inventory.account_id ||
    !inventory.source_sha256
  )
    return "";
  return JSON.stringify([
    epoch,
    revision,
    selected.account_id,
    selected.save_slot,
    selected.save_id,
    inventory.snapshot_id,
    inventory.source_sha256,
  ]);
}

// Backup metadata is bound to a registered save. A failed inventory read
// must not hide its backups or authorize a restore.
export function backupOwner(state: SaveSessionState, epoch: number) {
  const { selected, inventory, uncertainOperationId } = state;
  if (!selected || (inventory && !sessionOwner(state, epoch))) return "";
  return JSON.stringify([epoch, revision, selected.account_id, selected.save_slot, selected.save_id,
    state.selectionEpoch, inventory?.snapshot_id, uncertainOperationId]);
}

export function requireReportSource<T extends {source_sha256?:string}>(report:T, expected:string) {
  if (!/^[a-f0-9]{64}$/i.test(expected) || report.source_sha256?.toLowerCase() !== expected.toLowerCase())
    throw Error("SOURCE_STALE");
  return report;
}

export function sessionRead<T>(ttl = 15_000) {
  let cached: { owner: string; pending: Promise<T>; expires: number } | undefined;
  return {
    clear() {
      cached = undefined;
    },
    read(owner: string, load: () => Promise<T>, refresh = false): Promise<T> {
      if (!owner) return load();
      if (!refresh && cached?.owner === owner && cached.expires > Date.now()) return cached.pending;
      const entry = { owner, pending: Promise.resolve().then(load), expires: Infinity };
      cached = entry;
      void entry.pending.then(
        () => {
          entry.expires = Date.now() + ttl;
        },
        () => {
          if (cached === entry) cached = undefined;
        },
      );
      return entry.pending;
    },
  };
}
