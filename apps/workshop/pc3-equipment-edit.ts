export interface Pc3SetBonusPlusField {
  set_bonus_plus?: boolean;
}

export interface Pc3EquipmentRulesFields {
  set_bonus_plus_eligible?: boolean;
  starred_effect_ids?: number[];
  known_effect_ranges?: [number, number][];
  blacksmith_graces?: number[];
}

export interface InstalledStarMap {
  starred: Set<number>;
  ranges: [number, number][];
}

export function buildInstalledStarMap(rules: Pc3EquipmentRulesFields | null | undefined): InstalledStarMap | null {
  if (!rules || !Array.isArray(rules.starred_effect_ids) || !Array.isArray(rules.known_effect_ranges)) {
    return null;
  }
  return {
    starred: new Set(rules.starred_effect_ids),
    ranges: rules.known_effect_ranges,
  };
}

export function lookupInstalledStar(effectId: number, map: InstalledStarMap | null): boolean | null {
  if (!map || !Number.isInteger(effectId) || effectId <= 0 || effectId > 0xffff) return null;
  if (map.starred.has(effectId)) return true;
  for (const [lo, hi] of map.ranges) {
    if (effectId >= lo && effectId <= hi) return false;
    if (effectId < lo) break;
  }
  return null;
}

/** Explicit star-marker intent for a draft effect slot (PC 3.x modded toggle & repair). */
export type StarIntent = "inherit" | "derive" | "force_on" | "force_off";

export function starIntentOnIdChange(): StarIntent {
  return "derive";
}

export function starIntentOnModeChange(intent: StarIntent, modded: boolean): StarIntent {
  if (!modded && (intent === "force_on" || intent === "force_off")) return "inherit";
  return intent;
}

export function starIntentEffective(
  intent: StarIntent,
  savedStar: boolean | undefined,
  derivedStar: boolean | null | undefined,
): boolean {
  switch (intent) {
    case "force_on": return true;
    case "force_off": return false;
    case "derive": return derivedStar ?? savedStar ?? false;
    case "inherit": return savedStar ?? false;
  }
  const unreachable: never = intent;
  return unreachable;
}

export function starIntentPatchValue(
  intent: StarIntent,
  sameId: boolean,
  savedStar: boolean | undefined,
  derivedStar: boolean | null | undefined,
): boolean | null {
  switch (intent) {
    case "force_on": return sameId && savedStar === true ? null : true;
    case "force_off": return sameId && savedStar === false ? null : false;
    case "derive": return derivedStar ?? null;
    case "inherit": return null;
  }
  const unreachable: never = intent;
  return unreachable;
}

export interface SlotEffectValuesPayload {
  effect_id: number;
  rarity: number;
  level: number;
  star: boolean | null;
  values: {
    value: number;
    roll_min: number;
    roll_max: number;
    probability: number;
    top_fraction: number;
  }[];
}

export type SlotValuesState =
  | { kind: "empty" }
  | { kind: "loading"; retryKey: string }
  | { kind: "ready"; retryKey: string; entries: SlotEffectValuesPayload; star: boolean | null }
  | { kind: "unavailable"; retryKey: string; reason: string; attempts: number };

export function slotValuesIdentity(params: {
  isPc30001: boolean;
  mode: string;
  itemId: number | undefined;
  effectId: number;
  rarity: number;
  level: number;
  familiarityActive: boolean;
}): string {
  return [
    params.isPc30001 ? "pc3" : "pc2",
    params.mode,
    params.itemId ?? "",
    params.effectId,
    params.rarity,
    params.level,
    params.familiarityActive ? 1 : 0,
  ].join(":");
}

