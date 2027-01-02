import type { EquipmentAddition } from "../../../packages/contracts/protected-responses";
import { invalidateSessionReads } from "./session-reads";

type Invoke = (channel: string, value?: unknown) => Promise<unknown>;

const REPORTING_CHANNELS = new Set([
  "review:copy-log",
  "review:feedback",
  "review:log",
  "review:copy",
  "review:window",
]);

const TRACED_CHANNELS = new Set([
  "core:start",
  "core:cancel",
  "core:restart",
  "operations:select",
  "operations:prepare-count",
  "operations:prepare-scroll-edit",
  "operations:install",
  "operations:live-add",
  "operations:generate",
  "operations:native-search",
  "operations:capture-grace",
  "operations:bind-cache",
  "operations:execute",
  "operations:cancel",
  "review:prepare-cart",
  "review:visual-addon",
  "review:update",
]);

const loadoutMethods = new Set([
  "save.loadout_index", "runtime.loadout_index", "save.loadout_detail", "runtime.loadout_detail",
  "save.loadout_review", "save.prepare_loadout_items", "save.prepare_loadout_preset", "save.prepare_loadout_equip",
]);
const routine = /^(save|runtime|search)\.(equipment_affix_search|equipment_rules|equipment_selection|equipment_definitions|effect_values|character(?:_snapshot)?|inventory(?:_snapshot)?|backups|skill_capacity|catalog|equipment_(?:grace_)?seeds|title_progress_snapshot|prestige_snapshot|player_resources|shura_jade_snapshot)$/;
const playerWrites = new Set(["runtime.player_edit", "runtime.player_recover", "runtime.player_status"]);
const observation = new Set(["operations:snapshot", "operations:current", "operations:cancel"]);
const otherMethods = /^(?:runtime\.(?:(?:title_progress|prestige|shura_jade)_(?:status|recover|edit)|(?:count|live_add|live_batch|equipment_add)_(?:prepare|execute|recover|cancel|status)|(?:start|stop)_override|status|scroll_edit_prepare|character_edit|menu_selection|compatibility|reset_live_add_lock|skill_capacity_markers|generate|search|capture_grace|apply_equipment_batch|equipment_batch_status|equipment_unlock_all)|save\.(?:commit|operation|operations|prepare_(?:edit|delete|restore|resign|install|install_many|equipment_batch|equipment_unlock_all|character_edit)|discover|register|audit_scrolls|discard|grace_search|soul_core_search|recycle_backups|shura_jade_prepare)|(?:save|runtime)\.(?:equipment_collection|equipment_batch_review|equipment_unlock_preview|scroll_completion_predict|scroll_completion_plan)|catalog\.import_names)$/;
const visualActions = new Set([
  "inspect", "live_status", "quick_install", "install", "update", "uninstall", "recover", "save_settings", "apply_preset",
]);
const knownChannels = new Set([
  ...TRACED_CHANNELS, ...observation, "operations:resign", "core:catalog", "core:snapshot", "core:current",
  "core:handshake", "core:recommended-level", "core:feasibility", "pc30001:catalog", "review:game-installation",
  "review:favorites", "review:auxiliary", "review:preview", "review:retain", "review:release", "support:ready",
  "support:reset", "support:diagnostics", "support:export", "review:export-loadout", "review:reveal-exported-loadout",
]);

