import { isDiagnosticCode, parseBackendError, runtimeBindingMetadata, startupMetadata } from "../desktop/src/invoke-with-diagnostics";
import resources from "./ui-locales.json";
import { data } from "./model";
import type { Receipt } from "./title-progress-model";

const backupRequired = "这份备份仍用于核对未完成的操作。请先查看操作回执，再刷新备份。";
const activeReference = "无法安全解除当前配装中的引用。请先在游戏中卸下相关物品或魂核，保存后重新读取。";

export const loadoutMessages: Record<string,string> = {
  LOADOUT_OPT_ACTOR: "角色、守护灵或武家信息读不全，算不了伤害。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_ITEM: "你穿着一件编辑器不认识的装备。请把下面的诊断信息发给我们。",
  LOADOUT_OPT_GROWTH: "读不出游戏里的等级和强化数值。先在 Steam 里验证游戏文件完整性，再重启编辑器。",
  LOADOUT_OPT_EFFECT: "你穿的装备里有编辑器不认识的词条，伤害会算错，所以先不算。换下那件装备再试，或把下面的诊断信息发给我们。",
  LOADOUT_OPT_REPLAY: "结果没通过核对，所以没有显示。再算一次试试，还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_ACTION: "这个招式或武器现在用不了。请换一个再算。",
  LOADOUT_OPT_MOTIONS: "读不出游戏里的招式数据。先在 Steam 里验证游戏文件完整性，再重启编辑器。",
  LOADOUT_OPT_BUDGET: "能换的装备太多，算不完。请指定用哪一把武器，或取消“仓库里的也一起挑”，再算一次。",
  LOADOUT_OPT_CANCELLED: "已取消。",
  LOADOUT_OPT_INFEASIBLE: "按这些要求，凑不出一套能穿的装备。请放宽负重或坚忍度，或去掉必须保留的套装，再算一次。",
  LOADOUT_OPT_ACTIVE: "你现在穿的装备读不全。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_ALIAS: "存档里同一件装备占了几个位置，分不清哪个是真的。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_BANKS: "背包、绘卷或仓库没有读全。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_CATALOG: "套装和恩宠的数据对不上。请重新下载编辑器。",
  LOADOUT_OPT_GAME: "装备优化器只支持游戏版本 3.1.1.0。请更新游戏，或在设置里检查游戏安装位置。",
  LOADOUT_OPT_LAYOUT: "认不出你现在的形态或装备栏位。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_LINKS: "你穿的装备和背包里的对不上。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_POOL: "有装备放不进对应的位置，所以没有给出推荐。请把下面的诊断信息发给我们。",
  LOADOUT_OPT_RECORD: "有一件装备或绘卷的词条读不出来。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_REVISION: "这个存档还是旧版本的。请用 3.1.1.0 版游戏打开它，正常存一次档，再重新读取。",
  LOADOUT_OPT_ROLE: "有一件装备穿在了不该穿的位置。请在游戏里脱下重穿，存档后再重新读取。",
  LOADOUT_OPT_SEARCH: "没能算完，所以没有显示结果。再算一次试试，还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_SELECTION: "装备优化器只能看你现在穿的这一套。请先在左边选当前装备，再打开。",
  LOADOUT_OPT_STAGE: "读不出你打到了几周目。进游戏存一次档，再点重新读取。还不行就把下面的诊断信息发给我们。",
  LOADOUT_OPT_TABLES: "游戏里的装备数据读不全。先在 Steam 里验证游戏文件完整性，再重启编辑器。",
  LOADOUT_READ_CONTEXT: "游戏程序与当前读取引擎的版本不一致，请重启编辑器后重试。",
  LOADOUT_READ_INSTALL: "未识别到受支持的游戏程序，请检查游戏安装位置和版本。",
  LOADOUT_PACKAGE: "配装文件无效。请选择不超过 1 MiB 的原始配装 JSON。",
  LOADOUT_STALE: "配装来源或计划已变化，请重新读取并检查。",
  LOADOUT_UNSUPPORTED: "当前版本或来源不支持此配装操作。",
  LOADOUT_LAYOUT: "无法核实配装数据结构，请检查游戏版本。",
  LOADOUT_REFERENCE: "配装物品引用无效，请重新导出。",
  LOADOUT_FIELD: "配装包含无法核实的数值，请检查物品。",
  LOADOUT_AMBIGUOUS: "无法唯一匹配配装物品，请重新选择。",
  LOADOUT_CAPACITY: "物品空间不足，请减少选择或清理库存。",
  LOADOUT_PRESET_OCCUPIED: "所选神社战斗准备栏位已有配装，请选择空栏位。",
  LOADOUT_PRESET_NAME_INVALID: "预设名称无效：最多 32 个字符，且不能包含控制符或特殊扩展字符。",
  LOADOUT_PRESET_FULL: "神社战斗准备的 20 个栏位已满，请先在游戏内删除一个空出位置。",
  LOADOUT_MISSING_ITEMS: "仍有缺失或不可用的配装物品，请先补齐并在游戏内揭秘绘卷后再写入。",
  LOADOUT_COVERAGE_INCOMPLETE: "当前存档库存未完整核实，为确保安全已阻止写入配装。",
  LOADOUT_ITEM_IN_STORAGE: "部分配装物品位于仓库中，无法直接应用到当前穿戴。请先移至背包或改用“写入空神社预设”。",
  LOADOUT_EQUIP_INCOMPATIBLE: "部分物品与目标栏位或形态不兼容，无法直接应用到当前穿戴。",
  LOADOUT_EQUIP_NO_CHANGES: "当前穿戴的装备与绘卷已与该配装一致，无需再次直接应用。",
};
export function loadoutReadCode(error: unknown) {
  const {code} = backendFailure(error);
  if (Object.hasOwn(loadoutMessages, code) || code === "INVALID_LOADOUT_RESULT") return code;
  if (["SAVE_VIEW_STALE", "SAVE_PLAN_EXPIRED", "SAVE_PLAN_IDENTITY_MISMATCH"].includes(code)) return "LOADOUT_STALE";
  return "LOADOUT_FAILED";
}
export function loadoutError(error: unknown) {
  const failure = backendFailure(error);
  const { code } = failure;
  if (["SAVE_VIEW_STALE", "SAVE_PLAN_EXPIRED", "SAVE_PLAN_IDENTITY_MISMATCH"].includes(code)) return loadoutMessages.LOADOUT_STALE;
  if (code === "INVALID_LOADOUT_RESULT") return loadoutMessages.LOADOUT_LAYOUT;
  if (code === "INVALID_LOADOUT_EXPORT") return "配装导出数据无效，请重新读取后再试。";
  if (code === "EXPORTED_LOADOUT_NOT_FOUND") return "未找到最近导出的配装文件（可能已被移动或删除）。";
  if (code === "SAVE_PRE_INTENT_REFUSED") return preIntent;
  if (Object.hasOwn(loadoutMessages, code)) return loadoutMessages[code];
  return startupMessage(failure, formatMember) ?? "配装操作未完成，请重新读取后再试。";
}

type TitleCode = NonNullable<Exclude<Receipt, {state:"none"|"not_admitted"}>["error"]>;
export const titleMutationMessages: Record<TitleCode,string> = {
  TITLE_PROGRESS_UNSUPPORTED: "当前游戏版本不支持修改称号进度。",
  TITLE_PROGRESS_REFUSED: "称号进度修改被拒绝，请重新读取人物数据。",
  TITLE_PROGRESS_STALE: "游戏进程或角色状态已变化，请重新读取称号进度。",
  TITLE_PROGRESS_UNAVAILABLE: "暂时无法修改称号进度，请重新读取。",
  TITLE_PROGRESS_READ_ONLY: "这项称号进度仅供查看，请在游戏中达成。",
  TITLE_PROGRESS_NOT_INCREASING: "目标进度必须高于当前进度。",
  TITLE_PROGRESS_TARGET_LIMIT: "目标进度超出本次范围，请按提示调整。",
  TITLE_PROGRESS_GATE_UNVERIFIED: "尚未核实取得条件，仅供查看。",
  TITLE_PROGRESS_REWARD_INVALID: "无法核实奖励，请重新读取恩惠点数。",
  TITLE_PROGRESS_ID_CONFLICT: "修改记录不匹配，请核对上次修改。",
  TITLE_PROGRESS_RECOVERY_REQUIRED: "结果尚未确认，请核对上次修改，勿重复写入。",
  TITLE_PROGRESS_MODE_BLOCKED: "当前游戏状态不允许修改，未写入。",
  TITLE_PROGRESS_IDLE_TIMEOUT: "等待游戏空闲超时，请核对上次修改。",
  TITLE_PROGRESS_OWNER_PENDING: "游戏操作尚未结束，请稍后核对。",
  TITLE_PROGRESS_READBACK_MISMATCH: "无法确认这次修改是否完整生效。请先在游戏里查看称号和恩惠点数，再完全退出游戏、重新读档，然后点“核对上次修改”。",
  TITLE_PROGRESS_RECEIPT_IO: "无法保存或读取修改记录，请检查存储空间并核对上次修改。",
  TITLE_PROGRESS_DISPATCH_UNCERTAIN: "无法确认游戏是否执行了修改。请先在游戏里查看称号和恩惠点数，再完全退出游戏、重新读档，然后点“核对上次修改”。",
  TITLE_PROGRESS_CANCELLED: "称号进度修改已取消，请核对游戏内进度。",
};

