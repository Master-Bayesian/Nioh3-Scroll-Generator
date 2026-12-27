import type {
  TitleProgressReview, TitleProgressEdit, TitleProgressSnapshot, TitleProgressOperation,
} from "../../packages/contracts/player-editor";

export type Enhanced = TitleProgressReview["title_progress_review"];
export type TitleView = Enhanced | TitleProgressSnapshot["title_progress"];
export type ActiveRow = Extract<Enhanced["titles"][number], { editable: true }>;
export type LockReason = NonNullable<Enhanced["titles"][number]["read_only_reason"]>;
export type Projection = NonNullable<Enhanced["preview"]>;
export type Receipt = TitleProgressEdit["title_progress_edit"];
type Terminal = Extract<Receipt, { state: "verified" | "recovered" | "expired" | "rejected" | "not_admitted" }>;
export type EditorChoice = { kind: "none" } | { kind: "points"; category: number } | { kind: "title" };

export const lockReasons: Record<LockReason, string> = {
  event_kind_unsupported: "事件称号需在游戏中达成。",
  side_path_key_unsupported: "这项进度还会影响其他记录，仅供查看。",
  absent_defeat_entry_unverified: "尚无讨伐记录，请先在游戏中讨伐。",
  zero_defeat_entry_unverified: "讨伐次数为零，请先在游戏中讨伐。",
  counter_unverified: "无法核实进度，请重新读取。",
  already_at_cap: "已达最高目标值。",
  already_acquired: "已取得该称号。",
  eligibility_unverified: "尚未核实取得条件，仅供查看。",
  reward_unverified: "无法核实奖励，请重新读取恩惠点数。",
  writer_unavailable: "当前版本暂未开放称号进度修改。",
  save_mode_readonly: "存档模式仅供查看。",
};

export function assertNever(value: never): never {
  throw new Error("Unexpected title progress state: " + String(value));
}

export function effectiveCurrent(row: ActiveRow): string {
  if (row.kind === 2 && row.availability === "absent" && row.count === null && row.editable === true) return "0";
  if (row.count === null) throw new Error("Missing current count for editable title");
  return row.count;
}

export function validTarget(text: string, row: ActiveRow) {
  if (!/^[1-9][0-9]{0,7}$/.test(text)) return false;
  const target = BigInt(text), current = BigInt(effectiveCurrent(row));
  return target > current && target <= BigInt(row.max_target) && target - current <= BigInt(row.max_delta);
}

export function shortcut(row: ActiveRow, siblings: Enhanced["titles"]) {
  const current = BigInt(effectiveCurrent(row));
  const higher = siblings.filter(s => BigInt(s.threshold) > current && s.acquisition !== "acquired");
  const tier = BigInt(row.threshold) > current ? row.threshold : Math.min(...higher.map(s => s.threshold));
  if (!Number.isFinite(tier)) return null;
  const max = BigInt(row.max_target);
  return BigInt(tier) <= max ? { target: String(tier), gap: "0" }
    : { target: row.max_target, gap: String(BigInt(tier) - max) };
}

export function predictedAward(plan: Projection) {
  return plan.siblings.some(s => s.before !== "acquired" && s.after === "acquired");
}

export type Selection = Readonly<{ source: Enhanced; row: ActiveRow; generation: number; target: string }>;
type Draft = Selection & { kind: "Draft"; composing: boolean; plan?: Projection; error?: string };
export type Editing = Draft | (Selection & { kind: "Previewing"; request: Selection })
  | (Selection & { kind: "Reviewing"; plan: Projection; consent: boolean });
export type TitleState = Editing | { kind: "Browsing" } | { kind: "ReadOnly" }
  | { kind: "Submitting"; id: string } | { kind: "Checking"; id: string | null }
  | { kind: "RecoveryRequired"; id: string | null } | { kind: "Settled"; receipt: Terminal };

export type TitleEvent =
  | { type: "load"; enabled: boolean }
  | { type: "open"; source: Enhanced; row: ActiveRow; generation: number }
  | { type: "input"; target: string; composing: boolean }
  | { type: "preview"; selection: Selection }
  | { type: "reply"; selection: Selection; response?: Enhanced; error?: string }
  | { type: "review" } | { type: "consent"; checked: boolean } | { type: "back" } | { type: "cancel" }
  | { type: "submit"; id: string } | { type: "check"; id: string | null }
  | { type: "clearCheck" }
  | { type: "pending"; id: string | null } | { type: "settle"; receipt: Terminal };