// Keep the vocabulary explicit. Shape checks alone also admit identifiers, paths
// disguised as tokens and arbitrary strings supplied by a mismatched worker.
const diagnosticCodes = new Set([
  "AFFIX_BOUNDS", "AFFIX_BUSY", "AFFIX_PREVIEW", "AFFIX_QUERY_INVALID", "AFFIX_WORKER_FAILED", "BROKER_FAILED",
  "CANDIDATE_NOT_INSTALLABLE", "CATALOG_UNAVAILABLE", "CHECKPOINT_REFUSED", "COMPATIBILITY_AUDIT_FAILED",
  "COMPATIBILITY_BACKUP_REQUIRED", "COMPATIBILITY_BACKUP_UNVERIFIED", "COMPATIBILITY_CONFIRMATION_REQUIRED",
  "COMPATIBILITY_FEATURE_UNSUPPORTED", "COMPATIBILITY_IDENTITY_CHANGED", "COMPATIBILITY_PLAN_EXPIRED",
  "COMPATIBILITY_PLAN_MISMATCH", "COMPATIBILITY_RESOURCE_CONTEXT_CHANGED", "CONTRACT_MISMATCH", "CURSOR_STALE",
  "EQUIPMENT_ADDITION_RESULT_EXPECTED", "EQUIPMENT_BACKUP_SOURCE_REQUIRED",
  "EQUIPMENT_INVENTORY_FULL", "EQUIPMENT_ADD_PENDING",
  "EQUIPMENT_ADD_NATIVE_PENDING", "EQUIPMENT_ADD_BUSY",
  "EQUIPMENT_ADD_BUILD", "EQUIPMENT_ADD_PREVIEW_CHANGED",
  "EQUIPMENT_ADD_SOURCE_CHANGED", "EQUIPMENT_ADD_BACKUP_CHANGED",
  "EQUIPMENT_ADD_CHECKPOINT", "EQUIPMENT_ADD_INVENTORY_CHANGED",
  "EQUIPMENT_ADD_SKILL_UNVERIFIED", "EQUIPMENT_ADD_UNCERTAIN",
  "EQUIPMENT_ADD_UNVERIFIED", "EQUIPMENT_ADD_REJECTED",
  "EQUIPMENT_HELL_COMBINATION_UNSUPPORTED", "EQUIPMENT_RARITY_UNSUPPORTED",
  "EQUIPMENT_UNLOCK_BACKUP_SOURCE_REQUIRED", "EXPORTED_LOADOUT_NOT_FOUND",
  "UPDATE_ARCHIVE_INVALID", "UPDATE_ASSET_INVALID", "UPDATE_ASSET_ORIGIN_INVALID", "UPDATE_CANDIDATE_CHANGED",
  "UPDATE_CHANNEL_MISMATCH", "UPDATE_DISK_FULL", "UPDATE_FILE_DENIED", "UPDATE_FILE_FAILED",
  "UPDATE_HASH_MISMATCH", "UPDATE_INSTALL_FAILED", "UPDATE_KEY_INVALID", "UPDATE_MANIFEST_INVALID",
  "UPDATE_NETWORK_INTERRUPTED", "UPDATE_NETWORK_TIMEOUT", "UPDATE_NETWORK_UNREACHABLE", "UPDATE_NOT_READY",
  "UPDATE_ORIGIN_INVALID", "UPDATE_PACKAGE_INVALID", "UPDATE_PROFILE_INVALID", "UPDATE_RATE_LIMITED",
  "UPDATE_RESPONSE_INVALID", "UPDATE_RESPONSE_TOO_LARGE", "UPDATE_SERVER_REFUSED", "UPDATE_SIGNATURE_INVALID",
  "UPDATE_STAGE_CHANGED", "UPDATE_STAGE_EXISTS", "UPDATE_STAGE_INVALID", "UPDATE_TARGET_INVALID",
  "UPDATE_TOO_LARGE", "UPDATE_TOO_MANY_FILES", "UPDATE_VERSION_MISMATCH",
  "FILE_VERSION_UNREADABLE", "FRAME_TOO_LARGE", "GAME_EXECUTABLE_AMBIGUOUS", "GAME_EXECUTABLE_INVALID",
  "GAME_EXECUTABLE_NOT_FOUND", "GAME_EXECUTABLE_SELECTION_INVALID", "GAME_EXECUTABLE_UNREADABLE",
  "GAME_EXECUTABLE_UNSUPPORTED", "GAME_INSTALL_CONFIG_INVALID", "GAME_INSTALL_INSPECTION_FAILED",
  "GAME_RUNNING", "GAME_RUNNING_CLOSE_REQUIRED", "GAME_VERSION_MALFORMED", "GAME_VERSION_MISMATCH",
  "GAME_VERSION_UNAVAILABLE", "GAME_VERSION_UNREADABLE", "GAME_VERSION_UNSUPPORTED",
  "GAME_VERSION_UNSUPPORTED_PLATFORM", "HANDSHAKE_REQUIRED", "INVALID_BUDGET", "INVALID_ENHANCED_SKILL",
  "INVALID_FRAME_SIZE", "INVALID_LOADOUT_EXPORT", "INVALID_LOADOUT_RESULT", "INVALID_REQUEST", "INVALID_ROLE",
  "INVALID_TITLE_PROGRESS_RESULT", "INVALID_WORKER_RESPONSE", "JADE_BUDGET_UNDERFLOW",
  "JADE_GAIN_DELTA_INVALID", "JADE_HELD_CAPACITY", "JADE_LEDGER_UNAVAILABLE", "JADE_NOTIFICATION_UNAVAILABLE",
  "JADE_OVERFLOW", "JADE_READ_DENIED", "JADE_STACK_ABSENT", "JADE_STAT_UNAVAILABLE", "JOB_OBSERVE_FAILED",
  "LOADOUT_AMBIGUOUS", "LOADOUT_CAPACITY", "LOADOUT_COVERAGE_INCOMPLETE", "LOADOUT_EQUIP_INCOMPATIBLE",
  "LOADOUT_EQUIP_NO_CHANGES", "LOADOUT_EXPORT_FAILED", "LOADOUT_FAILED", "LOADOUT_FIELD",
  "LOADOUT_ITEM_IN_STORAGE", "LOADOUT_LAYOUT", "LOADOUT_MISSING_ITEMS",
  "LOADOUT_OPT_ACTIVE", "LOADOUT_OPT_ALIAS", "LOADOUT_OPT_BANKS",
  "LOADOUT_OPT_ACTOR",
  "LOADOUT_OPT_ITEM",
  "LOADOUT_OPT_GROWTH",
  "LOADOUT_OPT_EFFECT",
  "LOADOUT_OPT_REPLAY",
  "LOADOUT_OPT_ACTION",
  "LOADOUT_OPT_MOTIONS",
  "LOADOUT_OPT_CATALOG", "LOADOUT_OPT_GAME", "LOADOUT_OPT_LAYOUT",
  "LOADOUT_OPT_LINKS", "LOADOUT_OPT_POOL", "LOADOUT_OPT_RECORD",
  "LOADOUT_OPT_REVISION", "LOADOUT_OPT_ROLE", "LOADOUT_OPT_SEARCH",
  "LOADOUT_OPT_SELECTION", "LOADOUT_OPT_STAGE", "LOADOUT_OPT_TABLES",
  "LOADOUT_READ_CONTEXT", "LOADOUT_READ_INSTALL",
  "LOADOUT_PACKAGE",
  "LOADOUT_PRESET_FULL", "LOADOUT_PRESET_NAME_INVALID", "LOADOUT_PRESET_OCCUPIED", "LOADOUT_REFERENCE",
  "LOADOUT_REVEAL_FAILED", "LOADOUT_STALE", "LOADOUT_UNSUPPORTED", "OFFLINE_WORKER_CLOSED", "OPERATION_FAILED",
  "OPERATION_REJECTED", "PACKAGE_VERIFICATION_FAILED", "PC30001_INVALID_DATA", "PC30001_SOURCE_MISSING",
  "PLAYER_EDIT_REFUSED", "PLAYER_RESOURCE_AMBIGUOUS_PROCESS", "PLAYER_RESOURCE_CHARACTER_UNLOADED",
  "PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE", "PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH",
  "PLAYER_RESOURCE_CLAN_RECORD_MISSING", "PLAYER_RESOURCE_CLAN_TENURE_BLOCKS_RANK",
  "PLAYER_RESOURCE_GLORY_DESYNC", "PLAYER_RESOURCE_INGOT_ABSENT", "PLAYER_RESOURCE_INGOT_UNAVAILABLE",
  "PLAYER_RESOURCE_LAYOUT_UNAVAILABLE", "PLAYER_RESOURCE_MODULE_UNAVAILABLE", "PLAYER_RESOURCE_NO_CHANGE",
  "PLAYER_RESOURCE_OPEN_DENIED", "PLAYER_RESOURCE_PROCESS_ABSENT", "PLAYER_RESOURCE_REFUSED",
  "SCROLL_ENCOUNTER_INVALID", "SCROLL_ENCOUNTER_UNSUPPORTED", "SCROLL_TERRAIN_LOCKED",
  "PLAYER_RESOURCE_SNAPSHOT_STALE", "PLAYER_RESOURCE_UNSUPPORTED", "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE",
  "PLAYER_UNAVAILABLE", "PRESTIGE_CHARACTER_UNLOADED", "PRESTIGE_RECOVERY_REQUIRED", "PRESTIGE_REFUSED",
  "PRESTIGE_STALE", "PRESTIGE_STATE_INVALID", "PRESTIGE_UNSUPPORTED", "PRIVATE_OPERATION_JOB", "READ_FAILED",
  "REQUEST_REJECTED", "RESET_WORKER_BUSY", "RESOURCE_MISMATCH", "RUST_PROTECTED_WORKER_MISSING",
  "RUST_WORKER_CHANGED", "RUST_WORKER_MISSING", "SAVE_ACTIVE_REFERENCE", "SAVE_BACKUP_REQUIRED",
  "SAVE_COMMIT_UNCERTAIN", "SAVE_LOCKED", "SAVE_PLAN_EXPIRED",
  "SAVE_PLAN_IDENTITY_MISMATCH", "SAVE_PLAN_MISMATCH", "SAVE_PRE_INTENT_REFUSED", "SAVE_UNREADABLE",
  "SAVE_VIEW_STALE", "SEARCH_FAILED", "SEARCH_INVALID_REQUEST", "SOURCE_STALE", "TITLE_PROGRESS_CANCELLED",
  "TITLE_PROGRESS_DISPATCH_UNCERTAIN", "TITLE_PROGRESS_GATE_UNVERIFIED", "TITLE_PROGRESS_IDLE_TIMEOUT",
  "TITLE_PROGRESS_ID_CONFLICT", "TITLE_PROGRESS_MODE_BLOCKED", "TITLE_PROGRESS_NOT_INCREASING",
  "TITLE_PROGRESS_OWNER_PENDING", "TITLE_PROGRESS_READBACK_MISMATCH", "TITLE_PROGRESS_READ_ONLY",
  "TITLE_PROGRESS_RECEIPT_IO", "TITLE_PROGRESS_RECOVERY_REQUIRED", "TITLE_PROGRESS_REFUSED",
  "TITLE_PROGRESS_REWARD_INVALID", "TITLE_PROGRESS_STALE", "TITLE_PROGRESS_TARGET_LIMIT",
  "TITLE_PROGRESS_UNAVAILABLE", "TITLE_PROGRESS_UNSUPPORTED", "TOO_MANY_REQUESTS", "UNEXPECTED_RESPONSE_ID",
  "UNSUPPORTED_EXECUTABLE_VERSION", "UNSUPPORTED_GAME_VERSION", "VISUAL_ADDON_INVALID",
  "VISUAL_ADDON_RELEASE_UNAVAILABLE", "VISUAL_ADDON_REQUIRED", "VISUAL_CONFIRM_ADDON", "VISUAL_CONFIRM_DXGI",
  "VISUAL_DOWNLOAD_INVALID", "VISUAL_FILES_CHANGED", "VISUAL_FILE_INVALID", "VISUAL_GAME_DIR_REQUIRED",
  "VISUAL_GAME_STATE_UNKNOWN", "VISUAL_HASH_MISMATCH", "VISUAL_IO_FAILED", "VISUAL_LOADER_CONFLICT",
  "VISUAL_NETWORK_FAILED", "VISUAL_OTHER_ADDONS_CONSENT", "VISUAL_RECOVERY_REQUIRED", "VISUAL_REQUEST_INVALID",
  "VISUAL_RESHADE_ARCHIVE_INVALID", "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE", "VISUAL_RESHADE_INVALID",
  "VISUAL_RESHADE_REQUIRED", "VISUAL_RESHADE_STANDARD_UNSUPPORTED", "VISUAL_SETTINGS_INVALID",
  "WORKER_BACKEND_ESCAPES_PACKAGE", "WORKER_BACKEND_MALFORMED", "WORKER_BACKEND_MISSING",
  "WORKER_BACKEND_RESOURCE_MISSING", "WORKER_BACKEND_ROLE_BINARY", "WORKER_BACKEND_ROLE_MISSING",
  "WORKER_BACKEND_ROLE_NOT_PACKAGED", "WORKER_BACKEND_ROOTS_DISAGREE", "WORKER_BACKEND_SCHEMA_UNSUPPORTED",
  "WORKER_BACKEND_UNREADABLE", "WORKER_BACKEND_UNSUPPORTED", "WORKER_ERROR", "WORKER_EXIT_UNKNOWN",
  "WORKER_HANDSHAKE_FAILED", "WORKER_JOB_PENDING", "WORKER_NOT_SENT", "WORKER_PIPE_CLOSED",
  "WORKER_RECONCILIATION_REQUIRED", "WORKER_START_FAILED", "WORKER_TIMEOUT", "WORKER_UNAVAILABLE",
]);
const knownReasons = new Set([
  "signature_mismatch", "thresholds_mismatch", "wrapper_mismatch", "account_pointer_invalid",
  "memory_read_failed", "value_out_of_range", "mirror_out_of_range", "glory_mirror_mismatch",
  "unknown_current_clan", "current_clan_mirror_mismatch", "corrupted_clan_table", "contribution_overflow",
  "state_changed_while_reading", "held_read_failed", "held_framing_mismatch", "held_unrecognized_item_flags",
  "storage_read_failed", "storage_framing_mismatch", "storage_unrecognized_item_flags", "sequence_mismatch",
  "mirror_mismatch", "record_missing", "clock_pointer_invalid", "clock_changed_while_reading",
  "clock_frequency_invalid", "clock_arithmetic_out_of_bounds", "clock_platform_unsupported", "absent",
  "blocked", "unknown",
]);
const knownStates = new Set([
  "queued", "running", "cancel_requested", "cancelling", "completed", "failed", "cancelled",
  "verified", "rejected", "uncertain", "expired", "partial", "rejected_before_dispatch", "rejected_before_insertion", "not_applied",
  "not_admitted", "pending", "none", "unknown", "committed", "committed_with_warning", "not_committed",
  "dispatched_unverified", "prepared", "recovered", "released", "retained", "accepted", "unavailable", "ready",
]);
const PLAYER_RESOURCE_MODULES = ["ingot", "fragments", "glory", "clans"] as const;

