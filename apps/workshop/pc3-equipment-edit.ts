export interface Pc3SetBonusPlusField {
  set_bonus_plus?: boolean;
}

export interface Pc3EquipmentRulesFields {
  set_bonus_plus_eligible?: boolean;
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

export function setBonusPlusIntentOnRulesResolved(intent: SetBonusPlusIntent, targetEligible: boolean): SetBonusPlusIntent {
  if (intent === "explicit_enable" && !targetEligible) return "inherit_stored";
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