export function editing(state: TitleState): state is Editing {
  switch (state.kind) {
    case "Draft": case "Previewing": case "Reviewing": return true;
    case "Browsing": case "ReadOnly": case "Checking": case "RecoveryRequired":
    case "Submitting": case "Settled": return false;
    default: return assertNever(state);
  }
}

export function editorChoice(state: TitleState, points: number | null): EditorChoice {
  if (editing(state)) return { kind: "title" };
  return points === null ? { kind: "none" } : { kind: "points", category: points };
}

export function sameSelection(a: Selection, b: Selection) {
  // Object identity binds the complete immutable source (owner, process, both snapshots)
  // and the originating row (category, kind, key and title), even after an ABA reload.
  return a.source === b.source && a.row === b.row && a.generation === b.generation && a.target === b.target;
}

export function group({ source, row }: Selection) {
  return source.titles.filter(t => t.kind === row.kind && t.key === row.key);
}

export function matchesPreview(selection: Selection, response: Enhanced, plan = response.preview) {
  const { source, row, target } = selection;
  if (!plan || !validTarget(target, row) || response.process_id !== source.process_id ||
    response.process_birth !== source.process_birth || response.owner_binding !== source.owner_binding ||
    response.snapshot_id !== source.snapshot_id || response.prestige_snapshot_id !== source.prestige_snapshot_id ||
    plan.category_id !== row.category_id || plan.kind !== row.kind || plan.key !== row.key ||
    plan.current !== effectiveCurrent(row) || plan.target !== target || plan.before.spent !== plan.expected.spent) return false;
  const active = response.titles.find(t => t.id === row.id);
  if (!active?.editable || active.key !== row.key || active.kind !== row.kind || active.category_id !== row.category_id ||
    active.availability !== row.availability || active.count !== row.count ||
    active.max_target !== row.max_target || active.max_delta !== row.max_delta) return false;
  const siblings = group(selection);
  return siblings.length === plan.siblings.length && siblings.every(t =>
    t.category_id === row.category_id && plan.siblings.some(s =>
      s.id === t.id && s.threshold === t.threshold && s.before === t.acquisition && s.nominal_fame === t.fame));
}

export function canSubmit(state: TitleState): state is Extract<Editing, {kind:"Reviewing"}> {
  return state.kind === "Reviewing" && (state.consent || !predictedAward(state.plan)) &&
    matchesPreview(state, state.source, state.plan);
}

export function titleReducer(state: TitleState, event: TitleEvent): TitleState {
  switch (event.type) {
    case "load":
      return state.kind === "RecoveryRequired" || state.kind === "Submitting" || state.kind === "Checking"
        ? state : { kind: event.enabled ? "Browsing" : "ReadOnly" };
    case "open":
      return state.kind === "Browsing" && event.source.titles.includes(event.row) && event.row.acquisition !== "acquired"
        ? { kind: "Draft", row: event.row, source: event.source, generation: event.generation, composing: false, target: "" } : state;
    case "input":
      return state.kind === "Draft" || state.kind === "Previewing"
        ? { kind: "Draft", source: state.source, row: state.row, generation: state.generation + 1,
          composing: event.composing, target: event.target } : state;
    case "preview":
      return state.kind === "Draft" && !state.composing && validTarget(state.target, state.row) &&
        state === event.selection ? { ...state, kind: "Previewing", request: event.selection } : state;
    case "reply": {
      if (state.kind !== "Previewing" || state.request !== event.selection || !sameSelection(state, event.selection)) return state;
      const plan = event.response && matchesPreview(state, event.response) ? event.response.preview : null;
      return { ...state.request, kind: "Draft", composing: false, plan: plan ?? undefined,
        error: plan ? undefined : event.error ?? "游戏进程或角色状态已变化，请重新读取称号进度。" };
    }
    case "review":
      return state.kind === "Draft" && state.plan
        ? { ...state, kind: "Reviewing", plan: state.plan, consent: false } : state;
    case "consent": return state.kind === "Reviewing" ? { ...state, consent: event.checked } : state;
    case "back": return state.kind === "Reviewing" ? { ...state, kind: "Draft", composing: false } : state;
    case "cancel": return editing(state) ? { kind: "Browsing" } : state;
    case "submit": return canSubmit(state) ? { kind: "Submitting", id: event.id } : state;
    case "check":
      return "id" in state && state.id && state.id !== event.id ? state : { kind: "Checking", id: event.id };
    case "clearCheck":
      return (state.kind === "Checking" || state.kind === "RecoveryRequired") && !state.id ? {kind:"ReadOnly"} : state;
    case "pending":
      return { kind: "RecoveryRequired", id: "id" in state && state.id ? state.id : event.id };
    case "settle":
      return (state.kind === "Checking" || state.kind === "Submitting") && state.id === event.receipt.operation_id
        ? { kind: "Settled", receipt: event.receipt } : state;
    default: return assertNever(event);
  }
}