type Data = Record<string, unknown>;
type Fields = Record<string, string | number | boolean | undefined>;
const object = (value: unknown): Data | null => value && typeof value === "object" ? value as Data : null;
const counter = (value: unknown) =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : undefined;
const known = (set: ReadonlySet<string>, value: unknown) =>
  typeof value === "string" && set.has(value) ? value : undefined;
function knownMethod(value: unknown) {
  return typeof value === "string" && (routine.test(value) || playerWrites.has(value) ||
    loadoutMethods.has(value) || otherMethods.test(value)) ? value : undefined;
}

/** Extract the outer discriminator. The detail is untrusted, never a display or log field. */
export function parseBackendError(error: unknown): { code: string; detail: string } {
  const payload = object(error);
  const text = typeof error === "string" ? error : payload?.message;
  const raw = typeof text === "string" ? text.trim().replace(/^(?:(?:Uncaught\s+)?Error:\s*)+/, "") : "";
  if (payload && "code" in payload) {
    const code = payload.code;
    if (typeof code !== "string" || !/^[A-Z][A-Z_0-9]{1,63}$/.test(code)) return { code: "", detail: "" };
    return { code, detail: raw.startsWith(code + ":") ? raw.slice(code.length + 1).trim() : raw };
  }
  if (raw.startsWith("{")) {
    try {
      const parsed = object(JSON.parse(raw));
      if (parsed && "code" in parsed) return parseBackendError(parsed);
    } catch { /* A malformed envelope has no trustworthy discriminator. */ }
    return { code: "", detail: "" };
  }
  const match = /^([A-Z][A-Z_0-9]{1,63})(?::\s*([\s\S]*))?$/.exec(raw);
  return match ? { code: match[1], detail: match[2] ?? "" } : { code: "", detail: raw };
}

