import type { EquipmentAddition } from "../../packages/contracts/protected-responses";

export const LIVE_EQUIPMENT_ADD_STORAGE = "nioh3-live-equipment-add";
export const LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE = LIVE_EQUIPMENT_ADD_STORAGE + "-universal-v2";

export type LiveEquipmentAddOutcomeState = EquipmentAddition["equipment_add"]["state"];
export type SettledEquipmentAddState =
  | "verified"
  | "cancelled"
  | "rejected_before_dispatch"
  | "rejected_before_insertion";

export type StoredEquipmentAddGuard =
  | { kind: "none" }
  | { kind: "candidate"; operationId: string }
  | { kind: "blocked_malformed" }
  | { kind: "blocked_unreadable" };

export type EquipmentAddReconcileOutcome =
  | { kind: "clear" }
  | {
      kind: "blocked";
      operationId: string | null;
      reason: "pending" | "malformed" | "unreadable" | "rpc_error";
    };

export type StorageReader = Pick<Storage, "getItem">;
export type StorageReadWrite = Pick<Storage, "getItem" | "removeItem">;

const UUID_PATTERN = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const settledOperationIds = new Set<string>();
const inFlightReconciliations = new Map<string, Promise<EquipmentAddReconcileOutcome>>();
const listeners = new Set<() => void>();

export function isCanonicalUuid(value: unknown): value is string {
  return typeof value === "string" && UUID_PATTERN.test(value);
}

/**
 * Exhaustive classification of backend live equipment-add states.
 * Only definite settled outcomes (verified without unverified fields, cancelled,
 * or definite pre-write refusal) unblock navigation. Every pending, uncertain,
 * dispatched-unverified, or unknown state fails closed.
 */
export function classifyEquipmentAddState(
  state: unknown,
  enhancedSkillUnverified?: boolean,
): "settled" | "blocking" {
  if (enhancedSkillUnverified === true) return "blocking";
  switch (state as LiveEquipmentAddOutcomeState) {
    case "verified":
    case "cancelled":
    case "rejected_before_dispatch":
    case "rejected_before_insertion":
      return "settled";
    case "prepared":
    case "uncertain":
    case "dispatched_unverified":
      return "blocking";
    default:
      return "blocking";
  }
}

export function isSettledEquipmentAddResult(
  addition: { state: LiveEquipmentAddOutcomeState; enhanced_skill_unverified?: boolean } | null | undefined,
): addition is { state: SettledEquipmentAddState; enhanced_skill_unverified?: false } {
  return !!addition && classifyEquipmentAddState(addition.state, addition.enhanced_skill_unverified) === "settled";
}

function defaultStorage(): StorageReadWrite | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/**
 * Inspect durable live equipment-add storage keys without clearing anything.
 * Fails closed when storage cannot be read, JSON is corrupt, UUIDs are invalid,
 * or the primary and universal storage keys disagree on operation_id.
 */
export function inspectStoredEquipmentAdd(storage?: StorageReader | null): StoredEquipmentAddGuard {
  const store = storage === undefined ? defaultStorage() : storage;
  if (!store) return { kind: "blocked_unreadable" };
  let raw: string | null;
  let universal: string | null;
  try {
    raw = store.getItem(LIVE_EQUIPMENT_ADD_STORAGE);
    universal = store.getItem(LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE);
  } catch {
    return { kind: "blocked_unreadable" };
  }
  if (!raw && !universal) return { kind: "none" };
  if (raw) {
    let parsed: { operation_id?: unknown } | null = null;
    try {
      parsed = JSON.parse(raw) as { operation_id?: unknown } | null;
    } catch {
      return { kind: "blocked_malformed" };
    }
    if (!parsed || typeof parsed !== "object" || !isCanonicalUuid(parsed.operation_id)) {
      return { kind: "blocked_malformed" };
    }
    if (universal !== null && universal !== parsed.operation_id) {
      return { kind: "blocked_malformed" };
    }
    return { kind: "candidate", operationId: parsed.operation_id };
  }
  return isCanonicalUuid(universal)
    ? { kind: "candidate", operationId: universal }
    : { kind: "blocked_malformed" };
}

/** Remove persisted live-add keys only when they still match `operationId`. */
export function clearSettledEquipmentAddStorage(operationId: string, storage?: StorageReadWrite | null): void {
  const store = storage === undefined ? defaultStorage() : storage;
  if (!store) return;
  try {
    const raw = store.getItem(LIVE_EQUIPMENT_ADD_STORAGE);
    if (raw !== null) {
      const parsed = JSON.parse(raw) as { operation_id?: unknown } | null;
      if (parsed && typeof parsed === "object" && parsed.operation_id === operationId) {
        store.removeItem(LIVE_EQUIPMENT_ADD_STORAGE);
      }
    }
  } catch {
    /* Fail closed on corrupt/unreadable storage without touching unrelated entries. */
  }
  try {
    if (store.getItem(LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE) === operationId) {
      store.removeItem(LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE);
    }
  } catch {
    /* Ignore read-only storage errors; in-memory settled set still tracks this exact ID. */
  }
}

