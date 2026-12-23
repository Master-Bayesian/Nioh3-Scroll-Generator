import type { EffectValueParams } from "../../packages/contracts/scroll-route";
import { EFFECT_SCOPE_BITS } from "../../packages/contracts/scroll-route";

export interface AffixTierInfo {
  tier: 0 | 1 | 2 | 3 | 4 | 5;
  code: "C" | "B" | "A" | "S" | "SS" | "SSS";
  color: "white" | "yellow" | "blue" | "purple" | "green" | "orange";
  label: string;
}

const AFFIX_TIERS: readonly AffixTierInfo[] = [
  { tier: 0, code: "C", color: "white", label: "稀有度 · 白色" },
  { tier: 1, code: "B", color: "yellow", label: "稀有度 · 黄色" },
  { tier: 2, code: "A", color: "blue", label: "稀有度 · 蓝色" },
  { tier: 3, code: "S", color: "purple", label: "稀有度 · 紫色" },
  { tier: 4, code: "SS", color: "green", label: "稀有度 · 绿色" },
  { tier: 5, code: "SSS", color: "orange", label: "稀有度 · 橙色" },
];

export function affixTierInfo(tier: number | null | undefined): AffixTierInfo | null {
  if (typeof tier !== "number" || !Number.isInteger(tier) || tier < 0 || tier > 5) {
    return null;
  }
  return AFFIX_TIERS[tier];
}

export const JOURNEY_LABELS: Record<number, string> = {
  1: "一周目起",
  3: "三周目起",
  4: "四周目起",
};

const SCOPE_ENTRIES: readonly [number, string][] = [
  [EFFECT_SCOPE_BITS.melee, "近战"],
  [EFFECT_SCOPE_BITS.ranged, "远程"],
  [EFFECT_SCOPE_BITS.armor, "防具"],
  [EFFECT_SCOPE_BITS.accessory, "饰品"],
  [EFFECT_SCOPE_BITS.soul_core, "魂核"],
  [EFFECT_SCOPE_BITS.scroll, "绘卷"],
];

export function formatScopeLabels(scope: number | null | undefined): string[] {
  if (typeof scope !== "number" || !Number.isInteger(scope) || scope <= 0) return [];
  const labels: string[] = [];
  for (const [bit, label] of SCOPE_ENTRIES) {
    if ((scope & bit) !== 0) labels.push(label);
  }
  return labels;
}

export function scaleFromCurve(
  levelCurve: readonly (readonly number[])[],
  col: number,
  level: number,
): number {
  if (!Number.isInteger(col) || col < 0 || col >= 5) return 0;
  if (!Number.isInteger(level) || level < 0 || level >= levelCurve.length) return 0;
  return levelCurve[level]?.[col] ?? 0;
}

function interpF32(
  scaleVal: number,
  baseVal: number,
  loVal: number,
  hiVal: number,
  t: number,
): number {
  const f = Math.fround;
  const scaled = f(f(f(scaleVal) * f(0.001)) * f(f(loVal) + f(f(hiVal - loVal) * f(t))));
  return Math.trunc(f(f(baseVal) + scaled));
}

/**
 * Exact client-side parity with `crates/nioh3-pc30001/src/equipment_rules.rs:754-799`.
 * Uses IEEE-754 `f32` (`Math.fround`) and truncating `i32` casts (`Math.trunc`).
 */
export function normalizeEffectValue(
  params: EffectValueParams,
  levelCurve: readonly (readonly number[])[],
  roll: number,
  level: number,
  familiar: boolean,
  accessory: boolean,
): number {
  const clampedRoll = Math.min(100, Math.max(0, Math.trunc(roll)));
  const t = Math.fround(Math.fround(clampedRoll) * Math.fround(0.01));
  const baseScale = scaleFromCurve(levelCurve, params.scale, level);
  const base = params.upper20 && clampedRoll < 80
    ? params.base
    : interpF32(
        baseScale,
        params.base,
        params.lo,
        params.hi,
        params.upper20 ? Math.fround(Math.fround(clampedRoll - 80) / Math.fround(20)) : t,
      );
  const bonus = familiar && !accessory
    ? params.fam_base + Math.trunc((scaleFromCurve(levelCurve, params.fam_scale, level) * params.fam_hi) / 1000)
    : 0;
  const acc = accessory
    ? interpF32(
        scaleFromCurve(levelCurve, params.acc_scale, level),
        params.acc_base,
        params.acc_lo,
        params.acc_hi,
        t,
      )
    : 0;
  return base + bonus + acc;
}

