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
  name: string;
  flags: string;
  scope: string;
  journey: string;
  explicitId: string;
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
 * Order: attainable value/range -> star/hell/grace -> scope -> journey -> ordinal.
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
      out.set(only.id, { name:only.name, flags:"", scope:"", journey:"", explicitId:ctx.showIds ? "0x"+formatHexId(only.id) : "", text: "", rangeText, tier, isDuplicate: false, ordinal: "" });
      continue;
    }

    const sorted = [...group].sort((a, b) => a.id - b.id);
    const records = sorted.map((item) => {
      const meta = ctx.getMeta(item.id);
      const tier = affixTierInfo(meta?.raw_rarity_tier);
      const rangeText = formatValueRange(resolveRange(item, meta, ctx));
      const flags = [
        (item.star ?? meta?.star) ? "✦" : "",
        meta?.hell ? tr("地狱") : "",
        meta?.grace ? tr("恩宠") : "",
      ].filter(Boolean).join(" ");
      const scopeText = formatScopeLabels(meta?.scope).map(tr).join("/");
      const journeyText = meta?.journey_start != null && JOURNEY_LABELS[meta.journey_start]
        ? tr(JOURNEY_LABELS[meta.journey_start])
        : "";
      return { item, meta, tier, rangeText, flags, scopeText, journeyText };
    });

    const distinctFlags = new Set(records.map((r) => r.flags)).size > 1;
    const distinctScopes = new Set(records.map((r) => r.scopeText)).size > 1;
    const distinctJourneys = new Set(records.map((r) => r.journeyText)).size > 1;

    const baseKeyOf = (r: (typeof records)[number]) => {
      const parts: string[] = [];
      if (r.rangeText) parts.push(r.rangeText);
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
        const ordinal = !ctx.showIds && bucket.length > 1 ? "#" + (idx + 1) : "";
        const explicitId = ctx.showIds ? formatHexId(r.item.id) : "";
        const text = [baseKey, ordinal, explicitId].filter(Boolean).join(" · ");
        out.set(r.item.id, {
          name:r.item.name, flags:distinctFlags ? r.flags : "", scope:distinctScopes ? r.scopeText : "",
          journey:distinctJourneys || ctx.alwaysShowJourney ? r.journeyText : "", explicitId,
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

// Match complete decorations only. A sign, unit, or qualifier is part of the name.
function containsInterval(name: string, range: string) {
  const normalize = (text: string) => text.replace(/[（]/g,"(").replace(/[）]/g,")")
    .replace(/(\d)\s*[-–—~～]\s*(?=[+-]?\d)/g,"$1–").trim();
  const token = normalize(range);
  return normalize(name).split(/(?:[()·]|\s+)/).includes(token);
}

export function formatEffectLabel(name: string, entry?: DisambiguationEntry, metadata?: string, scroll = false) {
  const range = entry?.rangeText;
  const primary = !scroll && range && !containsInterval(name,range) ? name + "（" + range + "）" : name;
  const parts = metadata ?? (entry?.isDuplicate ? entry.text : entry?.explicitId) ?? "";
  const details = parts.split(" · ").map(part => primary.includes("✦") ? part.replace(/^✦\s*/, "") : part)
    .filter(part => part && !(part === range && containsInterval(primary, part)) &&
      !(part === entry?.explicitId && primary.includes(part.startsWith("0x") ? part : "0x"+part)) && !(part === entry?.journey && primary.includes(part)))
    .join(" · ");
  return {primary, details, text:[primary,details].filter(Boolean).join(" · ")};
}

/** An immutable scope owns its name buckets. Resolve only the requested collision group. */
export function collisionIndex<T extends {id:number}>(scope: readonly T[], nameOf: (item:T)=>string) {
  const byId = new Map<number,T>();
  const groups = new Map<string,T[]>();
  const names = new Map<number,string>();
  for (const item of scope) {
    if (byId.has(item.id)) continue;
    byId.set(item.id,item);
    const name = nameOf(item);
    names.set(item.id,name);
    const group = groups.get(name) ?? [];
    group.push(item);
    groups.set(name,group);
  }
  for (const group of groups.values()) if (group.length > 1) group.sort((a,b)=>a.id-b.id);
  type Memo = Map<string,Map<number,DisambiguationEntry>>;
  const base:Memo = new Map();
  const projections = new WeakMap<ReadonlyMap<number,T>,Memo>();
  return {
    byId,
    resolve(id:number, ctx:DisambiguationContext, override?:ReadonlyMap<number,T>) {
      const memo = override ? projections.get(override) ?? new Map() : base;
      if (override) projections.set(override,memo);
      const name = names.get(id);
      if (name === undefined) return;
      const group = groups.get(name)!;
      const key = JSON.stringify([name,ctx.level,ctx.rarity,ctx.familiar,ctx.accessory,
        group.some(row=>row.id===ctx.appliedId) ? ctx.appliedId : null,ctx.showIds,ctx.alwaysShowJourney]);
      let result = memo.get(key);
      if (!result) {
        result = disambiguateEffects(group.map(item => ({...(override?.get(item.id) ?? item),name})),ctx);
        if (memo.size >= 512) memo.delete(memo.keys().next().value!);
        memo.set(key,result);
      }
      return result.get(id);
    },
  };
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
