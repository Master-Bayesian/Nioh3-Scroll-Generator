import type {
  ClockUnavailableReason,
  CurrentClanState,
  GloryEditBlockReason,
  IngotOwnershipReason,
  IngotOwnershipState,
  PlayerEdit,
  PlayerResourceClanRow,
  PlayerResourceModule,
  PlayerResourceModuleReason,
  PlayerResourceModules,
  PlayerResources,
} from "../../packages/contracts/player-editor";
import { localize, localizeFormat } from "./presentation";
import { errorText, playerResourceMessages, runtimeBindingMessage } from "./public-errors";
import catalog from "./player-clans.json";

export type ResourceSection = "ingot" | "glory" | "fragments";

export interface NormalizedPlayerResources {
  process_id: number;
  process_birth: string;
  snapshot_id: string;
  modules: PlayerResourceModules;
}

type OwnershipSlice = Pick<
  PlayerResources["player_resources"],
  "ingot_owned" | "ingot_ownership_state" | "ingot_ownership_reason"
>;

const KNOWN_INGOT_REASONS: ReadonlySet<string> = new Set<IngotOwnershipReason>([
  "held_read_failed", "held_framing_mismatch", "held_unrecognized_item_flags",
  "storage_read_failed", "storage_framing_mismatch", "storage_unrecognized_item_flags",
]);

const KNOWN_MODULE_REASONS: ReadonlySet<string> = new Set<PlayerResourceModuleReason>([
  "signature_mismatch",
  "thresholds_mismatch",
  "wrapper_mismatch",
  "account_pointer_invalid",
  "memory_read_failed",
  "value_out_of_range",
  "mirror_out_of_range",
  "glory_mirror_mismatch",
  "unknown_current_clan",
  "current_clan_mirror_mismatch",
  "corrupted_clan_table",
  "contribution_overflow",
  "state_changed_while_reading",
]);

const KNOWN_CURRENT_CLAN_STATES: ReadonlySet<string> = new Set<CurrentClanState>([
  "unaffiliated",
  "synced",
  "record_missing",
  "tenure_clock_unavailable",
]);

const KNOWN_CLOCK_REASONS: ReadonlySet<string> = new Set<ClockUnavailableReason>([
  "clock_pointer_invalid",
  "clock_changed_while_reading",
  "clock_frequency_invalid",
  "clock_arithmetic_out_of_bounds",
  "clock_platform_unsupported",
]);

const KNOWN_GLORY_REASONS: ReadonlySet<string> = new Set<GloryEditBlockReason>([
  "sequence_mismatch",
  "mirror_mismatch",
]);

function coerceModuleReason(value: unknown): PlayerResourceModuleReason {
  return typeof value === "string" && KNOWN_MODULE_REASONS.has(value)
    ? (value as PlayerResourceModuleReason)
    : "memory_read_failed";
}

function coerceClockReason(value: unknown): ClockUnavailableReason | null {
  return typeof value === "string" && KNOWN_CLOCK_REASONS.has(value)
    ? (value as ClockUnavailableReason)
    : null;
}

function coerceGloryBlockReason(value: unknown): GloryEditBlockReason | null {
  return typeof value === "string" && KNOWN_GLORY_REASONS.has(value)
    ? (value as GloryEditBlockReason)
    : null;
}

export function modulesForSection(section: ResourceSection): PlayerResourceModule[] {
  switch (section) {
    case "ingot":
      return ["ingot"];
    case "fragments":
      return ["fragments"];
    case "glory":
      return ["glory", "clans"];
  }
}

/**
 * Resolve Silabar Ingot ownership strictly fail-closed.
 * Only allows writes when both `ingot_ownership_state === "owned"` and
 * `ingot_owned === true` (or legacy snapshots without `ingot_ownership_state`
 * where `ingot_owned === true`). Any unavailable or unrecognized state fails closed.
 */
export function resolveIngotOwnershipState(
  snapshot: Pick<OwnershipSlice, "ingot_owned"> & { ingot_ownership_state?: IngotOwnershipState | string },
): IngotOwnershipState {
  const raw = snapshot.ingot_ownership_state;
  if (raw === undefined) {
    return snapshot.ingot_owned === true ? "owned" : snapshot.ingot_owned === false ? "absent" : "unavailable";
  }
  switch (raw as IngotOwnershipState) {
    case "owned":
      return snapshot.ingot_owned === true ? "owned" : "unavailable";
    case "absent":
      return snapshot.ingot_owned === false ? "absent" : "unavailable";
    case "unavailable":
      return "unavailable";
    default:
      return "unavailable";
  }
}

export function canEditIngot(
  snapshot: Pick<OwnershipSlice, "ingot_owned"> & { ingot_ownership_state?: IngotOwnershipState | string },
): boolean {
  return resolveIngotOwnershipState(snapshot) === "owned";
}