const rollSupport = new Map<number, number[]>();
function supportedRolls(lo: number, hi: number) {
  const key = lo * 101 + hi;
  const cached = rollSupport.get(key);
  if (cached) return cached;
  // Two positive-weight draws in 0..45, with +10 on ties, support 1..89
  // and the even totals 90..100. Match Equipment::load's f32 truncation.
  const samples = Array.from({ length: 95 }, (_, i) => {
    const sum = i < 89 ? i + 1 : 90 + 2 * (i - 89);
    return Math.trunc(Math.fround(lo + Math.fround((hi - lo) * sum / 100)));
  });
  const distinct = [...new Set(samples)];
  rollSupport.set(key, distinct);
  return distinct;
}

/** Without a window this is the theoretical range, never the picker fallback. */
export function computeEffectValueRange(
  params: EffectValueParams | null | undefined,
  levelCurve: readonly (readonly number[])[],
  level: number,
  familiar: boolean,
  accessory: boolean,
  window?: readonly [number, number],
): [number, number] | null {
  if (!params || !levelCurve.length) return null;
  if (!Number.isInteger(level) || level < 0 || level >= levelCurve.length) return null;
  const [lo, hi] = window ?? [0, 100];
  if (!Number.isInteger(lo) || !Number.isInteger(hi) || lo < 0 || hi > 100 || lo > hi) return null;
  const samples = window ? supportedRolls(lo, hi) : [0, 79, 80, 100];
  let min = Infinity;
  let max = -Infinity;
  for (const roll of samples) {
    const val = normalizeEffectValue(params, levelCurve, roll, level, familiar, accessory);
    if (val < min) min = val;
    if (val > max) max = val;
  }
  return Number.isFinite(min) && Number.isFinite(max) ? [min, max] : null;
}

export function formatValueRange(range: [number, number] | null | undefined): string {
  if (!range) return "";
  const [min, max] = range;
  return min === max ? String(min) : `${min}–${max}`;
}

export interface EffectMetaInput {
  raw_rarity_tier?: number | null;
  star?: boolean;
  hell?: boolean;
  grace?: boolean;
  journey_start?: number | null;
  scope?: number | null;
  payload_group?: number | null;
  value_params?: EffectValueParams | null;
}

export interface DisambiguationContext {
  level?: number;
  rarity?: number;
  rollWindows?: readonly (readonly [number, number])[];
  appliedId?: number;
  familiar?: boolean;
  accessory?: boolean;
  levelCurve?: readonly (readonly number[])[];
  showIds?: boolean;
  alwaysShowJourney?: boolean;
  translate?: (text: string) => string;
  getMeta: (id: number) => EffectMetaInput | undefined;
}

export interface DisambiguableItem {
  id: number;
  name: string;
  min?: number;
  max?: number;
  star?: boolean;
  disabledReason?: string;
}

export interface DisambiguationEntry {
  text: string;
  rangeText: string;
  tier: AffixTierInfo | null;
  isDuplicate: boolean;
  ordinal: string;
}

function defaultTranslate(text: string): string {
  return text;
}

function formatHexId(id: number): string {
  return id.toString(16).toUpperCase().padStart(4, "0");
}

const STORED_LEVEL_CAP = 200;

function resolveRange(
  item: DisambiguableItem,
  meta: EffectMetaInput | undefined,
  ctx: DisambiguationContext,
): [number, number] | null {
  if (typeof item.min === "number" && typeof item.max === "number") {
    return [item.min, item.max];
  }
  if (typeof item.min === "number") return [item.min, item.min];
  if (typeof item.max === "number") return [item.max, item.max];
  const window = ctx.rarity === undefined ? undefined : ctx.rollWindows?.[ctx.rarity];
  if (window && ctx.rarity !== undefined && ctx.accessory !== undefined && ctx.familiar !== undefined &&
      ctx.level !== undefined && ctx.levelCurve && ctx.levelCurve.length > 0 && meta?.value_params) {
    return computeEffectValueRange(
      meta.value_params,
      ctx.levelCurve,
      Math.min(ctx.level, STORED_LEVEL_CAP) + (ctx.rarity >= 5 ? 10 : 0),
      ctx.familiar || ctx.appliedId === item.id,
      ctx.accessory,
      window,
    );
  }
  return null;
}

/**
 * Produces concise, natural-language disambiguating metadata for every effect ID
 * whose rendered name collides with at least one other distinct ID in `items`.
 * Order: attainable value/range -> rarity tier -> star/hell/grace -> scope -> journey -> ordinal.
 * Never emits raw hex IDs unless `showIds` is true.
 */