export const playerResourceMessages = {
  PLAYER_RESOURCE_UNSUPPORTED: "未能读取或修改人物数据。请确认已进入支持的 PC 2.0.2.0 / 3.0.2.0 / 3.1.1.0 游戏后重新读取。",
  PLAYER_RESOURCE_PROCESS_ABSENT: "未检测到正在运行的《仁王 3》游戏进程，请先启动游戏后重新读取。",
  PLAYER_RESOURCE_AMBIGUOUS_PROCESS: "检测到同时运行了多个《仁王3》，请只保留一个再试。",
  PLAYER_RESOURCE_OPEN_DENIED: "系统拒绝访问游戏进程，可能是游戏与工具的权限级别不同。如果游戏以管理员身份运行，请以管理员身份重新启动本工具；也可以关闭游戏的“以管理员身份运行”设置，再重新启动游戏和本工具，然后重试读取。",
  PLAYER_RESOURCE_CHARACTER_UNLOADED: "当前尚未进入已载入角色的游戏世界，请载入存档进入游戏后重新读取。",
  PLAYER_RESOURCE_LAYOUT_UNAVAILABLE: "人物数据布局未能通过校验，请确认游戏版本并重新读取。",
  PLAYER_RESOURCE_MODULE_UNAVAILABLE: "当前人物资源模块暂不可用，请重新读取后重试。",
  PLAYER_RESOURCE_INGOT_ABSENT: "当前角色尚未持有灵银地金，不能修改储存精华。",
  PLAYER_RESOURCE_INGOT_UNAVAILABLE: "暂时无法核实是否持有灵银地金，已禁止修改储存精华。",
  PLAYER_RESOURCE_GLORY_DESYNC: "账号与角色的武功同步标记不同；请在游戏内正常获取或消费武功后重新读取。",
  PLAYER_RESOURCE_CLAN_RECORD_MISSING: "该武家尚无可修改的贡献记录。",
  PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH: "账号与当前角色的隶属武家尚未同步，请先在游戏内进入茶室或切换场景完成同步后重新读取；武功、灵银地金与常世的残思不受影响。",
  PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE: "无法读取游戏时钟，当前隶属武家的阶级暂不可修改；其余武家不受影响。",
  PLAYER_RESOURCE_CLAN_TENURE_BLOCKS_RANK: "隶属时间贡献使该目标阶级不可用。",
  PLAYER_RESOURCE_VALUE_OUT_OF_RANGE: "目标数值超过游戏支持的上限。",
  PLAYER_RESOURCE_NO_CHANGE: "没有需要修改的内容。",
  PLAYER_RESOURCE_SNAPSHOT_STALE: "游戏进程或角色状态已变化，请重新读取人物数据。",
  PLAYER_RESOURCE_REFUSED: "本次未执行新的写入，请重新读取数据后核对。",
} as const;

export function titleMutationError(error: unknown) {
  const failure = backendFailure(error);
  const binding = bindingMessage(failure);
  if (binding) return binding;
  return Object.hasOwn(titleMutationMessages, failure.code)
    ? titleMutationMessages[failure.code as TitleCode]
    : startupMessage(failure, formatMember) ?? titleMutationMessages.TITLE_PROGRESS_UNAVAILABLE;
}

export type ErrorSubject = "scroll" | "equipment";

export interface ErrorNameContext {
  effectName?: (id: number) => string | undefined;
  ruleName?: (key: number) => string | undefined;
}

/** The message without the `Error:` prefix `String(error)` adds. */
export function stripErrorPrefix(message: string): string {
  return message.replace(/^\s*(?:Uncaught\s+)?Error:\s*/, "");
}

/** Display copy has no implicit severity based on its language. */
export function isFailureText(message: string): boolean {
  const text = message.trim();
  if (!text) return false;
  if (stripErrorPrefix(text) !== text) return true;
  if (isInterfaceText(text)) return false;
  if (/^(?:core:(?:catalog|handshake):\s*)?(?:early eof|unexpected end of file)$/i.test(text)) return true;
  const failure = backendFailure(text);
  return Boolean((failure.code && (text.includes(":") || isDiagnosticCode(failure.code) ||
    typedMessage(failure, "scroll"))) || text.startsWith("{") || parseScrollCompletionError(text));
}

/** The display name of an effect the worker names as `0xNNNN`. */
function effectName(hex: string, names?: ErrorNameContext): string {
  const numericId = parseInt(hex, 16);
  const dynamic = names?.effectName?.(numericId);
  if (dynamic) return `“${dynamic}”`;
  const id = String(numericId);
  const found =
    data.editorEffects.find((effect) => effect.id === id) ||
    Object.values(data.contexts)
      .flatMap((context) => [...context.effects, ...context.graces])
      .find((effect) => effect.id === id);
  return found ? `“${found.name}”` : "某个词条";
}

function ruleName(key: number, names?: ErrorNameContext): string {
  const dynamic = names?.ruleName?.(key);
  if (dynamic) return `“${dynamic}”`;
  return "某条特殊规则";
}

const effectNames = (text: string, names?: ErrorNameContext) =>
  (text.match(/0x[0-9A-F]{4,8}\b/gi) || []).map((hex) => effectName(hex, names)).join("、");

/** Why the search worker refused a condition set, in the player's terms. */
function infeasibleConditions(
  detail: string,
  subject: ErrorSubject = "scroll",
  namesCtx?: ErrorNameContext,
): string {
  const isEquipment = subject === "equipment";
  const specialSlot = detail.match(/Calamity slot 2, which holds at most 1, but (\d+) were selected/);
  if (specialSlot) {
    const names = effectNames(detail.split("can only appear")[0], namesCtx);
    return `${names ? `所选的 ${names} ` : `所选词条中有 ${specialSlot[1]} 个词条`}只能出现在逢魔绘卷的第 2 槽，最多只有 1 个位置，所以它们不可能同时出现。请去掉其中多余的词条再搜索。`;
  }
  const fillSlot = detail.match(/R5 fill slot, which holds at most (\d+), but (\d+) were selected/);
  if (fillSlot) {
    const names = effectNames(detail.split("can only appear")[0], namesCtx);
    return `${names ? `所选的 ${names} ` : `所选词条中有 ${fillSlot[2]} 个词条`}只能出现在 R5 补位槽，最多只有 ${fillSlot[1]} 个位置，所以它们不可能同时出现。请去掉多余的词条再搜索。`;
  }
  const category = detail.match(/holds at most (\d+), but (\d+) were selected/);
  if (category) {
    const [capacity, count] = [Number(category[1]), Number(category[2])];
    const names = effectNames(detail.split("share native category")[0], namesCtx);
    if (isEquipment) {
      return `${names ? `所选的 ${names} ` : `所选词条中有 ${count} 个词条`}在游戏里属于同一类词条，一件装备上这一类最多只有 ${capacity} 个，所以它们不可能同时出现。请去掉其中 ${count - capacity} 个再搜索。`;
    }
    return `${names ? `所选的 ${names} ` : `所选词条中有 ${count} 个词条`}在游戏里属于同一类词条，一张绘卷上这一类最多只有 ${capacity} 个，所以它们不可能同时出现。请去掉其中 ${count - capacity} 个再搜索。`;
  }
  const ruleConflict = detail.match(/^special rules (\d+) and (\d+) belong to native rule conflict groups/);
  if (ruleConflict) {
    return `${ruleName(Number(ruleConflict[1]), namesCtx)}、${ruleName(Number(ruleConflict[2]), namesCtx)} 属于相互冲突的特殊规则，不会出现在同一张绘卷上。请去掉其中一个再搜索。`;
  }
  const ruleOverflow = detail.match(/it needs (\d+) special rules but a scroll can hold at most 3/);
  if (ruleOverflow) {
    return `选的特殊规则太多了：一张绘卷最多只能同时有 3 条特殊规则。请减少特殊规则再搜索。`;
  }
  const ruleUnavailable = detail.match(/^special rule (\d+) cannot appear for this scroll type and revision/);
  if (ruleUnavailable) {
    return `${ruleName(Number(ruleUnavailable[1]), namesCtx)} 不会出现在当前绘卷类型和版本中。请去掉这个规则或切换设置后再搜索。`;
  }
  if (/belong to native conflict groups/.test(detail)) {
    return isEquipment
      ? `${effectNames(detail, namesCtx)} 在游戏里互相冲突，不会出现在同一件装备上。请去掉其中一个再搜索。`
      : `${effectNames(detail, namesCtx)} 在游戏里互相冲突，不会出现在同一张绘卷上。请去掉其中一个再搜索。`;
  }
  const calamityNonSpecial = detail.match(/non-special ordinary slots but Calamity reserves slot 2 for a Path effect, leaving only (\d+)/);
  if (calamityNonSpecial) {
    return `逢魔绘卷的第 2 槽固定为道词条，因此普通词条最多只有 ${calamityNonSpecial[1]} 个位置。请去掉多余的普通词条或换成道词条再搜索。`;
  }
  const slots = detail.match(/ordinary (?:secondary )?slots but this structure has only (\d+)/);
  if (slots) {
    return isEquipment
      ? `选的副词条太多了：这件装备最多只有 ${slots[1]} 个普通副词条位置。请减少副词条再搜索。`
      : `选的副词条太多了：这种绘卷最多只有 ${slots[1]} 个普通副词条位置。请减少副词条再搜索。`;
  }
  if (/cannot be generated for this scroll type|weight 0 for this playthrough and rarity|not in the native parameter table/.test(detail)) {
    return isEquipment
      ? `${effectNames(detail, namesCtx)} 不会出现在当前周目和稀有度的装备上。请换一个周目或稀有度，或去掉这个词条。`
      : `${effectNames(detail, namesCtx)} 不会出现在当前周目和稀有度的绘卷上。请换一个周目或稀有度，或去掉这个词条。`;
  }
  if (/rarity 5 has a single deep slot/.test(detail)) {
    return isEquipment
      ? `R5 装备只有一个深层词条位置，所以 ${effectNames(detail, namesCtx)} 最多只能同时出现一个。请只保留其中一个再搜索。`
      : `R5 绘卷只有一个深层词条位置，所以 ${effectNames(detail, namesCtx)} 最多只能同时出现一个。请只保留其中一个再搜索。`;
  }
  if (/never carry the promoted effect|promoted slot\(s\)/.test(detail)) {
    return `${effectNames(detail, namesCtx)} 不会出现在当前周目和稀有度的绘卷上。请换一个周目或稀有度，或去掉这个词条。`;
  }
  return "这个词条组合在游戏里不可能出现，请调整筛选条件后再搜索。";
}

/**
 * A refusal the player resolves by changing their own choices. It is shown
 * as a hint, never as a failure to report.
 */