const unavailable = (reason?: unknown) =>
  ({ status: "unavailable", reason_code: coerceModuleReason(reason) } as const);

function decimal(value: unknown): value is string {
  return typeof value === "string" && /^(0|[1-9][0-9]{0,19})$/.test(value) && BigInt(value) <= 0xffff_ffff_ffff_ffffn;
}

type Balance = { snapshot_id: string; value: string; max: string };

function validBalance(balance: Balance) {
  return decimal(balance.value) && decimal(balance.max) && BigInt(balance.value) <= BigInt(balance.max);
}

function ingotModule(balance: Balance, source: OwnershipSlice, legacy: boolean): PlayerResourceModules["ingot"] {
  const state = resolveIngotOwnershipState(source);
  const reason = source.ingot_ownership_reason;
  if (!validBalance(balance) || (!legacy && source.ingot_ownership_state === undefined)) return unavailable();
  if (state === "unavailable") {
    if (source.ingot_owned !== false || source.ingot_ownership_state !== "unavailable" ||
        !reason || !KNOWN_INGOT_REASONS.has(reason)) return unavailable();
    return { ...balance, status: "available", ingot_owned: false,
      ingot_ownership_state: "unavailable", ingot_ownership_reason: reason };
  }
  if (reason !== null && !(legacy && reason === undefined)) return unavailable();
  return state === "owned"
    ? { ...balance, status: "available", ingot_owned: true, ingot_ownership_state: "owned", ingot_ownership_reason: null }
    : { ...balance, status: "available", ingot_owned: false, ingot_ownership_state: "absent", ingot_ownership_reason: null };
}

function gloryModule(balance: Balance, editable: boolean, reason: unknown): PlayerResourceModules["glory"] {
  if (!validBalance(balance)) return unavailable();
  if (editable === true && reason === null) {
    return { ...balance, status: "available", editable: true, edit_block_reason: null };
  }
  const block = coerceGloryBlockReason(reason);
  return editable === false && block
    ? { ...balance, status: "available", editable: false, edit_block_reason: block }
    : unavailable();
}

const validClan = (id: number) => catalog.clans.some(c => c.id === id);

function clansModule(source: Extract<PlayerResourceModules["clans"], {status:"available"}>): PlayerResourceModules["clans"] {
  const { current_clan_id: current, current_clan_state: state, snapshot_id } = source;
  if (!KNOWN_CURRENT_CLAN_STATES.has(state) || !Array.isArray(source.clans) ||
      (state === "unaffiliated" ? current !== 0 : !validClan(current))) return unavailable();
  const ids = new Set<number>();
  const clans: PlayerResourceClanRow[] = [];
  for (const row of source.clans) {
    if (!row || !validClan(row.clan_id) || ids.has(row.clan_id) || !decimal(row.stored)) return unavailable();
    const { clan_id, stored } = row;
    ids.add(clan_id);
    if (clan_id === current && state === "tenure_clock_unavailable") {
      if (row.editable !== false || row.rank !== null || row.tenure !== null ||
          row.read_only_reason !== "tenure_clock_unavailable") return unavailable();
      clans.push({ clan_id, stored, rank: null, tenure: null, editable: false,
        read_only_reason: "tenure_clock_unavailable" });
    } else {
      if (row.editable !== true || row.read_only_reason !== null || !decimal(row.tenure) ||
          (clan_id !== current && row.tenure !== "0")) return unavailable();
      const total = BigInt(stored) + BigInt(row.tenure);
      const expected = catalog.ranks.filter(rank => BigInt(rank.minimum) <= total).length - 1;
      if (total > 0xffff_ffff_ffff_ffffn || row.rank !== expected) return unavailable();
      clans.push({ clan_id, stored, rank: row.rank, tenure: row.tenure, editable: true, read_only_reason: null });
    }
  }
  if (ids.has(current) !== (state === "synced" || state === "tenure_clock_unavailable")) return unavailable();
  const base = { status: "available", snapshot_id, current_clan_id: current, clans } as const;
  if (state === "tenure_clock_unavailable") {
    const reason = coerceClockReason(source.clock_reason);
    return reason ? { ...base, current_clan_state: state, clock_reason: reason } : unavailable();
  }
  return source.clock_reason === null ? { ...base, current_clan_state: state, clock_reason: null } : unavailable();
}

function inactive(mod: PlayerResourceModules[keyof PlayerResourceModules]) {
  return mod?.status === "not_requested" ? { status: "not_requested" } as const
    : unavailable(mod?.status === "unavailable" ? mod.reason_code : undefined);
}