export function validateEffectValuesResponse(
  result: unknown,
  effectId: number,
  rarity: number,
  level: number,
): result is SlotEffectValuesPayload {
  if (!result || typeof result !== "object") return false;
  const candidate = result as Partial<SlotEffectValuesPayload>;
  return candidate.effect_id === effectId
    && candidate.rarity === rarity
    && candidate.level === level
    && Array.isArray(candidate.values)
    && (typeof candidate.star === "boolean" || candidate.star === null)
    && candidate.values.length > 0
    && candidate.values.every(entry => entry && Number.isSafeInteger(entry.value)
      && Number.isSafeInteger(entry.roll_min) && Number.isSafeInteger(entry.roll_max)
      && entry.roll_min >= 0 && entry.roll_min <= entry.roll_max && entry.roll_max <= 255
      && Number.isFinite(entry.probability) && Number.isFinite(entry.top_fraction));
}

export function canUseMaxValue(state: SlotValuesState | undefined): state is Extract<SlotValuesState, { kind: "ready" }> {
  return state?.kind === "ready" && state.entries.values.length > 0;
}

export function shouldAutoRetrySlotValues(state: SlotValuesState | undefined): boolean {
  return state?.kind === "unavailable" && state.attempts < 2;
}

export function hasRollAuditMismatch(
  audit: { findings?: { code: string; slot?: number | null }[]; unverified?: { code: string; slot?: number | null }[] } | null | undefined,
  slot: number,
): boolean {
  if (!audit) return false;
  return [...(audit.findings ?? []), ...(audit.unverified ?? [])].some(finding =>
    finding.slot === slot && (finding.code === "value_not_natural" || finding.code === "roll_out_of_range"));
}

/**
 * Load per-slot legal values with validation,
 * single auto-retry per identity, and stale-completion rejection.
 */
export async function fetchSlotValuesWithRetry(params: {
  retryKey: string;
  effectId: number;
  rarity: number;
  level: number;
  load: (attempt: number) => Promise<unknown>;
  isCurrent?: () => boolean;
}): Promise<SlotValuesState> {
  let lastReason = "unavailable";
  for (let attempt = 1; attempt <= 2; attempt += 1) {
    if (params.isCurrent && !params.isCurrent()) {
      return { kind: "empty" };
    }
    try {
      const result = await params.load(attempt);
      if (params.isCurrent && !params.isCurrent()) {
        return { kind: "empty" };
      }
      if (validateEffectValuesResponse(result, params.effectId, params.rarity, params.level)) {
        return { kind: "ready", retryKey: params.retryKey, entries: result, star: result.star };
      }
      lastReason = "invalid_response";
    } catch (error) {
      if (params.isCurrent && !params.isCurrent()) {
        return { kind: "empty" };
      }
      lastReason = error instanceof Error ? error.message : String(error);
    }
  }
  return { kind: "unavailable", retryKey: params.retryKey, reason: lastReason, attempts: 2 };
}

export function createSlotCache() {
  const ready = new Map<string, SlotEffectValuesPayload>();
  // Siblings in a render generation share the same freshness guard.
  const pending = new WeakMap<() => boolean, Map<string, Promise<SlotValuesState>>>();
  return {
    get: (key: string) => ready.get(key),
    async load(params: Parameters<typeof fetchSlotValuesWithRetry>[0]): Promise<SlotValuesState> {
      const { retryKey, isCurrent } = params;
      if (isCurrent && !isCurrent()) return { kind: "empty" };
      const cached = ready.get(retryKey);
      if (cached) return { kind: "ready", retryKey, entries: cached, star: cached.star };
      const requests = isCurrent ? pending.get(isCurrent) ?? new Map<string, Promise<SlotValuesState>>() : null;
      if (isCurrent && requests) pending.set(isCurrent, requests);
      const task = requests?.get(retryKey) ?? fetchSlotValuesWithRetry(params);
      requests?.set(retryKey, task);
      const state = await task;
      if (state.kind === "empty" || (isCurrent && !isCurrent())) return { kind: "empty" };
      if (requests?.get(retryKey) === task) requests.delete(retryKey);
      if (state.kind === "ready" && !ready.has(retryKey)) ready.set(retryKey, state.entries);
      const sibling = ready.get(retryKey);
      return sibling ? { kind: "ready", retryKey, entries: sibling, star: sibling.star } : state;
    },
  };
}

