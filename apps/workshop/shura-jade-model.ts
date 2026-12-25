import type { ShuraJadeValues } from "../../packages/contracts/player-editor";
import rules from "../../packages/contracts/shura-jade-rules.json";

const u32Max = (1n << 32n) - 1n;
const u64Max = (1n << 64n) - 1n;
export const jadeAbsoluteLimits = {
  quantity: BigInt(rules.heldCap), count_a: u32Max,
  count_b: BigInt(rules.thresholds.at(-1)!), stat: u64Max,
};
export const jadeGainMessages = {
  JADE_GAIN_DELTA_INVALID: "请输入允许范围内的整数。",
  JADE_STACK_ABSENT: "请先在游戏中获得 1 个修罗血玉，再重新读取。",
  JADE_LEDGER_UNAVAILABLE: "无法验证已消耗数量，暂不能同步增加。",
  JADE_BUDGET_UNDERFLOW: "战界恩惠强化总额度不能低于已消耗数量。",
  JADE_STAT_UNAVAILABLE: "无法读取修罗血玉获取统计，暂不能同步增加。",
  JADE_NOTIFICATION_UNAVAILABLE: "无法读取战界恩惠待查看标记，暂不能同步增加。",
  JADE_HELD_CAPACITY: "道具栏修罗血玉数量将超过上限。",
  JADE_OVERFLOW: "同步增加将超出强化额度、累计获得量或获取统计的范围。",
} as const;

type GainError = keyof typeof jadeGainMessages;
type GainBlocked = { kind: "blocked"; code: GainError; maximum: number };
type GainSource = {
  kind: "ready"; maximum: number; quantity: bigint; totalSpent: bigint; stat: bigint;
};
const blocked = (code: GainError, maximum = 0): GainBlocked => ({kind: "blocked", code, maximum});

export function jadeProgress(count: number) {
  const next = rules.thresholds.findIndex(threshold => threshold > count);
  const tier = next < 0 ? rules.thresholds.length : next;
  return {
    cumulative_tier: tier, next_threshold: rules.thresholds[tier] ?? null,
    attack_bonus: rules.bonusPerTier * Math.ceil(tier / 2),
    defense_bonus: rules.bonusPerTier * Math.floor(tier / 2),
  };
}

function gainSource(before: ShuraJadeValues): GainBlocked | GainSource {
  const { quantity, paid, merchant_spent = 0, count_a, count_b, stat, notification_pending } = before;
  if (quantity === null) return blocked("JADE_STACK_ABSENT");
  if (paid == null) return blocked("JADE_LEDGER_UNAVAILABLE");
  const totalSpent = BigInt(paid) + BigInt(merchant_spent);
  if (BigInt(count_a) < totalSpent) return blocked("JADE_BUDGET_UNDERFLOW");
  if (stat === null) return blocked("JADE_STAT_UNAVAILABLE");
  if (notification_pending == null) return blocked("JADE_NOTIFICATION_UNAVAILABLE");
  const held = BigInt(quantity);
  const acquired = BigInt(stat);
  const heldSpace = BigInt(rules.heldCap) - held;
  const maxStorage = [u32Max - BigInt(count_a), u32Max - BigInt(count_b), u64Max - acquired];
  const maxBudget = BigInt(rules.availableCap) - (BigInt(count_a) - totalSpent);
  const maximum = [BigInt(rules.maxDelta), heldSpace, maxBudget, ...maxStorage]
    .reduce((cap, space) => space < cap ? space : cap);
  return {kind: "ready", maximum: Math.max(0, Number(maximum)), quantity: held, totalSpent, stat: acquired};
}

export function jadeGainAvailability(before: ShuraJadeValues): GainBlocked | {kind: "ready"; maximum: number} {
  const source = gainSource(before);
  if (source.kind === "blocked") return source;
  if (source.quantity >= BigInt(rules.heldCap)) return blocked("JADE_HELD_CAPACITY");
  return source.maximum < rules.minDelta
    ? blocked("JADE_OVERFLOW") : {kind: "ready", maximum: source.maximum};
}

export function previewJadeGain(before: ShuraJadeValues, text: string):
  GainBlocked | {kind: "preview"; maximum: number; after: ShuraJadeValues} {
  const source = gainSource(before);
  const {maximum} = source;
  const delta = /^[1-9][0-9]{0,3}$/.test(text) ? BigInt(text) : 0n;
  if (delta < BigInt(rules.minDelta) || delta > BigInt(rules.maxDelta)) {
    return blocked("JADE_GAIN_DELTA_INVALID", maximum);
  }
  if (source.kind === "blocked") return source;
  const quantity = source.quantity + delta;
  if (quantity > BigInt(rules.heldCap)) return blocked("JADE_HELD_CAPACITY", maximum);
  if (delta > BigInt(maximum)) return blocked("JADE_OVERFLOW", maximum);
  const count_a = Number(BigInt(before.count_a) + delta);
  const count_b = Number(BigInt(before.count_b) + delta);
  return {
    kind: "preview", maximum,
    after: {
      ...before, quantity: Number(quantity), count_a, count_b,
      stat: (source.stat + delta).toString(),
      available: Number(BigInt(count_a) - source.totalSpent), notification_pending: true, unlocked: true,
      ...jadeProgress(count_b),
    },
  };
}