/** Keep a malformed module local to its own card, including on legacy flat snapshots. */
export function normalizePlayerResourcesSnapshot(raw: PlayerResources["player_resources"]): NormalizedPlayerResources {
  const { process_id, process_birth, snapshot_id, modules: mods } = raw;
  const base = { process_id, process_birth, snapshot_id };
  if (!mods) {
    const rows = Array.isArray(raw.clans) ? raw.clans : [];
    const current = raw.current_clan_id;
    const fragments = { snapshot_id, value: raw.fragments, max: raw.fragments_max };
    return { ...base, modules: {
      ingot: ingotModule({ snapshot_id, value: raw.ingot, max: raw.ingot_max }, raw, true),
      fragments: validBalance(fragments) ? { status: "available", ...fragments } : unavailable(),
      glory: gloryModule({ snapshot_id, value: raw.glory, max: raw.glory_max }, raw.glory_editable,
        raw.glory_editable ? null : "sequence_mismatch"),
      clans: !Array.isArray(raw.clans) ? unavailable() : clansModule({
        status: "available", snapshot_id, current_clan_id: current,
        current_clan_state: current === 0 ? "unaffiliated" : rows.some(c => c?.clan_id === current) ? "synced" : "record_missing",
        clock_reason: null,
        clans: rows.map((c): PlayerResourceClanRow => ({ ...c, editable: true, read_only_reason: null })),
      }),
    } };
  }
  const { ingot, fragments, glory, clans } = mods;
  return { ...base, modules: {
    ingot: ingot?.status === "available" ? ingotModule(ingot, ingot, false) : inactive(ingot),
    fragments: fragments?.status === "available" && validBalance(fragments) ? fragments : inactive(fragments),
    glory: glory?.status === "available" ? gloryModule(glory, glory.editable, glory.edit_block_reason) : inactive(glory),
    clans: clans?.status === "available" ? clansModule(clans) : inactive(clans),
  } };
}

type Receipt = PlayerEdit["player_edit"];
export type PlayerReceiptTarget = { field: NonNullable<Receipt["field"]>; clan: number; before: string; after: string };
export type PlayerReceiptDisposition = "mismatch" | "missing" | "uncertain" | "sealed" | "terminal";

/** Null payloads are reserved for missing-by-ID observations and durable no-admission seals. */
export function playerReceiptDisposition(
  receipt: Receipt, id: string, expected?: PlayerReceiptTarget, source: "observation" | "edit" = "observation",
): PlayerReceiptDisposition {
  if (!receipt || !id || receipt.operation_id !== id) return "mismatch";
  const { field, clan_id, before, after, state } = receipt;
  if (field === null) {
    if (source !== "observation" || clan_id !== 0 || before !== null || after !== null) return "mismatch";
    if (state === "uncertain" && receipt.error === null) return "missing";
    if (state === "not_applied" && (receipt.error === null ||
        (typeof receipt.error === "string" && Object.hasOwn(playerResourceMessages, receipt.error)))) return "sealed";
    return "mismatch";
  }
  if (!decimal(before) || !decimal(after) || before === after ||
      (receipt.error !== null && typeof receipt.error !== "string") ||
      (field === "clan_rank" ? !validClan(clan_id) || !catalog.ranks[Number(before)] || !catalog.ranks[Number(after)]
        : !["ingot", "fragments", "glory"].includes(field) || clan_id !== 0)) return "mismatch";
  if (expected && (expected.field !== field || expected.clan !== clan_id ||
      expected.before !== before || expected.after !== after)) return "mismatch";
  switch (state) {
    case "uncertain": return "uncertain";
    case "verified": case "expired": case "rejected": case "not_applied": return "terminal";
    default: return "mismatch";
  }
}

/** Closed sanitized player-facing reason for degraded Silabar Ingot ownership checks. */
export function ingotOwnershipReasonText(reason: IngotOwnershipReason | null | undefined): string {
  switch (reason) {
    case "held_read_failed":
      return "持有道具列表读取失败";
    case "held_framing_mismatch":
      return "持有道具列表结构未通过校验";
    case "held_unrecognized_item_flags":
      return "持有道具列表包含未识别的标记";
    case "storage_read_failed":
      return "仓库道具列表读取失败";
    case "storage_framing_mismatch":
      return "仓库道具列表结构未通过校验";
    case "storage_unrecognized_item_flags":
      return "仓库道具列表包含未识别的标记";
    case null:
    case undefined:
      return "道具容器未通过布局校验";
    default:
      return "道具容器未通过布局校验";
  }
}

export function formatIngotOwnershipUnavailableMessage(reason: IngotOwnershipReason | null | undefined): string {
  return localizeFormat(
    "暂时无法核实是否持有灵银地金（{reason}），已禁止修改储存精华；武功、武家与常世的残思不受影响。",
    { reason: localize(ingotOwnershipReasonText(reason)) },
  );
}