export function isUserCorrectable(message: string): boolean {
  return /QUERY_INFEASIBLE|STAR_EFFECT_UNAVAILABLE|STAR_EFFECT_FILTER_UNSUPPORTED|MASTERPIECE_GRACE_UNSUPPORTED|REVISION_PREDICTION_UNSUPPORTED|no solution in the native generation structure|原生生成结构中无解|no legal native path|compiled no plan family|has no draw-1 preimage|at most 32 scratch keys|FAVORITES_CAPACITY_REACHED|CART_CAPACITY_REACHED|Possessed is available only|Unequip the item in game before removing it/i.test(
    message,
  );
}

/**
 * The save file changed since this view read it (the game saved, or the save
 * worker restarted). Reading the save again is the whole remedy.
 */
const STALE_SNAPSHOT = /SAVE_VIEW_STALE|Snapshot expired|Save changed after preview/i;

export function isStaleSnapshotError(message: string): boolean {
  return STALE_SNAPSHOT.test(message);
}

/** A live addition refused because another executor holds its admission lock. */
const LIVE_ADD_LOCK = /Another native executor is admitting an operation/i;
const liveAddLockMessage = "实时添加被上一次没有正常结束的操作锁住了（例如添加时程序被强制关闭）。请点下面的“重置实时添加状态”，然后重新操作一次。";

/** Whether the player can clear the refusal with the live-add lock reset. */
export function isLiveAddLockError(message: string): boolean {
  return message === liveAddLockMessage || (!isInterfaceText(message) && LIVE_ADD_LOCK.test(message));
}

export type ScrollCompletionErrorDetail =
  | { kind: "empty_scroll" }
  | { kind: "occupied_after_empty"; slot: number }
  | { kind: "invalid_effect_id"; slot: number }
  | { kind: "unsupported_effect_id"; slot: number }
  | { kind: "unknown_effect_id"; slot: number }
  | { kind: "roll_out_of_range"; slot: number; roll: number }
  | { kind: "category_out_of_range"; slot: number; category: number };

const SCROLL_COMPLETION_ERROR_TEMPLATES = {
  empty_scroll: "这张绘卷没有有效词条，无法进行预测。",
  occupied_after_empty: "第 {slot} 槽位在空槽后仍存在词条，无法进行预测。",
  invalid_effect_id: "第 {slot} 槽位的词条编号无效，无法进行预测。",
  unsupported_effect_id: "第 {slot} 槽位的词条暂不支持预测。",
  unknown_effect_id: "第 {slot} 槽位包含未知词条，无法进行预测。",
  roll_out_of_range: "第 {slot} 槽位的数值评分超出允许范围（{roll}），无法进行预测。",
  category_out_of_range: "第 {slot} 槽位的词条类别超出允许范围（{category}），无法进行预测。",
} as const;

export function parseScrollCompletionError(message: string): {
  template: (typeof SCROLL_COMPLETION_ERROR_TEMPLATES)[ScrollCompletionErrorDetail["kind"]];
  values: Record<string, number>;
  detail: ScrollCompletionErrorDetail;
} | null {
  const cleaned = stripErrorPrefix(message).trim();
  if (/\d{11}/.test(cleaned)) return null;
  const occupied = cleaned.match(/(?:^|:\s*)slot (\d+): occupied slot after empty slot$/i);
  if (occupied) {
    const slot = Number(occupied[1]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.occupied_after_empty,
      values: { slot: slot + 1 },
      detail: { kind: "occupied_after_empty", slot },
    };
  }
  const invalidId = cleaned.match(/(?:^|:\s*)slot (\d+): invalid effect id 0x[0-9a-f]+$/i);
  if (invalidId) {
    const slot = Number(invalidId[1]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.invalid_effect_id,
      values: { slot: slot + 1 },
      detail: { kind: "invalid_effect_id", slot },
    };
  }
  const unsupportedId = cleaned.match(/(?:^|:\s*)slot (\d+): unsupported effect id 0x[0-9a-f]+$/i);
  if (unsupportedId) {
    const slot = Number(unsupportedId[1]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.unsupported_effect_id,
      values: { slot: slot + 1 },
      detail: { kind: "unsupported_effect_id", slot },
    };
  }
  const unknownId = cleaned.match(/(?:^|:\s*)slot (\d+): unknown effect id \d+$/i);
  if (unknownId) {
    const slot = Number(unknownId[1]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.unknown_effect_id,
      values: { slot: slot + 1 },
      detail: { kind: "unknown_effect_id", slot },
    };
  }
  const roll = cleaned.match(/(?:^|:\s*)slot (\d+): roll out of range \((\d+)\)$/i);
  if (roll) {
    const slot = Number(roll[1]);
    const value = Number(roll[2]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.roll_out_of_range,
      values: { slot: slot + 1, roll: value },
      detail: { kind: "roll_out_of_range", slot, roll: value },
    };
  }
  const category = cleaned.match(/(?:^|:\s*)slot (\d+): category out of range \((\d+)\)$/i);
  if (category) {
    const slot = Number(category[1]);
    const value = Number(category[2]);
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.category_out_of_range,
      values: { slot: slot + 1, category: value },
      detail: { kind: "category_out_of_range", slot, category: value },
    };
  }
  if (/(?:^|:\s*)empty scroll$/i.test(cleaned)) {
    return {
      template: SCROLL_COMPLETION_ERROR_TEMPLATES.empty_scroll,
      values: {},
      detail: { kind: "empty_scroll" },
    };
  }
  // Also match already-converted Chinese messages so localize(publicError(raw)) works in en-US/ja-JP.
  if (cleaned === SCROLL_COMPLETION_ERROR_TEMPLATES.empty_scroll) {
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.empty_scroll, values: {}, detail: { kind: "empty_scroll" } };
  }
  const zhOccupied = cleaned.match(/^第 (\d+) 槽位在空槽后仍存在词条，无法进行预测。$/);
  if (zhOccupied) {
    const slot = Number(zhOccupied[1]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.occupied_after_empty, values: { slot }, detail: { kind: "occupied_after_empty", slot: slot - 1 } };
  }
  const zhInvalid = cleaned.match(/^第 (\d+) 槽位的词条编号无效，无法进行预测。$/);
  if (zhInvalid) {
    const slot = Number(zhInvalid[1]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.invalid_effect_id, values: { slot }, detail: { kind: "invalid_effect_id", slot: slot - 1 } };
  }
  const zhUnsupported = cleaned.match(/^第 (\d+) 槽位的词条暂不支持预测。$/);
  if (zhUnsupported) {
    const slot = Number(zhUnsupported[1]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.unsupported_effect_id, values: { slot }, detail: { kind: "unsupported_effect_id", slot: slot - 1 } };
  }
  const zhUnknown = cleaned.match(/^第 (\d+) 槽位包含未知词条，无法进行预测。$/);
  if (zhUnknown) {
    const slot = Number(zhUnknown[1]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.unknown_effect_id, values: { slot }, detail: { kind: "unknown_effect_id", slot: slot - 1 } };
  }
  const zhRoll = cleaned.match(/^第 (\d+) 槽位的(?:数值评分|分位)超出允许范围（(\d+)），无法进行预测。$/);
  if (zhRoll) {
    const slot = Number(zhRoll[1]);
    const value = Number(zhRoll[2]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.roll_out_of_range, values: { slot, roll: value }, detail: { kind: "roll_out_of_range", slot: slot - 1, roll: value } };
  }
  const zhCategory = cleaned.match(/^第 (\d+) 槽位的词条类别超出允许范围（(\d+)），无法进行预测。$/);
  if (zhCategory) {
    const slot = Number(zhCategory[1]);
    const value = Number(zhCategory[2]);
    return { template: SCROLL_COMPLETION_ERROR_TEMPLATES.category_out_of_range, values: { slot, category: value }, detail: { kind: "category_out_of_range", slot: slot - 1, category: value } };
  }
  return null;
}

export const unsupportedExecutable = "当前游戏程序版本不受支持。请检查游戏版本和工具支持范围。";
const archiveFailure = "游戏数据表校验失败（archive 03，成员 {member}）。文件可能被修改或损坏。请检查模组和游戏目录，并在 Steam 验证游戏文件完整性。";
const unknownResource = "无法加载游戏资源。请检查游戏目录，并在 Steam 验证游戏文件完整性。";
const startFailed = "程序的后台组件没有正常启动。请完全关闭本程序后重新打开；仍不行请重新下载安装。";
const pendingWrite = "操作结果尚未确认，请先核对上次操作，不要重复写入。";
const preIntent = "本次存档写入在开始前被拒绝，存档未修改。请重新读取存档并核对操作。";
const notSent = "本次请求未发送到后台组件。请检查后台组件状态。";
const handshakeFailed = "无法与后台组件建立连接。请重启工作室，若仍失败请重新安装完整的程序包。";
const unknownExit = "后台组件在启动时意外退出，原因尚未确定。请重启工作室，若仍失败请导出反馈文件。";
const packageFailed = "程序包校验失败。请重新下载并安装完整的官方程序包。";
const workerMissing = "找不到所需的后台组件。请重新安装完整的程序包。";
const workerChanged = "后台组件与安装包记录不符。请重新安装完整的程序包。";
const contractMismatch = "工作室与后台组件的通信协议不匹配。请重新安装同一版本的完整程序包。";
const timeout = "等待后台组件响应超时。涉及写入时，请先核对结果，不要重复写入。";
const transport = "与后台组件的通信中断或响应无效。涉及写入时，请先核对结果，不要重复写入。";
const startupMessages: Record<string, string> = {
  WORKER_NOT_SENT: notSent,
  WORKER_RECONCILIATION_REQUIRED: pendingWrite,
  WORKER_HANDSHAKE_FAILED: handshakeFailed,
  HANDSHAKE_REQUIRED: handshakeFailed,
  WORKER_EXIT_UNKNOWN: unknownExit,
  WORKER_START_FAILED: startFailed,
  WORKER_UNAVAILABLE: startFailed,
  RUST_WORKER_CHANGED: workerChanged,
  RUST_WORKER_MISSING: workerMissing,
  RUST_PROTECTED_WORKER_MISSING: workerMissing,
  CONTRACT_MISMATCH: contractMismatch,
  PACKAGE_VERIFICATION_FAILED: packageFailed,
  WORKER_TIMEOUT: timeout,
  WORKER_PIPE_CLOSED: transport,
  OFFLINE_WORKER_CLOSED: transport,
  INVALID_WORKER_RESPONSE: transport,
  INVALID_FRAME_SIZE: transport,
  UNEXPECTED_RESPONSE_ID: transport,
  READ_FAILED: transport,
  GAME_EXECUTABLE_NOT_FOUND: "没有找到《仁王3》的游戏程序，无法确认版本。请点“选择游戏程序”，或在设置中手动选择 Nioh3.exe。",
  GAME_EXECUTABLE_AMBIGUOUS: "找到了多个《仁王3》游戏程序。请在设置中选择要使用的 Nioh3.exe，重新打开工作室后生效。",
  GAME_EXECUTABLE_UNREADABLE: "无法读取《仁王3》游戏程序的版本信息。请在设置中重新选择实际的 Nioh3.exe，并确认文件完整。",
  GAME_EXECUTABLE_INVALID: "游戏程序路径记录无效，请在设置中重新选择实际的 Nioh3.exe。",
};

