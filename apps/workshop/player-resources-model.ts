import type {
  ClockUnavailableReason,
  CurrentClanState,
  GloryEditBlockReason,
  IngotOwnershipReason,
  IngotOwnershipState,
  PlayerResourceModule,
  PlayerResourceModuleReason,
  PlayerResourceModules,
  PlayerResources,
} from "../../packages/contracts/player-editor";
import { localize, localizeFormat } from "./presentation";
import { errorText, playerResourceMessages, publicError } from "./public-errors";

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
    return snapshot.ingot_owned ? "owned" : "absent";
  }
  switch (raw as IngotOwnershipState) {
    case "owned":
      return snapshot.ingot_owned ? "owned" : "unavailable";
    case "absent":
      return "absent";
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

/**
 * Normalize both v0.8.26 modular `runtime.player_resources` responses and
 * legacy flat payloads into one fail-closed per-module structure.
 */
export function normalizePlayerResourcesSnapshot(
  raw: PlayerResources["player_resources"],
): NormalizedPlayerResources {
  const mods = raw.modules;
  if (!mods) {
    const ingotState = resolveIngotOwnershipState(raw);
    const currentClanState: CurrentClanState =
      raw.current_clan_id === 0
        ? "unaffiliated"
        : raw.clans.some(c => c.clan_id === raw.current_clan_id)
          ? "synced"
          : "record_missing";
    return {
      process_id: raw.process_id,
      process_birth: raw.process_birth,
      snapshot_id: raw.snapshot_id,
      modules: {
        ingot: {
          status: "available",
          snapshot_id: raw.snapshot_id,
          value: raw.ingot,
          max: raw.ingot_max,
          ingot_owned: raw.ingot_owned,
          ingot_ownership_state: ingotState,
          ingot_ownership_reason: raw.ingot_ownership_reason ?? null,
        },
        fragments: {
          status: "available",
          snapshot_id: raw.snapshot_id,
          value: raw.fragments,
          max: raw.fragments_max,
        },
        glory: {
          status: "available",
          snapshot_id: raw.snapshot_id,
          value: raw.glory,
          max: raw.glory_max,
          editable: raw.glory_editable,
          edit_block_reason: raw.glory_editable ? null : "sequence_mismatch",
        },
        clans: {
          status: "available",
          snapshot_id: raw.snapshot_id,
          current_clan_id: raw.current_clan_id,
          current_clan_state: currentClanState,
          clock_reason: null,
          clans: raw.clans.map(c => ({
            clan_id: c.clan_id,
            rank: c.rank,
            stored: c.stored,
            tenure: c.tenure,
            editable: true,
            read_only_reason: null,
          })),
        },
      },
    };
  }

  const ingot: PlayerResourceModules["ingot"] =
    mods.ingot.status === "not_requested"
      ? { status: "not_requested" }
      : mods.ingot.status === "unavailable"
        ? { status: "unavailable", reason_code: coerceModuleReason(mods.ingot.reason_code) }
        : mods.ingot.status === "available"
          ? {
              status: "available",
              snapshot_id: mods.ingot.snapshot_id,
              value: mods.ingot.value,
              max: mods.ingot.max,
              ingot_owned: mods.ingot.ingot_owned,
              ingot_ownership_state: resolveIngotOwnershipState(mods.ingot),
              ingot_ownership_reason: mods.ingot.ingot_ownership_reason ?? null,
            }
          : { status: "unavailable", reason_code: "memory_read_failed" };

  const fragments: PlayerResourceModules["fragments"] =
    mods.fragments.status === "not_requested"
      ? { status: "not_requested" }
      : mods.fragments.status === "unavailable"
        ? { status: "unavailable", reason_code: coerceModuleReason(mods.fragments.reason_code) }
        : mods.fragments.status === "available"
          ? {
              status: "available",
              snapshot_id: mods.fragments.snapshot_id,
              value: mods.fragments.value,
              max: mods.fragments.max,
            }
          : { status: "unavailable", reason_code: "memory_read_failed" };

  const glory: PlayerResourceModules["glory"] =
    mods.glory.status === "not_requested"
      ? { status: "not_requested" }
      : mods.glory.status === "unavailable"
        ? { status: "unavailable", reason_code: coerceModuleReason(mods.glory.reason_code) }
        : mods.glory.status === "available"
          ? {
              status: "available",
              snapshot_id: mods.glory.snapshot_id,
              value: mods.glory.value,
              max: mods.glory.max,
              editable: mods.glory.editable === true,
              edit_block_reason: mods.glory.editable === true ? null : coerceGloryBlockReason(mods.glory.edit_block_reason),
            }
          : { status: "unavailable", reason_code: "memory_read_failed" };

  const clans: PlayerResourceModules["clans"] =
    mods.clans.status === "not_requested"
      ? { status: "not_requested" }
      : mods.clans.status === "unavailable"
        ? { status: "unavailable", reason_code: coerceModuleReason(mods.clans.reason_code) }
        : mods.clans.status === "available" && KNOWN_CURRENT_CLAN_STATES.has(mods.clans.current_clan_state)
          ? {
              status: "available",
              snapshot_id: mods.clans.snapshot_id,
              current_clan_id: mods.clans.current_clan_id,
              current_clan_state: mods.clans.current_clan_state,
              clock_reason: coerceClockReason(mods.clans.clock_reason),
              clans: mods.clans.clans.map(c => ({
                clan_id: c.clan_id,
                rank: c.rank,
                stored: c.stored,
                tenure: c.tenure,
                editable: c.editable === true && c.rank !== null && c.tenure !== null,
                read_only_reason: c.read_only_reason === "tenure_clock_unavailable" ? "tenure_clock_unavailable" : null,
              })),
            }
          : { status: "unavailable", reason_code: "memory_read_failed" };

  return {
    process_id: raw.process_id,
    process_birth: raw.process_birth,
    snapshot_id: raw.snapshot_id,
    modules: { ingot, fragments, glory, clans },
  };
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

export function formatPlayerResourcesError(error: unknown, hasPending: boolean): string {
  if (hasPending) {
    return localize("操作结果尚未确认，请先核对上次操作，不要重复写入。");
  }
  const raw = errorText(error, "");
  const code = raw.match(/\bPLAYER_RESOURCE_[A-Z0-9_]+\b/)?.[0];
  if (code && Object.hasOwn(playerResourceMessages, code)) {
    return localize(playerResourceMessages[code as keyof typeof playerResourceMessages]);
  }
  if (raw) {
    const mapped = publicError(raw);
    if (mapped !== raw && !mapped.includes("错误代码：")) {
      return localize(mapped);
    }
  }
  return localize(GENERIC_PLAYER_RESOURCES_ERROR);
}