/** Closed sanitized player-facing reason for a module-level unavailability code. */
export function moduleUnavailableReasonText(reason: PlayerResourceModuleReason | null | undefined): string {
  switch (reason) {
    case "signature_mismatch":
      return "当前模块的游戏代码特征未通过校验";
    case "thresholds_mismatch":
      return "武家阶级门槛表未通过校验";
    case "wrapper_mismatch":
      return "角色包装指针归属不一致";
    case "account_pointer_invalid":
      return "账号数据指针不可用（请先进入游戏世界）";
    case "memory_read_failed":
      return "游戏内存读取失败";
    case "value_out_of_range":
      return "数值超出游戏支持范围";
    case "mirror_out_of_range":
      return "角色镜像数值超出游戏支持范围";
    case "glory_mirror_mismatch":
      return "账号与角色的武功镜像不一致";
    case "unknown_current_clan":
      return "当前隶属武家编号超出范围";
    case "current_clan_mirror_mismatch":
      return "账号与角色的隶属武家不一致";
    case "corrupted_clan_table":
      return "武家贡献表包含重复或异常条目";
    case "contribution_overflow":
      return "武家贡献计算超出范围";
    case "state_changed_while_reading":
      return "读取期间游戏状态发生变化，请重试";
    case null:
    case undefined:
    default:
      return "游戏内存读取失败";
  }
}

export function formatModuleUnavailableMessage(
  module: PlayerResourceModule,
  reason: PlayerResourceModuleReason | null | undefined,
): string {
  if (module === "clans" && reason === "current_clan_mirror_mismatch") {
    return localize(
      "账号与当前角色的隶属武家尚未同步，请先在游戏内进入茶室或切换场景完成同步后重新读取；武功、灵银地金与常世的残思不受影响。",
    );
  }
  return localizeFormat("该模块暂不可用（{reason}），其余正常资源模块不受影响。", {
    reason: localize(moduleUnavailableReasonText(reason)),
  });
}

export function formatCurrentClanMissingRecordMessage(
  clanName: string,
  hasOtherEditableClans: boolean,
): string {
  const template = hasOtherEditableClans
    ? "当前隶属武家（{clan}）尚未生成贡献记录（当前阶级 0），请先在游戏内获得武功或献纳后再修改该武家；其余已有记录的武家仍可正常修改。"
    : "当前隶属武家（{clan}）尚未生成贡献记录（当前阶级 0），且暂无其他可修改的武家记录；请先在游戏内获得武功或献纳后重新读取。";
  return localizeFormat(template, { clan: localize(clanName) });
}

export function clockUnavailableReasonText(reason: ClockUnavailableReason | null | undefined): string {
  switch (reason) {
    case "clock_pointer_invalid":
      return "游戏时钟指针不可用";
    case "clock_changed_while_reading":
      return "读取期间游戏时钟发生变化";
    case "clock_frequency_invalid":
      return "系统计时器频率不可用";
    case "clock_arithmetic_out_of_bounds":
      return "游戏时钟计算超出范围";
    case "clock_platform_unsupported":
      return "当前平台不支持游戏时钟读取";
    case null:
    case undefined:
    default:
      return "游戏时钟指针不可用";
  }
}

export function formatClockUnavailableMessage(reason: ClockUnavailableReason | null | undefined): string {
  return localizeFormat(
    "无法读取游戏时钟（{reason}），当前隶属武家的隶属时间贡献暂不可核实并已禁止修改；其余武家不受影响。",
    { reason: localize(clockUnavailableReasonText(reason)) },
  );
}

export function formatGloryEditBlockedMessage(reason: GloryEditBlockReason | null | undefined): string {
  if (reason === "mirror_mismatch") {
    return localize("账号与角色的武功余额不同；请在游戏内正常获取或消费武功后重新读取。");
  }
  return localize("账号与角色的武功同步标记不同；请在游戏内正常获取或消费武功后重新读取。");
}

const GENERIC_PLAYER_RESOURCES_ERROR =
  "未能读取或修改人物数据。请确认已进入支持的 PC 2.0.2.0 / 3.0.2.0 / 3.1.1.0 游戏后重新读取。";

export function playerResourceCause(error: unknown): string | null {
  const code = errorText(error, "").match(/\bPLAYER_RESOURCE_[A-Z0-9_]+\b/)?.[0];
  return code && Object.hasOwn(playerResourceMessages, code)
    ? playerResourceMessages[code as keyof typeof playerResourceMessages] : null;
}

export function formatPlayerResourcesError(error: unknown, hasPending: boolean): string {
  if (hasPending) return localize("操作结果尚未确认，请先核对上次操作，不要重复写入。");
  return localize(runtimeBindingMessage(error) ?? playerResourceCause(error) ?? GENERIC_PLAYER_RESOURCES_ERROR);
}