export function startupMetadata(detail: string) {
  const match = /^(?:archive 03 member (\d{1,10}) )?origin=(host|catalog|offline_search|save|runtime) phase=(arguments|archive_member|resource_context|binary_identity|spawn|handshake|protocol|timeout|unknown_exit)(?: os_error=(\d{1,10}))?$/.exec(detail);
  if (!match || Number(match[1]) > 0xffffffff || Number(match[4]) > 0xffffffff) return undefined;
  return { origin: match[2], phase: match[3], member: match[1], os_error: match[4] };
}

/** Only the running executable can establish this evidence. Never derive it from the installed version. */
export function runtimeBindingMetadata(code: string, detail: string) {
  if (!["PRESTIGE_UNSUPPORTED", "TITLE_PROGRESS_UNSUPPORTED", "PLAYER_RESOURCE_UNSUPPORTED",
    "COMPATIBILITY_FEATURE_UNSUPPORTED"].includes(code)) return undefined;
  const match = /^origin=runtime phase=(version|binary_identity|verify) game_version=(\d{1,5}(?:\.\d{1,5}){3}) reference_match=(true|false)$/.exec(detail);
  if (!match || !match[2].split(".").every(part => Number(part) <= 65535 && String(Number(part)) === part)) return undefined;
  const [, phase, game_version, reference] = match;
  const reference_match = reference === "true";
  if ((phase === "binary_identity" && reference_match) ||
      (phase === "verify" && (!reference_match || code !== "PRESTIGE_UNSUPPORTED"))) return undefined;
  return { origin: "runtime", phase, game_version, reference_match };
}

