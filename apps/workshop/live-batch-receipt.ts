import type { LiveBatch } from "../../packages/contracts/protected-responses";

export const markerKey = "nioh3-review-live-batch";
const changeEvent = "nioh3-live-batch-changed";
const uuid = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const digest = /^[0-9a-f]{64}$/;
export const batchUuid = (value: unknown): value is string => typeof value === "string" && uuid.test(value);
export type BatchIdentity = Pick<LiveBatch, "batch_id" | "plan_digest">;
export type BatchReminder =
  | { kind: "none" }
  | { kind: "unavailable" }
  | { kind: "damaged"; raw: string }
  | { kind: "owned"; raw: string; ref: BatchIdentity; keys: string[] | null };

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export function readMarker(storage?: Pick<Storage, "getItem">): string | null | undefined {
  try {
    return (storage ?? localStorage).getItem(markerKey);
  } catch {
    return undefined;
  }
}

export function decodeMarker(raw: ReturnType<typeof readMarker>): BatchReminder {
  if (raw === undefined) return { kind: "unavailable" };
  if (raw === null) return { kind: "none" };
  const damaged = { kind: "damaged", raw } as const;
  if (raw.length > 65536) return damaged;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return damaged;
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) return damaged;
  const { version, batch_id, plan_digest, keys } = value as Record<string, unknown>;
  if (
    (version !== undefined && version !== 2) ||
    !batchUuid(batch_id) ||
    typeof plan_digest !== "string" ||
    !digest.test(plan_digest)
  )
    return damaged;
  const validKeys =
    Array.isArray(keys) &&
    keys.length > 0 &&
    keys.length <= 200 &&
    keys.every((key) => typeof key === "string" && key.length > 0 && key.length <= 256) &&
    new Set(keys).size === keys.length;
  // Legacy receipts can be inspected by ID even when display keys are absent.
  // A malformed display index cannot select any current cart item.
  return { kind: "owned", raw, ref: { batch_id, plan_digest }, keys: validKeys ? keys : null };
}

export function subscribeMarker(listener: () => void) {
  const changed = (event: StorageEvent) => {
    if (event.key === markerKey || event.key === null) listener();
  };
  window.addEventListener("storage", changed);
  window.addEventListener(changeEvent, listener);
  return () => {
    window.removeEventListener("storage", changed);
    window.removeEventListener(changeEvent, listener);
  };
}

function publish() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(changeEvent));
}

export function retainBatch(batch: LiveBatch, keys: string[], storage?: Store) {
  const raw = JSON.stringify({
    version: 2,
    batch_id: batch.batch_id,
    plan_digest: batch.plan_digest,
    keys,
  });
  const decoded = decodeMarker(raw);
  if (
    batch.state !== "prepared" ||
    batch.verified_count !== 0 ||
    batch.child_operation_ids.length ||
    decoded.kind !== "owned" ||
    decoded.keys?.length !== batch.count
  )
    throw Error("添加回执不匹配。");
  if (readMarker(storage) !== null) throw Error("请先核对上次添加结果。");
  try {
    (storage ?? localStorage).setItem(markerKey, raw);
    if (readMarker(storage) !== raw) throw Error("BATCH_MARKER_UNCONFIRMED");
  } catch {
    throw Error("无法保存添加记录，本次没有执行添加。请检查本地存储后重试。");
  } finally {
    publish();
  }
  return decoded;
}

/** Check ownership again after asynchronous status, cancellation or recovery.
 * A corrupt hint is archived on explicit dismissal, never on discovery. */
export function retireMarker(marker: BatchReminder, storage?: Store): boolean {
  if (marker.kind !== "owned" && marker.kind !== "damaged") return false;
  try {
    const store = storage ?? localStorage;
    if (readMarker(store) !== marker.raw) return false;
    if (marker.kind === "damaged") {
      const quarantine = markerKey + "-invalid";
      store.setItem(quarantine, marker.raw);
      if (store.getItem(quarantine) !== marker.raw || readMarker(store) !== marker.raw) return false;
    }
    store.removeItem(markerKey);
    return readMarker(store) === null;
  } catch {
    return false;
  } finally {
    publish();
  }
}

