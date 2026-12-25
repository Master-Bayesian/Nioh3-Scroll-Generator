export const transientRead = (error: unknown) => /TOO_MANY_REQUESTS|HOST_BUSY|transient IPC|WORKER_TIMEOUT/i.test(String(error));
export interface Pc3SetBonusPlusField {
  set_bonus_plus?: boolean;
}

export interface Pc3EquipmentRulesFields {
  set_bonus_plus_eligible?: boolean;
  starred_effect_ids?: number[];
  known_effect_ranges?: [number, number][];
  blacksmith_graces?: number[];
  definition_ids?: { supported: number[]; grace: number[]; set: number[]; fixed_zero: number[] };
}

/**
 * Blacksmith-temperable Graces that are NOT in the natural-drop `graces` pool.
 * Preserves `rules.graces` as the strict natural-drop set.
 */
export function blacksmithOnlyGraces(
  rules: { graces?: readonly number[] | null; blacksmith_graces?: readonly number[] | null } | null | undefined,
): number[] {
  if (!rules || !Array.isArray(rules.blacksmith_graces) || rules.blacksmith_graces.length === 0) return [];
  const natural = new Set(rules.graces ?? []);
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of rules.blacksmith_graces) {
    if (natural.has(id) || seen.has(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
}

export function isBlacksmithOnlyGrace(
  effectId: number | null | undefined,
  rules: { graces?: readonly number[] | null; blacksmith_graces?: readonly number[] | null } | null | undefined,
): boolean {
  if (effectId == null || !rules || !Array.isArray(rules.blacksmith_graces)) return false;
  if (rules.graces?.includes(effectId)) return false;
  return rules.blacksmith_graces.includes(effectId);
}

export type FixedWrite =
  | { kind: "held" }
  | { kind: "unresolved" }
  | { kind: "resolved"; value: number; roll: number; star: boolean };

export function resolveFixedWrite(
  sameId: boolean, smithOnly: boolean, unlocked: boolean,
  data?: { star?: boolean | null; values: readonly { value: number; roll_max: number }[] } | null,
): FixedWrite {
  if (sameId) return { kind: "held" };
  if (smithOnly) return unlocked
    ? { kind: "resolved", value: 0, roll: 99, star: false }
    : { kind: "unresolved" };
  if (data?.values.length !== 1 || typeof data.star !== "boolean") return { kind: "unresolved" };
  const entry = data.values[0];
  return { kind: "resolved", value: entry.value, roll: entry.roll_max, star: data.star };
}

export type SelectedEffectActualRole =
  | "empty"
  | "set"
  | "grace"
  | "innate"
  | "hell"
  | "random"
  | "ordinary"
  | "unknown";

export interface SelectedEffectValuePolicyInput {
  effectId: number | null;
  rules: (Pc3EquipmentRulesFields & {
    innate?: readonly number[] | null;
    set_effect?: number | null;
    graces?: readonly number[] | null;
    random_pool?: readonly { effect_id: number }[] | null;
    skill_pool?: readonly { effect_id: number }[] | null;
    hell_pool?: readonly { effect_id: number }[] | null;
  }) | null | undefined;
  /** True when the selected ID is a known Grace in version-specific rules/metadata. */
  isCatalogGrace?: boolean;
  /** True when the selected ID is a known Set effect in version-specific metadata (e.g. item-sets table). */
  isCatalogSet?: boolean;
  /** False only when the ID is outside the supported effect catalog. */
  isSupportedEffect?: boolean;
  /** Legal vs Modded edit mode. */
  modded: boolean;
  /** True when the selected effect is a proven flag-only affix with no numeric gameplay value. */
  isFlagOnly?: boolean;
}

export interface SelectedEffectValuePolicy {
  /** Resolved role of the SELECTED effect ID (never inferred from template slot role). */
  actualRole: SelectedEffectActualRole;
  /** Whether a numeric `<input>` must be rendered and editable for this slot. */
  showNumericInput: boolean;
  /** Whether this slot holds a fixed/non-numeric value (Set, Grace, or flag-only in Legal mode). */
  isFixedValue: boolean;
  /** Whether this slot is empty (`0xFFFFFFFF` / null). */
  isEmpty: boolean;
  /** Whether Legal mode default-fill, `最高`, and `maximize()` may fill this slot. */
  allowMaximize: boolean;
  /** Whether Legal mode value validation should check the draft value against natural values. */
  validateNaturalValue: boolean;
  /** Whether Legal mode requires a roll when value or ID changed. */
  requiresRoll: boolean;
  /** Whether Legal mode value range / top-fraction details should be shown. */
  showValueDetails: boolean;
  /** Value serialized when the slot is empty. */
  emptyWriteValue: 0;
  /** True when Modded mode should show a non-blocking hint that raw values may be ignored/recalculated. */
  showModdedRawValueHint: boolean;
}

/**
 * Single-source numeric value policy for an equipment effect slot.
 *
 * Determines the selected effect's actual role from version-specific definitions
 * and local template fields (respecting the PC3 `0xF6B6` innate-vs-Set collision:
 * local innate takes precedence over global Set fallback when local `set_effect` differs).
 * Never infers role from the template slot role (`rules.roles[index]`).
 */
export function resolveSelectedEffectValuePolicy(
  input: SelectedEffectValuePolicyInput,
): SelectedEffectValuePolicy {
  const { effectId, rules, modded, isCatalogGrace, isCatalogSet, isSupportedEffect, isFlagOnly } = input;
  if (effectId === null || effectId === 0xffffffff) {
    return {
      actualRole: "empty",
      showNumericInput: false,
      isFixedValue: true,
      isEmpty: true,
      allowMaximize: false,
      validateNaturalValue: false,
      requiresRoll: false,
      showValueDetails: false,
      emptyWriteValue: 0,
      showModdedRawValueHint: false,
    };
  }

  let actualRole: SelectedEffectActualRole;
  const isGrace =
    (rules?.graces?.includes(effectId) ?? false) ||
    (rules?.blacksmith_graces?.includes(effectId) ?? false) ||
    Boolean(isCatalogGrace);
  const isLocalSet = rules?.set_effect != null && rules.set_effect > 0 && rules.set_effect === effectId;
  const isLocalInnate = rules?.innate?.includes(effectId) ?? false;

  if (isGrace) {
    actualRole = "grace";
  } else if (isLocalSet) {
    actualRole = "set";
  } else if (isLocalInnate) {
    // PC 3.x innate-vs-Set collision guard (e.g. 0xF6B6 / 63158 on Yokai/Hell weapons):
    // when local innate matches and differs from local set_effect, treat as innate (numeric), NOT Set.
    actualRole = "innate";
  } else if (isCatalogSet) {
    actualRole = "set";
  } else if (rules?.hell_pool?.some(entry => entry.effect_id === effectId)) {
    actualRole = "hell";
  } else if (
    rules?.random_pool?.some(entry => entry.effect_id === effectId) ||
    rules?.skill_pool?.some(entry => entry.effect_id === effectId)
  ) {
    actualRole = "random";
  } else if (isSupportedEffect !== false && effectId > 0 && effectId <= 0xffff) {
    actualRole = "ordinary";
  } else {
    actualRole = "unknown";
  }

  const nonNumericRole = actualRole === "set" || actualRole === "grace" || Boolean(isFlagOnly);
  if (modded) {
    const supported = isSupportedEffect !== false && effectId > 0 && effectId <= 0xffff;
    return {
      actualRole,
      showNumericInput: supported,
      isFixedValue: !supported,
      isEmpty: false,
      allowMaximize: supported && !nonNumericRole,
      validateNaturalValue: false,
      requiresRoll: false,
      showValueDetails: supported && !nonNumericRole,
      emptyWriteValue: 0,
      showModdedRawValueHint: supported && nonNumericRole,
    };
  }

  return {
    actualRole,
    showNumericInput: !nonNumericRole,
    isFixedValue: nonNumericRole,
    isEmpty: false,
    allowMaximize: !nonNumericRole,
    validateNaturalValue: !nonNumericRole,
    requiresRoll: !nonNumericRole,
    showValueDetails: !nonNumericRole,
    emptyWriteValue: 0,
    showModdedRawValueHint: false,
  };
}

export interface InstalledStarMap {
  starred: Set<number>;
  ranges: [number, number][];
  known?: ReadonlySet<number>;
}

const indexedStars = new WeakMap<number[], InstalledStarMap>();
export function buildInstalledStarMap(rules: Pc3EquipmentRulesFields | null | undefined): InstalledStarMap | null {
  if (rules?.starred_effect_ids && rules.definition_ids && !rules.known_effect_ranges) {
    const cached = indexedStars.get(rules.starred_effect_ids);
    if (cached) return cached;
    const index = {starred:new Set(rules.starred_effect_ids), known:new Set(rules.definition_ids.supported), ranges:[]};
    indexedStars.set(rules.starred_effect_ids,index);
    return index;
  }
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
  if (map.known) return map.known.has(effectId) ? false : null;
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
  queued?: boolean;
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
      return {kind:"unavailable", retryKey:params.retryKey, reason:"invalid_response", attempts:attempt};
    } catch (error) {
      if (params.isCurrent && !params.isCurrent()) {
        return { kind: "empty" };
      }
      lastReason = error instanceof Error ? error.message : String(error);
      if (params.queued || !transientRead(error)) return {kind:"unavailable", retryKey:params.retryKey, reason:lastReason, attempts:attempt};
      if (attempt === 1) await new Promise(resolve => setTimeout(resolve, 100));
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
      const state = await task.finally(() => {
        if (requests?.get(retryKey) === task) requests.delete(retryKey);
      });
      if (state.kind === "empty" || (isCurrent && !isCurrent())) return { kind: "empty" };
      if (state.kind === "ready" && !ready.has(retryKey)) ready.set(retryKey, state.entries);
      if (ready.size > 256) ready.delete(ready.keys().next().value!);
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

/** PC 3.0.x soul cores allow rarity-bounded star markers: R0/R1=0, R2=1, R3+=2 (matching pc30001_lifecycle.rs). */
export function maxStarMarkers(
  isPc30001: boolean,
  soulCore: boolean | undefined,
  rarity?: number | null,
): number {
  if (!isPc30001 || !soulCore) return 1;
  if (rarity === undefined || rarity === null) return 2;
  if (rarity <= 1) return 0;
  if (rarity === 2) return 1;
  return 2;
}

export const starMarkerLimitMessage = (maxStars: number) =>
  maxStars <= 0
    ? "该稀有度的魂核不能带有星号标记"
    : maxStars === 2
      ? "魂核星号标记超过两个，游戏不会生成这样的魂核"
      : "星号标记超过一个，游戏不会生成这样的装备";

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