export function isDiagnosticCode(code: string): boolean {
  return diagnosticCodes.has(code);
}

function failureFields(error: unknown, fallback: string): Fields {
  const { code, detail } = parseBackendError(error);
  const inner = code === "OPERATION_REJECTED" && detail.startsWith("COMPATIBILITY_FEATURE_UNSUPPORTED: ")
    ? parseBackendError(detail) : { code, detail };
  const binding = runtimeBindingMetadata(inner.code, inner.detail);
  if (binding) return { code: inner.code, ...binding };
  return isDiagnosticCode(code) ? { code, ...startupMetadata(detail) } : { code: fallback };
}

const encoder = new TextEncoder();
const byteLength = (text: string) => encoder.encode(text).length;
// RFC3339 milliseconds, a space, "[client]" and a trailing space. LF is excluded.
const bodyLimit = 299 - 34;
function clientLine(header: string, fields: Fields, modules: readonly string[] = []): string {
  const parts = Object.entries(fields).filter(([, value]) => value !== undefined);
  // Header and fields come only from fixed tags, enums, booleans and safe counters.
  // Keep JSON summaries compatible with the broker. Its metadata projection is
  // shorter than the JSON and accepts complete module tokens and an omitted count.
  let count = modules.length;
  let omitted = 0;
  for (;;) {
    const summary = Object.fromEntries(parts);
    if (count) summary.modules = modules.slice(0, count).join(",");
    if (omitted) summary.omitted = omitted;
    const line = `${header} ${JSON.stringify(summary)}`;
    if (byteLength(line) <= bodyLimit) return line;
    if (count) count--;
    else if (!parts.pop()) return "redacted";
    omitted++;
  }
}

// Origin, phase, OS error, member and action must reach the host as named tokens.
function tokens(fields: Fields): string {
  return Object.entries(fields).filter(([, value]) => value !== undefined)
    .map(([key, value]) => `${key}=${value}`).join(" ");
}

function playerModules(data: Data | null, unavailableOnly = false): string[] {
  const modules = object(object(data?.player_resources)?.modules);
  const parts: string[] = [];
  for (const name of PLAYER_RESOURCE_MODULES) {
    const slice = object(modules?.[name]);
    if (!slice || slice.status === "not_requested") continue;
    if (slice.status === "unavailable") {
      parts.push(`${name}:unavailable(${known(knownReasons, slice.reason_code) ?? "unknown"})`);
    } else if (!unavailableOnly && slice.status === "available") {
      let reason: string | undefined;
      if (name === "ingot" && slice.ingot_ownership_state === "unavailable")
        reason = known(knownReasons, slice.ingot_ownership_reason) ?? "unknown";
      if (name === "ingot" && slice.ingot_ownership_state === "absent") reason = "absent";
      if (name === "glory" && slice.editable === false)
        reason = known(knownReasons, slice.edit_block_reason) ?? "blocked";
      if (name === "clans" && slice.current_clan_state === "record_missing") reason = "record_missing";
      if (name === "clans" && slice.current_clan_state === "tenure_clock_unavailable")
        reason = "clock:" + (known(knownReasons, slice.clock_reason) ?? "unknown");
      parts.push(`${name}:ok` + (reason ? `(${reason})` : ""));
    }
  }
  return parts;
}

function jobFrom(result: unknown): Data | null {
  const value = object(result);
  const job = object(value?.job) ?? value;
  return job && typeof job.state === "string" && ("job_id" in job || "kind" in job) ? job : null;
}

/** Pure formatter, also exercised at the largest safe request/time counters. */
export function readTraceLine(channel: string, id: number, method: string, elapsed: number, result: unknown) {
  const data = object(jobFrom(result)?.result ?? result);
  const rows = [
    ...["slots", "values", "items", "equipment", "backups", "rows", "outcomes", "random_pool"].map(key => data?.[key]),
    object(data?.title_progress_review)?.titles, object(data?.title_progress)?.titles,
    object(data?.prestige)?.categories, object(data?.player_resources)?.clans,
  ].find(Array.isArray);
  const header = `[operation] accepted request=${counter(id) ?? 0} channel=${known(knownChannels, channel) ?? "other"}`;
  return clientLine(header, { method: knownMethod(method), elapsed_ms: counter(elapsed), rows: rows?.length },
    method === "runtime.player_resources" ? playerModules(data) : []);
}