export function subscribeEquipmentAddGuard(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function notifyEquipmentAddGuardChanged(): void {
  for (const listener of listeners) listener();
}

export function observeEquipmentAddResult(
  addition: { operation_id: string; state: LiveEquipmentAddOutcomeState; enhanced_skill_unverified?: boolean },
  storage?: StorageReadWrite | null,
): "settled" | "blocking" {
  const classification = classifyEquipmentAddState(addition.state, addition.enhanced_skill_unverified);
  if (classification === "settled") {
    settledOperationIds.add(addition.operation_id);
    clearSettledEquipmentAddStorage(addition.operation_id, storage);
  } else {
    settledOperationIds.delete(addition.operation_id);
  }
  notifyEquipmentAddGuardChanged();
  return classification;
}

/** Durable UI ownership starts before prepare. Settled records do not block navigation. */
export function pendingEquipmentAddition(storage?: StorageReader | null): boolean {
  const guard = inspectStoredEquipmentAdd(storage);
  switch (guard.kind) {
    case "none":
      return false;
    case "candidate":
      return !settledOperationIds.has(guard.operationId);
    case "blocked_malformed":
    case "blocked_unreadable":
      return true;
  }
}

function isMatchingStatusReply(
  reply: unknown,
  operationId: string,
): reply is { equipment_add: { operation_id: string; state: LiveEquipmentAddOutcomeState; enhanced_skill_unverified?: boolean } } {
  if (!reply || typeof reply !== "object" || !("equipment_add" in reply)) return false;
  const addition = (reply as { equipment_add?: unknown }).equipment_add;
  if (!addition || typeof addition !== "object") return false;
  const record = addition as { operation_id?: unknown; state?: unknown };
  return record.operation_id === operationId && typeof record.state === "string";
}

/**
 * Reconcile a persisted live equipment-add operation read-only via
 * `runtime.equipment_add_status`. Clears storage only when the backend
 * confirms a settled outcome for that exact `operation_id`; keeps storage
 * intact and blocks navigation on pending, unknown, or transport-failed states.
 */
export async function reconcilePendingEquipmentAddition(
  queryStatus: (operationId: string) => Promise<unknown>,
  storage?: StorageReadWrite | null,
): Promise<EquipmentAddReconcileOutcome> {
  const guard = inspectStoredEquipmentAdd(storage);
  switch (guard.kind) {
    case "none":
      return { kind: "clear" };
    case "blocked_malformed":
      return { kind: "blocked", operationId: null, reason: "malformed" };
    case "blocked_unreadable":
      return { kind: "blocked", operationId: null, reason: "unreadable" };
    case "candidate": {
      const { operationId } = guard;
      if (settledOperationIds.has(operationId)) {
        clearSettledEquipmentAddStorage(operationId, storage);
        notifyEquipmentAddGuardChanged();
        return { kind: "clear" };
      }
      const existing = inFlightReconciliations.get(operationId);
      if (existing) return existing;
      const task = (async (): Promise<EquipmentAddReconcileOutcome> => {
        try {
          const reply = await queryStatus(operationId);
          if (!isMatchingStatusReply(reply, operationId)) {
            return { kind: "blocked", operationId, reason: "rpc_error" };
          }
          const outcome = observeEquipmentAddResult(reply.equipment_add, storage);
          return outcome === "settled"
            ? { kind: "clear" }
            : { kind: "blocked", operationId, reason: "pending" };
        } catch {
          return { kind: "blocked", operationId, reason: "rpc_error" };
        }
      })().finally(() => {
        if (inFlightReconciliations.get(operationId) === task) {
          inFlightReconciliations.delete(operationId);
        }
      });
      inFlightReconciliations.set(operationId, task);
      return task;
    }
  }
}

export interface LoadoutNavigationSnapshot {
  reviewRequired: boolean;
  blocksLocal: () => boolean;
  enterLoadout: () => void;
  onBlocked: () => void;
}

/**
 * Complete an async `openSection("loadout")` request after reconciling a
 * persisted live-add guard. Reads live blocking/navigation state from
 * `latestRef` and aborts silently whenever `epochRef` changed in flight
 * (e.g., mode switch, unmount, another tab click, or new local blocker).
 */
export async function completePendingLoadoutNavigation(
  epochRef: { current: number },
  latestRef: { current: LoadoutNavigationSnapshot },
  queryStatus: (operationId: string) => Promise<unknown>,
  storage?: StorageReadWrite | null,
): Promise<"entered" | "blocked" | "cancelled"> {
  const token = ++epochRef.current;
  const outcome = await reconcilePendingEquipmentAddition(queryStatus, storage);
  if (token !== epochRef.current) return "cancelled";
  const current = latestRef.current;
  if (outcome.kind === "clear" && !current.reviewRequired && !current.blocksLocal()) {
    current.enterLoadout();
    return "entered";
  }
  current.onBlocked();
  return "blocked";
}

export function resetEquipmentAddGuardStateForTests(): void {
  settledOperationIds.clear();
  inFlightReconciliations.clear();
}