type BackendFailure = ReturnType<typeof parseBackendError>;

// Unwrap only actual transport envelopes. A typed operation owns its detail,
// even when that detail happens to quote another code or a legacy sentence.
function backendFailure(input: unknown): BackendFailure {
  let failure = parseBackendError(input);
  for (let i = 0; i < 3; i++) {
    const { code, detail } = failure;
    if (!["OPERATION_FAILED", "OPERATION_REJECTED", "INVALID_REQUEST", "RESOURCE_MISMATCH", "COUNT_SOURCE_CHANGED"].includes(code)) break;
    const nested = parseBackendError(detail);
    if (!nested.code) break;
    if (code === "RESOURCE_MISMATCH" && !["RESOURCE_MISMATCH", "PC30001_INVALID_DATA"].includes(nested.code)) break;
    if (code === "COUNT_SOURCE_CHANGED" && nested.code !== "COMPATIBILITY_IDENTITY_CHANGED") break;
    failure = nested;
  }
  return failure;
}

const bindingMessages = {
  version: "正在运行的游戏版本不支持这项实时功能。其他功能会在使用时单独检查。",
  binary_identity: "游戏版本号受支持，但运行中的程序与已验证的同版本文件不一致。兼容模式也无法启用这项实时功能。",
  verify: "游戏程序已匹配，但称号恩惠的数据结构校验失败。请导出反馈文件。",
} as const;

function bindingMessage({code, detail}: BackendFailure) {
  const check = runtimeBindingMetadata(code, detail);
  if (!check) return undefined;
  switch (check.phase) {
    case "binary_identity": return bindingMessages.binary_identity;
    case "version": return bindingMessages.version;
    case "verify": return bindingMessages.verify;
    default: return undefined;
  }
}

export function previousEquipmentClaim(error: unknown): boolean {
  const { code, detail } = backendFailure(error);
  return (code === "EQUIPMENT_ADD_PENDING" && detail === "") ||
    (["", "LIVE_ADD_REJECTED", "OPERATION_FAILED", "OPERATION_REJECTED"].includes(code) &&
      detail === "Recover the previous equipment addition before preparing another");
}

export function runtimeBindingMessage(error: unknown) {
  return bindingMessage(backendFailure(error));
}

function startupMessage({ code, detail }: BackendFailure,
  format: (message: string, values: Record<string, string>) => string): string | undefined {
  const metadata = startupMetadata(detail);
  if (code === "PC30001_INVALID_DATA") {
    const member = metadata?.phase === "archive_member" ? metadata.member :
      /^archive 03 member (\d{1,10})(?=\s|$)/.exec(detail)?.[1];
    if (member && Number(member) <= 0xffffffff) return format(archiveFailure, { member });
  }
  if (["RESOURCE_MISMATCH", "PC30001_INVALID_DATA", "PC30001_SOURCE_MISSING", "PC30001_DATA_INCOMPLETE"].includes(code))
    return format(unknownResource, {});
  if (["GAME_VERSION_UNSUPPORTED", "GAME_VERSION_UNSUPPORTED_PLATFORM", "GAME_EXECUTABLE_UNSUPPORTED",
    "UNSUPPORTED_GAME_VERSION", "UNSUPPORTED_EXECUTABLE_VERSION", "GAME_VERSION_MISMATCH"].includes(code) ||
    (!code && /^unsupported (?:Nioh 3 |game )?(?:executable )?version\b/i.test(detail)))
    return format(unsupportedExecutable, {});
  if (["GAME_VERSION_UNAVAILABLE", "GAME_VERSION_UNREADABLE", "GAME_VERSION_MALFORMED", "FILE_VERSION_UNREADABLE"].includes(code))
    return format(startupMessages.GAME_EXECUTABLE_UNREADABLE, {});
  if (["GAME_EXECUTABLE_SELECTION_INVALID", "GAME_INSTALL_CONFIG_INVALID"].includes(code))
    return format(startupMessages.GAME_EXECUTABLE_INVALID, {});
  if (code.startsWith("WORKER_BACKEND_") && isDiagnosticCode(code)) return format(packageFailed, {});
  if (Object.hasOwn(startupMessages, code)) return format(startupMessages[code], {});
  if (!code && /^(?:core:(?:catalog|handshake):\s*)?(?:early eof|unexpected end of file)$/i.test(detail))
    return format(transport, {});
}

const formatMember = (message: string, values: Record<string, string>) => message.replace("{member}", values.member ?? "");
export function startupProblems(problem: string, mismatch: boolean, format = formatMember) {
  const failure = backendFailure(problem);
  let unsupported = mismatch;
  const resource = !problem ? "" : startupMessage(failure, (key, values) => {
    if (key !== unsupportedExecutable) return format(key, values);
    unsupported = true;
    return "";
  }) ?? format(unknownResource, {});
  return { resource, unsupported };
}

const visualMessages: Record<string, string> = {
  GAME_RUNNING_CLOSE_REQUIRED: "安装、更新或还原护眼插件前，请关闭游戏。",
  VISUAL_GAME_STATE_UNKNOWN: "无法检测游戏是否运行。",
  VISUAL_GAME_DIR_REQUIRED: "请先选择游戏程序。",
  VISUAL_RESHADE_STANDARD_UNSUPPORTED: "检测到标准版 ReShade（仅限有限插件功能），无法加载护眼插件。请使用一键启用，或下载 ReShade 完整插件版。",
  VISUAL_NETWORK_FAILED: "下载官方组件失败，请检查网络连接后重试，或展开下方手动安装指引。",
  VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE: "无法从 ReShade 官网获取固定版本的完整插件安装包，请稍后重试或使用下方手动安装。",
  VISUAL_RESHADE_ARCHIVE_INVALID: "ReShade 安装包校验失败或缺少 ReShade64.dll，未改动游戏目录。",
  VISUAL_ADDON_RELEASE_UNAVAILABLE: "无法从项目 GitHub 发布页获取 RenoDX SDR 插件，请检查网络或使用下方本地导入。",
  VISUAL_RESHADE_INVALID: "请导入支持完整插件功能的 ReShade DLL。",
  VISUAL_RESHADE_REQUIRED: "请导入支持完整插件功能的 ReShade DLL。",
  VISUAL_ADDON_INVALID: "请选择有效的 64 位 RenoDX SDR 插件。",
  VISUAL_ADDON_REQUIRED: "请选择有效的 64 位 RenoDX SDR 插件。",
  VISUAL_CONFIRM_DXGI: "请确认是否备份并替换现有 DXGI 插件。",
  VISUAL_CONFIRM_ADDON: "请确认是否备份并替换无法识别的 RenoDX 文件。",
  VISUAL_OTHER_ADDONS_CONSENT: "请逐项确认要备份的其他插件。",
  VISUAL_FILES_CHANGED: "文件已在工作室外更改，请核对当前文件和备份。",
  VISUAL_RECOVERY_REQUIRED: "上一次文件操作需要恢复，请关闭游戏后重试恢复。",
  VISUAL_DOWNLOAD_INVALID: "请填写项目发布的 RenoDX 资产链接和 SHA-256。",
  VISUAL_HASH_MISMATCH: "文件的 SHA-256 校验失败。",
  VISUAL_FILE_INVALID: "所选文件无效或超过大小限制。",
  VISUAL_SETTINGS_INVALID: "护眼设置文件无效，请重置为预设 1。",
  VISUAL_REQUEST_INVALID: "无法完成护眼模式请求。",
  VISUAL_IO_FAILED: "访问护眼模式文件失败，请检查文件权限和磁盘空间。",
  VISUAL_LOADER_CONFLICT: "ReShade.ini 的插件设置有冲突。请检查 [ADDON] 配置，恢复默认插件路径并启用 RenoDX，然后重新检测。",
};

const encounterMessages = {
  SCROLL_ENCOUNTER_INVALID: "请核对波次、敌人和挑战等级，再重新应用。",
  SCROLL_ENCOUNTER_UNSUPPORTED: "自定义挑战需要 PC 3.1.1.0 的游戏和资源。",
  SCROLL_TERRAIN_LOCKED: "临时修改保留原地形，避免神社和敌人消失。",
};
const titleReadMessages: Record<string, string> = {
  TITLE_PROGRESS_UNSUPPORTED: "当前游戏版本不支持称号进度查看。称号进度仅支持已验证的 PC 3.0.2.0 / 3.1.1.0。",
  TITLE_PROGRESS_REFUSED: "已拒绝读取称号进度，请重新读取角色数据后重试。",
  TITLE_PROGRESS_STALE: "游戏进程或角色状态已变化，请重新读取称号进度。",
  TITLE_PROGRESS_UNAVAILABLE: "暂时无法读取称号进度。可重新读取人物数据。",
  TITLE_PROGRESS_SNAPSHOT_EXPECTED: "没有读到有效的称号进度，请重新读取。",
};