async function bestEffort(action: () => Promise<unknown>, timeoutMs: number): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      Promise.resolve().then(action).then(() => undefined, () => undefined),
      new Promise<void>(resolve => { timer = setTimeout(resolve, timeoutMs); }),
    ]);
  } finally { clearTimeout(timer); }
}

function failedJob(job: Data, method: string | undefined): Fields {
  const phase = object(job.progress)?.phase;
  const failure = failureFields(job.error, method && routine.test(method) ? "READ_FAILED" : "OPERATION_FAILED");
  return {
    method, ...failure,
    state: "failed", phase: failure.phase ?? (phase === "prepare" || phase === "scan" ? phase : "failed"),
    sequence: counter(job.sequence),
  };
}

type Outcome =
  | { kind: "accepted"; fields?: Fields }
  | { kind: "failed"; fields: Fields }
  | { kind: "partial"; fields: Fields; modules: string[] };

function readOutcome(method: string, job: Data | null, reply: Data | null): Outcome {
  // Select by request before considering the returned kind or nested business
  // states. Even a well-formed, misrouted write receipt must stay out of a read.
  if (job && job.kind !== method) return { kind: "failed", fields: { method, code: "INVALID_WORKER_RESPONSE" } };
  if (job?.state === "failed") return { kind: "failed", fields: failedJob(job, method) };
  if (method === "runtime.player_resources") {
    if (job || !object(reply?.player_resources))
      return { kind: "failed", fields: { method, code: "INVALID_WORKER_RESPONSE" } };
    const modules = playerModules(reply, true);
    if (modules.length)
      return { kind: "partial", fields: { method, code: "PLAYER_RESOURCE_MODULE_UNAVAILABLE" }, modules };
  }
  return { kind: "accepted" };
}

function playerOutcome(method: string, job: Data | null, reply: Data | null): Outcome {
  if (job && (job.kind !== method || method === "runtime.player_status"))
    return { kind: "failed", fields: { method, code: "INVALID_WORKER_RESPONSE" } };
  if (job?.state === "failed") return { kind: "failed", fields: failedJob(job, method) };
  if (job && job.state !== "completed")
    return { kind: "accepted", fields: { method, state: known(knownStates, job.state) ?? "unknown" } };
  const receipt = object((job ? object(job.result) : reply)?.player_edit);
  const state = known(knownStates, receipt?.state);
  if (!state || !["verified", "rejected", "uncertain", "not_applied", "expired"].includes(state))
    return { kind: "failed", fields: { method, code: "INVALID_WORKER_RESPONSE" } };
  // A passive lookup with no pending operation returns missing(None, "rejected").
  if (method === "runtime.player_status" && state === "rejected" &&
      receipt?.operation_id === null && receipt.field === null && receipt.error === null)
    return { kind: "accepted", fields: { method, state: "none" } };
  if (state === "rejected" || state === "uncertain" || receipt?.error)
    return { kind: "failed", fields: { method, state, ...failureFields(receipt?.error, "OPERATION_FAILED") } };
  return { kind: "accepted", fields: { method, state } };
}

// Map only the fixed equipment protocol vocabulary. Neither paths, operation
// IDs nor free-form worker details belong in support logs.
function equipmentFailure(method: string | undefined, error: unknown, state: string, skill = false): Fields {
  const { code, detail } = parseBackendError(error);
  const phase = method?.endsWith("_prepare") ? "prepare" : method?.endsWith("_execute") ? "dispatch"
    : method?.endsWith("_recover") ? "recover" : "observe";
  const fields = (cause: string): Fields => ({ method, phase, state, code: cause });
  if (skill) return fields("EQUIPMENT_ADD_SKILL_UNVERIFIED");
  if (code !== "OPERATION_FAILED" && isDiagnosticCode(code)) return fields(code);
  if (detail === "Another native executor is admitting an operation" ||
      detail === "Equipment addition requires an idle runtime host" ||
      detail === "Operation already submitted or executor is occupied") return fields("EQUIPMENT_ADD_BUSY");
  if (detail === "Recover the previous equipment addition before preparing another")
    return fields("EQUIPMENT_ADD_PENDING");
  if (/^Previous native operation [0-9a-f-]{36} is unresolved; recover it, never replay$/i.test(detail))
    return fields("EQUIPMENT_ADD_NATIVE_PENDING");
  if (detail === "Equipment addition requires the pinned executable") return fields("EQUIPMENT_ADD_BUILD");
  if (detail === "Equipment preview changed inventory or allocated a serial") return fields("EQUIPMENT_ADD_PREVIEW_CHANGED");
  if (detail.startsWith("Source save changed after equipment preparation at ")) return fields("EQUIPMENT_ADD_SOURCE_CHANGED");
  if (detail.startsWith("Verified backup changed after equipment preparation at ")) return fields("EQUIPMENT_ADD_BACKUP_CHANGED");
  if (/^(Equipment save checkpoint |A verified save checkpoint |Source save cannot be read at |Verified backup cannot be read at )/.test(detail))
    return fields("EQUIPMENT_ADD_CHECKPOINT");
  if (/^Equipment (mode changed after preview|changed after preview|changed during the read)/.test(detail))
    return fields("EQUIPMENT_ADD_INVENTORY_CHANGED");
  if (state === "uncertain") return fields("EQUIPMENT_ADD_UNCERTAIN");
  if (state === "dispatched_unverified") return fields("EQUIPMENT_ADD_UNVERIFIED");
  if (state === "rejected_before_dispatch" || state === "rejected_before_insertion")
    return fields("EQUIPMENT_ADD_REJECTED");
  return fields("OPERATION_FAILED");
}

