import type { ScrollRouteReason, ScrollRouteStatus } from "../../packages/contracts/scroll-route";

export interface ParsedScrollSlot {
  slot: number;
  effect_id: number;
  value: number;
  roll_percent: number;
  fixed: boolean;
}

export interface ParsedScrollRecord {
  rarity: number;
  painted: boolean;
  finished: boolean;
  graceId?: number;
  attempts: number;
  counter: number;
  slots: ParsedScrollSlot[];
}

export const SCROLL_ROUTE_DEFAULT_DEPTH = 5;
export const SCROLL_ROUTE_MIN_DEPTH = 1;
export const SCROLL_ROUTE_MAX_DEPTH = 20;
export const SCROLL_ROUTE_DEFAULT_THRESHOLD = 0;
export const SCROLL_ROUTE_MAX_THRESHOLD = 10000;
export const SCROLL_ROUTE_DEFAULT_SOLUTIONS = 3;
export const SCROLL_ROUTE_MIN_SOLUTIONS = 1;
export const SCROLL_ROUTE_MAX_SOLUTIONS = 5;

export function clampRouteInt(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.trunc(value)));
}

export function scrollRouteMethod(isPc3: boolean): "save.scroll_completion_plan" | "runtime.scroll_completion_plan" {
  return isPc3 ? "save.scroll_completion_plan" : "runtime.scroll_completion_plan";
}

function readU16Le(bytes: Uint8Array, offset: number): number {
  return bytes[offset] | (bytes[offset + 1] << 8);
}

function readI32Le(bytes: Uint8Array, offset: number): number {
  return (
    bytes[offset] |
    (bytes[offset + 1] << 8) |
    (bytes[offset + 2] << 16) |
    (bytes[offset + 3] << 24)
  );
}

function readU32Le(bytes: Uint8Array, offset: number): number {
  return readI32Le(bytes, offset) >>> 0;
}

/**
 * Decodes the 232-byte (464-hex-char) scroll record header and occupied slots
 * strictly matching `crates/nioh3-protected/src/scroll_route.rs:245-269`.
 */
export function parseScrollRecordSlots(recordHex?: string): ParsedScrollRecord | null {
  if (!recordHex || recordHex.length !== 464 || !/^[0-9a-f]+$/i.test(recordHex)) {
    return null;
  }
  const bytes = new Uint8Array(232);
  for (let i = 0; i < 232; i++) {
    bytes[i] = Number.parseInt(recordHex.slice(i * 2, i * 2 + 2), 16);
  }
  const slots: ParsedScrollSlot[] = [];
  let graceId: number | undefined;
  for (let slot = 0; slot < 7; slot++) {
    const base = 52 + slot * 24;
    if (readU16Le(bytes, base) === 0) break;
    const effectId = readU16Le(bytes, base + 4);
    if (effectId === 0 || effectId === 0xffff) continue;
    const flag13 = bytes[base + 13];
    const flag14 = bytes[base + 14];
    const rawIdU32 = readU32Le(bytes, base + 4);
    if ((flag14 & 2) !== 0 && rawIdU32 > 1 && rawIdU32 < 0xffff) graceId ??= rawIdU32;
    slots.push({
      slot,
      effect_id: effectId,
      value: readI32Le(bytes, base + 8),
      roll_percent: Math.min(100, bytes[base + 12]),
      fixed: (flag13 & 64) !== 0 || (flag14 & 2) !== 0 || rawIdU32 === 1,
    });
  }
  return {
    rarity: bytes[48],
    painted: (bytes[27] & 32) !== 0,
    finished: (bytes[27] & 16) !== 0,
    graceId,
    attempts: bytes[51],
    counter: readU16Le(bytes, 12),
    slots,
  };
}

/** Read the branch returned by the PC 3.x engine after its slot exchange. */
export function finishingResult(before: ParsedScrollRecord | null, afterHex: string) {
  if (!before || before.finished || !before.slots.some(s => s.effect_id === 1)) return null;
  const after = parseScrollRecordSlots(afterHex);
  if (!after) return null;
  if (!after.finished && after.slots.some(s => s.effect_id === 1)) return { kind: "pending" } as const;
  if (!after.finished || !after.graceId || after.slots.some(s => s.effect_id === 1)) return null;
  return { kind: "finished", rarity: after.rarity, graceId: after.graceId } as const;
}

export const SCROLL_ROUTE_STATUS_LABELS: Record<ScrollRouteStatus, string> = {
  already_satisfied: "当前绘卷已满足全部目标词条，无需再洗练。",
  found: "已在已探索范围内找到最短普通通关路径。",
  impossible: "在当前游戏规则与锁定条件下，目标组合不可能同时达成。",
  exhausted: "已穷举全部可达状态，未找到满足目标的路径；这仅反映当前锁定与次数限制。",
  depth_limit: "在设定的通关次数内没找到路线（不代表目标无法实现）。可以调高“最多通关次数”再试。",
  state_limit: "已发现的状态数（含初始状态）达到上限，当前范围内未找到路径（不代表目标无法实现）。",
  time_limit: "已达到搜索时间上限，当前范围内未找到路径（不代表目标无法实现）。",
  cancelled: "搜索已取消。",
  insufficient_data: "现有绘卷数据不足以继续可靠预测。",
};

export const SCROLL_ROUTE_REASON_LABELS: Record<ScrollRouteReason, string> = {
  too_many_required_effects: "同时要求的目标词条数量超过可用槽位上限。",
  unknown_target_effect: "所选目标词条无法在当前游戏资源中解析。",
  fixed_slot_capacity: "不可替换或已锁定的槽位占满，没有足够槽位容纳新目标词条。",
  conflict_group: "目标词条之间或与已锁定词条属于同一互斥组，不能同时存在。",
  conflict_mask: "目标词条之间或与已锁定词条存在互斥屏蔽规则，不能同时存在。",
  category_cap_exceeded: "目标词条与已锁定词条的类别数量超出当前绘卷品级上限。",
  no_attempts_remaining: "当前绘卷已没有剩余挑战次数。",
  unreachable_in_scroll_pool: "该词条不在当前绘卷的可抽取范围内。",
  pool_index_failed: "无法读取当前绘卷的词条抽取表。",
  transition_unavailable: "无法可靠预测下一次通关结果。",
  counter_limit_reached: "通关计数器已达上限，无法继续推进。",
  invalid_record: "当前绘卷记录格式未通过校验。",
  painting_residual_invalid: "预测添画结果时发现残余词条校验异常。",
};

export function scrollRouteStatusText(status: ScrollRouteStatus): string {
  return SCROLL_ROUTE_STATUS_LABELS[status];
}

export function scrollRouteReasonText(code: string | null | undefined): string {
  if (!code) return "";
  return Object.hasOwn(SCROLL_ROUTE_REASON_LABELS, code)
    ? SCROLL_ROUTE_REASON_LABELS[code as ScrollRouteReason] : "无法确定具体原因。";
}

export function isNonExhaustiveStatus(status: ScrollRouteStatus): boolean {
  return status === "depth_limit" || status === "state_limit" || status === "time_limit";
}