export function disambiguateEffects(
  items: readonly DisambiguableItem[],
  ctx: DisambiguationContext,
): Map<number, DisambiguationEntry> {
  const tr = ctx.translate ?? defaultTranslate;
  const byName = new Map<string, DisambiguableItem[]>();
  const seenIds = new Set<number>();
  for (const item of items) {
    if (seenIds.has(item.id)) continue;
    seenIds.add(item.id);
    const list = byName.get(item.name) ?? [];
    list.push(item);
    byName.set(item.name, list);
  }

  const out = new Map<number, DisambiguationEntry>();
  for (const group of byName.values()) {
    const isDuplicate = group.length > 1;
    if (!isDuplicate) {
      const only = group[0];
      const meta = ctx.getMeta(only.id);
      const tier = affixTierInfo(meta?.raw_rarity_tier);
      const rangeText = formatValueRange(resolveRange(only, meta, ctx));
      out.set(only.id, { text: "", rangeText, tier, isDuplicate: false, ordinal: "" });
      continue;
    }

    const sorted = [...group].sort((a, b) => a.id - b.id);
    const records = sorted.map((item) => {
      const meta = ctx.getMeta(item.id);
      const tier = affixTierInfo(meta?.raw_rarity_tier);
      const rangeText = formatValueRange(resolveRange(item, meta, ctx));
      const flags = [
        item.star || meta?.star ? "✦" : "",
        meta?.hell ? tr("地狱") : "",
        meta?.grace ? tr("恩宠") : "",
      ].filter(Boolean).join(" ");
      const scopeText = formatScopeLabels(meta?.scope).map(tr).join("/");
      const journeyText = meta?.journey_start != null && JOURNEY_LABELS[meta.journey_start]
        ? tr(JOURNEY_LABELS[meta.journey_start])
        : "";
      return { item, meta, tier, rangeText, flags, scopeText, journeyText };
    });

    const distinctRanges = new Set(records.map((r) => r.rangeText)).size > 1;
    const distinctTiers = new Set(records.map((r) => r.tier?.code ?? "")).size > 1;
    const distinctFlags = new Set(records.map((r) => r.flags)).size > 1;
    const distinctScopes = new Set(records.map((r) => r.scopeText)).size > 1;
    const distinctJourneys = new Set(records.map((r) => r.journeyText)).size > 1;

    const baseKeyOf = (r: (typeof records)[number]) => {
      const parts: string[] = [];
      if (distinctRanges && r.rangeText) parts.push(r.rangeText);
      else if (!distinctRanges && r.rangeText) parts.push(r.rangeText);
      if (distinctTiers && r.tier) parts.push(r.tier.code);
      if (distinctFlags && r.flags) parts.push(r.flags);
      if (distinctScopes && r.scopeText) parts.push(r.scopeText);
      if ((distinctJourneys || ctx.alwaysShowJourney) && r.journeyText) parts.push(r.journeyText);
      return parts.join(" · ");
    };

    const byBaseKey = new Map<string, (typeof records)[number][]>();
    for (const r of records) {
      const key = baseKeyOf(r);
      const bucket = byBaseKey.get(key) ?? [];
      bucket.push(r);
      byBaseKey.set(key, bucket);
    }

    for (const [baseKey, bucket] of byBaseKey) {
      bucket.forEach((r, idx) => {
        let ordinal = "";
        let text = baseKey;
        if (ctx.showIds) {
          const hex = formatHexId(r.item.id);
          text = baseKey ? `${baseKey} · ${hex}` : hex;
        } else if (bucket.length > 1) {
          ordinal = `#${idx + 1}`;
          text = baseKey ? `${baseKey} · ${ordinal}` : ordinal;
        } else if (!baseKey) {
          ordinal = "#1";
          text = "#1";
        }
        out.set(r.item.id, {
          text,
          rangeText: r.rangeText,
          tier: r.tier,
          isDuplicate: true,
          ordinal,
        });
      });
    }
  }
  return out;
}

export interface FoldedEffectGroup<T extends { id: number; disabledReason?: string }> {
  primary: T;
  variants: T[];
  payloadGroup: number | null;
}

/**
 * Visually folds exact byte-identical `payload_group` duplicates behind an expandable
 * variant list while preserving every distinct ID for explicit selection.
 */
export function foldPayloadDuplicates<T extends { id: number; disabledReason?: string }>(
  items: readonly T[],
  getName: (item: T) => string,
  getPayloadGroup: (id: number) => number | null | undefined,
  preferredPrimaryId?: number,
): FoldedEffectGroup<T>[] {
  const groups: FoldedEffectGroup<T>[] = [];
  const bucketIndex = new Map<string, number>();

  for (const item of items) {
    const pg = getPayloadGroup(item.id);
    if (pg === null || pg === undefined) {
      groups.push({ primary: item, variants: [], payloadGroup: null });
      continue;
    }
    const key = `${pg}\0${getName(item)}\0${item.disabledReason ?? ""}`;
    const existingIdx = bucketIndex.get(key);
    if (existingIdx === undefined) {
      bucketIndex.set(key, groups.length);
      groups.push({ primary: item, variants: [], payloadGroup: pg });
      continue;
    }
    const group = groups[existingIdx];
    if (preferredPrimaryId !== undefined && item.id === preferredPrimaryId && group.primary.id !== preferredPrimaryId) {
      group.variants.unshift(group.primary);
      group.primary = item;
    } else {
      group.variants.push(item);
    }
  }
  return groups;
}