function equipmentOutcome(method: string | undefined, job: Data | null, reply: Data | null): Outcome {
  const invalid: Outcome = { kind: "failed", fields: { method, code: "INVALID_WORKER_RESPONSE" } };
  if (job && job.kind !== undefined && job.kind !== method) return invalid;
  if (job?.state === "failed") return { kind: "failed", fields: equipmentFailure(method, job.error, "failed") };
  if (job && job.state !== "completed")
    return { kind: "accepted", fields: { method, state: known(knownStates, job.state) ?? "unknown" } };
  const addition = object((job ? object(job.result) : reply)?.equipment_add);
  if (!addition) return invalid;
  const state = known(knownStates, addition.state) as EquipmentAddition["equipment_add"]["state"] | undefined;
  if (state === undefined) return invalid;
  const skill = addition.enhanced_skill_unverified === true;
  switch (state) {
    case "verified":
    case "prepared":
    case "cancelled":
      if (!skill && !addition.error) return { kind: "accepted", fields: { method, state } };
      return { kind: "failed", fields: equipmentFailure(method, addition.error, state, skill) };
    case "uncertain":
    case "rejected_before_dispatch":
    case "rejected_before_insertion":
    case "dispatched_unverified":
      return { kind: "failed", fields: equipmentFailure(method, addition.error, state, skill) };
    default: return invalid;
  }
}

function operationOutcome(method: string | undefined, job: Data | null, reply: Data | null): Outcome {
  if (method && routine.test(method)) return readOutcome(method, job, reply);
  if (method && playerWrites.has(method)) return playerOutcome(method, job, reply);
  if (method?.startsWith("runtime.equipment_add_")) return equipmentOutcome(method, job, reply);
  if (job?.state === "failed") return { kind: "failed", fields: failedJob(job, method) };
  // Legacy business failures may be nested. Project states and closed codes
  // only, even when neither the request nor the poll identifies the operation.
  const inspect = (value: Data | null, depth: number): Fields | undefined => {
    if (!value || depth > 4) return;
    if (value.state === "failed") return failedJob(value, method);
    const state = known(knownStates, value.commit_status ?? value.state);
    if (state && ["not_committed", "unknown", "committed_with_warning", "uncertain", "rejected_before_dispatch", "partial", "rejected"].includes(state)) {
      return { method, state, ...failureFields(value.warning ?? value.error, "OPERATION_FAILED") };
    }
    if (!method && object(value.equipment_add)) {
      const outcome = equipmentOutcome(undefined, null, value);
      if (outcome.kind === "failed") return outcome.fields;
    }
    for (const key of ["job", "result", "live_add", "live_batch"]) {
      const failure = inspect(object(value[key]), depth + 1);
      if (failure) return failure;
    }
  };
  const failure = inspect(reply, 0);
  return failure ? { kind: "failed", fields: failure } : { kind: "accepted" };
}

function failureLine(header: string, fields: Fields, modules?: string[]) {
  const { origin, phase, member, os_error, game_version, reference_match, ...rest } = fields;
  if (!origin) return clientLine(header, fields, modules);
  return clientLine(header + " " + tokens({ origin, phase, member, os_error, game_version, reference_match }), rest, modules);
}

type LoadoutReader = "optimizer" | "detail" | "index" | "unknown";
function loadoutLine(method: string, elapsed: number, input: unknown, failure?: unknown,
  reader?: LoadoutReader, phase?: "dispatch" | "observe", state?: string) {
  const params = object(object(input)?.params);
  const refs = params?.choices ?? params?.selected_refs;
  return failureLine("[loadout]", {
    method, elapsed_ms: counter(elapsed),
    ...(reader ? {reader, phase, state} : {
      bytes: typeof params?.package === "string" ? byteLength(params.package) : 0,
      count: Array.isArray(refs) ? Math.min(30, refs.length) : 0,
    }),
    ...(failure === undefined ? {} : failureFields(failure, "LOADOUT_FAILED")),
  });
}