export function editRequest(state: Extract<Editing, {kind:"Reviewing"}>, id: string): TitleProgressOperation {
  const { process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id } = state.source;
  return { method: "runtime.title_progress_edit", params: {
    process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id,
    kind: state.row.kind, key: state.row.key, target: state.target,
    operation_id: id, review_id: state.plan.review_id, confirmed: true,
  } };
}

export const titleStorageKey = "nioh3-title-progress-operation-v1";
const operationId = (value: unknown): value is string =>
  typeof value === "string" && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(value);
export function retainedId(storage: Storage) {
  const id = storage.getItem(titleStorageKey);
  if (id !== null && !operationId(id)) throw Error("TITLE_PROGRESS_RECEIPT_IO");
  return id;
}

/** Only a global journal read may displace a malformed hint. A valid UUID
 * still needs its own status and, if absent, the worker's no-write proof. */
export function reconcileTitleHint(storage: Storage, global: Receipt): string | null {
  if (global.state === "none" ? global.operation_id !== null : !operationId(global.operation_id))
    throw Error("TITLE_PROGRESS_RECEIPT_IO");
  const raw = storage.getItem(titleStorageKey);
  if (raw === null || operationId(raw)) return raw;
  const quarantine = titleStorageKey + "-invalid";
  storage.setItem(quarantine, raw);
  if (storage.getItem(quarantine) !== raw || storage.getItem(titleStorageKey) !== raw)
    throw Error("TITLE_PROGRESS_ID_CONFLICT");
  if (global.operation_id) storage.setItem(titleStorageKey, global.operation_id);
  else storage.removeItem(titleStorageKey);
  if (retainedId(storage) !== global.operation_id) throw Error("TITLE_PROGRESS_RECEIPT_IO");
  return global.operation_id;
}
export function retain(storage: Storage, id: string) {
  const existing = retainedId(storage);
  if (existing && existing !== id) throw Error("TITLE_PROGRESS_ID_CONFLICT");
  storage.setItem(titleStorageKey, id);
  if (retainedId(storage) !== id) throw Error("TITLE_PROGRESS_RECEIPT_IO");
}
export function terminal(receipt: Receipt): receipt is Terminal {
  switch (receipt.state) {
    case "not_admitted": return receipt.outcome === "not_applied";
    case "recovered": case "verified": case "rejected": case "expired": return true;
    case "none": case "prepared": case "attempted": case "uncertain": return false;
    default: return assertNever(receipt);
  }
}
export function clearMatching(storage: Storage, receipt: Receipt) {
  if (terminal(receipt) && retainedId(storage) === receipt.operation_id) storage.removeItem(titleStorageKey);
}
export function legacyTitleStatus(error: unknown) {
  const code = error && typeof error === "object" && "code" in error ? error.code : error;
  return /\b(UNKNOWN_METHOD|METHOD_NOT_FOUND|INVALID_REQUEST|UNSUPPORTED_METHOD)\b/.test(String(code));
}

export async function titleStatus(id?: string | null) {
  const reply = await window.operations.execute({ method: "runtime.title_progress_status", params: id ? {operation_id:id} : {} });
  if (!reply || !("title_progress_edit" in reply)) throw Error("TITLE_PROGRESS_UNAVAILABLE");
  return reply.title_progress_edit;
}