type RollFinding = { code: string; slot?: number | null; roll?: number; familiarity_mismatch?: boolean };
export function rollRepair(
  audit: { findings?: RollFinding[]; unverified?: RollFinding[] } | null | undefined,
  index: number, originalId: number | undefined, id: number | null, value: string,
  staged: number | null, legal: readonly { value: number; roll_min: number; roll_max: number }[],
) {
  if (originalId !== id || !hasRollAuditMismatch(audit, index)) return null;
  const diagnostic = [...(audit?.findings ?? []), ...(audit?.unverified ?? [])].find(entry =>
    entry.slot === index && (entry.code === "value_not_natural" || entry.code === "roll_out_of_range"));
  const match = legal.find(entry => String(entry.value) === value.trim());
  if (!match) return { kind: "correct_value" } as const;
  if (staged !== null && staged >= match.roll_min && staged <= match.roll_max) return null;
  if (!diagnostic || !Number.isInteger(diagnostic.roll) ||
      (diagnostic.roll === match.roll_max && !diagnostic.familiarity_mismatch)) return { kind: "warning" } as const;
  return { kind: "repair", roll: match.roll_max } as const;
}

export function manualStar(intent: StarIntent, inherited: boolean | undefined, derived: boolean | null | undefined) {
  if (intent === "inherit" && inherited != null) return inherited;
  if (intent === "force_on" || intent === "force_off") return starIntentEffective(intent, inherited, derived);
  return derived ?? undefined;
}

export function queuedEffect(index: number, effect_id: number, value: number, star?: boolean) {
  return { index, effect_id, value, ...(star == null ? {} : { star }) };
}

export function matchingSetRow(role: string | undefined, id: number | null, fixed: number | null | undefined) {
  return role === "set" && fixed != null && fixed > 0 && fixed !== 0xffffffff && fixed === id;
}

export const PC3_LEVEL_CAP = 200;
export const PC3_RARITY_CAP = 5;
export const PC3_MODDED_FAMILIARITY_CAP = 2_147_483_647;

const PC3_PLUS_CAP = 120;
export const pc3PlusCap = (rarity: number) => rarity >= 3 ? PC3_PLUS_CAP : 0;

export const PC3_RANGE_LABELS = {
  level: "合法范围：1–200",
  level_before_forge: "合法范围：1–200",
  plus: "合法范围：0–120（R3+）；R0–R2 为 0",
  rarity: "合法范围：0–5",
} as const;

export const PC3_OUT_OF_RANGE = "超出合法范围，写入后将判定为非自然";
export const PC3_EDIT_RANGE_ERROR = "数值超出合法范围。请调整数值或切换到魔改。";

export type Pc3BoundField = keyof typeof PC3_RANGE_LABELS | "familiarity";
type Pc3BoundValues = Record<Pc3BoundField, number | null>;

export function pc3LegalRange(field: Pc3BoundField, rarity: number, familiarityCap: number | undefined) {
  switch (field) {
    case "level":
    case "level_before_forge": return { min: 1, max: PC3_LEVEL_CAP };
    case "plus": return { min: 0, max: pc3PlusCap(rarity) };
    case "rarity": return { min: 0, max: PC3_RARITY_CAP };
    case "familiarity": return familiarityCap === undefined ? null : { min: 0, max: familiarityCap };
  }
}

export function pc3LegalChangesFit(
  before: Pc3BoundValues,
  after: Pc3BoundValues,
  familiarityCap: number | undefined,
): boolean {
  const rarity = after.rarity;
  if (rarity === null) return false;
  const rarityChanged = rarity !== before.rarity;
  const fields: Pc3BoundField[] = ["level", "level_before_forge", "plus", "rarity", "familiarity"];
  return fields.every(field => {
    const value = after[field];
    if (value === null) return false;
    if (value === before[field] && !(rarityChanged && (field === "plus" || field === "familiarity"))) return true;
    const range = pc3LegalRange(field, rarity, familiarityCap);
    return !!range && value >= range.min && value <= range.max;
  });
}