/** Add bounded, best-effort support capture around a desktop transport. */
export function createDiagnosticInvoker(rawInvoke: Invoke, diagnosticTimeoutMs = 750): Invoke {
  let requestSequence = 0;
  const jobStates = new Map<string, string>();
  // The public job kind is shared by ordinary detail and optimizer requests.
  // Retain a fixed label only for the lifetime of that job.
  const readers = new Map<string, LoadoutReader>();
  function traceRead(method: string, elapsed: number, input: unknown, failure?: unknown, job?: Data | null) {
    if (method !== "save.loadout_detail" && method !== "save.loadout_index")
      return loadoutLine(method, elapsed, input, failure);
    const cmd = object(input);
    const submitted = cmd?.method === method;
    const id = typeof job?.job_id === "string" ? job.job_id : undefined;
    const reader = method === "save.loadout_index" ? "index"
      : submitted ? (object(cmd?.params)?.water === true ? "optimizer" : "detail")
      : (id && readers.get(id)) || "unknown";
    const state = known(knownStates, job?.state);
    if (id && submitted) {
      readers.set(id, reader);
      if (readers.size > 64) readers.delete(readers.keys().next().value!);
    }
    if (id && (state === "failed" || state === "completed" || state === "cancelled")) readers.delete(id);
    return loadoutLine(method, elapsed, input, failure, reader, submitted ? "dispatch" : "observe", state);
  }
  const scheduled = new Map<string, number>();
  const write = (message: string) => bestEffort(
    () => rawInvoke("review:log", message), diagnosticTimeoutMs,
  );

  const recordJobTransition = (channel: string, job: Data, method: string | undefined) => {
    if (typeof job.job_id !== "string") return;
    const state = known(knownStates, job.state) ?? "unknown";
    if (jobStates.get(job.job_id) === state) return;
    jobStates.set(job.job_id, state);
    if (jobStates.size > 64) jobStates.delete(jobStates.keys().next().value!);
    // A finished job can still carry an unsettled title edit. Name why.
    const edit = object(object(job.result)?.title_progress_edit);
    void write(clientLine(`[operation-job] channel=${channel}`, { kind: method, state, sequence: counter(job.sequence),
      ...(edit ? { code: known(diagnosticCodes, edit.error) } : {}) }));
  };

  const report = (channel: string, failure: Fields, modules?: string[], deduplicate = true) => {
    const line = failureLine(`[automatic-failure] channel=${channel}`, failure, modules);
    const now = Date.now();
    // Independent writes: an in-flight A must neither consume B nor mark it as
    // reported. Never use raw failure detail as a key for unknown rejections.
    if (deduplicate) {
      const previous = scheduled.get(line);
      if (previous !== undefined && now - previous < 10_000) return;
      scheduled.delete(line);
      scheduled.set(line, now);
      if (scheduled.size > 64) scheduled.delete(scheduled.keys().next().value!);
    }
    return write(line);
  };

  return async (channel: string, value: unknown = null) => {
    if (REPORTING_CHANNELS.has(channel)) return rawInvoke(channel, value);
    const id = ++requestSequence;
    const input = object(value);
    const method = knownMethod(input?.method);
    const safeChannel = known(knownChannels, channel) ?? "other";
    const action = channel === "review:visual-addon" ? known(visualActions, input?.action) : undefined;
    const traced = TRACED_CHANNELS.has(channel) && !(channel === "review:update" && input?.action === "status");
    const header = (kind: string) => `[operation] ${kind} request=${id} channel=${safeChannel}` + (action ? ` action=${action}` : "");
    const started = Date.now();
    const elapsed = () => counter(Date.now() - started) ?? 0;
    if (typeof input?.method === "string" && /\.(?:commit|operation|recycle_backups|.*_execute|.*_recover|backup|restore|resign)$/.test(input.method))
      invalidateSessionReads();

    if (channel === "review:export-loadout" || channel === "review:reveal-exported-loadout") {
      const bytes = typeof input?.content === "string" ? byteLength(input.content) : 0;
      const logExport = (extra: Fields) =>
        write(clientLine("[loadout]", { channel, elapsed_ms: elapsed(), bytes, ...extra }));
      try {
        const result = await rawInvoke(channel, value);
        await logExport(channel === "review:export-loadout"
          ? { saved: object(result)?.saved === true } : { revealed: object(result)?.revealed === true });
        return result;
      } catch (error) {
        await logExport({ code: channel === "review:export-loadout" ? "LOADOUT_EXPORT_FAILED" : "LOADOUT_REVEAL_FAILED" });
        throw error;
      }
    }
    const loadout = method && loadoutMethods.has(method) ? method : undefined;
    const read = method && routine.test(method);
    if (traced && !read && !loadout && !observation.has(channel))
      await write(clientLine(header("start"), { method }));

    let result: unknown;
    try {
      result = await rawInvoke(channel, value);
    } catch (error) {
      try {
        if (loadout) await write(traceRead(loadout, elapsed(), value, error ?? null));
        else {
          const fallback = observation.has(channel) ? "JOB_OBSERVE_FAILED" : read ? "READ_FAILED" :
            channel === "review:visual-addon" ? "REQUEST_REJECTED" : "OPERATION_FAILED";
          const failure: Fields = method?.startsWith("runtime.equipment_add_")
            ? equipmentFailure(method, error, "failed") : { method, ...failureFields(error, fallback) };
          if (traced) await write(failureLine(header("error"), failure));
          await report(safeChannel, failure, undefined, failure.code !== fallback);
        }
      } catch { /* Diagnostics must never replace the original rejection. */ }
      throw error;
    }
    try {
      const job = jobFrom(result);
      const effective = method ?? knownMethod(job?.kind);
      if (effective && loadoutMethods.has(effective)) {
        await write(traceRead(effective, elapsed(), value, job?.state === "failed" ? job.error ?? null : undefined, job));
        return result;
      }
      const outcome = operationOutcome(effective, job, object(result));
      if (job && (!method || method === job.kind)) recordJobTransition(safeChannel, job, effective);
      if (outcome.kind !== "accepted")
        await report(safeChannel, outcome.fields, outcome.kind === "partial" ? outcome.modules : undefined);
      if (outcome.kind !== "failed" && traced) {
        if (read && method) void write(readTraceLine(channel, id, method, elapsed(), result));
        else await write(clientLine(header("accepted"), {
          method: effective, elapsed_ms: elapsed(), state: known(knownStates, job?.state), ...outcome.fields,
        }));
      }
    } catch { /* An unexpected reply shape must not turn success into failure. */ }
    return result;
  };
}