export type ItemState = "verified" | "rejected" | "not_started" | "unresolved";
export type BatchReport = {
  batch: LiveBatch;
  items: ItemState[];
  verified: string[];
  remainder: string[];
  correlated: string[];
  unresolved: boolean;
};

function isItem(value: unknown): value is ItemState {
  return value === "verified" || value === "rejected" || value === "not_started" || value === "unresolved";
}

function mismatch(): never {
  throw Error("添加回执不匹配。");
}

/** The worker's base digest is unchanged. Legacy terminal counts are useful
 * only for a complete, verified prefix. A missing index is never guessed. */
export function batchReport(
  batch: LiveBatch,
  ref: { batch_id: string; plan_digest?: string },
  keys: string[] | null,
): BatchReport {
  const { batch_id, plan_digest, state, count, verified_count: verified, child_operation_ids: ids } = batch;
  if (
    !batchUuid(batch_id) ||
    batch_id !== ref.batch_id ||
    typeof plan_digest !== "string" ||
    !digest.test(plan_digest) ||
    (ref.plan_digest !== undefined && ref.plan_digest !== plan_digest) ||
    !["prepared", "complete", "partial", "uncertain", "cancelled"].includes(state) ||
    !Number.isInteger(count) ||
    count < 1 ||
    count > 200 ||
    !Number.isInteger(verified) ||
    verified < 0 ||
    verified > count ||
    !Array.isArray(ids) ||
    ids.length > count ||
    ids.length < verified ||
    !ids.every(batchUuid) ||
    new Set(ids).size !== ids.length
  )
    mismatch();
  const states: unknown = "item_states" in batch ? batch.item_states : undefined;
  let items: ItemState[];
  if (states !== undefined) {
    if (!Array.isArray(states) || states.length !== count || !states.every(isItem)) mismatch();
    items = [...states];
  } else {
    items = Array.from({ length: count }, (_, i) =>
      i < verified
        ? "verified"
        : state === "cancelled" || state === "prepared"
          ? "not_started"
          : "unresolved",
    );
  }
  if (
    items.some(
      (item, i) =>
        (item === "verified") !== i < verified ||
        (i < ids.length ? item === "not_started" : item === "rejected") ||
        (i < ids.length - 1 && item !== "verified"),
    ) ||
    (state === "complete" && verified !== count) ||
    ((state === "prepared" || state === "cancelled") &&
      (ids.length || items.some((item) => item !== "not_started")))
  )
    mismatch();
  const correlated = keys?.length === count ? keys : [];
  return {
    batch,
    items,
    correlated,
    verified: correlated.filter((_, i) => items[i] === "verified"),
    remainder: correlated.filter((_, i) => items[i] === "not_started"),
    unresolved: state === "uncertain" || state === "prepared" || items.includes("unresolved"),
  };
}

// A sequential batch stops at its first unverified child. Trailing holes
// have no request ID and cannot be recovered by inference from the prefix.
export function pendingChild(report: BatchReport): string | undefined {
  return report.batch.child_operation_ids.find((_, i) => report.items[i] === "unresolved");
}

export type ChildCheck =
  | { kind: "none" }
  | { kind: "manual" | "recoverable" | "refresh"; operationId: string };

export function childCheck(operationId: string, snapshot: { operation_id: string; state: string }): ChildCheck {
  if (snapshot.operation_id !== operationId || !batchUuid(operationId)) mismatch();
  switch (snapshot.state) {
    case "uncertain":
      return { kind: "recoverable", operationId };
    case "dispatched_unverified":
      return { kind: "manual", operationId };
    case "prepared":
    case "preparing_preview":
    case "preview_completed":
    case "cancelled":
    case "verified":
    case "rejected_before_dispatch":
    case "rejected_before_insertion":
    case "rejected_after_preview":
    default:
      return { kind: "refresh", operationId };
  }
}