export type SetBonusPlusIntent = "inherit_stored" | "explicit_enable" | "explicit_clear";

export function isSetBonusPlusDowngraded(stored: boolean, storedRarity: number, targetRarity: number | null): boolean {
  return stored && targetRarity !== null && targetRarity < PC3_RARITY_CAP && targetRarity < storedRarity;
}

export function setBonusPlusIntentOnToggle(stored: boolean, checked: boolean): SetBonusPlusIntent {
  return checked === stored ? "inherit_stored" : checked ? "explicit_enable" : "explicit_clear";
}

export function setBonusPlusIntentOnRarityChange(intent: SetBonusPlusIntent, newRarity: number | null): SetBonusPlusIntent {
  if (intent === "explicit_enable" && newRarity !== null && newRarity < PC3_RARITY_CAP) return "inherit_stored";
  return intent;
}

export function setBonusPlusIntentOnRulesResolved(intent: SetBonusPlusIntent, targetEligible: boolean | "checking" | "unavailable"): SetBonusPlusIntent {
  if (intent === "explicit_enable" && targetEligible === false) return "inherit_stored";
  return intent;
}

export function setBonusPlusIntentOnModeChange(intent: SetBonusPlusIntent, modded: boolean): SetBonusPlusIntent {
  if (!modded && intent === "explicit_clear") return "inherit_stored";
  return intent;
}

export function setBonusPlusEffective(stored: boolean, intent: SetBonusPlusIntent, downgraded: boolean): boolean {
  if (downgraded) return false;
  switch (intent) {
    case "inherit_stored": return stored;
    case "explicit_enable": return true;
    case "explicit_clear": return false;
  }
  const unreachable: never = intent;
  return unreachable;
}

export function setBonusPlusControl(
  stored: boolean, intent: SetBonusPlusIntent, targetEligible: boolean, modded: boolean, downgraded: boolean,
) {
  const disabled = !targetEligible || (stored && !modded);
  return { disabled, checked: setBonusPlusEffective(stored, intent, downgraded) };
}

export function setBonusPlusChange(stored: boolean, intent: SetBonusPlusIntent, downgraded: boolean): boolean | undefined {
  const effective = setBonusPlusEffective(stored, intent, downgraded);
  return effective === stored ? undefined : effective;
}

export const setBonusPlusStatus = (enabled: boolean) => enabled ? "套装+：有" : "套装+：无";

/** Pre-DLC2 PC 2.0.2.0 soul core random slots retain the old star bit on re-roll; PC 3.0.x updates it. */
export function soulCoreKeepsMarker(isPc30001: boolean, soulCore: boolean | undefined, role: string | undefined): boolean {
  return !isPc30001 && !!soulCore && role === "random";
}

/** PC 3.0.x soul cores allow up to 2 valid star shrine-offer effects (matching pc30001_lifecycle.rs). */
export function maxStarMarkers(isPc30001: boolean, soulCore: boolean | undefined): number {
  return isPc30001 && !!soulCore ? 2 : 1;
}

export const starMarkerLimitMessage = (maxStars: number) =>
  maxStars === 2 ? "魂核星号标记超过两个，游戏不会生成这样的魂核" : "星号标记超过一个，游戏不会生成这样的装备";

/** Effective star marker for a slot: unchanged slots keep saved state; PC 3.0.x soul core replacements update to the new effect's marker. */
export function resolveSlotStarMarker(params: {
  isPc30001: boolean;
  soulCore: boolean | undefined;
  role: string | undefined;
  savedEffectId: number | undefined;
  savedStar: boolean | undefined;
  draftEffectId: number | null;
  draftStar: boolean | null;
  rowStar?: boolean | null;
}): boolean {
  if (params.draftEffectId === null || params.draftEffectId === 0xffffffff) return false;
  const keeps = soulCoreKeepsMarker(params.isPc30001, params.soulCore, params.role);
  if (params.savedEffectId === params.draftEffectId || keeps) return params.savedStar ?? false;
  return params.draftStar ?? params.rowStar ?? false;
}