const interfaceStrings = new Set(Object.values(resources.ui).flat());
const archiveTemplates = [archiveFailure, ...((resources.ui as Record<string, string[]>)[archiveFailure] ?? [])]
  .map(template => template.split("{member}"));

/** Only a bounded member number can fill the startup archive template. */
export function archiveCopy(text: string) {
  for (const [before, after] of archiveTemplates) {
    if (!text.startsWith(before) || !text.endsWith(after)) continue;
    const member = text.slice(before.length, text.length - after.length);
    if (/^\d{1,10}$/.test(member) && Number(member) <= 0xffffffff)
      return { template: archiveFailure, member };
  }
}

export function isInterfaceText(text: string): boolean {
  return Object.hasOwn(resources.ui, text) || interfaceStrings.has(text) ||
    (text.includes("archive 03") && Boolean(archiveCopy(text)));
}

function typedMessage(failure: BackendFailure, subject: ErrorSubject, names?: ErrorNameContext): string | undefined {
  const { code, detail } = failure;
  const binding = bindingMessage(failure);
  if (binding) return binding;
  if (code === "REVIEWED_PLAN_REQUIRED") return "请先完成或取消正在核对的修改。";
  if (code === "SAVE_DISCARD_UNCONFIRMED") return "未能取消核对计划。没有提交写入，请重试取消。";
  const startup = startupMessage(failure, formatMember);
  if (startup) return startup;
  if (code === "SAVE_PRE_INTENT_REFUSED") return preIntent;
  if (code === "SEARCH_INVALID_REQUEST" || (code === "INVALID_REQUEST" && /^search\.start\b/.test(detail)))
    return "筛选条件无法提交。请更新应用；若仍出现，请导出反馈文件发给开发者。";
  if (code === "REQUEST_REJECTED") return visualMessages.VISUAL_REQUEST_INVALID;
  for (const table of [encounterMessages, playerResourceMessages, titleReadMessages, titleMutationMessages, visualMessages] as Record<string, string>[]) {
    if (Object.hasOwn(table, code)) return table[code];
  }
  if (code === "SAVE_BACKUP_REQUIRED") return backupRequired;
  if (code === "SAVE_ACTIVE_REFERENCE") return activeReference;
  if (Object.hasOwn(loadoutMessages, code) || ["INVALID_LOADOUT_EXPORT", "INVALID_LOADOUT_RESULT", "EXPORTED_LOADOUT_NOT_FOUND"].includes(code))
    return loadoutError(code);
  // Legacy wrappers carry a structured refusal or a known English sentence.
  // An arbitrary code must never delegate to the contents of its message.
  if (!code || ["OPERATION_FAILED", "OPERATION_REJECTED", "INVALID_REQUEST", "QUERY_INFEASIBLE",
    "CANDIDATE_REJECTED", "LIVE_ADD_REJECTED", "IO_ERROR"].includes(code)) {
    if (isInterfaceText(detail)) return detail;
    return legacyMessage(detail, subject, names);
  }
  return legacyMessage(code, subject, names, true);
}

const reportableCodes = new Set(["OPERATION_FAILED", "OPERATION_REJECTED", "INVALID_REQUEST", "CATALOG_UNAVAILABLE"]);
/** Return only authored copy, bounded template arguments, or a closed support code. */
export function publicError(input: unknown, subject: ErrorSubject = "scroll", names?: ErrorNameContext): string {
  if (typeof input === "string" && isInterfaceText(input)) return input;
  const failure = backendFailure(input);
  const mapped = typedMessage(failure, subject, names);
  if (mapped) return mapped;
  const code = reportableCodes.has(failure.code) ? `错误代码：${failure.code}。` : "";
  return `操作没有完成。${code}${FAILURE_ADVICE}`;
}

function legacyMessage(message: string, subject: ErrorSubject, namesCtx?: ErrorNameContext, codeOnly = false): string | undefined {
  const scrollErr = parseScrollCompletionError(message);
  if (scrollErr) {
    return scrollErr.template.replace(/\{(\w+)\}/g, (_, key: string) => String(scrollErr.values[key] ?? ""));
  }
  // A mixed-language exception is not UI copy. A terminal Windows error
  // number is a supported legacy discriminator, independent of the OS locale.
  if (/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(message) &&
      !/^(?:No save was found under |Source save (?:changed|cannot be read)|Verified backup (?:changed|cannot be read)|Equipment save checkpoint )/i.test(message)) {
    const os = /\(os error (2|5|32|112)\)$/i.exec(message);
    if (!os) return;
    message = os[0];
  }
  const isEquipment = subject === "equipment";
  if (message === "STAR_EFFECT_UNAVAILABLE")
    return isEquipment
      ? "当前装备类型和稀有度无法生成星号词条。"
      : "当前绘卷类型和稀有度无法生成星号词条。";
  if (message === "STAR_EFFECT_FILTER_UNSUPPORTED")
    return "当前搜索服务不支持星号词条筛选。";
  if (message === "MASTERPIECE_GRACE_UNSUPPORTED")
    return "当前绘卷类型、版本或稀有度不支持未完成的杰作恩宠预测筛选。";
  if (message === "REVISION_PREDICTION_UNSUPPORTED")
    return "添画预测词条筛选仅支持稀有度 5（R5）绘卷。";
  const infeasible = message.match(/no solution in the native generation structure: ([\s\S]*)$/);
  if (infeasible && !/\d{11}/.test(infeasible[1])) return infeasibleConditions(infeasible[1], subject, namesCtx);
  const cases: [RegExp, string][] = [
    [/\bPRESTIGE_STATE_INVALID\b/, "当前角色的称号恩惠数据超出已验证范围，无法读取点数。"],
    [/\bPRESTIGE_CHARACTER_UNLOADED\b/, "游戏里还没有读档进入角色。请读档后再试。"],
    [/\bPRESTIGE_UNSUPPORTED\b/, "当前游戏程序与称号恩惠编辑器不兼容。支持已验证的 PC 2.0.2.0、3.0.2.0 和 3.1.1.0。"],
    [/\bEQUIPMENT_RARITY_UNSUPPORTED\b/, "稀有度仅支持 0–5。"],
    [/\bEQUIPMENT_FAMILIARITY_UNSUPPORTED\b/, "爱用度必须在 0–21474836.47 之间。"],
    [/\bEQUIPMENT_LEVEL_UNSUPPORTED\b/, "装备等级必须在 1–65535 之间。"],
    [/\bEQUIPMENT_TEMPLATE_UNSUPPORTED\b/, "当前版本不支持此装备。"],
    [/\bEQUIPMENT_HELL_COMBINATION_UNSUPPORTED\b/, "此装备、地狱标记和武技的组合不受支持。"],
    [/\bINVALID_ENHANCED_SKILL\b/, "该强化武技不适用于当前装备、稀有度或地狱状态。"],
    [/\bEQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED\b/, "套装+ 仅支持神宝固定套装装备，清除时请使用魔改。"],
    [/\bEQUIPMENT_EFFECT_ROLE_AMBIGUOUS\b/, "该词条的角色定义存在冲突，无法写入。"],
    [/\bEQUIPMENT_EFFECT_ID_UNSUPPORTED\b/, "所选词条不受支持。"],
    [/\bEQUIPMENT_EFFECT_SLOT_INVALID\b/, "词条槽位无效或重复。"],
    [/\bCHARACTER_EQUIPMENT_STALE\b/, "装备在游戏中已变化，请重新读取角色后再修改。"],
    [/EQUIPMENT_INVENTORY_FULL/, "背包里的装备已满（2000 件）。请先在游戏里分解、出售或存入仓库，空出位置后再添加。"],
    [/Hell grade exceeds progress/i, "所选周目的主线进度还不够，生成不了这个稀有度的地狱武器。请换一个进度更靠后的周目，或先在游戏里推进这个周目，再查找。"],
    [/RESIGN_LAYOUT_MISMATCH/, "当前游戏版本无法读取较新版本的存档。"],
    [/RESIGN_ACCOUNT_INVALID/, "账号目录或来源账号无效，请检查所选的存档文件和目标目录。"],
    [/RESIGN_UNKNOWN_RECORD/, "来源存档含有暂不支持的绘卷，未改签。"],
    [/RESIGN_VALIDATION_FAILED/, "来源文件校验失败，未修改目标存档。"],
    [/PC30001_SAVE_REQUIRED/, "请先用 PC 3.00.01 载入这个角色并存档一次，然后重新读取。"],
    [/UNVERIFIED_FOR_PC30001|PC30001_UNVERIFIED_OPERATION|GENERATION_UNVERIFIED/, "这项功能正在适配当前游戏版本。"],
    [/RESET_GAME_RUNNING/, "游戏正在运行。请先关闭游戏，再点“确认重置”。"],
    [/RESET_WORKER_BUSY/, "工具还有操作没有结束。请等它完成，或关闭并重新打开工具后再重置。"],
    [/RESET_ARCHIVE_FAILED/, "有文件正被占用，无法移走。请关闭并重新打开工具后再重置；仍不行时请导出反馈文件发给开发者。"],
    [/EQUIPMENT_ADD_PENDING|Recover the previous equipment addition before preparing another/, "上一件装备还没核实。请先查看游戏背包，避免重复添加。如果已放下那条记录，请在游戏中正常存档，重启游戏并读档后再准备新装备。"],
    [/EQUIPMENT_BATCH_EMPTY_TARGETS/, "请先选择装备。"],
    [/EQUIPMENT_BATCH_DUPLICATE_TARGET/, "选择中有重复装备，请重新选择。"],
    [/EQUIPMENT_BATCH_STALE_TARGET/, "装备已变化，请刷新后重新选择。"],
    [/EQUIPMENT_BATCH_STOREHOUSE_UNAVAILABLE/, "仓库布局未验证，暂不可用"],
    [/EQUIPMENT_BATCH_CAPABILITY_UNSUPPORTED/, "当前模式不支持此批量操作。"],
    [/EQUIPMENT_BATCH_REVIEW_MISMATCH/, "核对内容已变化，请重新核对。"],
    [/EQUIPMENT_BATCH_NO_ELIGIBLE_TARGETS/, "没有符合条件的装备。"],
    [/\b(?:SOURCE_STALE|CURSOR_STALE)\b/, "存档或搜索条件已变化，请重新搜索。"],
    [/\b(?:AFFIX_QUERY_INVALID|AFFIX_BOUNDS|INVALID_BUDGET)\b/, "请核对装备搜索条件。"],
    [/\b(?:AFFIX_PREVIEW|AFFIX_WORKER_FAILED)\b/, "无法核对搜索结果，请重新搜索。"],
    [/\bAFFIX_BUSY\b/, "正在处理存档，请稍后重试。"],
    [/\b(?:UNSUPPORTED_ROUTE|GENERATION_UNAVAILABLE|PROGRESS_UNAVAILABLE|SKILL_STATE_UNKNOWN)\b/, "无法验证此存档的装备生成条件。"],
    [/\bGRACE_STALE\b/, "存档已更新，请关闭窗口并重新读取装备。"],
    [/\bGRACE_DIFFICULTY\b/, "只支持四周目的存档。请先在游戏里进入四周目并存档，再重新读取。"],
    [/\bGRACE_VERSION\b/, "恩宠搜索仅支持 PC 3.00.02 / 3.01.01。"],
    [/\bGRACE_ITEM\b/, "未识别到可预测的恩宠，请选择带有恩宠的武器或防具。"],
    [/\bGRACE_MENU\b/, "无法确认普通词条候选，请保护所有词条后重试。"],
    [/\bGRACE_TARGET\b/, "目标恩宠无效。"],
    [/\bGRACE_MASK\b/, "保护设置无效。"],
    [/CHECKPOINT_REFUSED/, "无法创建装备备份。请检查当前角色的存档和备份目录后重新核对。"],
    [/EQUIPMENT_UNLOCK_BACKUP_SOURCE_REQUIRED/, "请在解锁窗口选择当前角色的存档，再重新核对。"],
    [/EQUIPMENT_BACKUP_SOURCE_REQUIRED/, "发现多个存档。读取添加状态并确认本次未执行后，点击“准备另一件装备”，在“目标存档”里选中当前角色的存档，再生成预览。"],
    [/No save was found under .*expected <account>\/SAVEDATAxx\/SAVEDATA\.BIN/i, "未找到可读的角色存档。请查看技术详情中的搜索目录，在游戏中创建存档或恢复目录访问后重试；也可以在“目标存档”旁点“手动定位”选择存档。"],
    [/Source save (?:changed during backup|changed after equipment preparation)|Source save cannot be read at .*Cancel this equipment plan/i, "源存档已变化或无法读取。请查看技术详情中的源文件路径，等待游戏存档完成并恢复文件访问，再核对或取消旧操作并重新准备。结果不明时先恢复核对，不要重复添加。"],
    [/Verified backup (?:changed after equipment preparation|cannot be read at .*Cancel this equipment plan)|Automatic save backup verification failed/i, "备份副本未通过校验或无法读取。请查看技术详情中的备份路径并恢复访问，再核对或取消旧操作并重新准备，生成新的已验证备份。结果不明时先恢复核对，不要重复添加。"],
    [/Equipment save checkpoint (?:is missing|belongs to another operation|has an invalid source hash|cannot read|must be a separate backup file)|A verified save checkpoint is required before equipment preview/i, "本次装备操作缺少有效的备份记录。请查看技术详情中的具体原因，核对或取消旧操作后，在“目标存档”里选中当前角色的存档并重新准备。结果不明时先恢复核对，不要重复添加。"],
    [/COMPATIBILITY_IDENTITY_CHANGED/,"游戏进程或程序身份已变化。请查看兼容提示，重新连接并准备新计划。结果不明的写入必须先核对恢复凭据，不能直接重试。"],
    // The Rust save and runtime layers report in English; these restore the
    // explanations the Python backend gave players for the same refusals.
    [
      /no legal native path|compiled no plan family/i,
      isEquipment
        ? "所选词条在游戏里无法组成一件合法的装备（无论哪个作为主词条，生成到一半都会冲突或无词条可抽）。请调整词条后再搜索。"
        : "所选词条在游戏里无法组成一张合法的绘卷（无论哪个作为主词条，生成到一半都会冲突或无词条可抽）。请调整词条后再搜索。",
    ],
    [
      /has no draw-1 preimage/i,
      isEquipment
        ? "所选恩宠不会出现在这件装备上。请换一个恩宠或稀有度后再搜索。"
        : "所选恩宠不会出现在这种绘卷上。请换一个恩宠或稀有度后再搜索。",
    ],
    [
      /at most 32 scratch keys/i,
      "选择的特殊规则太多了（最多 32 条）。请减少特殊规则后再搜索。",
    ],
    [
      /SEARCH_BACKEND_UNAVAILABLE|accelerator refused to run|accelerator is (?:unavailable|missing)|CPU fallback is disabled/i,
      "当前搜索无法使用显卡加速，已停止搜索。可以在“设置”里打开“允许使用 CPU 搜索”（会慢很多）；也可以展开技术详情或导出反馈文件，以确认具体的兼容性问题。",
    ],
    [
      /HOOK_MODIFIED|was changed by another program/i,
      "游戏里的同一处代码已被其他程序（例如 Cheat Engine 脚本）修改，本工具不会覆盖它。请先关闭相关脚本或重启游戏再试。",
    ],
    [
      /HOOK_RESTORE_UNVERIFIED|HOOK_NOT_RESTORED|could not be read or restored|temporary override at 0x[0-9a-f]+ was not removed/i,
      "无法确认临时修改已经撤销。为安全起见，请直接退出游戏；重启游戏后临时修改会自然消失。",
    ],
    [/SESSION_NOT_OPEN|override session is not open/i, "临时修改已经停止。"],
    [
      /stop the existing override and wait for pending native calls/i,
      "上一次的临时修改还在生效，或游戏里还有调用没完成。请先点“停止临时修改”，稍等片刻再试。",
    ],
    [/no running process matches Nioh3\.exe/i, "没有检测到正在运行的仁王3。请先启动游戏并读档进入角色。"],
    [/character layout: no character is loaded/i, "游戏里还没有读档进入角色。请读档后再试。"],
    [
      /character layout: (?:the player object's vtable does not match|the equipment container does not sit)/i,
      "当前游戏版本的角色数据位置与本工具不一致，已停止读取，游戏没有被改动。",
    ],
    [
      /the character changed during the read|the game changed a value since it was read|equipment changed in game since it was read/i,
      "游戏里的数值刚好在变化（例如正在拾取物品）。请在游戏里停下来后重新读取，再修改。",
    ],
    [/CHARACTER_PROCESS_STALE|the game process changed since the character was read/i, "游戏已经重启过。请重新读取角色后再修改。"],
    [/a written value did not read back as written/i, "写入后核对不一致，结果不确定。请重新读取角色核对当前数值。"],
    [/Finish the live scroll addition before editing the character/i, "实时添加绘卷还没结束，请等它完成后再修改角色。"],
    [/Save changed; refresh inventory/i, "游戏刚刚存过档。请点“重新读取”后再核对修改。"],
    [/Save changed (?:since it was read|while reading the character)/i,"存档文件刚刚发生了变化（可能是游戏存了档）。请重新读取后再修改。"],
    [/Only occupied equipment slots may be edited/i, "这个装备格是空的，不能修改。"],
    [/Unequip the item in game before removing it|an equipped item cannot be removed/i, "这件装备正在装备中，请先在游戏里卸下再移除。"],
    [/(?:^|:\s*)Nothing to change$/i, "没有需要修改的内容。"],
    [
      /has not initialized its player identity yet/i,
      "游戏还没有加载好角色。请进入角色存档、能自由行动后再试。",
    ],
    [
      /COUNT_INSTANCE_UNAVAILABLE|is no longer in the current inventory/i,
      isEquipment
        ? "这件装备已不在当前背包里（可能已被分解、出售或存入仓库）。请重新读取后再试。"
        : "这张绘卷已不在当前背包里（可能已被使用或丢弃）。请重新读取后再试。",
    ],
    [
      /COUNT_SOURCE_CHANGED|COUNT_INSTANCE_CHANGED/,
      isEquipment
        ? "游戏里的装备状态已经变化。请重新读取后再试。"
        : "游戏里的绘卷状态已经变化。请重新读取后再试。",
    ],
    [
      /manifest does not declare the v2 schema/i,
      "这是旧版本工具创建的备份，缺少身份清单，不能自动恢复。当前存档没有被修改。",
    ],
    [
      /manifest save-layout profile differs from this build/i,
      "这个备份的存档结构版本与当前程序不一致，不能恢复。当前存档没有被修改。",
    ],
    [
      /restore bundle is missing role|is missing or is not a regular file/i,
      "备份文件不完整（缺少文件），不能恢复。当前存档没有被修改。",
    ],
    [
      /has an invalid SHA-256|manifest operation id is not one this product records|is declared more than once|unknown restore role/i,
      "备份清单格式无效，不能恢复。当前存档没有被修改。",
    ],
    [
      /selected restore bundle changed after preparation/i,
      "所选备份在准备恢复后又发生了变化，已停止恢复。请重新选择备份。",
    ],
    [
      /escapes the managed backups root|is a link to another location|backup path .* is unsafe or aliased/i,
      "拒绝操作不在本工具备份目录里的备份。",
    ],
    [/recycle-bin move was cancelled/i, "已取消删除备份。"],
    [
      /Windows refused the recycle-bin move/i,
      "Windows 拒绝把备份移入回收站，备份没有被删除。",
    ],
    [
      /UPDATE_(?:HASH_MISMATCH|SIGNATURE_INVALID|ARCHIVE_INVALID|MANIFEST_INVALID|ASSET_INVALID|ASSET_ORIGIN_INVALID|KEY_INVALID|TOO_LARGE|RESPONSE_TOO_LARGE|TOO_MANY_FILES)/,
      "更新文件没有通过校验，已停止更新，当前版本不受影响。请稍后重试，或到 GitHub 手动下载新版本。",
    ],
    [/COMPATIBILITY_CONFIRMATION_REQUIRED/,"检测到旧版本或不同的游戏程序，请核对兼容提示和存档备份后继续。"],
    [/COMPATIBILITY_PLAN_EXPIRED|COMPATIBILITY_PLAN_MISMATCH/,"兼容计划已失效。请重新准备并验证备份，再核对新计划。"],
    [/COMPATIBILITY_BACKUP_REQUIRED|COMPATIBILITY_BACKUP_UNVERIFIED/,"存档备份尚未通过验证，无法确认兼容计划。请查看兼容提示，解决备份问题后重试。"],
    [/COMPATIBILITY_AUDIT_FAILED/,"兼容确认记录未能安全保存，尚未获得继续权限。请查看兼容提示并重新准备。"],
    [/COMPATIBILITY_RESOURCE_CONTEXT_CHANGED/,"当前游戏版本与工作室已加载的数据不一致。请在下方选择当前运行的 Nioh3.exe，再重新打开工作室并准备计划。游戏无需关闭。"],
    [/COMPATIBILITY_FEATURE_UNSUPPORTED/,"当前游戏版本号不支持这项操作，继续使用可能出现 bug，操作前请先备份存档。请查看兼容提示中的功能范围，改用存档模式或等待工具更新。"],
    [/not the digest this surface pins|EXECUTABLE_DIGEST_MISMATCH/,"这份游戏程序与已验证版本不同。请查看兼容提示，核对存档备份后再继续实时操作。"],
    [/executable hash mismatch/i,"当前游戏程序版本或校验值与支持的版本不匹配。请更新 Nioh 3 Studio 到最新版本，或在 Steam 中验证游戏文件完整性。"],
    [
      /no contiguous run of \d+ free scroll slots|All 400 scroll slots/i,
      "存档里没有足够的空绘卷栏位（最多 400 张），本次没有写入。请先在游戏里处理掉一些绘卷再添加。",
    ],
    [
      /slot \d+ is occupied|is not fully zeroed, so it cannot receive/i,
      isEquipment
        ? "目标装备栏位已被占用（存档可能刚被游戏修改），已拒绝写入。请点“重新读取”后再试。"
        : "目标绘卷栏位已被占用（存档可能刚被游戏修改），已拒绝写入。请点“重新读取”后再试。",
    ],
    [
      /no unused .+ remains in this save/i,
      isEquipment
        ? "这个存档里可分配给新装备的编号已经用尽，无法再添加，存档没有被修改。"
        : "这个存档里可分配给新绘卷的编号已经用尽，无法再添加，存档没有被修改。",
    ],
    [
      /changed after the operation was prepared/i,
      "生成计划之后游戏又写入了存档（游戏可能没有停在标题界面），本次没有写入，存档没有改动。请让游戏回到标题界面后点“重新读取”，再重新生成计划。",
    ],
    [
      /no authentic scroll template is available/i,
      "存档里没有可作为模板的同周目绘卷（至少需要一张现有绘卷），本次没有写入。",
    ],
    [
      /has no numeric Steam account directory|is not a SAVEDATA\?\? directory entry|is not a readable save root directory/i,
      "无法从这个路径识别存档。请用“手动定位”选择 Savedata\\<数字账号>\\SAVEDATAxx\\SAVEDATA.BIN。",
    ],
    [
      /not a shipped container size|must (?:start with|decrypt to a buffer starting with) RNNUSR|save is too small for the fixed inventory region/i,
      "这个文件不是《仁王3》的角色存档，或者存档版本不受支持。存档没有被修改。",
    ],
    [
      /backup account \d+ slot \d+|does not match the save path account/i,
      "这个备份属于其他账号或其他存档栏位，不能恢复到当前存档。",
    ],
    [
      /digest mismatch: expected/i,
      "备份文件校验失败（文件可能被改动或损坏），已停止恢复，当前存档没有被修改。",
    ],
    [
      /commit finished in an unprovable state/i,
      "写入结果无法确认。请先核对存档和操作记录，不要重复添加。",
    ],
    [
      /exactly one .+ must be running, but \d+ were found|AMBIGUOUS_PROCESS/,
      "检测到同时运行了多个《仁王3》，请只保留一个再试。",
    ],
    [
      /(?:OpenProcess\(\d+\)|CreateToolhelp32Snapshot\(modules, \d+\)) failed with error 5\b/,
      "系统拒绝访问游戏进程，可能是游戏与工具的权限级别不同。如果游戏以管理员身份运行，请以管理员身份重新启动本工具；也可以关闭游戏的“以管理员身份运行”设置，再重新启动游戏和本工具，然后重试读取。",
    ],
    [
      /module .+ was not found in process/i,
      "游戏还没有完全启动，请进入角色存档后再试。",
    ],
    [
      /GAME_RUNNING|GAME_STATE_UNKNOWN/,
      "请让游戏回到标题界面后重试写入存档。本次没有修改存档。",
    ],
    [/Stop temporary overrides before editing remaining count/, "请先停止临时修改，再核对当前次数。"],
    [
      /Current scroll state is not supported for (?:count|live) editing/i,
      "这张绘卷的当前状态暂不支持实时修改。",
    ],
    [
      /Unknown or inconsistent scroll effect/i,
      "绘卷词条数据校验未通过，未写入修改。请重新读取存档后再试；若仍出现，请导出反馈文件发给开发者。",
    ],
    [
      /An existing record changed|Another container byte changed/i,
      isEquipment
        ? "写入期间游戏背包发生了变化，本次核对已中止。请先点“读取添加状态”或“恢复核对”，并在游戏背包里查看装备状态。"
        : "写入期间游戏背包发生了变化，本次核对已中止。请先点“核对上次实时添加”，并在游戏背包里查看绘卷状态。",
    ],
    [/FAVORITES_CAPACITY_REACHED/, "收藏夹最多保存 50 张绘卷。"],
    [/CART_CAPACITY_REACHED/, "购物车最多保存 50 张绘卷。"],
    [
      /Possessed is available only for eligible low-pool enemy variants/i,
      "这个敌人没有地狱附身变体，请关闭开关或选择标有“可附身”的低手敌人。",
    ],
    [
      /Saved defined record fields differ|Saved inventory serial set differs/i,
      isEquipment
        ? "存档与当前装备状态不一致。请先在神社保存，关闭菜单后重新核对添加。"
        : "存档与当前绘卷状态不一致。请先在神社保存，关闭菜单后重新核对添加。",
    ],
    [
      /context has changed|context.*differs|identity does not match|CART_REFERENCE_EXPIRED/i,
      "候选已失效，请按原 ID 重新搜索后添加。",
    ],
    [
      /\bno\b.*\bNioh3(?:\.exe)?\b|\bnot\s+running\b|\bprocess\s+not\s+found\b/i,
      "请先启动游戏并进入角色存档。",
    ],
    [
      /Pickup queue|not idle|scheduler|menu/i,
      "请关闭游戏菜单，原地等待片刻后重新核对。",
    ],
    [
      /backup.*(missing|changed|invalid|corrupt)|Backup.*(differ|match)/i,
      "自动备份无法通过校验，本次没有继续添加。请重新核对添加。",
    ],
    [
      STALE_SNAPSHOT,
      "存档在游戏里保存后已经变化，请点“重新读取”后再添加。",
    ],
    [
      /Foreign native receipt/,
      "实时添加的状态目录里有不属于本工具操作的回执文件，添加已停止，游戏没有被改动。请导出反馈文件发给开发者。",
    ],
    [
      /No accepted idle dispatch before timeout/,
      "游戏没有及时响应添加请求，这次没有添加任何东西。请确认已经读档进入游戏（不是标题界面或读盘画面），然后重试。",
    ],
    [
      /was rejected after dispatch|Native builder output differs|Native assembly differs/i,
      isEquipment
        ? "装备构造结果未通过核对。请先查看本次添加状态，结果未确认前不要重复添加。"
        : "游戏生成的绘卷与预期不一致，这次没有添加，背包和存档都没有改动，可以直接重试。若反复出现，请导出反馈文件发给开发者。",
    ],
    [
      /QueryFullProcessImageNameW|PROCESS_INSTANCE_CHANGED|PROCESS_GONE|replaced by a different process instance|is no longer running/i,
      "游戏已退出或重新启动。请进入角色存档后重新核对添加。",
    ],
    [
      LIVE_ADD_LOCK,
      liveAddLockMessage,
    ],
    [
      /uncertain|unresolved|already submitted/i,
      "上次操作尚未确认，请先核对结果，不要重复添加。",
    ],
    [
      /APPEND_ONLY_REPAIR_REQUIRED|duplicate serials/i,
      isEquipment
        ? "这个存档里已有装备的序列号重复，为避免改动已有装备，“添加到存档”已停止，存档没有被修改。请改用“游戏内实时添加”。"
        : "这个存档里已有绘卷的序列号重复，为避免改动已有绘卷，“添加到存档”已停止，存档没有被修改。请改用“游戏内实时添加”。",
    ],
    [/BUSY|occupied/i, "另一项操作仍在进行，请等待完成。"],
    [/INVALID_SCROLL_ID/, "这个绘卷 ID 不是游戏能生成的：ID 的低 4 位十六进制不能全为 0，也不能大于 0x0FFFFFFF。"],
    [
      /not a verified supported version|not approved for product use|requires verified|requires accepted|profile changed|UNSUPPORTED_GAME_VERSION|GAME_EXECUTABLE_UNSUPPORTED|PROFILE_NOT_APPROVED|PROFILE_INTEGRITY|PROFILE_UNRESOLVED|SIGNATURE_MISMATCH|unsupported Nioh 3 executable version/i,
      "当前游戏版本尚未支持，请检查更新。",
    ],
    [
      /FAVORITE.*INVALID|Unexpected token.*JSON/,
      "收藏夹文件无法读取，原文件已保留。请导出反馈文件发给开发者。",
    ],
    // Broader groups, after every specific explanation above: refusals the
    // player clears with one step of their own, grouped by that step. Every
    // other backend failure falls through to the generic advice below, so
    // none of them is ever shown as raw English or JSON alone.
    [
      /Save changed after preparation|Save changed while reading inventory|Batch source save changed|Plan expired|Unknown save ID/i,
      "存档刚被游戏改写，或这次的计划已经过期。请点“重新读取”，然后重新核对。",
    ],
    [
      /changed in game since it was read|changed during capture|changed between batch items|index changed during preview|Preview changed inventory|Inventory owner changed|Batch process context changed|Batch disk checkpoint changed|retry at rest/i,
      "游戏里的背包刚好在变化（例如正在拾取、使用或整理物品）。请在游戏里停下来、关闭菜单，然后重新核对。",
    ],
    [
      /Insufficient scroll capacity/i,
      "游戏里的绘卷背包没有足够的空位。请先在游戏里出售或丢弃一些绘卷，再重新核对。",
    ],
    [
      /Inventory data is not loaded|Item manager is not loaded|Unexpected inventory owner/i,
      "游戏还没有加载好角色。请进入角色存档、能自由行动后再试。",
    ],
    [
      /(?:Live addition|Count editing) is not accepted for this game version|Equipment (?:rules|generation) (?:are|is) unavailable for this game version|PC v2\.01 is required|validated only for PC v2\.01|UNSUPPORTED_CONTEXT/,
      "当前游戏版本尚未支持，请检查更新。",
    ],
    [
      /This item cannot be generated: it is not equipment/,
      "这件物品不是装备，不能按游戏规则生成。请在列表里换一件武器、防具、饰品或魂核。",
    ],
    [
      /This item cannot be generated at this rarity|The difficulty must be 1 to 5/,
      "稀有度请填 0–5，周目请在下拉框里选择，然后重新查找。",
    ],
    [
      /The save's difficulty and progress could not be read/,
      "没有从存档里读到周目和进度，不能按游戏规则生成。请点“重新读取”后再试；仍然不行的话，可以改用“魔改”添加。",
    ],
    [
      /The character has not played this difficulty/,
      "这个角色还没有玩过所选周目，这个周目的掉落不算自然。请换一个周目后重新查找。",
    ],
    [
      /This item never becomes a hell weapon/,
      "这件装备在游戏里不会变成地狱武器。请取消“地狱武器”，或换一把可以成为地狱武器的近战武器。",
    ],
    [
      /A hell weapon has the rarity the character's progress gives it/,
      "地狱武器的稀有度由所选周目的进度决定：进度靠后时是 4 或 3，较早时只能是 3（最早是 2）。请改稀有度后重新查找。",
    ],
    [
      /Choose a hell martial skill this weapon can have at this level/,
      "请为这把地狱武器选择一个它在当前等级能出现的地狱武技，然后重新添加。",
    ],
    [
      /Choose a searched hell weapon before adding it|The searched equipment candidate is incomplete|The equipment generation conditions changed|The searched equipment candidate changed/,
      "所选装备的搜索结果或生成条件已变化。请重新搜索并选择结果，再加入清单。",
    ],
    [
      /This seed gives the item no effects/,
      "按现在的设置，这个种子生成不出装备。请重新查找并选择其他结果。",
    ],
    [
      /Ask for at most seven effects/,
      "想要的词条最多 7 个。请去掉一些后重新查找。",
    ],
    [
      /requires an idle runtime host|Resolve existing runtime ownership|CLOSING: protected host|wait for its commit outcome/i,
      "上一项游戏内操作还没有结束。请等它完成后再试；一直这样的话，请完全关闭本程序后重新打开。",
    ],
    [
      /Native candidate expired|regenerate before installation|Materialize and finalize the candidate|CANDIDATE_NOT_INSTALLABLE|Candidate record length is invalid/i,
      "这个候选已经失效。请重新搜索或重新生成后再添加。",
    ],
    [
      /Previous batch item has not been verified/i,
      "上次操作尚未确认，请先核对结果，不要重复添加。",
    ],
    [
      /Backup does not belong to the selected save|Select backups belonging to this save/i,
      "选中的备份不属于当前存档。请先在上面选对存档，再选择它的备份。",
    ],
    [/Select a character SAVEDATA\.BIN/i, "请选择角色存档文件 SAVEDATA.BIN。"],
    [
      /os error 32\b|being used by another process/i,
      "文件正被其他程序占用（例如游戏正在存档，或云同步、杀毒软件正在读取）。请稍等片刻再试。",
    ],
    [
      /os error 5\b|Access is denied/i,
      "没有权限读写这个文件。请检查杀毒软件是否拦截了本程序，或文件夹是否设为只读。",
    ],
    [/os error 112\b|not enough space on the disk/i, "磁盘空间不足。请清理磁盘后再试。"],
    [/os error 2\b|No such file or directory/i, "找不到需要的文件。请点“重新检测”或重新选择存档后再试。"],
    [/\bUPDATE_CLOSE_BUSY\b/, "后台任务还没结束，暂时无法安装更新。安装包已保留，请稍后再点“安全退出并安装更新”。"],
    [
      /UPDATE_(?:CHANNEL_MISMATCH|NOT_READY|ORIGIN_INVALID|PREVIOUS_HAS_USER_FILES|PREVIOUS_INVALID|PREVIOUS_MISMATCH|PROFILE_INVALID|RECEIPT_INVALID|RECEIPT_MISMATCH|STAGE_CHANGED|STAGE_EXISTS|STAGE_INVALID|STARTUP_PENDING|TARGET_INVALID|UNINSTALLER_MISMATCH|VERSION_MISMATCH)/,
      "更新没有完成，当前版本不受影响。请稍后再试，或到 GitHub 下载最新版本。",
    ],
  ];
  for (const [pattern, text] of cases) {
    const match = pattern.exec(message);
    if (match && (!codeOnly || match[0] === message)) return text;
  }
}

/** Closed codes and exact translated keys also carry tone for legacy string callers. */
export type FailureTone = "warning" | "error" | "success" | "info";
const outcomeTones = new Map<string, FailureTone>();
function registerTone(tone: FailureTone, ...messages: string[]) {
  const ui = resources.ui as Record<string, string[]>;
  for (const source of messages) {
    outcomeTones.set(source, tone);
    for (const translated of ui[source] ?? []) outcomeTones.set(translated, tone);
  }
}
registerTone("error", ...Object.values(bindingMessages), ...Object.values(encounterMessages), ...Object.values(playerResourceMessages), ...Object.values(titleReadMessages),
  ...Object.values(titleMutationMessages), ...Object.values(visualMessages), ...Object.values(startupMessages),
  backupRequired, activeReference, preIntent, packageFailed, unsupportedExecutable, unknownResource, liveAddLockMessage, ...Object.values(loadoutMessages));
registerTone("warning", pendingWrite, playerResourceMessages.PLAYER_RESOURCE_REFUSED,
  playerResourceMessages.PLAYER_RESOURCE_VALUE_OUT_OF_RANGE, "原游戏进程已结束。请重新读取当前角色并核对点数。",
  "当前仍为修改前的数据，未重新执行写入。", titleMutationMessages.TITLE_PROGRESS_RECOVERY_REQUIRED,
  titleMutationMessages.TITLE_PROGRESS_DISPATCH_UNCERTAIN);
registerTone("info", playerResourceMessages.PLAYER_RESOURCE_NO_CHANGE);
registerTone("success", "人物数据已写入，并已核对。请在游戏内确认效果，并正常存档。");

export function outcomeTone(text: string): FailureTone | undefined {
  return outcomeTones.get(text);
}

/** The next step every unexplained failure ends with. */
export const FAILURE_ADVICE =
  "涉及写入时，请先核对结果再重试；反复出现请导出反馈文件发给开发者。";

/** Normalize a rejection for callers that route by code before rendering it. */
export const DEFAULT_ERROR_FALLBACK = "操作没有完成，也没有返回原因；请导出反馈文件发给开发者。";
registerTone("error", DEFAULT_ERROR_FALLBACK);

export function errorText(
  error: unknown,
  fallbackOrSubject?: string,
  subject?: ErrorSubject,
): string {
  const isSubjectArg = fallbackOrSubject === "scroll" || fallbackOrSubject === "equipment";
  const resolvedSubject: ErrorSubject = subject ?? (isSubjectArg ? fallbackOrSubject : "scroll");
  const fallback = isSubjectArg ? DEFAULT_ERROR_FALLBACK : (fallbackOrSubject ?? DEFAULT_ERROR_FALLBACK);
  const failure = backendFailure(error);
  const { code, detail } = failure;
  if (!code && !detail) return fallback;
  if (fallbackOrSubject === "") return isDiagnosticCode(code) ? code : "";
  const mapped = typedMessage(failure, resolvedSubject);
  // Keep the bounded reason when another component forwards this text to a Notice.
  // Callers asking for the discriminator alone use the explicit empty fallback above.
  if (mapped && bindingMessage(failure)) return mapped;
  if (resolvedSubject === "equipment") return mapped ?? publicError(error, resolvedSubject);
  // Retain only the discriminator for code-aware callers. Do not pass quoted
  // codes, arbitrary JSON, addresses, paths or exception text down the chain.
  if (code && (isDiagnosticCode(code) || mapped) &&
      !["OPERATION_FAILED", "OPERATION_REJECTED", "INVALID_REQUEST", "QUERY_INFEASIBLE",
        "IO_ERROR", "LIVE_ADD_REJECTED", "CANDIDATE_REJECTED", "PC30001_INVALID_DATA"].includes(code)) return code;
  // A caller may choose its subject later. Preserve the closed rejection
  // without carrying native operation IDs or prematurely promising no write.
  if (mapped && (!code || code === "CANDIDATE_REJECTED" || code === "OPERATION_FAILED") &&
      /was rejected after dispatch|Native builder output differs|Native assembly differs/i.test(detail))
    return "Error: CANDIDATE_REJECTED: Native builder output differs from reviewed record";
  if (mapped) return mapped;
  return reportableCodes.has(code) ? code : fallback;
}
