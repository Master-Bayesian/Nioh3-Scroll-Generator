import { journeyLabel } from "./journey";
import {UniversalEquipmentSearch,wantedLabel,type WantedRows} from "./UniversalEquipmentSearch";
import {groups as affixGroups, sameFields, affixOwner, ownsAffix, type AffixOwner, type Adoption} from "../../packages/contracts/equipment-affix";
import {rememberGeneration} from "./scroll-defaults";
import {sessionOwner, sessionRead} from "../desktop/src/session-reads";
import { selectEquipment as readSelection, readValues, type SelectionView } from "./equipment-reads";
import { resourceEpoch } from "../tauri/pc30001-data";
import { commitWarning } from "./operation-feedback";
import { equipmentOwners, requestDeparture, requestReplacement, useReviewDraft } from "./review-departure";
import {DropMode, type DropMask} from "./DropMode";
import { installedItemValues, installedEffects, installedSkillNames, pc30001 } from "../tauri/pc30001-data";
import { affixQueryVersion } from "./desktop-bridge";
import {
  canEditEnhancedSkill,
  pc3SkillText,
  type EnhancedRulesFields,
  type EnhancedSkillEntry,
  type EnhancedSkillFields,
} from "./enhanced-skill";
import {
  WeaponSkillRow,
  deriveWeaponSkillDraft,
  isWeaponSkillDraftBlocking,
  transitionWeaponMode,
} from "./WeaponSkillRow";
type EquipmentFieldsWithEnhanced = CharacterEquipment & EnhancedSkillFields;
import React, { useCallback, useEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore } from "react";
import type {
  CharacterEquipment as BaseCharacterEquipment,
  CharacterItem,
  EffectValues,
  EquipmentRules as BaseEquipmentRules,
  EquipmentSeeds,
  LiveCharacter,
  SaveCharacter,
} from "../../packages/contracts/protected-responses";
import { data } from "./model";
import itemNames from "./item-names.json";
import itemSets from "./item-sets.json";
import hellSkillNames from "./hell-skill-names.json";
import effectSources from "./effect-sources.json";
import { copyText, desktop } from "./desktop-bridge";
import { fillTemplateSlots, plainGameText } from "./game-text";
import { Notice } from "./Notice";
import { UseSupportPrompt } from "./SupportPrompt";
import { recordSupportUse } from "./support-prompts";
import { scrollEffectRarity } from "./scroll-effect-labels";
import { GraceSeeker } from "./GraceSeeker";
import type { GraceCharacterEquipment } from "../../packages/contracts/grace-seeker";
import { LiveCharacterAuthority } from "./live-character-authority";
import { liveEditReceipt, planLiveRebase, rebaseCurrencies, type LiveEditReceipt, type LiveEditTarget,
  type LiveRebase } from "./live-character-receipt";
import { LoadoutPanel } from "./LoadoutPanel";
import { LiveEquipmentAdd, pendingEquipmentAddition } from "./LiveEquipmentAdd";
import {
  completePendingLoadoutNavigation,
  reconcilePendingEquipmentAddition,
  subscribeEquipmentAddGuard,
  type LoadoutNavigationSnapshot,
} from "./live-equipment-add-guard";
import { EquipmentBatchBar } from "./EquipmentBatchBar";
import { EquipmentUnlockModal } from "./EquipmentUnlockModal";
import type { EquipmentUnlockCounts } from "../desktop/src/operations-api";
import { RarityMark, levelText } from "./ItemCard";
import { LockMark, StarIcon } from "./StarIcon";
import { pinnedFirst, togglePinned, usePinned } from "./pinned";
import { EMPTY_EFFECT, EffectPicker, pickerLabel, pickerScope, hex, parseEffectId } from "./EffectPicker";
import { favoriteKey, importEquipmentFavorites, removeEquipmentFavorite, toggleEquipmentFavorite, useEquipmentFavorites, type EquipmentFavorite } from "./equipment-favorites";
import { decodeLoadout, encodeLoadout, type LoadoutPiece } from "./loadout-code";
import { ADD_CATALOG, ADD_COUNTS, CategoryRail, EVERYTHING, RailRow, categoryOf, countCategories, facetsOf, itemCatalog, kindOf, matchesPick, nameLabel } from "./equipment-facets";
import { errorText, FAILURE_ADVICE, publicError, stripErrorPrefix } from "./public-errors";
import { findHigherTierHint, PickerUnlockHint, TierGuidanceStrip } from "./equipment-tier-guidance";
import {
  createEmptyHeaderConflicts,
  effectTierRequirement,
  graceOnlyInTierPools,
  formatAffixSlotMismatchReason,
  formatDisabledOptionReason,
  isHeldPurifiedGrace,
  resolveEffectiveSlotRoles,
  type AuditRoleContext,
  type HeaderFieldConflicts,
  type RowConflictState,
  type TierRuleSnapshot,
} from "./equipment-conflict-diagnostics";
import { localize, listSeparator, localizeFormat, localizeName, useUiLocale } from "./presentation";
import {
  PC3_EDIT_RANGE_ERROR, PC3_LEVEL_CAP, PC3_MODDED_FAMILIARITY_CAP, PC3_OUT_OF_RANGE,
  PC3_RANGE_LABELS, PC3_RARITY_CAP, pc3LegalChangesFit, pc3LegalRange, pc3PlusCap,
  blacksmithOnlyGraces, buildInstalledStarMap, canUseMaxValue, createSlotCache, hasRollAuditMismatch,
  isBlacksmithOnlyGrace, manualStar, matchingSetRow, queuedEffect, resolveFixedWrite, resolveSelectedEffectValuePolicy, rollRepair,
  isSetBonusPlusDowngraded, lookupInstalledStar, maxStarMarkers, setBonusPlusChange,
  setBonusPlusControl, setBonusPlusStatus, setBonusPlusIntentOnModeChange,
  setBonusPlusIntentOnRarityChange, setBonusPlusIntentOnRulesResolved, setBonusPlusIntentOnToggle,
  slotValuesIdentity, soulCoreKeepsMarker, starIntentEffective, starIntentOnIdChange,
  starIntentOnModeChange, starIntentPatchValue, starMarkerLimitMessage,
  type InstalledStarMap, type Pc3BoundField, type Pc3EquipmentRulesFields, type Pc3SetBonusPlusField,
  type SetBonusPlusIntent, type SlotValuesState, type StarIntent,
} from "./pc3-equipment-edit";

type CharacterEquipment = BaseCharacterEquipment & Pc3SetBonusPlusField;
type EquipmentRules = BaseEquipmentRules & Pc3EquipmentRulesFields;
type GearPatch = Record<string, unknown> & Pc3SetBonusPlusField;
import { SavePicker } from "./CartActions";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";
import { equipmentSeedReducer } from "./equipment-seed-state";

type Mode = "live" | "save";
type DraftRulesState =
  | { kind: "idle" }
  | { kind: "checking"; identity: string }
  | ({ kind: "ready"; identity: string } & SelectionView)
  | { kind: "unverified"; identity: string };
type Tab = "equipment" | "items";
/** These sections share the current character and save owner. */
type Section = "edit" | "add" | "loadout";
type Character = (LiveCharacter | SaveCharacter) & { mode: Mode };
type Currency = "amrita" | "gold";
type Container = CharacterItem["container"];
/** One item id with its held and stored stacks. */
interface ItemRow {
  item_id: number;
  held?: CharacterItem;
  storage?: CharacterItem;
}
/** Crucible Arts (地狱武技) names by skill id (PC v2.02, read from the game). */
const HELL_SKILL_NAMES: Record<string, string> = hellSkillNames.skills;
const CONTAINER_LABEL: Record<Container, string> = { held: "持有", storage: "仓库" };
type LegalValue = EffectValues["values"][number];
const NO_EFFECT_VALUES: (EffectValues | null)[] = [];
type Finding = NonNullable<CharacterEquipment["audit"]>["findings"][number];
interface Candidate {
  id: number;
  star?: boolean;
  blacksmithTemper?: boolean;
  min?: number;
  max?: number;
  best?: NonNullable<EquipmentRules["random_pool"]>[number]["best"];
  /** Group and conflict masks of a drawn (random or hell) candidate. */
  group?: number;
  masks?: number[];
  disabledReason?: string;
  disabledAction?: { label: string; onClick: () => void };
}
/** The generator's exclusion: drawn effects sharing a group or any mask bit never appear together. */
function excludes(a: Candidate, b: Candidate) {
  if (a.group == null || b.group == null || !a.masks || !b.masks) return false;
  return a.group === b.group || (a.masks[0] & b.masks[0]) !== 0 || (a.masks[1] & b.masks[1]) !== 0;
}
type DraftRole = "set" | "grace" | "hell" | "innate" | "random";
const GENERATION_ORDER: Record<DraftRole, number> = { set: 0, grace: 0, hell: 1, innate: 2, random: 3 };
const isDrawn = (role: DraftRole | undefined) => role === "hell" || role === "random";
const usesCapacity = (role: DraftRole | undefined) => role === "innate" || isDrawn(role);

/** One item to add to a save (`save.prepare_character_edit` `add`). */
interface NewEquipmentRequest {
  mode_mask?: DropMask;
  item_id: number;
  level: number;
  plus: number;
  rarity: number;
  hell?: boolean;
  hell_skill?: number;
  enhanced_skill?: number;
  effects?: { index: number; effect_id: number; value: number; star?: boolean }[];
  /** Generate the item as the game does from this seed. */
  seed?: number;
  difficulty?: number;
  generation_context?: EquipmentSeeds["generation_context"];
  generation_level?: number;
  generation_progress?: [number, number, number, number];
  candidate_digest?: string;
}
/** One wanted effect: ids that read the same, any of which counts. */
interface WantedEffect {
  original?: readonly number[];
  key: string;
  ids: number[];
}
/** The selection of an item being added to the save; it has no slot yet. */
const NEW_SLOT = -1;
/** Search text in Chinese and in the interface language, so either finds a name. */
const searchable = (text: string) => text + " " + localize(text);
/** Items a loadout code may name: the equipment the add list offers. */
const ADDABLE_IDS = new Set(ADD_CATALOG.map(item => item.id));

const effectNames = new Map<number, string>();
for (const row of data.editorEffects as { id: string; name: string }[]) {
  const id = Number(row.id);
  if (Number.isInteger(id) && row.name && !effectNames.has(id))
    effectNames.set(
      id,
      // The game fills the remaining "{}" from the item; the record does not say with what.
      fillTemplateSlots(plainGameText(row.name), "增益效果", "异常状态").replaceAll("{}", "（特定对象）"),
    );
}
/**
 * Where natural generation can put each effect row, e.g. "武器随机 75". One
 * group has a row per context and every row shows the group's name, so this
 * is what tells same-named effects apart (PC v2.02, rarity 4, level 180).
 */
const EFFECT_SOURCES: Record<string, string> = effectSources.sources;
const NO_DROP = "非装备掉落";
function sourceOf(id: number) {
  return pc30001 ? "" : EFFECT_SOURCES[String(id)] ?? "";
}
/** Every effect, same names together and rows no drop can carry last. */
const ALL_EFFECTS: Candidate[] = [...effectNames.keys()]
  .map(id => ({ id }))
  .sort((a, b) =>
    Number(sourceOf(a.id).startsWith(NO_DROP)) - Number(sourceOf(b.id).startsWith(NO_DROP)) ||
    (effectNames.get(a.id) ?? "").localeCompare(effectNames.get(b.id) ?? "", "zh-CN") ||
    a.id - b.id);
/** The add-list chip that shows saved equipment (#21). */
const FAVORITES_MAJOR = "收藏";
/** Most new items one plan adds (the request contract's limit). */
const ADD_LIMIT = 16;

/**
 * Item classes with one sub-class (材料 is all 素材, 重要物品 all 任务或关键物品):
 * the sub-class is only a synonym, so the list shows the class its filter names.
 */
const SINGLE_KIND_MAJORS = new Set(
  Object.entries(
    Object.values(itemCatalog).reduce<Record<string, Set<string>>>((kinds, entry) => {
      if (entry[1] && entry[3]) (kinds[entry[1]] ??= new Set()).add(entry[3]);
      return kinds;
    }, {}),
  ).filter(([, kinds]) => kinds.size === 1).map(([major]) => major),
);
/** `[major, middle, minor]` from the bundled catalog, falling back to the type class. */
function itemGroups(id: number, typeClass: number | null | undefined): [string, string, string] {
  const entry = itemCatalog[String(id)];
  return [entry?.[1] || kindOf(typeClass), entry?.[3] ?? "", entry?.[2] ?? ""];
}

function parseAmount(text: string, max: number): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const value = Number(text.trim());
  return Number.isSafeInteger(value) && value <= max ? value : null;
}
function percent(fraction: number) {
  const value = fraction * 100;
  return (value >= 10 ? value.toFixed(0) : value >= 1 ? value.toFixed(1) : value.toFixed(2)) + "%";
}
function rangeText(min?: number, max?: number) {
  if (min == null || max == null || (min === 0 && max === 0)) return "";
  return min === max ? String(min) : min + "–" + max;
}

const ROLE_LABEL: Record<string, string> = {
  innate: "固有",
  hell: "地狱",
  random: "随机",
  set: "套装",
  grace: "恩宠",
};
const FINDING_LABEL: Record<string, string> = {
  unknown_item: "物品不在当前版本的物品表中",
  unsupported_rarity: "稀有度超出自然范围",
  unverified_route: "这件装备的获得或加工方式需要进一步验证",
  skill_state_required: "需要角色的技能状态才能确认这些词条",
  multiple_skill_slots: "技能限定词条位置超过一个",
  invalid_hell_skill: "地狱武技不适用于这件装备。",
  invalid_enhanced_skill: "强化武技不适用于这件装备。",
  invalid_level: "装备等级超出允许范围。",
  invalid_plus: "装备的 + 值超出允许范围。",
  invalid_familiarity: "爱用度超出允许范围。",
  invalid_set_bonus_plus: "套装+标记只适用于神宝固定套装装备。",
  set_bonus_plus_missing: "这件神宝固定套装装备缺少套装+标记，取得或加工过程待核实。",
  crucible_r5_purification_five_affixes: "符合游戏原生的地狱武器净化异常（已知游戏 Bug）：R4 升至 R5 时仅保留 5 条词条且恩宠位于第 5 槽，其他检查均通过。",
  crucible_r5_five_effect_window: "这件 5 词条神宝地狱武器未同时满足原生净化异常的全部条件，暂无法确认其来源。",
  invalid_defiled_state: "该装备类别不能污染，或污染等级无效（允许 0–3）。",
  defiled_state_unverified: "装备的污染状态待核实。",
  enhanced_skill_dead_roll: "这项强化武技为地狱武技，额外伤害加成为 +0%。",
  blacksmith_temperable_grace: "此恩宠在该稀有度下可通过铁匠铺洗练合法获得",
  unverified_acquisition: "游戏能重现这组词条，原件的取得条件还未证实。",
  reward_requires_dlc: "词条与原生掉落一致。这条途径需要对应 DLC，存档中没有当时的授权记录。",
  effect_count: "词条数量与该稀有度不符",
  unknown_effect: "词条 ID 不存在",
  missing_innate: "缺少该物品自带的固有词条",
  missing_set: "缺少该物品自带的套装效果",
  missing_grace: "缺少恩宠效果",
  unexpected_fixed: "多出不该有的套装或恩宠效果",
  not_in_pool: "该词条不会出现在这类装备上",
  hell_effect_on_normal: "地狱词条只会出现在地狱武器上",
  missing_hell_effect: "地狱武器缺少地狱词条",
  hell_on_ineligible_item: "该物品不能成为地狱武器",
  star_below_rarity: "星号词条需要更高稀有度",
  multiple_stars: "星号词条超过一条",
  soul_core_two_stars_without_reroll: "未在神社变更过词条的魂核（洗词条次数为 0）最多只能带 1 条星号词条；双星魂核必须在神社变更过词条（次数 ≥ 1）。",
  soul_core_stars_exceed_limit: "魂核星号词条数量超出该稀有度上限（R2 最多 1 条，R3–R5 最多 2 条）。",
  star_flag_mismatch: "星号标记与词条不一致",
  role_marker_mismatch: "角色标记与词条定义不一致",
  multiple_graces: "存在多条恩宠词条",
  group_conflict: "与另一条词条互斥",
  category_capacity: "同类词条超过自然生成上限",
  value_not_natural: "数值不是自然生成能出现的值",
  value_above_formula: "数值高于公式（可能有额外加成）",
  roll_out_of_range: "数值评分超出该稀有度的范围",
  replaced_effect: "词条被替换过，游戏自己生成不会留下这种痕迹",
};
const VERDICT_LABEL: Record<string, string> = { natural: "自然", unverified: "待确认", unnatural: "非自然" };
const VERDICT_SUMMARY: Record<string, string> = {
  natural: "，判定为自然",
  unverified: "，判定为待确认",
  unnatural: "，判定为非自然",
};
const VERDICT_ORDER = ["unnatural", "unverified", "natural"];
type SortKey = "level" | "rarity";

/**
 * At the title screen the game holds a placeholder character: no Amrita or
 * gold, a few level-1 rarity-0 pieces and almost no items (PC v2.02, seen
 * live 2026-10-04). A brand-new character can look the same, so this only
 * warns.
 */
function looksLikeTitlePlaceholder(character: Character) {
  return (
    !character.currencies.amrita &&
    !character.currencies.gold &&
    character.equipment.length <= 12 &&
    character.equipment.every(entry => entry.level <= 1 && entry.rarity === 0) &&
    (character.items?.length ?? 0) <= 2
  );
}

function verdictOf(entry: Pick<CharacterEquipment, "audit">): string | null {
  const audit = entry.audit;
  if (!audit) return null;
  return audit.verdict ?? (audit.natural ? "natural" : "unnatural");
}

interface DraftEffect {
  /** New equipment also receives slots and default values from the rules. */
  editedForAddition?: boolean;
  defaultToken?: number;
  id: string;
  value: string;
  roll: number | null;
  star: boolean | null;
  star_intent?: StarIntent;
}
interface Draft {
  level: string;
  level_before_forge: string;
  plus: string;
  rarity: string;
  familiarity: string;
  hell: boolean;
  hell_skill: number;
  enhanced_skill: number;
  set_bonus_plus_intent: SetBonusPlusIntent;
  /** The game's protection (lock) and 喜好项目 (favourite) marks. */
  locked: boolean;
  favorite: boolean;
  effects: DraftEffect[];
}
function draftOf(row: CharacterEquipment & EnhancedSkillFields): Draft {
  return {
    level: String(row.level),
    level_before_forge: String(row.level_before_forge),
    plus: String(row.plus),
    rarity: String(row.rarity),
    familiarity: familiarityText(row.familiarity),
    hell: row.hell ?? false,
    hell_skill: row.hell_skill ?? 0,
    enhanced_skill: row.enhanced_skill ?? 0,
    set_bonus_plus_intent: "inherit_stored",
    locked: !!row.locked,
    favorite: !!row.favorite,
    effects: row.effects.map(effect => ({
      id: effect.effect_id === EMPTY_EFFECT ? "" : hex(effect.effect_id),
      value: String(effect.value),
      roll: null,
      star: null,
      star_intent: "inherit",
    })),
  };
}

/**
 * The star marker slot `index` will carry: an unchanged effect keeps its own,
 * and so does a slot the game re-rolls in place (`keepsMarker`, a soul core's
 * random slot); a new effect elsewhere takes the marker a drop would give it.
 */
function markerOf(row: CharacterEquipment, draft: Draft, index: number, keepsMarker: boolean, rowStar?: boolean | null) {
  const entry = draft.effects[index];
  const id = parseEffectId(entry.id);
  const before = row.effects[index];
  if (id === null || id === EMPTY_EFFECT) return false;
  const intent: StarIntent = entry.star_intent ?? "inherit";
  if (row.slot_index === NEW_SLOT) return manualStar(intent, before?.effect_id === id ? before.star : undefined, entry.star ?? rowStar);
  if (intent === "force_on" || intent === "force_off") {
    return starIntentEffective(intent, before?.star, entry.star ?? rowStar);
  }
  if (before?.effect_id === id || keepsMarker) return before?.star ?? false;
  return entry.star ?? rowStar ?? false;
}

/** The changed fields of one record, or an error message when a field is invalid. */
function patchOf(row: CharacterEquipment, draft: Draft, keepsMarker: (index: number) => boolean = () => false) {
  const patch: GearPatch = {};
  const fields = [
    ["level", 1, 65535],
    ["level_before_forge", 1, 65535],
    ["plus", 0, 65535],
    ["rarity", 0, pc30001 ? PC3_RARITY_CAP : 255],
  ] as const;
  for (const [key, min, max] of fields) {
    const value = parseAmount(draft[key], 65535);
    if (pc30001 && key !== "rarity" && value === row[key]) continue;
    if (value === null || value < min || value > max) return { error: "请输入有效的数值。" };
    if (value !== row[key]) patch[key] = value;
  }
  const familiarity = parseFamiliarity(draft.familiarity);
  if (familiarity === null) return { error: "请输入有效的爱用度（游戏里显示的数值，最多两位小数）。" };
  if (familiarity !== row.familiarity) {
    if (pc30001 && familiarity > PC3_MODDED_FAMILIARITY_CAP)
      return { error: "爱用度必须在 0–21474836.47 之间。" };
    patch.familiarity = familiarity;
  }
  if (draft.hell !== (row.hell ?? false)) patch.hell = draft.hell;
  if (draft.hell_skill !== (row.hell_skill ?? 0)) patch.hell_skill = draft.hell_skill;
  const targetRarity = parseAmount(draft.rarity, 255) ?? row.rarity;
  const rowEnhanced = (row as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0;
  const targetEnhanced = !draft.hell && targetRarity >= 5 ? draft.enhanced_skill : 0;
  if (pc30001 && targetEnhanced !== rowEnhanced) patch.enhanced_skill = targetEnhanced;
  if (pc30001) {
    const stored = Boolean(row.set_bonus_plus);
    const downgraded = isSetBonusPlusDowngraded(stored, row.rarity, targetRarity);
    const setPlus = setBonusPlusChange(stored, draft.set_bonus_plus_intent, downgraded);
    if (setPlus !== undefined) patch.set_bonus_plus = setPlus;
  }
  if (draft.locked !== !!row.locked) patch.locked = draft.locked;
  if (draft.favorite !== !!row.favorite) patch.favorite = draft.favorite;
  const effects = [];
  for (const [index, effect] of draft.effects.entries()) {
    const id = parseEffectId(effect.id);
    const value = id === EMPTY_EFFECT ? 0 : parseAmount(effect.value, 4294967295);
    if (id === null || value === null) return { error: "请输入有效的词条和数值。" };
    const before = row.effects[index];
    const sameId = before?.effect_id === id;
    const intent: StarIntent = effect.star_intent ?? "inherit";
    const explicitStar = id === EMPTY_EFFECT
      ? null
      : (intent === "force_on" || intent === "force_off")
        ? starIntentPatchValue(intent, sameId, before?.star, effect.star)
        : sameId
          ? null
          : keepsMarker(index)
            ? markerOf(row, draft, index, true)
            : effect.star;
    const starChanged = explicitStar !== null && (!sameId || before?.star !== explicitStar);
    if (!before || !sameId || (id !== EMPTY_EFFECT && before.value !== value) || effect.roll !== null || starChanged)
      effects.push({
        index,
        effect_id: id,
        value,
        ...(effect.roll !== null && id !== EMPTY_EFFECT ? { roll: effect.roll } : {}),
        ...(explicitStar !== null && id !== EMPTY_EFFECT ? { star: explicitStar } : {}),
      });
  }
  if (effects.length) patch.effects = effects;
  return { patch };
}

/**
 * The game stores familiarity in hundredths and shows whole points (99900 is
 * 999). Show and edit it in the game's unit; a stored remainder stays as a
 * decimal so nothing is lost.
 */
function familiarityText(raw: number) {
  return raw % 100 === 0 ? String(raw / 100) : (raw / 100).toFixed(2).replace(/0$/, "");
}
function parseFamiliarity(text: string): number | null {
  if (!/^\d+(\.\d{1,2})?$/.test(text.trim())) return null;
  const raw = Math.round(Number(text.trim()) * 100);
  return Number.isSafeInteger(raw) && raw <= 4294967295 ? raw : null;
}
function fieldText(key: keyof CharacterEquipment, value: unknown) {
  return key === "familiarity" && typeof value === "number" ? familiarityText(value) : String(value);
}

const CURRENCY_LABEL: Record<string, string> = { amrita: "精华", gold: "持有金钱" };
const FIELD_LABEL: [keyof CharacterEquipment, string][] = [
  ["level", "等级"],
  ["level_before_forge", "锻造前等级"],
  ["plus", "+值"],
  ["rarity", "稀有度"],
  ["familiarity", "爱用度"],
];



const savedCharacters = sessionRead<SaveCharacter>();
const NO_TIERS: TierRuleSnapshot[] = [];
type DefinitionIds = NonNullable<EquipmentRules["definition_ids"]>;
const definitionIndexes = new WeakMap<DefinitionIds,ReturnType<typeof indexDefinitions>>();
function indexDefinitions(ids:DefinitionIds) {
  return {supported:new Set(ids.supported),grace:new Set(ids.grace),set:new Set(ids.set),fixedZero:new Set(ids.fixed_zero)};
}
const valueCaches = new Map<number,ReturnType<typeof createSlotCache>>();
function slotCache() {
  let cache = valueCaches.get(resourceEpoch);
  if (!cache) {valueCaches.clear();cache=createSlotCache();valueCaches.set(resourceEpoch,cache);}
  return cache;
}
const installedStarCache = new Map<string, InstalledStarMap>();
async function loadSlotValues(
  mode: Mode,
  effectId: number,
  rarity: number,
  level: number,
  itemId: number | undefined,
  familiarityActive: boolean,
  isCurrent: () => boolean,
): Promise<SlotValuesState> {
  const retryKey = slotValuesIdentity({
    isPc30001: pc30001,
    mode,
    itemId,
    effectId,
    rarity,
    level,
    familiarityActive,
  });
  return slotCache().load({
    retryKey,
    effectId,
    rarity,
    level,
    isCurrent,
    queued:true,
    load: () => readValues(pc30001 && mode === "save" ? "save" : "runtime", {
      effect_id: effectId, rarity, level, item_id: itemId, familiarity_active: familiarityActive,
    }, isCurrent),
  });
}

// Row event handlers read current draft intent through the latest callback ref.
const InventoryRow = React.memo(function InventoryRow({render}: {
  entry: CharacterEquipment; selected: boolean; dirty: boolean; staged: boolean;
  locale: string; showIds: boolean; render: () => React.ReactNode;
}) { return render(); },(a,b) => a.entry === b.entry && a.selected === b.selected && a.dirty === b.dirty &&
  a.staged === b.staged && a.locale === b.locale && a.showIds === b.showIds);

const SHURA_BLOOD_JADE_ITEM_ID = 0x6a7f;

export function CharacterEditor({ showIds = false, optimizerRequest = 0, onOpenShuraJade }: {
  showIds?: boolean;
  /** Counts explicit requests from the navigation. Zero means an ordinary visit. */
  optimizerRequest?: number;
  onOpenShuraJade?: (mode: Mode) => void;
}) {
  const locale = useUiLocale();
  const [dropMask,setDropMask]=useState<DropMask>(1);
  const catalogEffects = useMemo(
    () => (data.editorEffects as { id: string; name: string }[]).map(entry => ({ id: Number(entry.id), name: effectNames.get(Number(entry.id)) ?? entry.name })),
    [],
  );
  const [mode, setMode] = useState<Mode>(pc30001 ? "save" : "live");
  const [character, setCharacter] = useState<Character | null>(null);
  const [taskRunning, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  type DockNotice = { text: string; tone: "success" | "error" | "info" } | null;
  const [dockNotice, setDockNotice] = useState<DockNotice>(null);
  const dockNoticeDraftRef = useRef<string | null>(null);
  const showDockNotice = (next: Exclude<DockNotice, null>, nextDraft: Draft | null = draft) => {
    dockNoticeDraftRef.current = nextDraft ? JSON.stringify(nextDraft) : null;
    setDockNotice(next);
  };
  const clearDockNotice = () => {
    dockNoticeDraftRef.current = null;
    setDockNotice(null);
  };
  const [currencyDraft, setCurrencyDraft] = useState<Record<Currency, string>>({ amrita: "", gold: "" });
  const [query, setQuery] = useState("");
  const [pick, setPick] = useState(EVERYTHING);
  const [selected, setSelected] = useState<number | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [enhancedClearReason, setEnhancedClearReason] = useState<"hell" | "rarity" | null>(null);
  const [weaponPending, setWeaponPending] = useState<"hell" | "enhanced" | null>(null);
  const [modded, setModded] = useState(false);
  const preferredModdedRef = useRef(false);
  const [ruleState, setRuleState] = useState<DraftRulesState>({ kind: "idle" });
  const [valueState, setValueState] = useState<{ identity: string; slots: SlotValuesState[] } | null>(null);
  const pendingDefaultRef = useRef<Map<number, { effectId: number; token: number }>>(new Map());
  const defaultTokenRef = useRef(0);
  const manualEditedRef = useRef<Set<number>>(new Set());
  const resetSlotEditGuards = () => {
    pendingDefaultRef.current.clear();
    manualEditedRef.current.clear();
  };
  type StagedGear = { patch: Record<string, unknown>; draft: Draft; modded: boolean };
  type SubmittedFields = {
    currency?: { key: Currency; text: string };
    item?: { id: number; quantities: Record<Container, string> };
    queue?: number[];
  };
  const [plan, setPlan] = useState<{
    plan_id: string; preview: Record<string, unknown>; gear: Map<number, StagedGear>;
    fields?: SubmittedFields;
  } | null>(null);
  const staged = (slot: number) => plan?.gear.get(slot);
  // A new plan is shown where the player is looking, not above a scrolled side panel (UI-026).
  const planRef = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (plan) planRef.current?.scrollIntoView({ block: "nearest" });
  }, [plan]);
  const [tab, setTab] = useState<Tab>("equipment");
  const [itemQuery, setItemQuery] = useState("");
  // Starred equipment and items list first; "favorites only" filters to them.
  const pinnedItems = usePinned("item");
  const [equipmentPinnedOnly, setEquipmentPinnedOnly] = useState(false);
  const [itemPinnedOnly, setItemPinnedOnly] = useState(false);
  const equipmentKey = (entry: CharacterEquipment) => [entry.item_id, entry.inventory_key, entry.seed].join(":");
  // Equipment stars are the game's own 喜好项目 marks; item stars stay local
  // because item records have no verified favourite mark.
  const equipmentFavorite = (entry: CharacterEquipment) => !!entry.favorite;
  const [itemMajor, setItemMajor] = useState("");
  const [selectedItem, setSelectedItem] = useState<number | null>(null);
  const [itemDraft, setItemDraft] = useState<Record<Container, string>>({ held: "", storage: "" });
  /** The item being added (save mode), shown as a row without a slot. */
  const [newItem, setNewItem] = useState<CharacterEquipment | null>(null);
  const [addQuery, setAddQuery] = useState("");
  const [loadoutCode, setLoadoutCode] = useState("");
  const [section, setSection] = useState<Section>("edit");
  // The navigation asks once. "waiting" holds that request until the panel has its save.
  const [optimizerVisit, setOptimizerVisit] = useState<{ seen: number; phase: "idle" | "waiting" }>({ seen: 0, phase: "idle" });
  const clearOptimizerRequest = React.useCallback(() => setOptimizerVisit(old => old.phase === "idle" ? old : { ...old, phase: "idle" }), []);
  const [liveAddDraft,setLiveAddDraft] = useState(false);
  const [liveAddRefreshEpoch, bumpLiveAddRefreshEpoch] = useReducer((n: number) => n + 1, 0);
  const pendingLiveAdd = useSyncExternalStore(subscribeEquipmentAddGuard, pendingEquipmentAddition, () => false);
  const loadoutCheckEpoch = useRef(0);
  const pausedFollow = useRef<{owner:Character; revision:number; enabled:boolean} | null>(null);
  const [loadoutEpoch, reloadLoadout] = useReducer((n: number) => n + 1, 0);
  const queryLiveAddStatus = useCallback((operationId: string) => {
    const submit = () => window.operations.execute({
      method: "runtime.equipment_add_status",
      params: { operation_id: operationId },
    });
    return runtimeObserver ? runtimeObserver.run(submit) : submit();
  }, []);
  useEffect(() => () => { loadoutCheckEpoch.current += 1; }, []);
  useEffect(() => {
    if (!desktop || !pendingLiveAdd || (section === "add" && mode === "live")) return;
    void reconcilePendingEquipmentAddition(queryLiveAddStatus);
  }, [pendingLiveAdd, section, mode, queryLiveAddStatus]);
  const [addPick, setAddPick] = useState(EVERYTHING);
  const showsFavorites = addPick.category === FAVORITES_MAJOR;
  const equipmentFavorites = useEquipmentFavorites();
  /** Items waiting to be added together in one plan. */
  const [queue, setQueue] = useState<{ key: number; owner?: AffixOwner; request: NewEquipmentRequest; modded: boolean; candidate?: EquipmentSeeds["outcomes"][number] }[]>([]);
  const queueKey = useRef(0);
  /** The player confirmed the game is at the title screen. */
  const [titleConfirmed, setTitleConfirmed] = useState(false);
  /** Legal adds: the effects wanted, the difficulty, and the seed search. */
  const [adoptedRows, setAdoptedRows] = useState<WantedRows>([]);
  const [wanted, setWanted] = useState<WantedEffect[]>([]);
  const [difficulty, setDifficulty] = useState<number | null>(null);
  const [seedState, dispatchSeed] = useReducer(equipmentSeedReducer, { phase: "idle", identity: "" });
  const seedRequestId = useRef(0);
  /** The slot to select once the character is read again after an add. */
  const pendingSelect = useRef<number | null>(null);
  const save = useSyncExternalStore(
    saveSession ? saveSession.subscribe : () => () => {},
    saveSession ? saveSession.getSnapshot : () => null,
  );

  const busy = taskRunning || (mode === "save" && !!save?.busy);
  const effectText = useCallback((id: number) => {
    if (id === EMPTY_EFFECT) return "（空）";
    const name = effectNames.get(id);
    if (!name) return hex(id);
    return showIds ? name + " " + hex(id) : name;
  }, [showIds, locale]);
  const itemText = (id: number) => {
    const name = itemCatalog[String(id)]?.[0] || "";
    if (!name) return "未收录物品 " + hex(id);
    return showIds ? name + " " + hex(id) : name;
  };
  // Item names are Chinese catalog text; React.createElement keeps them out of
  // the UI translator, which would otherwise replace substrings such as 忍者.
  const itemLabel = (id: number) => {
    const name = itemCatalog[String(id)]?.[0];
    return name ? React.createElement(React.Fragment, null, nameLabel(name), showIds ? " " + hex(id) : null) : itemText(id);
  };
  const skillText = (id: number) => {
    if (!id) return "无";
    const name = installedSkillNames.get(id) ?? HELL_SKILL_NAMES[String(id)];
    if (!name) return pc30001 ? pc3SkillText(id) : "其他武技 " + hex(id);
    return showIds ? name + " " + hex(id) : name;
  };
  const renderColoredEffectList = (effects: readonly { effect_id: number; star?: boolean }[]) => {
    const visible = effects.filter(effect => effect.effect_id !== EMPTY_EFFECT);
    return visible.map((effect, idx) => {
      const tier = scrollEffectRarity(effect.effect_id);
      const label = (effect.star ? "✦ " : "") + effectText(effect.effect_id);
      return (
        <React.Fragment key={idx}>
          {idx > 0 && <span className="affix-sep" aria-hidden="true" title={listSeparator()}>{listSeparator()}</span>}
          <span
            className="affix-rarity-ink"
            data-affix-tier={tier ? String(tier.tier) : undefined}
            title={label}
          >
            {label}
          </span>
        </React.Fragment>
      );
    });
  };
  const candidateLabel = useCallback((candidate: Candidate) => {
    const range = rangeText(candidate.min, candidate.max);
    const source = modded && !range ? sourceOf(candidate.id) : "";
    const smithTag = candidate.blacksmithTemper ? " · " + localize("铁匠铺洗练") : "";
    return (candidate.star ? "✦ " : "") + effectText(candidate.id) +
      (source ? "〔" + source + "〕" : "") + smithTag;
  }, [modded, effectText, locale]);

  const row: CharacterEquipment | null = selected === NEW_SLOT ? newItem : character?.equipment.find(entry => entry.slot_index === selected) ?? null;
  const adding = selected === NEW_SLOT;
  useEffect(() => {
    setEnhancedClearReason(null);
    setWeaponPending(null);
  }, [selected, row?.item_id]);
  const addCandidates = useMemo(() => {
    const needle = addQuery.trim().toLowerCase();
    if (section !== "add" || mode !== "save") return [];
    return ADD_CATALOG
      .filter(item => matchesPick(item.id, item, addPick))
      .filter(item => !needle || searchable(item.name + " " + item.major + " " + item.type + " " + hex(item.id)).toLowerCase().includes(needle));
  }, [section, mode, addQuery, addPick]);
  /** Owned equipment per category, for the rail. */
  const ownedCounts = useMemo(() => countCategories((character?.equipment ?? []).map(entry => ({
    id: entry.item_id, facets: facetsOf(entry.item_id, entry.type_class),
  }))), [character]);
  const [verdictFilter, setVerdictFilter] = useState("");
  const [sort, setSort] = useState<{ key: SortKey; descending: boolean } | null>(null);
  const verdictCounts = useMemo(() => {
    const counts: Record<string, number> = {};
    for (const entry of character?.equipment ?? []) {
      const verdict = verdictOf(entry);
      if (verdict) counts[verdict] = (counts[verdict] ?? 0) + 1;
    }
    return counts;
  }, [character]);
  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const matches = (character?.equipment ?? []).filter(entry => {
      const facets = facetsOf(entry.item_id, entry.type_class);
      if (!matchesPick(entry.item_id, facets, pick)) return false;
      if (verdictFilter && verdictOf(entry) !== verdictFilter) return false;
      if (equipmentPinnedOnly && !equipmentFavorite(entry)) return false;
      if (!needle) return true;
      const text = [itemText(entry.item_id), facets.major, facets.type, ...entry.effects.map(effect => effectText(effect.effect_id))].join(" ");
      return searchable(text).toLowerCase().includes(needle);
    });
    const pinned = equipmentFavorite;
    if (!sort) return pinnedFirst(matches, pinned);
    // Ties keep the game's inventory order (the sort is stable).
    const sign = sort.descending ? -1 : 1;
    const key = (entry: CharacterEquipment) => sort.key === "level" ? entry.level * 100 + (entry.plus ?? 0) : entry.rarity;
    return pinnedFirst([...matches].sort((left, right) => sign * (key(left) - key(right))), pinned);
  }, [character, query, pick, verdictFilter, sort, showIds, equipmentPinnedOnly]);
  // Descending first, then ascending, then back to the game's order.
  const toggleSort = (key: SortKey) =>
    setSort(current => current?.key !== key ? { key, descending: true } : current.descending ? { key, descending: false } : null);
  const sortHeader = (key: SortKey, label: string) => {
    const active = sort?.key === key;
    return (
      <th aria-sort={active ? (sort.descending ? "descending" : "ascending") : "none"}>
        <button type="button" className={"character-sort" + (active ? " active" : "")} onClick={() => toggleSort(key)}
          title="点击排序：从高到低 → 从低到高 → 游戏顺序">
          {label}<span aria-hidden="true">{active ? (sort.descending ? " ▼" : " ▲") : " ↕"}</span>
        </button>
      </th>
    );
  };
  // The lists scroll; a new filter starts at the top.
  const tableWrap = useRef<HTMLDivElement>(null);
  // WebView2's scrollTo returns a promise, which an effect must not return.
  useEffect(() => { tableWrap.current?.scrollTo({ top: 0 }); },
    [query, pick, verdictFilter, sort, itemQuery, itemMajor, addQuery, addPick, tab, section]);

  // Items: one row per item id, held and stored stacks side by side.
  const itemRows = useMemo(() => {
    const byId = new Map<number, ItemRow>();
    for (const stack of character?.items ?? []) {
      const entry = byId.get(stack.item_id) ?? { item_id: stack.item_id };
      if (!entry[stack.container]) entry[stack.container] = stack;
      byId.set(stack.item_id, entry);
    }
    // Books are learned recipes, not counted stock; single-count records have no count to edit.
    return [...byId.values()].filter(
      entry =>
        itemGroups(entry.item_id, null)[0] !== "书籍与指南" &&
        (entry.held?.quantity != null || entry.storage?.quantity != null),
    );
  }, [character]);
  const itemMajors = useMemo(() => {
    const counts = new Map<string, number>();
    for (const entry of itemRows) {
      const [group] = itemGroups(entry.item_id, null);
      counts.set(group, (counts.get(group) ?? 0) + 1);
    }
    return [...counts];
  }, [itemRows]);
  const filteredItems = useMemo(() => {
    const needle = itemQuery.trim().toLowerCase();
    const pinned = (entry: ItemRow) => pinnedItems.has(String(entry.item_id));
    return pinnedFirst(itemRows.filter(entry => {
      const [a, b] = itemGroups(entry.item_id, null);
      if (itemMajor && a !== itemMajor) return false;
      if (itemPinnedOnly && !pinned(entry)) return false;
      return !needle || searchable([itemText(entry.item_id), a, b].join(" ")).toLowerCase().includes(needle);
    }), pinned);
  }, [itemRows, itemQuery, itemMajor, showIds, itemPinnedOnly, pinnedItems]);
  const itemRow = itemRows.find(entry => entry.item_id === selectedItem) ?? null;
  const itemDraftOf = (entry: ItemRow | null): Record<Container, string> => ({
    held: entry?.held?.quantity == null ? "" : String(entry.held.quantity),
    storage: entry?.storage?.quantity == null ? "" : String(entry.storage.quantity),
  });
  function selectItem(entry: ItemRow) {
    if (authority.reviewRequired || entry.item_id === selectedItem) return;
    requestReplacement(itemDirty, () => {
      if (authority.reviewRequired) return;
      setSelectedItem(entry.item_id);
      setItemDraft(itemDraftOf(entry));
    });
  }

  // Follow the item under the in-game inventory cursor (live mode, read-only).
  const removeDialog = useRef<HTMLDialogElement>(null);
  /** The outcome of the last removal attempt, shown beside the button that started it. */
  const [removeNote, setRemoveNote] = useState("");
  const [follow, setFollow] = useState(true);
  const [followNote, setFollowNote] = useState("");
  // Opening the page, switching mode or picking a save reads the character once;
  // the toolbar button re-reads it.
  const saveId = mode === "save" ? save?.selected?.save_id ?? null : null;
  const characterMatchesSave = character?.mode === "save" && "save_id" in character &&
    !!save?.selected && !!save.inventory && save.inventory.save_id === save.selected.save_id &&
    character.save_id === save.selected.save_id && character.source_sha256 === save.inventory.source_sha256;
  const automaticCharacterLoad = useRef("");
  const authority = useRef(new LiveCharacterAuthority()).current;
  const [reviewLiveDraft, setReviewLiveDraft] = useState(false);
  const [liveReceipt, setLiveReceipt] = useState<LiveEditReceipt | null>(null);
  const readBlocked = mode === "live" && liveReceipt?.readback === "failed";
  useEffect(() => {
    // A new optimizer request decides the section first, so both pages never read at once.
    if (section === "loadout" || optimizerRequest !== optimizerVisit.seen) return;
    const currentCharacter = character && (mode !== "save" || characterMatchesSave);
    if (currentCharacter || busy || (mode === "save" && (!saveId || save?.busy || !save?.inventory))) return;
    const identity = JSON.stringify([mode, saveId, save?.inventory?.source_sha256 ?? null]);
    if (automaticCharacterLoad.current === identity) return;
    automaticCharacterLoad.current = identity;
    void load(mode,true);
  }, [mode, saveId, save?.busy, save?.inventory?.source_sha256, busy, characterMatchesSave, section, optimizerRequest, optimizerVisit.seen]);
  const revealRef = useRef<{ tab: Tab; key: number } | null>(null);
  const missingRef = useRef<string | null>(null);
  const baselineDraft = draft && row ? staged(row.slot_index)?.draft ?? draftOf(row) : null;
  const changedFields = draft && baselineDraft
    ? (Object.keys(draft) as (keyof Draft)[]).filter(key => {
      if (adding && key === "effects") {
        // Expanding an untouched template into its natural slots is not an edit.
        return draft.effects.some((effect, index) => {
          if (!effect.editedForAddition) return false;
          const original = baselineDraft.effects[index];
          if (!original) return !!(effect.id || effect.value);
          return effect.id !== original.id || effect.value !== original.value ||
            effect.roll !== original.roll || effect.star_intent !== original.star_intent;
        });
      }
      return JSON.stringify(draft[key]) !== JSON.stringify(baselineDraft[key]);
    }).length
    : 0;
  // The queued request already owns this form. Only later edits would be
  // lost when leaving the form. The queue itself has a separate leave guard.
  const [queuedDraft, setQueuedDraft] = useState<Draft | null>(null);
  const equipmentDirty = changedFields > 0 && (!adding || draft !== queuedDraft);
  const itemDirty = !!itemRow && JSON.stringify(itemDraft) !== JSON.stringify(itemDraftOf(itemRow));
  const dirty = equipmentDirty || itemDirty;
  const dirtyCurrencies = !!character && (["amrita", "gold"] as const).some(key =>
    currencyDraft[key] !== String(character.currencies[key] ?? ""));
  const currencyReview = plan?.fields?.currency;
  const itemReview = plan?.fields?.item;
  const planChanged = !!(
    (currencyReview && currencyDraft[currencyReview.key] !== currencyReview.text) ||
    (itemReview && (itemReview.id !== selectedItem ||
      itemReview.quantities.held !== itemDraft.held || itemReview.quantities.storage !== itemDraft.storage)) ||
    (plan?.fields?.queue && JSON.stringify(plan.fields.queue) !== JSON.stringify(queue.map(entry => entry.key))) ||
    (plan?.gear.size && equipmentDirty)
  );
  useEffect(() => {
    if (planChanged || save?.pendingDiscard) setTitleConfirmed(false);
  }, [planChanged, save?.pendingDiscard]);
  useEffect(() => {
    // A retry from SavePicker or a local expiry also retires the page review.
    if (plan && !save?.busy && save?.plan?.plan_id !== plan.plan_id) {
      setTitleConfirmed(false);
      setPlan(null);
    }
  }, [plan, save?.busy, save?.plan?.plan_id]);
  const draftRevision = useMemo(() => [draft, itemDraft, currencyDraft, queue, liveAddDraft, reviewLiveDraft],
    [draft, itemDraft, currencyDraft, queue, liveAddDraft, reviewLiveDraft]);
  useReviewDraft("character", !!(dirty || dirtyCurrencies || queue.length || liveAddDraft || reviewLiveDraft), draftRevision);
  const latest = useRef({ selected, selectedItem, dirty, dirtyCurrencies, character, busy, filtered, filteredItems, itemRows,
    draft, equipmentDirty, currencyDraft, itemDraft, readBlocked });
  latest.current = { selected, selectedItem, dirty, dirtyCurrencies, character, busy, filtered, filteredItems, itemRows,
    draft, equipmentDirty, currencyDraft, itemDraft, readBlocked };
  const invalidateLiveSnapshot = useCallback(() => {
    const snapshot = latest.current;
    const preserve = snapshot.character?.mode === "live" && (snapshot.dirty || snapshot.dirtyCurrencies);
    authority.invalidate(preserve);
    setLiveReceipt(prior => prior ? { ...prior, readback: "stale" } : null);
    if (snapshot.character?.mode !== "live") return;
    setFollowNote("");
    if (preserve) {
      setReviewLiveDraft(true);
      return;
    }
    latest.current.character = null;
    setCharacter(null);
    setSelected(null);
    setSelectedItem(null);
    resetSlotEditGuards();
    setDraft(null);
    setItemDraft(itemDraftOf(null));
    setMessage(errorText(new Error("CHARACTER_PROCESS_STALE"), "equipment"));
  }, [authority]);
  useEffect(() => {
    window.addEventListener("nioh3:compatibility-accepted", invalidateLiveSnapshot);
    return () => window.removeEventListener("nioh3:compatibility-accepted", invalidateLiveSnapshot);
  }, [invalidateLiveSnapshot]);
  useEffect(() => {
    if (readBlocked || reviewLiveDraft || !follow || mode !== "live" || !character || section !== "edit") return;
    const revision = authority.revision;
    let inFlight = false;
    let stopped = false;
    const reloadOnce = (key: string) => {
      if (latest.current.dirty || latest.current.dirtyCurrencies) {
        setFollowNote("当前有未应用的修改，已暂停跟随");
        return;
      }
      setFollowNote("游戏内选中的物品不在已读取的列表中，正在重新读取");
      if (missingRef.current !== key) {
        missingRef.current = key;
        void load("live");
      }
    };
    const timer = window.setInterval(async () => {
      if (inFlight || !authority.permits(revision) || latest.current.busy) return;
      inFlight = true;
      try {
        const result = await window.operations.execute({ method: "runtime.menu_selection", params: {} });
        if (stopped || !authority.permits(revision) || !result || !("menu_open" in result)) return;
        const now = latest.current;
        if (now.busy || now.readBlocked) return;
        if (!result.menu_open) { setFollowNote("游戏内的持有物品菜单未打开"); return; }
        if (result.item_id == null) { setFollowNote("持有物品菜单已打开，请在游戏中选中一件物品"); return; }
        if (result.slot_index == null) { setFollowNote("游戏内选中的物品无法修改"); return; }
        if (result.container === "scroll") { setFollowNote("游戏内选中的是绘卷，可以在“绘卷编辑”页定位"); return; }
        if (result.container === "held" || result.container === "storage") {
          const entry = now.itemRows.find(item => item.item_id === result.item_id);
          if (!entry) {
            if (now.character?.items?.some(stack => stack.item_id === result.item_id)) {
              setFollowNote("游戏内选中的物品没有可修改的数量");
              return;
            }
            return reloadOnce(result.container + result.slot_index);
          }
          missingRef.current = null;
          if (entry.item_id === now.selectedItem) { setFollowNote(""); setTab("items"); return; }
          if (now.dirty) { setFollowNote("当前有未应用的修改，已暂停跟随"); return; }
          setFollowNote("");
          setTab("items");
          if (!now.filteredItems.some(item => item.item_id === entry.item_id)) {
            setItemQuery("");
            setItemMajor("");
          }
          revealRef.current = { tab: "items", key: entry.item_id };
          selectItem(entry);
          return;
        }
        const entry = now.character?.equipment.find(item => item.slot_index === result.slot_index);
        if (!entry) return reloadOnce("equipment" + result.slot_index);
        missingRef.current = null;
        if (entry.slot_index === now.selected) { setFollowNote(""); setTab("equipment"); return; }
        if (now.dirty) { setFollowNote("当前有未应用的修改，已暂停跟随"); return; }
        setFollowNote("");
        setTab("equipment");
        if (!now.filtered.some(item => item.slot_index === entry.slot_index)) {
          setQuery("");
          setPick({ category: categoryOf(facetsOf(entry.item_id, entry.type_class)), type: "" });
        }
        revealRef.current = { tab: "equipment", key: entry.slot_index };
        const pending = staged(entry.slot_index);
        const nextDraft = pending ? structuredClone(pending.draft) : draftOf(entry);
        const forceModded = !!pending?.modded || nextDraft.set_bonus_plus_intent === "explicit_clear";
        setSelected(entry.slot_index);
        resetSlotEditGuards();
        setDraft(nextDraft);
        setModded(forceModded ? true : preferredModdedRef.current);
        clearDockNotice();
      } catch (error) {
        if (stopped || !authority.permits(revision)) return;
        setFollow(false);
        setFollowNote("");
        setMessage(String(error instanceof Error ? error.message : error));
      } finally {
        inFlight = false;
      }
    }, 300);
    return () => { stopped = true; window.clearInterval(timer); };
  }, [follow, mode, character, section, readBlocked, reviewLiveDraft, authority]);
  // In the single-column layout the editor sits below the list; bring it up.
  useEffect(() => {
    if (selected == null && selectedItem == null) return;
    if (!window.matchMedia?.("(max-width: 1100px)").matches) return;
    document.querySelector(".character-side")?.scrollIntoView({ block: "start", behavior: "smooth" });
  }, [selected, selectedItem]);
  // Turn to the page holding a followed row and bring it into view.
  useEffect(() => {
    const target = revealRef.current;
    if (!target) return;
    const list = target.tab === "equipment"
      ? filtered.map(item => item.slot_index)
      : filteredItems.map(item => item.item_id);
    const index = list.indexOf(target.key);
    if (index < 0) return;
    revealRef.current = null;
    window.setTimeout(
      () => document.querySelector(`tr[data-row="${target.tab}-${target.key}"]`)?.scrollIntoView({ block: "nearest" }),
      50,
    );
  }, [filtered, filteredItems, selected, selectedItem]);

  const rarity = draft ? parseAmount(draft.rarity, pc30001 ? PC3_RARITY_CAP : 255) : null;
  const storedLevel = draft ? parseAmount(draft.level, 65535) : null;
  const level = pc30001 && storedLevel !== null
    ? (storedLevel > 0 && (!adding || storedLevel <= PC3_LEVEL_CAP) ? Math.min(storedLevel, PC3_LEVEL_CAP) : null)
    : storedLevel;
  const draftHell = draft?.hell ?? false;
  const itemValues = row && pc30001 ? installedItemValues.get(row.item_id) : undefined;
  const familiarityCapForRarity = rarity === null ? 0 : pc30001
    ? itemValues?.caps[rarity] ?? 0
    : [30000, 55000, 75000, 90000, 99900, 99900][rarity] ?? 99900;
  const draftFamiliarity = draft ? parseFamiliarity(draft.familiarity) : null;
  const fullFamiliarity = !adding && familiarityCapForRarity > 0 && draftFamiliarity !== null && draftFamiliarity >= familiarityCapForRarity;
  const slotRequests = adding && !modded ? [] : draft?.effects.flatMap((effect,index) => {
    const id = parseEffectId(effect.id);
    const original = row?.effects[index];
    return id === null || id > 0xffff ? [] : [{index,effect_id:id,
      original_id:original && original.effect_id <= 0xffff ? original.effect_id : null,
      original_applied: original?.familiarity_applied === true}];
  }) ?? [];
  const ruleIdentity = row && rarity !== null && level !== null && !(section === "add" && mode === "live")
    ? JSON.stringify([row.slot_index, row.item_id, row.record_sha256,
      mode === "save" ? save?.inventory?.source_sha256 : null, rarity, level, draftHell, fullFamiliarity,
      dropMask, mode, resourceEpoch, pc30001 && [adding,draftFamiliarity,slotRequests]])
    : null;
  const rules = ruleState.kind === "ready" && ruleState.identity === ruleIdentity ? ruleState.rules : null;
  const effectiveRoles = useMemo(() => resolveEffectiveSlotRoles({
    adding,
    rulesRoles: rules?.roles,
    rowRarity: row?.rarity,
    rowHell: row?.hell,
    draftRarity: rarity,
    draftHell,
    audit: row?.audit as AuditRoleContext | null | undefined,
  }), [adding, rules?.roles, row?.rarity, row?.hell, rarity, draftHell, row?.audit]);
  const cap = rules?.familiarity_cap;
  const activeValueContext = useMemo(() => row && rules?.known && cap !== undefined ? {
    level: level ?? undefined, rarity: rarity ?? undefined,
    familiar: !adding && cap > 0 && draftFamiliarity !== null && draftFamiliarity >= cap,
    accessory: itemValues?.accessory,
  } : undefined, [row?.item_id,rules?.known,cap,level,rarity,adding,draftFamiliarity,itemValues?.accessory]);
  const slotFamiliarityActive = (index: number) => {
    if (adding || !draftFamiliarity || (pc30001 && !(cap && cap > 0))) return false;
    if (pc30001 ? activeValueContext?.familiar : fullFamiliarity) return true;
    const original = row?.effects[index];
    const currentId = draft ? parseEffectId(draft.effects[index]?.id ?? "") : null;
    return original?.familiarity_applied === true && currentId === original.effect_id;
  };
  const draftBounds = draft && {
    level: storedLevel,
    level_before_forge: parseAmount(draft.level_before_forge, 65535),
    plus: parseAmount(draft.plus, 65535),
    rarity,
    familiarity: draftFamiliarity,
  };
  const storedSetPlus = Boolean(row?.set_bonus_plus);
  const setPlusDowngraded = row ? isSetBonusPlusDowngraded(storedSetPlus, row.rarity, rarity) : false;
  const [ruleRetry, setRuleRetry] = useState(0);
  const eligibility = !rules
    ? ruleState.kind === "unverified" && ruleState.identity === ruleIdentity ? "unavailable" : "checking"
    : !rules.known || typeof rules.set_bonus_plus_eligible !== "boolean" ? "unavailable"
    : rarity === PC3_RARITY_CAP && rules.set_bonus_plus_eligible;
  const matchingSet = effectiveRoles?.some((role, index) =>
    matchingSetRow(role, parseEffectId(draft?.effects[index]?.id ?? ""), rules?.set_effect)) ?? false;
  const setPlusEligible = eligibility === true && matchingSet;
  const setPlusIntent = draft?.set_bonus_plus_intent ?? "inherit_stored";
  const setPlusControl = setBonusPlusControl(storedSetPlus, setPlusIntent, setPlusEligible, modded, setPlusDowngraded);
  const rulesResolved = typeof eligibility === "boolean";
  const pendingSetUnverified = setPlusIntent === "explicit_enable" && !setPlusEligible;
  useEffect(() => {
    setWeaponPending(null);
  }, [rarity, mode]);

  useEffect(() => {
    if (!pc30001 || adding || !rulesResolved) return;
    setDraft(current => {
      if (!current) return current;
      const intent = setBonusPlusIntentOnRulesResolved(current.set_bonus_plus_intent, eligibility);
      return intent === current.set_bonus_plus_intent ? current : { ...current, set_bonus_plus_intent: intent };
    });
  }, [adding, rulesResolved, eligibility, setPlusIntent]);

  useEffect(() => {
    if (!row || rarity === null || level === null || ruleIdentity === null) {
      setRuleState({ kind: "idle" });
      return;
    }
    let live = true;
    const current = () => live && (mode !== "save" || saveSession?.getSnapshot().inventory === save?.inventory);
    setRuleState({ kind: "checking", identity: ruleIdentity });
    setValueState(null);
    void readSelection(pc30001 && mode === "save" ? "save" : "runtime", {
      item_id: row.item_id, rarity, level, mode_mask: dropMask, hell: draftHell,
      adding, familiarity: draftFamiliarity ?? 0, slots: slotRequests,
    }, current, fullFamiliarity).then(view => {
      if (!current()) return;
      if (pc30001 || view.rules.roles) setRuleState({kind:"ready", identity:ruleIdentity, ...view});
      else setRuleState({kind:"unverified",identity:ruleIdentity});
    }).catch(() => { if (current()) setRuleState({kind:"unverified",identity:ruleIdentity}); });
    return () => { live = false; };
  }, [ruleIdentity, ruleRetry, save?.inventory]);

  const projection = ruleState.kind === "ready" && ruleState.identity === ruleIdentity ? ruleState : null;
  const tierSnapshots = projection?.tiers ?? NO_TIERS;
  const definitions = useMemo(() => {
    const ids = rules?.definition_ids;
    if (!ids) return;
    const cached = definitionIndexes.get(ids);
    if (cached) return cached;
    const index = indexDefinitions(ids);
    definitionIndexes.set(ids,index);
    return index;
  }, [rules?.definition_ids]);
  const globalSetIds = useMemo(() => new Set(Object.values(itemSets.items)), [resourceEpoch]);
  const knownGraceIds = useMemo(() => {
    if (definitions) return definitions.grace;
    const ids = new Set<number>();
    for (const id of rules?.graces ?? []) ids.add(id);
    for (const id of rules?.blacksmith_graces ?? []) ids.add(id);
    for (const snapshot of tierSnapshots) {
      for (const id of snapshot.graces ?? []) ids.add(id);
    }
    for (const context of Object.values(data.contexts)) {
      for (const grace of context.graces) ids.add(Number(grace.id));
    }
    return ids;
  }, [rules, tierSnapshots, definitions]);
  const heldPurifiedGrace = useMemo(() => {
    if (!row || !effectiveRoles || adding) return null;
    const graceIndex = effectiveRoles.indexOf("grace");
    if (graceIndex < 0) return null;
    const savedId = row.effects[graceIndex]?.effect_id;
    const draftId = draft ? parseEffectId(draft.effects[graceIndex]?.id ?? "") : null;
    const graceSet = definitions?.grace ?? knownGraceIds;
    const admitted = !rules?.graces?.includes(savedId ?? -1)
      && !isBlacksmithOnlyGrace(savedId, rules)
      && isHeldPurifiedGrace({
      adding,
      slotRole: effectiveRoles[graceIndex],
      effectId: draftId,
      savedEffectId: savedId,
      rowRarity: row.rarity,
      rowHell: row.hell,
      draftRarity: rarity,
      draftHell,
      audit: row.audit as AuditRoleContext | null | undefined,
      isKnownGrace: savedId !== undefined && savedId !== EMPTY_EFFECT
        && (graceSet.has(savedId) || Boolean(installedEffects.get(savedId)?.grace)),
    });
    return admitted && savedId !== undefined ? { index: graceIndex, effectId: savedId } : null;
  }, [row, effectiveRoles, adding, draft, rules, definitions, knownGraceIds, rarity, draftHell]);
  const valuePolicyFor = (effectId: number | null, overrideModded = modded) =>
    resolveSelectedEffectValuePolicy({
      effectId,
      rules,
      modded: overrideModded,
      isCatalogGrace: effectId !== null && effectId !== EMPTY_EFFECT && (definitions?.grace ?? knownGraceIds).has(effectId),
      isCatalogSet: effectId !== null && effectId !== EMPTY_EFFECT && (definitions?.set ?? globalSetIds).has(effectId),
      isFlagOnly: effectId !== null && definitions?.fixedZero.has(effectId),
      isSupportedEffect: effectId !== null && definitions?.supported.has(effectId),
    });
  const quickSwitchTo = (nextRarity: 5, nextDropMask: DropMask) => {
    setDropMask(nextDropMask);
    setDraft(current => {
      if (!current) return current;
      const intent = pc30001
        ? setBonusPlusIntentOnRarityChange(current.set_bonus_plus_intent, nextRarity)
        : current.set_bonus_plus_intent;
      return { ...current, rarity: String(nextRarity), set_bonus_plus_intent: intent };
    });
  };

  // A new item takes the slot layout natural generation gives it: innate and
  // set slots are fixed, the others keep what was already picked.
  const rolesKey = rules?.roles?.join(",") ?? "";
  useEffect(() => {
    if (!adding || !newItem || !draft || !rules?.known || !rules.roles) return;
    let innate = 0;
    const effects = rules.roles.map((role, index): DraftEffect => {
      const kept = draft.effects[index] ?? { id: "", value: "", roll: null, star: null };
      const fixed = role === "innate" ? rules.innate?.[innate++] : role === "set" ? rules.set_effect ?? undefined : undefined;
      if (fixed == null) return kept;
      return parseEffectId(kept.id) === fixed ? kept : { id: hex(fixed), value: "", roll: null, star: null };
    });
    if (JSON.stringify(effects) !== JSON.stringify(draft.effects)) setDraft({ ...draft, effects });
  }, [adding, newItem, rolesKey, rules, draft?.effects.length]);

  // Legal values of every chosen effect (discriminated state per slot with retry & stale guard).
  const effectKey = draft?.effects.map((effect, index) => effect.id + (slotFamiliarityActive(index) ? ":f" : "")).join(",") ?? "";
  const valueIdentity = JSON.stringify([resourceEpoch, ruleIdentity, effectKey]);
  // The rules and slot evidence become visible in the same render. Only legacy
  // hydration and explicit per-slot retries need a separate mutable overlay.
  const projectedSlots = useMemo<SlotValuesState[]>(() => {
    if (!projection?.slots || !draft || rarity === null || level === null) return [];
    const slots = draft.effects.map((): SlotValuesState => ({kind:"empty"}));
    for (const outcome of projection.slots) {
      const retryKey = slotValuesIdentity({isPc30001:pc30001,mode,itemId:row?.item_id,
        effectId:outcome.effect_id,rarity,level,familiarityActive:outcome.familiarity_active});
      slots[outcome.index] = outcome.state === "ready"
        ? {kind:"ready", retryKey, entries:outcome.entries, star:outcome.entries.star}
        : {kind:"unavailable", retryKey, reason:"unavailable", attempts:1};
    }
    return slots;
  },[projection,mode,row?.item_id,rarity,level,draft?.effects.length]);
  const slotValueStates = valueState?.identity === valueIdentity ? valueState.slots : projectedSlots;
  const values = useMemo(() => slotValueStates.map(slot => (slot.kind === "ready" ? slot.entries as EffectValues : null)), [slotValueStates]);
  const valueGeneration = useRef(0);
  useEffect(() => {
    if (!projection || !draft || rarity === null || level === null || rarity > 5 || (adding && !modded)) return;
    const gen = ++valueGeneration.current;
    if (projection.slots) return () => { valueGeneration.current += 1; };
    const isCurrent = () => gen === valueGeneration.current;
    const initial: SlotValuesState[] = draft.effects.map((effect, index) => {
      const id = parseEffectId(effect.id);
      if (id === null || id === EMPTY_EFFECT || id > 0xffff) return { kind: "empty" };
      const retryKey = slotValuesIdentity({
        isPc30001: pc30001,
        mode,
        itemId: row?.item_id,
        effectId: id,
        rarity,
        level,
        familiarityActive: slotFamiliarityActive(index),
      });
      const cached = slotCache().get(retryKey);
      return cached ? { kind: "ready", retryKey, entries: cached, star: cached.star } : { kind: "loading", retryKey };
    });
    setValueState({ identity: valueIdentity, slots: initial });
    draft.effects.forEach((effect, index) => {
      const id = parseEffectId(effect.id);
      if (id === null || id === EMPTY_EFFECT || id > 0xffff) return;
      if (initial[index].kind === "ready") return;
      const fam = slotFamiliarityActive(index);
      void loadSlotValues(mode, id, rarity, level, row?.item_id, fam, isCurrent).then(result => {
        if (!isCurrent() || result.kind === "empty") return;
        setValueState(prev => {
          if (!prev || prev.identity !== valueIdentity) return prev;
          const next = prev.slots.slice();
          next[index] = result;
          return { identity: valueIdentity, slots: next };
        });
      });
    });
    return () => { valueGeneration.current += 1; };
  }, [valueIdentity, projection, adding, modded]);

  function retrySlotValues(index: number) {
    if (!draft || rarity === null || level === null || rarity > 5) return;
    const id = parseEffectId(draft.effects[index].id);
    if (id === null || id === EMPTY_EFFECT || id > 0xffff) return;
    const retryKey = slotValuesIdentity({
      isPc30001: pc30001,
      mode,
      itemId: row?.item_id,
      effectId: id,
      rarity,
      level,
      familiarityActive: slotFamiliarityActive(index),
    });
    const gen = valueGeneration.current;
    const isCurrent = () => gen === valueGeneration.current;
    setValueState(prev => {
      const next = (prev?.identity === valueIdentity ? prev.slots : projectedSlots).slice();
      next[index] = { kind: "loading", retryKey };
      return { identity: valueIdentity, slots: next };
    });
    void loadSlotValues(mode, id, rarity, level, row?.item_id, slotFamiliarityActive(index), isCurrent).then(result => {
      if (!isCurrent() || result.kind === "empty") return;
      setValueState(prev => {
        if (!prev || prev.identity !== valueIdentity) return prev;
        const next = prev.slots.slice();
        next[index] = result;
        return { identity: valueIdentity, slots: next };
      });
    });
  }

  const installedStarMap = useMemo(() => {
    const versionKey = [resourceEpoch,mode].join(":");
    const fresh = buildInstalledStarMap(rules);
    if (fresh) {
      installedStarCache.set(versionKey, fresh);
      return fresh;
    }
    return installedStarCache.get(versionKey) ?? null;
  }, [rules,mode]);

  // Fill natural best values for newly added slots or newly picked effects that
  // have not been manually edited since selection.
  useEffect(() => {
    if (!draft || !values.length) return;
    let changed = false;
    const effects = draft.effects.map((effect, index) => {
      const list = values[index]?.values;
      if (!list?.length) return effect;
      const id = parseEffectId(effect.id);
      const policy = valuePolicyFor(id);
      const pending = pendingDefaultRef.current.get(index);
      const matchesPending = pending && id !== null && pending.effectId === id && effect.defaultToken === pending.token;
      const shouldFillNew = adding && !effect.value.trim() && !manualEditedRef.current.has(index);
      if (!matchesPending && !shouldFillNew) return effect;
      if (matchesPending) pendingDefaultRef.current.delete(index);
      if (!policy.allowMaximize) return effect;
      changed = true;
      const top = list[list.length - 1];
      return {
        ...effect,
        value: String(top.value),
        roll: top.roll_max,
        star: values[index]?.star ?? effect.star ?? null,
      };
    });
    if (changed) setDraft({ ...draft, effects });
  }, [values, adding, rules, modded, tierSnapshots]);

  /** The generator's player state, read from the save. */
  const generation = characterMatchesSave && character && "generation" in character ? character.generation ?? null : null;
  const admittedSkills = generation?.admitted_skills;
  /** A legal add is generated from a seed, as the game does. */
  const seedMode = adding && !modded && mode === "save" && character?.mode === "save";
  const weaponDraft = deriveWeaponSkillDraft({
    hell: draft?.hell ?? false,
    hellSkill: draft?.hell_skill ?? 0,
    enhancedSkill: draft?.enhanced_skill ?? 0,
    pending: weaponPending,
    seedMode,
  });
  const weaponDraftBlocked = isWeaponSkillDraftBlocking(weaponDraft)
    || (!seedMode && weaponDraft.kind === "hell" && !rules?.hell_skills?.includes(weaponDraft.skill));
  const draftPlus = draft ? parseAmount(draft.plus, 65535) : null;
  const wantedKey = JSON.stringify(wanted);
  const seedDifficulty = generation?.difficulties.find(entry => entry.difficulty === (difficulty ?? generation.difficulty));
  const seedSearchIdentity = JSON.stringify({
    mode,
    section,
    legal: seedMode,
    ...(pc30001 ? {mode_mask:dropMask} : {}),
    save_id: save?.selected?.save_id ?? null,
    source_sha256: character && "source_sha256" in character ? character.source_sha256 : null,
    snapshot_id: save?.inventory?.snapshot_id ?? null,
    snapshot_sha256: save?.inventory?.source_sha256 ?? null,
    item_id: newItem?.item_id ?? null,
    rarity: draft ? parseAmount(draft.rarity, 5) : null,
    level: draft ? parseAmount(draft.level, pc30001 ? 200 : 180) : null,
    plus: draftPlus,
    difficulty: seedDifficulty?.difficulty ?? null,
    progress: seedDifficulty?.progress ?? null,
    hell: draftHell,
    admitted_skills: admittedSkills ?? null,
    want: wanted.map(entry => entry.ids),
    limit: 40,
  });
  const currentSeedSearchIdentity = useRef(seedSearchIdentity);
  currentSeedSearchIdentity.current = seedSearchIdentity;
  const adopting=useRef<string|null>(null);
  const currentSeedState = seedState.identity === seedSearchIdentity ? seedState : null;
  const fromUniversal=currentSeedState?.phase==="selected" && currentSeedState.universal;
  const seedResult = currentSeedState && "result" in currentSeedState ? currentSeedState.result : null;
  const selectedOutcome = currentSeedState?.phase === "selected"
    ? currentSeedState.result.outcomes.find(outcome => outcome.candidate_digest === currentSeedState.candidateDigest) ?? null
    : null;
  const seedSkills = seedResult?.hell ? seedResult.hell_skills : rules?.hell_skills ?? [];
  const validSeedSkill = !draftHell || !!draft && seedSkills.includes(draft.hell_skill);
  useEffect(() => setDifficulty(generation?.difficulty ?? null), [generation?.difficulty]);
  // A response cannot survive a change of draft, generation route, source or mode.
  useEffect(() => {
    seedRequestId.current += 1;
    if(adopting.current===seedSearchIdentity){adopting.current=null;return}
    adopting.current=null;
    dispatchSeed({ type: "invalidate", identity: seedSearchIdentity });
  }, [seedSearchIdentity]);

  /** Effects a legal add can ask for, rows that read the same merged into one choice. */
  const wantOptions = useMemo(() => {
    const options = new Map<string, { candidate: Candidate; ids: number[] }>();
    if (!seedMode || !rules?.known) return options;
    const pool: Candidate[] = (rules.random_pool ?? []).map(entry => ({
      id: entry.effect_id, star: entry.star, min: entry.min, max: entry.max, group: entry.group, masks: entry.masks,
    }));
    const skillPool: Candidate[] = rules.affix_context?.skill_state_required && Array.isArray(admittedSkills)
      ? (rules.skill_pool ?? [])
        .filter(entry => entry.skill_key == null || admittedSkills.includes(entry.skill_key))
        .map(entry => ({
          id: entry.effect_id, star: entry.star, min: entry.min, max: entry.max, group: entry.group, masks: entry.masks,
        }))
      : [];
    const hellPool: Candidate[] = draftHell ? (rules.hell_pool ?? []).map(entry => ({
      id: entry.effect_id, star: entry.star, min: entry.min, max: entry.max, group: entry.group, masks: entry.masks,
    })) : [];
    const graces: Candidate[] = rarity !== null && rarity >= 4 && rules.set_effect == null && !rules.soul_core
      ? (rules.graces ?? []).map(id => ({ id }))
      : [];
    const fixedSet: Candidate[] = rules.set_effect == null || !rules.roles?.some(role => role === "set") ? [] : [{ id: rules.set_effect }];
    for (const candidate of [...pool, ...skillPool, ...hellPool, ...graces, ...fixedSet]) {
      const key = String(candidate.id);
      if (!options.has(key)) options.set(key, { candidate, ids: [candidate.id] });
    }
    return options;
  }, [seedMode, rules, rarity, draftHell, admittedSkills]);
  // Keep wanted effects that are still offered, including when their displayed range changes.
  // Rules are temporarily null while a different item or generation condition is loading.
  useEffect(() => {
    if (fromUniversal || !rules?.known || rules.item_id !== newItem?.item_id ||
      (rules.rarity != null && rules.rarity !== rarity) ||
      (rules.level != null && rules.level !== level) ||
      (rules.hell != null && rules.hell !== draftHell)) return;
    setWanted(previous => {
      const next: WantedEffect[] = [];
      for (const entry of previous) {
        // Preserve the complete adopted predicate until explicit chip removal,
        // even when this item only lists a subset (or an innate is fixed).
        if (entry.original) { next.push(entry); continue; }
        const option = [...wantOptions.entries()].find(([, option]) => sameFields(option.ids, entry.ids));
        if (option && !next.some(kept => kept.key === option[0])) next.push({ key: option[0], ids: option[1].ids });
      }
      return JSON.stringify(previous) === JSON.stringify(next) ? previous : next;
    });
  }, [wantOptions, rules, newItem?.item_id, rarity, level, draftHell,fromUniversal]);
  const wantScope = useMemo(() => [...wantOptions.values()].map(option => option.candidate), [wantOptions]);
  const wantCandidates = useMemo(() => () => {
    if (!seedMode) return [];
    const chosen = wanted.map(entry => ({ entry, candidate: wantOptions.get(entry.key)?.candidate }));
    const available: Candidate[] = [];
    const unavailable: Candidate[] = [];
    const seenIds = new Set<number>();
    for (const [key, option] of wantOptions.entries()) {
      seenIds.add(option.candidate.id);
      const dupIndex = wanted.findIndex(entry => entry.key === key);
      if (dupIndex >= 0) {
        unavailable.push({
          ...option.candidate,
          disabledReason: formatDisabledOptionReason("duplicate", { slotNumber: dupIndex + 1 }),
        });
        continue;
      }
      const clashIndex = chosen.findIndex(item => item.candidate && excludes(option.candidate, item.candidate));
      if (clashIndex >= 0) {
        const otherId = chosen[clashIndex].entry.ids[0];
        unavailable.push({
          ...option.candidate,
          disabledReason: formatDisabledOptionReason("conflict_group", {
            slotNumber: clashIndex + 1,
            otherName: effectText(otherId),
          }),
        });
        continue;
      }
      available.push(option.candidate);
    }
    if (pc30001 && tierSnapshots.length > 0) {
      const seenTier = new Set<number>();
      for (const snapshot of tierSnapshots) {
        const pool = [
          ...(snapshot.graces ?? []),
          ...(snapshot.random_pool ?? []).map(entry => entry.effect_id),
        ];
        for (const id of pool) {
          if (seenIds.has(id) || seenTier.has(id)) continue;
          const req = effectTierRequirement(id, effectText(id), rarity, dropMask, tierSnapshots);
          if (!req) continue;
          seenTier.add(id);
          unavailable.push({
            id,
            disabledReason: formatDisabledOptionReason("higher_tier", {
              requiredLabel: req.requiredLabel,
              currentRarity: rarity,
              currentDropMask: dropMask,
            }),
            disabledAction: req.quickAction
              ? { label: req.quickAction.label, onClick: () => quickSwitchTo(req.quickAction!.rarity, req.quickAction!.dropMask) }
              : undefined,
          });
        }
      }
    }
    return [...available, ...unavailable];
  }, [seedMode, wantOptions, wantedKey, tierSnapshots, rarity, dropMask, locale, showIds]);
  function pickWanted(candidate: Candidate) {
    if (candidate.id === EMPTY_EFFECT || wanted.length >= 7) return;
    for (const [key, option] of wantOptions) {
      if (option.candidate.id !== candidate.id) continue;
      if (!wanted.some(entry => entry.key === key)) setWanted([...wanted, { key, ids: option.ids }]);
      return;
    }
  }

  const skillSlot = (index: number) => rules?.affix_context?.skill_state_required === true
    && row?.effects[index]?.skill_slot === true;

  const rolePools = useMemo(() => {
    const build = (rows: Candidate[]) => {
      const byId = new Map(rows.map(candidate => [candidate.id,candidate]));
      const scopeRows = [...byId.values()];
      return {byId, rows:scopeRows, index:pickerScope(scopeRows,candidateLabel,locale)};
    };
    const pool = (rows: EquipmentRules["random_pool"]) => build((rows ?? []).map(entry => ({...entry,id:entry.effect_id})));
    return {
      innate:build((rules?.innate ?? []).map(id => ({id}))),
      set:build(rules?.set_effect == null ? [] : [{id:rules.set_effect}]),
      grace:build([
        ...(rules?.graces ?? []).map(id => ({id})),
        ...blacksmithOnlyGraces(rules).map(id => ({id,blacksmithTemper:true})),
        ...(heldPurifiedGrace ? [{id:heldPurifiedGrace.effectId}] : []),
      ]),
      hell:pool(rules?.hell_pool), random:pool(rules?.random_pool), skill:pool(rules?.skill_pool), empty:build([]),
    };
  }, [rules,candidateLabel,locale,heldPurifiedGrace]);
  const allIndex = useMemo(() => modded ? pickerScope(ALL_EFFECTS,candidateLabel,locale) : undefined, [modded,candidateLabel,locale]);
  const scopeFor = (index:number) => {
    const role = effectiveRoles?.[index];
    return rolePools[role === "random" && skillSlot(index) ? "skill" : role ?? "empty"];
  };
  function candidatesFor(index: number): Candidate[] {
    if (!rules?.known || !effectiveRoles) return ALL_EFFECTS;
    const {rows:list,byId} = scopeFor(index);
    if (modded) {
      const extras = ALL_EFFECTS.filter(candidate=>!byId.has(candidate.id)).map(candidate => {
        const star = lookupInstalledStar(candidate.id, installedStarMap);
        return star === null ? candidate : { ...candidate, star };
      });
      return [...list,...extras];
    }
    const role = effectiveRoles[index];
    const seenIds = new Set<number>();
    const available: Candidate[] = [];
    const unavailable: Candidate[] = [];
    for (const candidate of list) {
      if (seenIds.has(candidate.id)) continue;
      seenIds.add(candidate.id);
      const dupSlot = draft?.effects.findIndex((entry, slot) => slot !== index && parseEffectId(entry.id) === candidate.id) ?? -1;
      const conflictSlot = draftGroupConflict(index, candidate.id);
      const overflow = categoryOverflow(index, candidate.id);
      if (dupSlot >= 0) {
        unavailable.push({
          ...candidate,
          disabledReason: formatDisabledOptionReason("duplicate", { slotNumber: dupSlot + 1 }),
        });
      } else if (conflictSlot !== undefined) {
        const otherId = draft ? parseEffectId(draft.effects[conflictSlot].id) : null;
        unavailable.push({
          ...candidate,
          disabledReason: formatDisabledOptionReason("conflict_group", {
            slotNumber: conflictSlot + 1,
            otherName: otherId === null ? "" : effectText(otherId),
          }),
        });
      } else if (overflow) {
        if (overflow.limit === 0 || overflow.other === undefined) {
          unavailable.push({
            ...candidate,
            disabledReason: formatDisabledOptionReason("category_limit_zero", {}),
          });
        } else {
          const otherId = draft ? parseEffectId(draft.effects[overflow.other].id) : null;
          unavailable.push({
            ...candidate,
            disabledReason: formatDisabledOptionReason("category_capacity", {
              slotNumber: overflow.other + 1,
              otherName: otherId === null ? "" : effectText(otherId),
            }),
          });
        }
      } else {
        available.push(candidate);
      }
    }
    // Keep higher-tier Graces and affixes visible and dimmed with hover reasons & 1-click upgrade.
    if (pc30001 && tierSnapshots.length > 0) {
      const tierPoolIds = new Set<number>();
      for (const snapshot of tierSnapshots) {
        if (role === "grace" || role === undefined) {
          for (const id of snapshot.graces ?? []) tierPoolIds.add(id);
        } else if (role === "random") {
          for (const entry of (skillSlot(index) ? snapshot.skill_pool : snapshot.random_pool) ?? []) tierPoolIds.add(entry.effect_id);
          for (const id of snapshot.graces ?? []) tierPoolIds.add(id);
        } else if (role === "hell") {
          for (const entry of snapshot.hell_pool ?? []) tierPoolIds.add(entry.effect_id);
        }
      }
      for (const id of tierPoolIds) {
        if (seenIds.has(id)) continue;
        if (role === "random" && graceOnlyInTierPools(id, tierSnapshots)) {
          seenIds.add(id);
          unavailable.push({ id, disabledReason: formatDisabledOptionReason("slot_role", { isGrace: true }) });
          continue;
        }
        const req = effectTierRequirement(id, effectText(id), rarity, dropMask, tierSnapshots);
        if (req) {
          seenIds.add(id);
          unavailable.push({
            id,
            disabledReason: formatDisabledOptionReason("higher_tier", {
              requiredLabel: req.requiredLabel,
              currentRarity: rarity,
              currentDropMask: dropMask,
            }),
            disabledAction: req.quickAction
              ? { label: req.quickAction.label, onClick: () => quickSwitchTo(req.quickAction!.rarity, req.quickAction!.dropMask) }
              : undefined,
          });
        }
      }
    }
    return [...available, ...unavailable];
  }

  function categoryOverflow(index: number, id: number, earlierOnly = false): { limit: number; other: number | undefined } | undefined {
    const capacity = rules?.category_limits;
    const role = effectiveRoles?.[index];
    if (!draft || !capacity || role !== "random") return undefined;
    const category = capacity.effects[id];
    if (category === undefined) return undefined;
    const limit = capacity.limits[category];
    if (limit === undefined) return undefined;
    const occupied = draft.effects.flatMap((effect, slot) => {
      const otherRole = effectiveRoles?.[slot];
      if (slot === index || !usesCapacity(otherRole) || (earlierOnly && otherRole === "random" && slot >= index)) return [];
      const otherId = parseEffectId(effect.id);
      return otherId !== null && capacity.effects[otherId] === category ? [slot] : [];
    });
    return occupied.length >= limit ? { limit, other: occupied[0] } : undefined;
  }

  function categoryFindingText(slot: number, effectId: number, other?: { slot: number; effectId: number }) {
    const label = "#" + (slot + 1) + " " + effectText(effectId);
    const pair = other ? label + " / #" + (other.slot + 1) + " " + effectText(other.effectId) : label;
    return pair + " · " + localize(FINDING_LABEL.category_capacity);
  }

  const drawKeys = useMemo(() => new Map(
    [...(rules?.random_pool ?? []), ...(rules?.skill_pool ?? []), ...(rules?.hell_pool ?? [])].map(entry => [entry.effect_id, entry]),
  ), [rules]);

  function draftGroupConflict(index: number, id: number, earlierOnly = false) {
    const role = effectiveRoles?.[index];
    if (!draft || !role) return undefined;
    const keyOf = (effectId: number, placement: DraftRole): Candidate | undefined => {
      if (isDrawn(placement)) {
        const row = drawKeys.get(effectId);
        return row && { id: effectId, group: row.group, masks: row.masks };
      }
      const fixed = rules?.category_limits?.fixed_keys?.[effectId];
      return fixed && { id: effectId, group: fixed[0], masks: [fixed[1], fixed[2]] };
    };
    const mine = keyOf(id, role);
    if (!mine) return undefined;
    const otherSlot = draft.effects.findIndex((entry, slot) => {
      const otherRole = effectiveRoles?.[slot];
      const otherId = parseEffectId(entry.id);
      if (slot === index || !otherRole || otherId === null) return false;
      const other = keyOf(otherId, otherRole);
      if (!other) return false;
      const mineComesFirst = GENERATION_ORDER[role] < GENERATION_ORDER[otherRole]
        || (role === otherRole && index < slot);
      if (earlierOnly && mineComesFirst) return false;
      const earlierRole = mineComesFirst ? role : otherRole;
      const laterRole = mineComesFirst ? otherRole : role;
      if (!isDrawn(laterRole)) return false;
      if (earlierRole === "set" || earlierRole === "grace") {
        return !!mine.masks && !!other.masks
          && ((mine.masks[0] & other.masks[0]) !== 0 || (mine.masks[1] & other.masks[1]) !== 0);
      }
      return excludes(mine, other);
    });
    return otherSlot < 0 ? undefined : otherSlot;
  }

  function setEffect(index: number, next: Partial<DraftEffect>) {
    if (!draft) return;
    const effects = draft.effects.slice();
    effects[index] = { ...effects[index], ...next, ...(adding ? { editedForAddition: true } : {}) };
    setDraft({ ...draft, effects });
  }

  function pickEffect(index: number, candidate: Candidate) {
    const id = candidate.id;
    if (!draft || parseEffectId(draft.effects[index].id) === id) return;
    const derivedStar = id === EMPTY_EFFECT
      ? null
      : (candidate.star ?? lookupInstalledStar(id, installedStarMap));
    manualEditedRef.current.delete(index);
    if (id === EMPTY_EFFECT) {
      pendingDefaultRef.current.delete(index);
      setEffect(index, {
        id: "",
        value: "",
        roll: null,
        star: null,
        star_intent: "inherit",
      });
      return;
    }
    const policy = valuePolicyFor(id);
    if (candidate.best && policy.allowMaximize) {
      pendingDefaultRef.current.delete(index);
      setEffect(index, {
        id: hex(id),
        value: String(candidate.best.value),
        roll: candidate.best.roll,
        star: derivedStar,
        star_intent: starIntentOnIdChange(),
      });
      return;
    }
    // Discard stale roll and old value immediately; populate selected effect's
    // natural default once effect_values resolves (unless edited manually first).
    if (policy.allowMaximize) {
      pendingDefaultRef.current.set(index, { effectId: id, token: ++defaultTokenRef.current });
    } else {
      pendingDefaultRef.current.delete(index);
    }
    setEffect(index, {
      id: hex(id),
      value: "0",
      defaultToken: pendingDefaultRef.current.get(index)?.token,
      roll: null,
      star: derivedStar,
      star_intent: starIntentOnIdChange(),
    });
  }

  /** Match a changed value to its roll; restoring the source value clears the edit. */
  function valueFields(index: number, text: string): Partial<DraftEffect> {
    const before = row?.effects[index];
    const wrongRoll = before?.effect_id === parseEffectId(draft?.effects[index].id ?? "") && hasRollAuditMismatch(row?.audit, index);
    const restored = !wrongRoll && before?.effect_id === parseEffectId(draft?.effects[index].id ?? "")
      && String(before?.value) === text;
    const match = values[index]?.values.find(entry => String(entry.value) === text.trim());
    return { value: text, roll: restored ? null : match?.roll_max ?? null, star: restored ? null : values[index]?.star ?? null };
  }

  function toggleStarIntent(index: number) {
    if (!draft || !row) return;
    const entry = draft.effects[index];
    const currentStar = markerOf(row, draft, index, keepsMarker(index), values[index]?.star ?? lookupInstalledStar(parseEffectId(entry.id) ?? -1, installedStarMap));
    setEffect(index, { star_intent: currentStar ? "force_off" : "force_on" });
  }

  function restoreDefaultStar(index: number) {
    if (!draft) return;
    const entry = draft.effects[index];
    const id = parseEffectId(entry.id);
    const defStar = id === null || id === EMPTY_EFFECT ? null : (values[index]?.star ?? lookupInstalledStar(id, installedStarMap));
    if (defStar === null) {
      setEffect(index, { star_intent: "inherit" });
    } else {
      setEffect(index, { star_intent: defStar ? "force_on" : "force_off" });
    }
  }

  function chooseValue(index: number, text: string) {
    pendingDefaultRef.current.delete(index);
    manualEditedRef.current.add(index);
    const current = draft?.effects[index];
    const next = valueFields(index, text);
    if (current && current.value === next.value && current.roll === next.roll) return;
    setEffect(index, next);
  }

  function best(index: number): LegalValue | undefined {
    const list = values[index]?.values;
    return list?.length ? list[list.length - 1] : undefined;
  }

  function maximize() {
    if (!draft) return;
    const effects = draft.effects.map((effect, index) => {
      const id = parseEffectId(effect.id);
      const policy = valuePolicyFor(id);
      const top = best(index);
      if (!top || !policy.allowMaximize || !canUseMaxValue(slotValueStates[index])) return effect;
      pendingDefaultRef.current.delete(index);
      manualEditedRef.current.add(index);
      return { ...effect, ...valueFields(index, String(top.value)), ...(adding ? { editedForAddition: true } : {}) };
    });
    setDraft({ ...draft, effects });
  }

  /** Pre-DLC2 PC 2.0.2.0 soul cores keep their star marker when re-rolled; PC 3.0.x updates it. */
  const keepsMarker = (index: number) => soulCoreKeepsMarker(pc30001, rules?.soul_core, effectiveRoles?.[index]);

  /** Slots whose shown star disagrees with the effect: the pre-DLC2 re-roll bug (PC 2.0.2.0 only). */
  const markerNotes = useMemo(() => {
    if (pc30001 || !draft || !row || !rules?.soul_core) return [] as string[];
    const notes: string[] = [];
    draft.effects.forEach((effect, index) => {
      const starRow = values[index]?.star;
      if (!keepsMarker(index) || starRow == null) return;
      const marked = markerOf(row, draft, index, true);
      if (marked === starRow) return;
      notes.push("#" + (index + 1) + " " + (starRow
        ? "这是星号词条，但游戏里不显示星号：游戏洗魂核词条时不会更新星号标记（游戏自身的 bug），这是正常结果。"
        : "这不是星号词条，但游戏里仍显示星号：游戏洗魂核词条时不会去掉原来的星号标记（游戏自身的 bug），这是正常结果。"));
    });
    return notes;
  }, [draft, row, rules, values]);

  /** Per-row and header-level conflict diagnostics powering red-frame highlights and human-readable reasons. */
  const { generalDraftNotes, equipmentWideNotes, headerBoundNotes, rowConflictStates, headerConflicts } = useMemo(() => {
    const header: HeaderFieldConflicts = createEmptyHeaderConflicts();
    if (!draft) return {
      generalDraftNotes: [] as string[],
      equipmentWideNotes: [] as string[],
      headerBoundNotes: [] as string[],
      rowConflictStates: [] as RowConflictState[],
      headerConflicts: header,
    };
    const rowStates: RowConflictState[] = draft.effects.map(() => ({
      effectConflict: false,
      valueConflict: false,
      reasons: [],
    }));
    const notes: string[] = [];
    const wideNotes: string[] = [];
    const headerNotes: string[] = [];
    const addHeaderReason = (
      field: "rarity" | "dropRule" | "level" | "plus" | "familiarity" | "setBonusPlus",
      reason: string,
    ) => {
      header[field] = true;
      const key = `${field}Reasons` as
        | "rarityReasons"
        | "dropRuleReasons"
        | "levelReasons"
        | "plusReasons"
        | "familiarityReasons"
        | "setBonusPlusReasons";
      if (!header[key].includes(reason)) header[key].push(reason);
    };
    const pushRowReason = (slotIndex: number, reason: string, target: "effect" | "value", quickAction?: RowConflictState["quickAction"]) => {
      const state = rowStates[slotIndex];
      if (!state) return;
      if (target === "effect") state.effectConflict = true;
      else state.valueConflict = true;
      if (!state.reasons.includes(reason)) state.reasons.push(reason);
      if (quickAction && !state.quickAction) state.quickAction = quickAction;
    };

    if (pc30001) {
      for (const field of ["level", "plus", "rarity", "familiarity"] as const) {
        const bounds = pc3LegalRange(field, rarity ?? 0, rules?.familiarity_cap);
        const val = draftBounds?.[field];
        if (bounds && val != null && (val < bounds.min || val > bounds.max)) {
          addHeaderReason(field, modded && !adding ? PC3_OUT_OF_RANGE : "超出合法范围");
        }
      }
      if (setPlusControl.checked && rarity !== PC3_RARITY_CAP) {
        addHeaderReason("setBonusPlus", "套装+ 仅适用于神宝稀有度 5 固定套装装备");
        addHeaderReason("rarity", "套装+ 仅适用于稀有度 5 装备");
      }
    }

    if (!rules?.known) {
      return {
        generalDraftNotes: notes,
        equipmentWideNotes: wideNotes,
        headerBoundNotes: headerNotes,
        rowConflictStates: rowStates,
        headerConflicts: header,
      };
    }

    const observedInnates = new Set<number>();
    const used = draft.effects.filter(effect => parseEffectId(effect.id) !== EMPTY_EFFECT).length;
    if (effectiveRoles && used !== effectiveRoles.length) {
      const capMsg = used > effectiveRoles.length
        ? localizeFormat("词条数量与当前稀有度不符（{used}/{cap}，需提高至 R5 或删去多余词条）", { used, cap: effectiveRoles.length })
        : localizeFormat("词条数量与该稀有度不符（{used}/{cap}）", { used, cap: effectiveRoles.length });
      notes.push(capMsg);
      if (used > effectiveRoles.length) {
        addHeaderReason("rarity", capMsg);
        headerNotes.push(capMsg);
      } else {
        wideNotes.push(capMsg);
      }
    }

    draft.effects.forEach((effect, index) => {
      const id = parseEffectId(effect.id);
      if (id === null || id === EMPTY_EFFECT) return;
      const role = effectiveRoles?.[index];
      if (!scopeFor(index).byId.has(id)) {
        const diagnosis = formatAffixSlotMismatchReason({
          effectId: id,
          effectName: effectText(id),
          slotRole: role,
          usedCount: used,
          roleCap: effectiveRoles?.length,
          currentRarity: rarity,
          currentDropMask: dropMask,
          tierSnapshots,
        });
        notes.push(`#${index + 1} ${diagnosis.message}`);
        pushRowReason(index, diagnosis.message, "effect", diagnosis.tierReq?.quickAction);
        if (diagnosis.requiresHigherRarity) addHeaderReason("rarity", diagnosis.message);
        if (diagnosis.requiresHigherDropMask) addHeaderReason("dropRule", diagnosis.message);
      }
      if (role === "innate") {
        if (observedInnates.has(id)) {
          const msg = localize(FINDING_LABEL.missing_innate);
          notes.push(`#${index + 1} ${msg}`);
          pushRowReason(index, msg, "effect");
        }
        observedInnates.add(id);
      }
      const policy = valuePolicyFor(id);
      if (!policy.validateNaturalValue) return;
      const legal = values[index]?.values;
      if (legal && !legal.some(entry => String(entry.value) === effect.value.trim())) {
        const msg = localize("数值不是自然生成能出现的值");
        notes.push(`#${index + 1} ${msg}`);
        pushRowReason(index, msg, "value");
      }
    });

    draft.effects.forEach((effect, index) => {
      const id = parseEffectId(effect.id);
      if (id === null || id === EMPTY_EFFECT) return;
      const clash = draftGroupConflict(index, id, true);
      if (clash !== undefined) {
        const clashId = parseEffectId(draft.effects[clash].id);
        const msg = localizeFormat("与第 {slot} 槽「{name}」同组冲突，不能同时存在", {
          slot: clash + 1,
          name: clashId === null ? "" : effectText(clashId),
        });
        const reverseMsg = localizeFormat("与第 {slot} 槽「{name}」同组冲突，不能同时存在", {
          slot: index + 1,
          name: effectText(id),
        });
        notes.push(`#${index + 1} ${msg}`);
        pushRowReason(index, msg, "effect");
        pushRowReason(clash, reverseMsg, "effect");
      }
    });

    // Category capacity overflow highlights both conflicting slots.
    draft.effects.forEach((effect, index) => {
      const id = parseEffectId(effect.id);
      if (id === null || id === EMPTY_EFFECT) return;
      const overflow = categoryOverflow(index, id, true);
      if (!overflow) return;
      if (overflow.limit === 0 || overflow.other === undefined) {
        pushRowReason(index, formatDisabledOptionReason("category_limit_zero", {}), "effect");
        return;
      }
      const otherId = parseEffectId(draft.effects[overflow.other].id);
      const msg = localizeFormat("与第 {slot} 槽「{name}」同类上限冲突，不能同时存在", {
        slot: overflow.other + 1,
        name: otherId === null ? "" : effectText(otherId),
      });
      pushRowReason(index, msg, "effect");
      pushRowReason(overflow.other, localizeFormat("与第 {slot} 槽「{name}」同类上限冲突，不能同时存在", {
        slot: index + 1,
        name: effectText(id),
      }), "effect");
    });

    // An unedited slot that only had its id swapped; writing it again repairs the marker.
    for (const finding of row?.audit?.findings ?? []) {
      if (finding.code === "replaced_effect" && finding.slot != null
        && draft.effects[finding.slot] && parseEffectId(draft.effects[finding.slot].id) === row!.effects[finding.slot]?.effect_id) {
        const msg = findingText(finding);
        notes.push(msg);
        pushRowReason(finding.slot, msg, "effect");
      }
    }
    if (row) {
      const maxStars = maxStarMarkers(pc30001, rules?.soul_core, rarity ?? row.rarity);
      const markedSlots = draft.effects
        .map((_, index) => (markerOf(row, draft, index, keepsMarker(index), values[index]?.star) ? index : -1))
        .filter(index => index >= 0);
      if (markedSlots.length > maxStars) {
        const msg = localize(starMarkerLimitMessage(maxStars));
        notes.push(msg);
        for (const slot of markedSlots) pushRowReason(slot, msg, "effect");
      }
    }
    if (draft.hell && !rules.hell_capable) {
      const msg = "这件装备不会自然成为地狱武器";
      notes.push(msg);
      wideNotes.push(msg);
    }
    if (draft.hell && !(rules.hell_skills ?? []).includes(draft.hell_skill)) {
      const msg = "这个地狱武技不会出现在这类武器上";
      notes.push(msg);
      wideNotes.push(msg);
    }
    const enhancedList = (rules as EnhancedRulesFields).enhanced_skills;
    if (pc30001 && !draft.hell && draft.enhanced_skill > 0) {
      const targetRarity = parseAmount(draft.rarity, 255) ?? 0;
      if (targetRarity < 5 || !enhancedList?.some(entry => entry.skill === draft.enhanced_skill)) {
        const msg = localize("这个强化武技不适用于当前装备或稀有度");
        notes.push(msg);
        if (targetRarity < 5) {
          addHeaderReason("rarity", msg);
          headerNotes.push(msg);
        } else {
          wideNotes.push(msg);
        }
      }
    }
    return {
      generalDraftNotes: notes,
      equipmentWideNotes: wideNotes,
      headerBoundNotes: headerNotes,
      rowConflictStates: rowStates,
      headerConflicts: header,
    };
  }, [draft, rules, effectiveRoles, heldPurifiedGrace, values, modded, row, rarity, dropMask, tierSnapshots, draftBounds, setPlusControl.checked]);

  const draftCategoryNotes = draft?.effects.flatMap((effect, index) => {
    const id = parseEffectId(effect.id);
    if (id === null || id === EMPTY_EFFECT) return [];
    const overflow = categoryOverflow(index, id, true);
    if (!overflow) return [];
    const other = overflow.limit === 1 ? overflow.other : undefined;
    const otherId = other === undefined ? null : parseEffectId(draft.effects[other].id);
    return [categoryFindingText(index, id,
      other !== undefined && otherId !== null ? { slot: other, effectId: otherId } : undefined)];
  }) ?? [];
  const affixContext = rules?.affix_context;
  const templateNeedsSkillState = affixContext?.skill_state_required === true;
  const seedSearchSupported = rules?.known === true
    && (!templateNeedsSkillState || Array.isArray(admittedSkills))
    && (!draftHell || rules.hell_capable);
  // Final rules and per-slot value identities include item, grade, level and familiarity.
  // Never carry hidden raw overrides into an owned Legal patch.
  function fixedFields(effect: DraftEffect, index: number): DraftEffect | null {
    const id = parseEffectId(effect.id);
    if (!row || adding || id === null || id === EMPTY_EFFECT) return effect;
    const before = row.effects[index];
    const smith = pc30001 && isBlacksmithOnlyGrace(id, rules);
    if (definitions && !definitions.supported.has(id) && before?.effect_id !== id) return null;
    if (!valuePolicyFor(id, false).isFixedValue) return effect;
    const audit = row.audit as { unlocked_slots?: number[] } | undefined;
    const result = resolveFixedWrite(before?.effect_id === id, smith,
      effectiveRoles?.[index] === "grace" && !!audit?.unlocked_slots?.includes(index), values[index]);
    switch (result.kind) {
      case "held": return { id: effect.id, value: String(before.value), roll: null, star: null, star_intent: "inherit" };
      case "unresolved": return null;
      case "resolved": return { id: effect.id, value: String(result.value), roll: result.roll,
        star: result.star, star_intent: "inherit" };
    }
  }
  // Keep the staged draft and its displayed review aligned with the serialized fields,
  // including when a fixed definition arrives after returning from Modded.
  useEffect(() => {
    if (adding || modded || !draft || !rules?.known) return;
    let changed = false;
    const effects = draft.effects.map((effect, index) => {
      const resolved = fixedFields(effect, index);
      if (!resolved || resolved === effect ||
          (effect.value === resolved.value && effect.roll === resolved.roll &&
           effect.star === resolved.star && effect.star_intent === resolved.star_intent)) return effect;
      changed = true;
      return resolved;
    });
    if (changed) setDraft(current => current === draft ? { ...draft, effects } : current);
  }, [draft, adding, modded, rules, valueState]);

  const draftNeedsRoll = !adding && !!draft?.effects.some((effect, index) => {
    const id = parseEffectId(effect.id);
    const policy = valuePolicyFor(id);
    const original = row?.effects[index];
    if (!modded && !fixedFields(effect, index)) return true;
    return policy.requiresRoll
      && effect.roll === null && (id !== original?.effect_id || effect.value.trim() !== String(original?.value));
  });
  const draftEnvironmentNotes: string[] = [];
  const unslottedEnvironmentNotes: string[] = [];
  if (draft && affixContext && !rules?.soul_core) {
    let possible = 3;
    draft.effects.forEach((effect, index) => {
      const role = effectiveRoles?.[index];
      if (role !== "random" && role !== "hell") return;
      const id = parseEffectId(effect.id);
      if (id === null) return;
      const eligible = affixContext.environment_by_effect[id];
      if (eligible === undefined) return;
      const remaining = possible & eligible;
      if (remaining === 0) {
        const msg = localize("该词条与已有词条需要不同的生成情境");
        draftEnvironmentNotes.push("#" + (index + 1) + " " + msg);
        const state = rowConflictStates[index];
        if (state) {
          state.effectConflict = true;
          if (!state.reasons.includes(msg)) state.reasons.push(msg);
        } else {
          unslottedEnvironmentNotes.push("#" + (index + 1) + " " + msg);
        }
      }
      else possible = remaining;
    });
  }
  const draftStaticNotes = [...generalDraftNotes, ...draftCategoryNotes, ...draftEnvironmentNotes];
  const draftNotes = [
    ...draftStaticNotes,
    ...(draftNeedsRoll && !draftStaticNotes.length ? ["词条数值尚未确认"] : []),
  ];
  const headerSummaryReasons = [...new Set([...headerConflicts.rarityReasons, ...headerConflicts.dropRuleReasons])];
  const headerSummaryFirst = headerSummaryReasons[0];
  const inlineReasonSet = new Set(rowConflictStates.flatMap(state => state.reasons));
  const unslottedDraftNotes = [...new Set([
    ...equipmentWideNotes,
    ...headerBoundNotes.filter(note => note !== headerSummaryFirst),
    ...unslottedEnvironmentNotes,
    ...(draftNeedsRoll && !draftStaticNotes.length ? ["词条数值尚未确认"] : []),
  ])].filter(note => note !== headerSummaryFirst && !inlineReasonSet.has(note));

  function adopt(next: Character, rebase?: Extract<LiveRebase, {kind:"current"}>, savedAmounts?: Record<Currency,string>) {
    if (!rebase?.keepEquipment) resetSlotEditGuards();
    setCharacter(next);
    setCurrencyDraft(rebase?.currencies ?? savedAmounts ?? {
      amrita: next.currencies.amrita == null ? "" : String(next.currencies.amrita),
      gold: next.currencies.gold == null ? "" : String(next.currencies.gold),
    });
    // After an add, select the new record; while adding, keep the add form.
    const target = pendingSelect.current ?? selected;
    pendingSelect.current = null;
    if (target !== NEW_SLOT && !rebase?.keepEquipment) {
      const kept = next.equipment.find(entry => entry.slot_index === target);
      setSelected(kept ? target : null);
      setDraft(kept ? draftOf(kept) : null);
      setNewItem(null);
    }
    const stacks = (next.items ?? []).filter(stack => stack.item_id === selectedItem);
    if (stacks.length) {
      const entry: ItemRow = { item_id: stacks[0].item_id };
      for (const stack of stacks) entry[stack.container] ??= stack;
      setItemDraft({ ...itemDraftOf(entry), ...rebase?.quantities });
    } else setSelectedItem(null);
  }

  useEffect(() => {
    if (!dockNotice || !dirty) return;
    const current = draft ? JSON.stringify(draft) : null;
    if (current !== dockNoticeDraftRef.current) {
      dockNoticeDraftRef.current = null;
      setDockNotice(null);
    }
  }, [draft, dirty, dockNotice]);

  async function run(task: () => Promise<void>) {
    setBusy(true);
    setMessage("");
    try {
      await task();
    } catch (error) {
      setMessage(String(error instanceof Error ? error.message : error));
    } finally {
      setBusy(false);
    }
  }

  async function runDock(task: () => Promise<void>) {
    setBusy(true);
    clearDockNotice();
    try {
      await task();
    } catch (error) {
      showDockNotice({ tone: "error", text: errorText(error, "equipment") });
    } finally {
      setBusy(false);
    }
  }

  function load(target: Mode = mode, automatic = false, submitted?: SubmittedFields) {
    if (target === "live" && (authority.reviewRequired || readBlocked)) return;
    return run(async () => {
      if (target === "save" && saveSession?.getReview()?.owner === "character")
        throw new Error("请先写入或放弃当前修改计划。");
      setPlan(null);
      if (target === "live") {
        const revision = authority.revision;
        try {
          const result = await window.operations.execute({ method: "runtime.character_snapshot", params: {} });
          if (!authority.permits(revision)) return;
          if (!result || !("source" in result) || result.source !== "runtime") throw new Error("UNEXPECTED_CHARACTER_SNAPSHOT");
          if(result.compatibility)window.dispatchEvent(new CustomEvent("nioh3:compatibility-detected",{detail:result.compatibility}));
          if (authority.permits(revision)) adopt({ ...result, mode: "live" });
        } catch (error) {
          if (!authority.permits(revision)) return;
          const detail = errorText(error, "equipment");
          const missing = /no running process matches Nioh3\.exe/i.test(detail);
          if (!missing && !/character layout: no character is loaded/i.test(detail)) throw error;
          // An offline or unloaded game is a normal state. Do not leave a
          // former live snapshot editable after the character becomes unavailable.
          setCharacter(null);
          setMessage(missing
            ? "未检测到正在运行的仁王3。可以直接使用“修改存档文件”；实时修改需要启动游戏并读档。"
            : "当前没有可读取的游戏角色。可以使用“修改存档文件”，或进入角色存档后点“重新读取”。");
        }
      } else {
        const selectedSave = saveSession?.getSnapshot().selected;
        if (!selectedSave) throw new Error("请先选择存档。");
        if (!automatic) {
          savedCharacters.clear();
          await saveSession!.refresh();
        }
        const session = saveSession!.getSnapshot();
        const snapshot = session.inventory;
        const owner = sessionOwner(session,resourceEpoch);
        if (!snapshot || selectedSave.save_id !== snapshot.save_id) return;
        const result = await savedCharacters.read(owner, async () => {
          const reply = await saveObserver!.run(() =>
            window.operations.execute({method:"save.character",params:{save_id:selectedSave.save_id}}));
          if (!reply || !("equipment_slots" in reply) || !("save_id" in reply) ||
            reply.save_id !== selectedSave.save_id || reply.source_sha256 !== snapshot.source_sha256)
            throw Error("SAVE_VIEW_STALE");
          return reply as SaveCharacter;
        },!automatic);
        if (owner !== sessionOwner(saveSession!.getSnapshot(),resourceEpoch)) return;
        const current = saveSession!.getSnapshot();
        if (current.selected?.save_id !== selectedSave.save_id || current.inventory?.snapshot_id !== snapshot?.snapshot_id ||
          current.inventory?.source_sha256 !== (result as SaveCharacter).source_sha256) return;
        rememberGeneration(result as SaveCharacter);
        const next = result as SaveCharacter;
        const amounts = submitted && character?.mode === "save" && "save_id" in character && character.save_id === next.save_id
          ? rebaseCurrencies(character.currencies, next.currencies, latest.current.currencyDraft,
            submitted.currency ? { [submitted.currency.key]: submitted.currency.text } : {})
          : undefined;
        adopt({ ...next, mode: "save" }, undefined, amounts);
      }
    });
  }

  // Only a confirmed refresh or an actual save switch retires local edits.
  // A failed read can still display the last snapshot without reviving its queue.
  function retireSaveEdits(reason: "switch" | "refresh") {
    resetSlotEditGuards();
    pendingSelect.current = null;
    setQueue([]);
    setQueuedDraft(null);
    setTitleConfirmed(false);
    setWeaponPending(null);
    if (reason === "switch" && !adding) setSelected(null);
    setDraft(row && (adding || reason === "refresh") ? draftOf(row) : null);
    if (reason === "switch") setSelectedItem(null);
    setItemDraft(itemDraftOf(reason === "switch" ? null : itemRow));
    if (character?.mode === "save") setCurrencyDraft({
      amrita: String(character.currencies.amrita ?? ""),
      gold: String(character.currencies.gold ?? ""),
    });
    clearDockNotice();
  }

  const previousSaveId = useRef(saveId);
  React.useLayoutEffect(() => {
    const previous = previousSaveId.current;
    previousSaveId.current = saveId;
    if (previous && saveId && previous !== saveId) retireSaveEdits("switch");
  }, [saveId]);

  function discardAndReloadLiveDraft() {
    authority.discardDraft();
    setReviewLiveDraft(false);
    latest.current.character = null;
    setCharacter(null);
    setSelected(null);
    setSelectedItem(null);
    resetSlotEditGuards();
    setDraft(null);
    setItemDraft(itemDraftOf(null));
    setCurrencyDraft({ amrita: "", gold: "" });
    clearDockNotice();
    void load("live");
  }

  function switchMode(next: Mode) {
    if (authority.reviewRequired) return;
    // The current mode's button changes nothing; clearing here would leave an
    // empty page with no reload.
    if (next === mode) return;
    loadoutCheckEpoch.current += 1;
    requestDeparture(equipmentOwners, () => changeMode(next), setMessage);
  }

  function changeMode(next: Mode) {
    if (authority.reviewRequired) return;
    setQueue([]);
    setTitleConfirmed(false);
    setLiveReceipt(null);
    setMode(next);
    pausedFollow.current = null;
    automaticCharacterLoad.current = "";
    setFollow(next === "live" && section !== "loadout");
    setCharacter(null);
    setSelected(section === "add" ? NEW_SLOT : null);
    setNewItem(null);
    setSelectedItem(null);
    resetSlotEditGuards();
    setDraft(null);
    setPlan(null);
    setMessage("");
    clearDockNotice();
  }

  async function readLiveResult(receipt: LiveEditReceipt) {
    if (!authority.permits(receipt.revision)) return;
    const before = latest.current.character;
    if (before?.mode !== "live" || !("source" in before) || before.source !== "runtime") return;
    setLiveReceipt({ ...receipt, readback: "reading" });
    let next: LiveCharacter;
    try {
      const result = await window.operations.execute({ method: "runtime.character_snapshot", params: {} });
      if (!result || !("source" in result) || result.source !== "runtime") throw Error("UNEXPECTED_CHARACTER_SNAPSHOT");
      next = result;
    } catch {
      if (authority.permits(receipt.revision)) setLiveReceipt({ ...receipt, readback: "failed" });
      return;
    }
    if (!authority.permits(receipt.revision) || before !== latest.current.character) return;
    if (next.compatibility)
      window.dispatchEvent(new CustomEvent("nioh3:compatibility-detected", { detail: next.compatibility }));
    if (!authority.permits(receipt.revision)) return;
    const rebase = planLiveRebase(before, next, receipt.target, latest.current);
    if (rebase.kind === "stale") {
      invalidateLiveSnapshot();
      setLiveReceipt({ ...receipt, readback: "stale" });
      return;
    }
    adopt({ ...next, mode: "live" }, rebase);
    const equipment = receipt.target.equipment;
    if (equipment && !rebase.keepEquipment && equipment.slot === latest.current.selected) {
      if (equipment.remove && receipt.state === "verified") {
        setSelected(null);
        setDraft(null);
      } else if (next.equipment.some(row => row.slot_index === equipment.slot)) {
        // Only the matching current row owns the dock. Failed reloads and
        // removals must remain visible even without an equipment selection.
        const reason = receipt.detail ? publicError(receipt.detail, "equipment") : "";
        showDockNotice({
          tone: receipt.state === "verified" ? "success" : "error",
          text: receipt.state === "verified"
            ? "已写入游戏。到神社存档即可保存到存档文件。"
            : receipt.state === "uncertain"
              ? "本次写入结果不确定。请先核对游戏中的数值，不要重复写入。"
              : localize("本次修改被拒绝，没有写入游戏。") +
                (reason && !reason.endsWith(FAILURE_ADVICE) ? " " + localize(reason) : ""),
        });
        setLiveReceipt(null);
        return;
      }
    }
    setLiveReceipt({ ...receipt, readback: "current" });
  }

  async function submit(edit: {
    currencies?: Record<string, number>;
    equipment?: { slot_index: number; patch: Record<string, unknown> }[];
    items?: { container: Container; slot_index: number; quantity: number }[];
    remove?: number[];
    add?: NewEquipmentRequest[];
  }) {
    if (!character || character !== latest.current.character) return;
    if (character.mode === "live") {
      if (authority.reviewRequired || latest.current.readBlocked) return;
      const revision = authority.revision;
      const live = character as LiveCharacter & { mode: Mode };
      const equipment = (edit.equipment ?? []).map(item => ({
        ...item,
        expected_record_sha256: live.equipment.find(entry => entry.slot_index === item.slot_index)?.record_sha256 ?? "",
      }));
      const items = (edit.items ?? []).map(item => ({
        ...item,
        expected_record_sha256:
          live.items?.find(stack => stack.container === item.container && stack.slot_index === item.slot_index)?.record_sha256 ?? "",
      }));
      const remove = (edit.remove ?? []).map(slot_index => ({
        slot_index,
        expected_record_sha256: live.equipment.find(entry => entry.slot_index === slot_index)?.record_sha256 ?? "",
      }));
      const expected: Record<string, number> = {};
      for (const key of Object.keys(edit.currencies ?? {})) expected[key] = Number(live.currencies[key as Currency]);
      const target: LiveEditTarget = {
        currencies: Object.fromEntries(Object.keys(expected).map(key => [key, currencyDraft[key as Currency]])),
        equipment: equipment.length || remove.length
          ? { slot: (equipment[0] ?? remove[0]).slot_index, draft, remove: !!remove.length } : null,
        itemId: selectedItem, items: Object.fromEntries(items.map(({container}) => [container, itemDraft[container]])),
      };
      let submitted = false;
      let receipt: LiveEditReceipt;
      try {
        const result = await runtimeObserver!.run(() => {
          if (!authority.permits(revision)) throw new Error("CHARACTER_PROCESS_STALE");
          submitted = true;
          return window.operations.execute({
            method: "runtime.character_edit",
            params: {
              process_id: live.process_id,
              ...(edit.currencies ? { currencies: edit.currencies, expected_currencies: expected } : {}),
              ...(equipment.length ? { equipment } : {}),
              ...(items.length ? { items } : {}),
              ...(remove.length ? { remove } : {}),
            },
          });
        });
        receipt = liveEditReceipt(result && "character_edit" in result ? result.character_edit : null,
          live.process_id, revision, target);
      } catch (error) {
        if (!submitted) throw error;
        // Losing the reply is not evidence that the write failed.
        receipt = liveEditReceipt(null, live.process_id, revision, target, errorText(error, "equipment"));
      }
      if (!authority.permits(revision)) {
        setLiveReceipt({ ...receipt, readback: "stale" });
        return;
      }
      await readLiveResult(receipt);
    } else {
      if (!characterMatchesSave) throw new Error("SAVE_VIEW_STALE");
      const { remove, add, ...rest } = edit;
      const gear = new Map(plan?.gear);
      if (edit.equipment && draft && row) {
        if (plan && !gear.size) throw new Error("请先写入或放弃当前修改计划。");
        const change = edit.equipment[0];
        if (Object.keys(change.patch).length) {
          gear.set(change.slot_index, {patch: change.patch, draft: structuredClone(draft), modded});
        } else {
          gear.delete(change.slot_index);
        }
        rest.equipment = Array.from(gear, ([slot_index, entry]) => ({slot_index, patch: entry.patch}));
      } else if (plan) {
        const sameCurrency = currencyReview && edit.currencies?.[currencyReview.key] !== undefined;
        const sameItem = itemReview && edit.items && itemReview.id === selectedItem;
        if (!sameCurrency && !sameItem) throw new Error("请先写入或放弃当前修改计划。");
      }
      setTitleConfirmed(false);
      if (edit.equipment && !gear.size) {
        if (plan && !await saveSession!.discardReviewed("character", plan.plan_id)) return;
        setPlan(null);
        showDockNotice({ tone: "info", text: "已移出修改计划。" });
        return;
      }
      type SaveEdit = Parameters<NonNullable<typeof saveSession>["prepareCharacterEdit"]>[0];
      const result = await saveSession!.prepareCharacterEdit({
        ...rest,
        ...(remove?.length ? { remove: remove.map(slot_index => ({ slot_index })) } : {}),
        // At most seven effects each, which the request contract spells as tuples.
        ...(add?.length ? { add: add as unknown as NonNullable<SaveEdit["add"]> } : {}),
      }, plan?.plan_id);
      if (!("plan_id" in result)) throw new Error("UNEXPECTED_CHARACTER_PLAN");
      const currency = Object.keys(edit.currencies ?? {})[0] as Currency | undefined;
      setPlan({
        gear, plan_id: result.plan_id, preview: result.preview as Record<string, unknown>,
        fields: {
          currency: currency ? { key: currency, text: currencyDraft[currency] } : undefined,
          item: edit.items && selectedItem !== null ? { id: selectedItem, quantities: itemDraft } : undefined,
          queue: edit.add ? queue.map(entry => entry.key) : undefined,
        },
      });
      if (edit.equipment && gear.size) {
        showDockNotice({ tone: "success", text: "已加入修改计划。可继续选择其他装备，最后统一写入存档。" });
      } else {
        setMessage(gear.size ? "已加入修改计划。可继续选择其他装备，最后统一写入存档。" : "已生成修改计划。核对右侧内容，让游戏回到标题界面后勾选确认，再点“写入存档”。");
      }
    }
  }

  function applyCurrency(key: Currency) {
    return run(async () => {
      if (!character) return;
      const value = parseAmount(currencyDraft[key], 9007199254740991);
      if (value === null) throw new Error("请输入有效的数值。");
      if (value === character.currencies[key]) throw new Error("没有需要修改的内容。");
      await submit({ currencies: { [key]: value } });
    });
  }

  function applyEquipment() {
    return runDock(async () => {
      if (!row || !draft) return;
      if (weaponDraftBlocked) throw new Error("请选择武技");
      // Preserve metadata-only edits (lock/favorite/+value) on items the backend
      // already audited natural (e.g. Stone of Penance or authored rewards).
      const onlyMetadataChanged = !adding
        && draft.level.trim() === String(row.level)
        && draft.level_before_forge.trim() === String(row.level_before_forge)
        && draft.rarity.trim() === String(row.rarity)
        && parseFamiliarity(draft.familiarity) === row.familiarity
        && draft.hell === (row.hell ?? false)
        && draft.hell_skill === (row.hell_skill ?? 0)
        && draft.enhanced_skill === ((row as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0)
        && draft.effects.every((effect, index) => {
          const before = row.effects[index];
          const id = parseEffectId(effect.id);
          return before && id === before.effect_id
            && (id === EMPTY_EFFECT || effect.value.trim() === String(before.value))
            && effect.roll === null;
        });
      const setPlusPatch = setBonusPlusChange(storedSetPlus, draft.set_bonus_plus_intent, setPlusDowngraded);
      if (pc30001 && !adding) {
        if (!modded && (!draftBounds || !pc3LegalChangesFit(row, draftBounds, rules?.familiarity_cap)))
          throw new Error(PC3_EDIT_RANGE_ERROR);
        if ((setPlusPatch === true && !setPlusEligible)
          || (setPlusPatch === false && !setPlusDowngraded && (!modded || !setPlusEligible)))
          throw new Error("EQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED");
      }
      const setPlusRepair = pc30001 && setPlusPatch === true && setPlusEligible;
      const onlySafeMetaChanged = onlyMetadataChanged
        && ((setPlusPatch === undefined && row.audit?.verdict === "natural") || setPlusRepair);
      if (!modded && !onlySafeMetaChanged) {
        if (!effectiveRoles) throw new Error("装备规则尚未确认，无法按合法模式写入。");
        if (draftStaticNotes.length) throw new Error("当前修改不符合自然规则。如需保留，请切换到“魔改”。");
        if (draftNeedsRoll) throw new Error("词条数值尚未确认，请从合法范围选择数值。");
      }
      if (row.slot_index === NEW_SLOT) {
        const level = parseAmount(draft.level, pc30001 ? 200 : 65535);
        const plus = parseAmount(draft.plus, 65535);
        const rarity = parseAmount(draft.rarity, 5);
        if (level === null || level < 1 || plus === null || rarity === null) throw new Error("请输入有效的数值。");
        if (pc30001 && plus > pc3PlusCap(rarity)) throw new Error(PC3_RANGE_LABELS.plus);
        const effects: NewEquipmentRequest["effects"] = [];
        for (const [index, effect] of draft.effects.entries()) {
          const id = parseEffectId(effect.id);
          if (id === EMPTY_EFFECT) continue;
          const value = parseAmount(effect.value || "0", 4294967295);
          if (id === null || id > 0xffff || value === null) throw new Error("请输入有效的词条和数值。");
          effects.push(queuedEffect(index, id, value, markerOf(row, draft, index, false,
            values[index]?.star ?? lookupInstalledStar(id, installedStarMap))));
        }
        if (queue.length >= ADD_LIMIT) throw new Error("待添加清单最多 " + ADD_LIMIT + " 件。请先写入存档，再继续添加。");
        const enhancedList = (rules as EnhancedRulesFields | null)?.enhanced_skills;
        const canEnhanced = canEditEnhancedSkill({ pc3: pc30001, hell: draft.hell, rarity, enhancedSkills: enhancedList });
        const request: NewEquipmentRequest = {
          item_id: row.item_id,
          level,
          plus,
          rarity,
          ...(draft.hell ? { hell: true, hell_skill: draft.hell_skill } : {}),
          ...(canEnhanced && draft.enhanced_skill > 0 ? { enhanced_skill: draft.enhanced_skill } : {}),
          effects,
        };
        if (plan) throw Error("请先写入或放弃当前修改计划。");
        setQueuedDraft(draft);
        setQueue([...queue, { key: ++queueKey.current, request, modded: modded || draftNotes.length > 0 }]);
        showDockNotice({ tone: "success", text: "已加入待添加清单。可以继续挑选其他装备，全部选好后点“生成修改计划”。" });
        return;
      }
      const submitted = modded ? draft : { ...draft, effects: draft.effects.map((effect, index) => {
        const resolved = fixedFields(effect, index);
        if (!resolved) throw new Error("词条数值尚未确认，请从合法范围选择数值。");
        return resolved;
      }) };
      const result = patchOf(row, submitted, keepsMarker);
      if ("error" in result) throw new Error(result.error);
      if (!Object.keys(result.patch).length && !staged(row.slot_index)) throw new Error("没有需要修改的内容。");
      await submit({ equipment: [{ slot_index: row.slot_index, patch: result.patch }] });
    });
  }

  /** Run the game's generator over every seed and keep the ones with every wanted effect. */
  async function findSeeds() {
    if (!row || !draft || !seedMode || !seedSearchSupported || !generation) return;
    const requestId = ++seedRequestId.current;
    const requestIdentity = seedSearchIdentity;
    const current = () => requestId === seedRequestId.current && requestIdentity === currentSeedSearchIdentity.current;
    dispatchSeed({ type: "start", identity: requestIdentity, requestId });
    setMessage("");
    try {
      const level = parseAmount(draft.level, pc30001 ? 200 : 180);
      const plus = parseAmount(draft.plus, 65535);
      const rarity = parseAmount(draft.rarity, 5);
      if (level === null || level < 1 || plus === null || rarity === null) throw new Error(pc30001 ? "请填写有效的等级（1–200）、+ 数值和稀有度（0–5）。" : "请填写有效的等级（1–180）、+ 数值和稀有度（0–5）。");
      if (pc30001 && plus > pc3PlusCap(rarity)) throw new Error(PC3_RANGE_LABELS.plus);
      const chosen = generation.difficulties.find(entry => entry.difficulty === (difficulty ?? generation.difficulty));
      if (!chosen) throw new Error("存档里没有这个周目的进度。请换一个周目后重新查找。");
      const params = {
        item_id: row.item_id, rarity, level, plus,
        ...(pc30001 ? {mode_mask:dropMask} : {}),
        difficulty: chosen.difficulty,
        progress: chosen.progress as [number, number, number, number],
        hell: draft.hell,
        want: wanted.map(entry => entry.ids) as never,
        limit: 40,
        ...(templateNeedsSkillState && Array.isArray(admittedSkills) ? { admitted_skills: admittedSkills } : {}),
      };
      const result = await window.operations.execute({ method: pc30001 ? "save.equipment_seeds" : "runtime.equipment_seeds", params });
      if (!current()) return;
      if (!result || !("outcomes" in result) || !("matches" in result)) throw new Error("UNEXPECTED_SEED_SEARCH");
      const found = result as EquipmentSeeds;
      if (found.item_id !== row.item_id || found.rarity !== rarity || found.generation_level !== level || found.hell !== draft.hell ||
        found.generation_context !== (draft.hell ? "hell_conversion_zero_flags" : "reward_zero_flags") ||
        found.difficulty !== chosen.difficulty || JSON.stringify(found.progress) !== JSON.stringify(chosen.progress) ||
        found.outcomes.some(outcome => !/^[0-9a-f]{64}$/.test(outcome.candidate_digest)))
        throw new Error("UNEXPECTED_SEED_SEARCH");
      dispatchSeed({ type: "resolve", identity: requestIdentity, requestId, result: structuredClone(found) });
    } catch (error) {
      if (!current()) return;
      dispatchSeed({ type: "reject", identity: requestIdentity, requestId, message: errorText(error, "equipment") });
    }
  }

  /** Queue the item the chosen seed gives. */
  function addSeeded() {
    return run(async () => {
      if (!draft || !seedMode || !seedResult || !selectedOutcome) return;
      if (seedResult.hell && !seedResult.hell_skills.includes(draft.hell_skill))
        throw new Error("这个地狱武技不会出现在这类武器上");
      if (queue.length >= ADD_LIMIT) throw new Error("待添加清单最多 " + ADD_LIMIT + " 件。请先写入存档，再继续添加。");
      const enhancedList = (rules as EnhancedRulesFields | null)?.enhanced_skills;
      const canEnhanced = canEditEnhancedSkill({ pc3: pc30001, hell: seedResult.hell, rarity: seedResult.rarity, enhancedSkills: enhancedList });
      const request: NewEquipmentRequest = {
        item_id: seedResult.item_id,
        ...(pc30001 ? {mode_mask:dropMask} : {}),
        level: seedResult.level,
        plus: seedResult.plus,
        rarity: seedResult.rarity,
        seed: selectedOutcome.seed,
        difficulty: seedResult.difficulty,
        generation_context: seedResult.generation_context,
        generation_level: seedResult.generation_level,
        generation_progress: [...seedResult.progress] as [number, number, number, number],
        candidate_digest: selectedOutcome.candidate_digest,
        hell: seedResult.hell,
        ...(seedResult.hell ? { hell_skill: draft.hell_skill } : {}),
        ...(canEnhanced && draft.enhanced_skill > 0 ? { enhanced_skill: draft.enhanced_skill } : {}),
      };
      if (fromUniversal && !ownsAffix(fromUniversal, saveSession?.getSnapshot().inventory, affixQueryVersion()))
        throw Error("SOURCE_STALE");
      if (plan) throw Error("请先写入或放弃当前修改计划。");
      setQueuedDraft(draft);
      setQueue([...queue, { key: ++queueKey.current, owner: fromUniversal || undefined, request, modded: false, candidate: structuredClone(selectedOutcome) }]);
      setMessage("已加入待添加清单。可以继续挑选其他装备，全部选好后点“生成修改计划”。");
    });
  }

  /**
   * Remove the selected equipment after the dialog confirms it: live for an
   * unworn item, or as a save plan, where a worn item also leaves its sets.
   */
  function removeEquipment() {
    removeDialog.current?.close();
    setRemoveNote("");
    return runDock(async () => {
      if (!row || !character) return;
      try {
        if (character.mode === "live" && row.worn) throw new Error("这件装备正在装备中，请先在游戏里卸下。");
        await submit({ remove: [row.slot_index] });
      } catch (error) {
        setRemoveNote(publicError(stripErrorPrefix(String(error instanceof Error ? error.message : error)), "equipment"));
        throw error;
      }
    });
  }

  function applyItems() {
    return run(async () => {
      if (!itemRow) return;
      const items: { container: Container; slot_index: number; quantity: number }[] = [];
      for (const container of ["held", "storage"] as const) {
        const stack = itemRow[container];
        if (!stack || stack.quantity == null) continue;
        const value = parseAmount(itemDraft[container], stack.limit);
        if (value === null) throw new Error("请输入有效的数量。");
        if (value !== stack.quantity) items.push({ container, slot_index: stack.slot_index, quantity: value });
      }
      if (!items.length) throw new Error("没有需要修改的内容。");
      await submit({ items });
    });
  }

  /** Turn the waiting list into one save plan. */
  const staleQueue = (session: typeof save) => queue.some(({owner}) => owner && (
    session?.selected?.save_id !== owner.save_id || !ownsAffix(owner, session.inventory, affixQueryVersion())));
  function planQueue() {
    return run(async () => {
      if (!queue.length) throw new Error("待添加清单是空的。请先在左侧选一件装备，设置好后点“加入待添加清单”。");
      if (staleQueue(saveSession!.getSnapshot())) throw Error("SOURCE_STALE");
      await submit({ add: queue.map(entry => entry.request) });
    });
  }

  /**
   * Settle a commit that failed: a refused write (for example because the
   * game wrote the save in the meantime) is proven from the bytes on disk, so
   * the save is not left locked behind a question the player cannot answer.
   */
  async function settleFailedCommit(error: unknown, onWarning: (text: string) => void): Promise<string> {
    const reason = publicError(stripErrorPrefix(String(error instanceof Error ? error.message : error)), "equipment");
    if (!saveSession!.getSnapshot().uncertainOperationId) return reason;
    try {
      const receipt = await saveSession!.recoverReceipt();
      if (receipt.commit_status === "not_committed") return reason + "（已核对：存档没有改动。）";
      if (receipt.commit_status.startsWith("committed")) { onWarning(commitWarning(receipt)); return ""; }
    } catch {
      // The banner above the list stays and explains how to check by hand.
    }
    return reason + " 写入结果暂时无法确认，请按上方黄色提示核对。";
  }

  function commitPlan() {
    return run(async () => {
      if (!plan || planChanged || save?.pendingDiscard || saveSession!.getReview()?.planId !== plan.plan_id) return;
      if (!titleConfirmed) throw new Error("请先让游戏回到标题界面，再勾选“游戏已回到标题界面”。");
      const added = (plan.preview.added ?? []) as { slot_index: number }[];
      let committed = false;
      let warning = "";
      let failure = "";
      try {
        const receipt = await saveSession!.commit(plan.plan_id);
        warning = commitWarning(receipt);
        committed = receipt.commit_status === "committed" || !!warning;
        if (!committed) failure = receipt.commit_status === "not_committed"
          ? "已确认：上次写入没有写进存档，存档保持原样，已解锁。"
          : "写入结果不确定，请在存档管理中核对操作结果。";
      } catch (error) {
        if (saveSession!.getReview()?.planId === plan.plan_id) {
          setTitleConfirmed(false);
          throw error;
        }
        failure = await settleFailedCommit(error, text => { warning = text; });
        committed = !failure;
      }
      setPlan(null);
      setTitleConfirmed(false);
      if (committed && added.length) setQueue([]);
      // Reading the save again clears the message, so it is set afterwards.
      if (!saveSession!.getSnapshot().uncertainOperationId) await load("save", false, plan.fields ?? {});
      const outcome = !committed
          ? failure
          : warning || (added.length
            ? "已写入存档：新增 " + added.length + " 件装备，原存档已自动备份。进游戏读取这个存档即可看到（带“新”标记）；游戏如果一直开着，要回到标题界面重新读取。"
            : "已写入存档，并已自动备份原存档。");
      if (committed && !warning) recordSupportUse(outcome);
      setMessage(outcome);
    });
  }

  function planLines(preview: Record<string, unknown>) {
    const currencies = (preview.currencies ?? []) as { currency: string; before: number; after: number }[];
    const equipment = (preview.equipment ?? []) as { slot_index: number; before: CharacterEquipment; after: CharacterEquipment }[];
    const items = (preview.items ?? []) as { container: Container; item_id: number; before: number; after: number }[];
    const removed = (preview.removed ?? []) as { slot_index: number; before: CharacterEquipment }[];
    const added = (preview.added ?? []) as { slot_index: number; after: CharacterEquipment; audit?: CharacterEquipment["audit"] | null; seeded?: boolean }[];
    const lines: string[] = [];
    const batch = preview.equipment_batch as import("../../packages/contracts/equipment-batch").Review | undefined;
    if (batch) {
      const changes = batch.transitions;
      lines.push("保护 +" + changes.lock_set + " −" + changes.lock_cleared);
      lines.push("喜好项目 +" + changes.favorite_set + " −" + changes.favorite_cleared);
    }
    const unlock = preview.equipment_unlock as { before: EquipmentUnlockCounts; after: EquipmentUnlockCounts } | undefined;
    if (unlock) {
      for (const [label, locked, favorite] of [
        ["背包（未装备）", "bag_unequipped_locked", "bag_unequipped_favorite"],
        ["当前装备中", "equipped_locked", "equipped_favorite"],
        ["仓库", "storehouse_locked", "storehouse_favorite"],
      ] as const) {
        if (unlock.before[locked] !== unlock.after[locked]) {
          lines.push(label + " · " + "受保护" + " " + unlock.before[locked] + " → " + unlock.after[locked]
            + " · " + "喜好项目" + " " + unlock.before[favorite] + " → " + unlock.after[favorite]);
        }
      }
    }
    for (const change of added) {
      const item = change.after;
      lines.push("新增 " + itemText(item.item_id) + "（Lv." + item.level + (item.plus ? " +" + item.plus : "") +
        "，稀有度 " + item.rarity + (item.hell ? "，地狱武器" : "") + "）" +
        (change.seeded ? "，按游戏发放物品的规则生成" : "") +
        (change.audit ? (VERDICT_SUMMARY[verdictOf(change) ?? "unverified"] ?? VERDICT_SUMMARY.unverified) : ""));
      if (item.set_bonus_plus !== undefined) lines.push(setBonusPlusStatus(item.set_bonus_plus));
      if (item.hell) lines.push("地狱武技：" + skillText(item.hell_skill ?? 0));
      if (!item.hell && ((item as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0) > 0)
        lines.push("强化武技：" + skillText((item as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0));
      item.effects.forEach((effect, index) => {
        if (effect.effect_id !== EMPTY_EFFECT)
          lines.push("　#" + (index + 1) + " " + effectText(effect.effect_id) + " " + effect.value);
      });
    }
    for (const change of removed)
      lines.push("移除 " + itemText(change.before.item_id) + "（Lv." + change.before.level + "）" +
        (change.before.worn ? "，并从装备栏卸下" : ""));
    for (const change of currencies)
      lines.push((CURRENCY_LABEL[change.currency] ?? change.currency) + "：" + change.before + " → " + change.after);
    for (const change of items)
      lines.push(itemText(change.item_id) + " " + CONTAINER_LABEL[change.container] + "数量：" + change.before + " → " + change.after);
    for (const change of equipment) {
      const prefix = itemText(change.before.item_id) + (equipment.length > 1 ? " [" + (change.slot_index + 1) + "]" : "");
      const verdict = verdictOf(change.after);
      if (verdict) lines.push(prefix + (VERDICT_SUMMARY[verdict] ?? VERDICT_SUMMARY.unverified));
      if ((change.before.hell ?? false) !== (change.after.hell ?? false))
        lines.push(prefix + " 地狱武器：" + (change.before.hell ? "是" : "否") + " → " + (change.after.hell ? "是" : "否"));
      if ((change.before.hell_skill ?? 0) !== (change.after.hell_skill ?? 0))
        lines.push(prefix + " 地狱武技：" + skillText(change.before.hell_skill ?? 0) + " → " + skillText(change.after.hell_skill ?? 0));
      if (change.after.set_bonus_plus !== undefined && change.before.set_bonus_plus !== change.after.set_bonus_plus)
        lines.push(prefix + " · " + (change.after.set_bonus_plus ? "套装+ 将启用" : "套装+ 将清除"));
      const beforeEnhanced = (change.before as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0;
      const afterEnhanced = (change.after as EquipmentFieldsWithEnhanced).enhanced_skill ?? 0;
      if (beforeEnhanced !== afterEnhanced)
        lines.push(prefix + " 强化武技：" + skillText(beforeEnhanced) + " → " + skillText(afterEnhanced));
      // The game's marks: a plan that only changes them must still show what it does.
      if ((change.before.locked ?? false) !== (change.after.locked ?? false))
        lines.push(prefix + " 保护：" + (change.before.locked ? "是" : "否") + " → " + (change.after.locked ? "是" : "否"));
      if ((change.before.favorite ?? false) !== (change.after.favorite ?? false))
        lines.push(prefix + " 喜好项目：" + (change.before.favorite ? "是" : "否") + " → " + (change.after.favorite ? "是" : "否"));
      for (const [key, label] of FIELD_LABEL)
        if (change.before[key] !== change.after[key])
          lines.push(prefix + " " + label + "：" + fieldText(key, change.before[key]) + " → " + fieldText(key, change.after[key]));
      change.after.effects.forEach((effect, index) => {
        const before = change.before.effects[index];
        if (!before || before.effect_id !== effect.effect_id || before.value !== effect.value)
          lines.push(prefix + " #" + (index + 1) + "：" +
            effectText(before?.effect_id ?? EMPTY_EFFECT) + " " + (before?.value ?? 0) + " → " +
            effectText(effect.effect_id) + " " + effect.value);
      });
    }
    return lines;
  }

  function findingText(finding: Finding, equipment?: CharacterEquipment) {
    const slot = finding.slot == null ? "" : "#" + (finding.slot + 1) + " ";
    if (finding.code === "category_capacity" && equipment && finding.slot != null) {
      const effect = equipment.effects.find(entry => entry.index === finding.slot);
      const other = finding.expected === 1 ? equipment.effects.find(entry => entry.index === finding.other) : undefined;
      if (effect) return categoryFindingText(effect.index, effect.effect_id,
        other ? { slot: other.index, effectId: other.effect_id } : undefined);
    }
    if (finding.code === "replaced_effect" && finding.original != null)
      return slot + "词条被替换过（槽位里还留着原词条「" + effectText(finding.original) + "」的标记），游戏自己生成不会这样";
    return slot + (FINDING_LABEL[finding.code] ?? finding.code);
  }
  function verdictCell(entry: CharacterEquipment, showDraft = false, compact = false) {
    if (showDraft && equipmentDirty && (rules?.category_limits || rules?.affix_context)) {
      if (!draftNotes.length) return null;
      const verdict = draftStaticNotes.length ? "unnatural" : "unverified";
      return <span className={"character-verdict " + verdict} title={draftNotes.join("\n")}>{VERDICT_LABEL[verdict]}</span>;
    }
    const audit = entry.audit;
    const verdict = verdictOf(entry);
    if (!audit || !verdict) return <span title="规则未载入">—</span>;
    const reasons = [...audit.findings, ...(audit.unverified ?? [])].map(finding => findingText(finding, entry));
    if (verdict === "unverified") reasons.unshift(localize("需要更多规则或取得历史证据才能确认。"));
    const info = (audit as typeof audit & { info?: Finding[] }).info ?? [];
    return <><span className={"character-verdict " + verdict} title={reasons.join("\n")}>{VERDICT_LABEL[verdict]}</span>{info.map(finding =>
      finding.code === "blacksmith_temperable_grace"
        ? <small key={`${finding.code}-${finding.slot ?? ""}`} className="character-info-pill" title={findingText(finding, entry)}>{localize("铁匠铺洗练")}</small>
        : compact && finding.code === "crucible_r5_purification_five_affixes"
          ? <small key={`${finding.code}-${finding.slot ?? ""}`} className="character-info-pill" title={localize(findingText(finding))}>{localize("净化 5 词条")}</small>
          : <small key={`${finding.code}-${finding.slot ?? ""}`} className={finding.code === "crucible_r5_purification_five_affixes" ? "purification-info" : "character-muted"} title={localize(findingText(finding))} aria-label={localize(findingText(finding))}> {localize(findingText(finding))}</small>)}</>;
  }

  const openOptimizerEntry = useRef<() => void>(() => {});
  useEffect(() => {
    if (optimizerRequest === optimizerVisit.seen) return;
    // The section buttons are locked during a read as well. Open when it ends.
    if (optimizerRequest && (busy || save?.busy)) return;
    setOptimizerVisit({ seen: optimizerRequest, phase: "idle" });
    if (optimizerRequest) openOptimizerEntry.current();
  }, [optimizerRequest, optimizerVisit.seen, busy, save?.busy]);

  const rowActions = useRef<{select:(entry:CharacterEquipment)=>void; favorite:(entry:CharacterEquipment)=>void} | null>(null);
  const localNavigationBlocked = !!(
    dirty || dirtyCurrencies || plan || queue.length || newItem || save?.plan ||
    save?.uncertainOperationId || save?.busy || reviewLiveDraft || liveAddDraft ||
    authority.reviewRequired
  );
  useEffect(() => {
    if (localNavigationBlocked) {
      loadoutCheckEpoch.current += 1;
    }
  }, [localNavigationBlocked]);
  const loadoutNavRef = useRef<LoadoutNavigationSnapshot>({
    reviewRequired: false,
    blocksLocal: () => false,
    enterLoadout: () => {},
    onBlocked: () => {},
  });
  if (!desktop) return <main className="equipment-page"><Notice text="请在桌面版中使用此功能。" /></main>;
  const selectEquipment = (entry: CharacterEquipment) => {
    if (authority.reviewRequired || entry.slot_index === selected) return;
    requestReplacement(equipmentDirty, () => showEquipment(entry));
  };
  const showEquipment = (entry: CharacterEquipment) => {
    if (authority.reviewRequired) return;
    clearDockNotice();
    resetSlotEditGuards();
    setSelected(entry.slot_index);
    const pending = staged(entry.slot_index);
    const nextDraft = pending ? structuredClone(pending.draft) : draftOf(entry);
    const forceModded = !!pending?.modded || nextDraft.set_bonus_plus_intent === "explicit_clear";
    setDraft(nextDraft);
    setModded(forceModded ? true : preferredModdedRef.current);
    setNewItem(null);
  };
  const changeEquipmentMode = (nextModded: boolean) => {
    if (nextModded !== modded) resetSlotEditGuards();
    preferredModdedRef.current = nextModded;
    setModded(nextModded);
    setDraft(current => {
      if (!current) return current;
      const intent = setBonusPlusIntentOnModeChange(current.set_bonus_plus_intent, nextModded);
      const effects = nextModded
        ? current.effects
        : current.effects.map((effect, index) => {
          const fixed = fixedFields(effect, index);
          if (fixed && fixed !== effect) return fixed;
          const nextStarIntent = starIntentOnModeChange(effect.star_intent ?? "inherit", false);
          return nextStarIntent === (effect.star_intent ?? "inherit") ? effect : { ...effect, star_intent: nextStarIntent };
        });
      const effectsChanged = effects.some((e, i) => e !== current.effects[i]);
      if (intent === current.set_bonus_plus_intent && !effectsChanged) return current;
      return { ...current, set_bonus_plus_intent: intent, effects };
    });
  };
  const revertEquipmentDraft = () => {
    if (!baselineDraft) return;
    if (baselineDraft.set_bonus_plus_intent === "explicit_clear") setModded(true);
    setWeaponPending(null);
    setEnhancedClearReason(null);
    resetSlotEditGuards();
    setDraft(structuredClone(baselineDraft));
    clearDockNotice();
  };
  const blocksNavigationLocal = () => !!(dirty || dirtyCurrencies || plan || queue.length || newItem || save?.plan ||
    save?.uncertainOperationId || save?.busy || reviewLiveDraft || liveAddDraft);
  const blocksNavigation = () => blocksNavigationLocal() || pendingLiveAdd || pendingEquipmentAddition();
  const enterSection = (next: Section) => {
    if (next === "loadout" || section === "loadout") setMessage("");
    if (plan?.gear.size) { setMessage("请先写入或放弃当前修改计划。"); return; }
    if (next === "loadout" && mode === "live") {
      pausedFollow.current = character ? {owner:character,revision:authority.revision,enabled:follow} : null;
      setFollow(false);
      setFollowNote("");
    } else if (section === "loadout") {
      const prior = pausedFollow.current;
      if (prior && prior.owner === character && authority.permits(prior.revision)) setFollow(prior.enabled);
      pausedFollow.current = null;
    }
    setSection(next);
    resetSlotEditGuards();
    setSelected(next === "add" ? NEW_SLOT : null);
    setNewItem(null);
    setDraft(null);
    setModded(next === "add" ? false : preferredModdedRef.current);
    clearDockNotice();
  };
  loadoutNavRef.current = {
    reviewRequired: authority.reviewRequired,
    blocksLocal: blocksNavigationLocal,
    enterLoadout: () => enterSection("loadout"),
    onBlocked: () => {
      clearOptimizerRequest();
      setMessage("请先处理未完成的修改或核对上次写入。");
    },
  };
  /** Keep pending edits and recovery ownership out of the loadout reader. */
  const openSection = (next: Section) => {
    if (authority.reviewRequired || next === section) return;
    if (next === "loadout") {
      if (blocksNavigationLocal()) {
        setMessage("请先处理未完成的修改或核对上次写入。");
        return;
      }
      if (pendingLiveAdd || pendingEquipmentAddition()) {
        void completePendingLoadoutNavigation(loadoutCheckEpoch, loadoutNavRef, queryLiveAddStatus);
        return;
      }
    }
    const change = () => {
      loadoutCheckEpoch.current += 1;
      enterSection(next);
    };
    if (section === "loadout") requestDeparture(["loadout"], change, setMessage);
    else if (plan) setMessage("请先写入或放弃当前修改计划。");
    else requestReplacement(equipmentDirty || liveAddDraft, change);
  };
  openOptimizerEntry.current = () => {
    if (authority.reviewRequired || (section !== "loadout" && blocksNavigationLocal())) {
      setMessage("请先处理未完成的修改或核对上次写入。");
      return;
    }
    setOptimizerVisit(old => ({ ...old, phase: "waiting" }));
    openSection("loadout");
  };
  const chooseSection = (next: Section) => {
    clearOptimizerRequest();
    openSection(next);
  };
  const refreshLiveAddSources = () => {
    const currentSave = saveSession?.getSnapshot();
    const canRefreshSave = !!(currentSave?.selected && !currentSave.uncertainOperationId);
    const refreshSave = canRefreshSave
      ? saveSession!.refresh().then(
          () => { bumpLiveAddRefreshEpoch(); },
          () => { /* SavePicker surfaces save.error cleanly. */ },
        )
      : Promise.resolve();
    return Promise.all([load("live"), refreshSave]);
  };
  function adoptAffix({query:q,hit,progress,skills,covered}:Adoption, rows:WantedRows){
    const inv=saveSession?.getSnapshot().inventory;
    const played=generation?.difficulties.find(row=>row.difficulty===q.difficulty);
    if(busy||plan||!characterMatchesSave||q.target!=="save"||!ADDABLE_IDS.has(hit.item_id)||
       !ownsAffix(q,inv,affixQueryVersion())||
       !sameFields(played?.progress,progress)||q.hell&&!skills.length)throw Error("SOURCE_STALE");
    const item:EquipmentFieldsWithEnhanced={slot_index:NEW_SLOT,item_id:hit.item_id,appearance_id:hit.item_id,
      quantity:1,level:q.level,level_before_forge:q.level,plus:q.plus,familiarity:0,inventory_key:0,
      seed:hit.seed,rarity:q.rarity,hell:q.hell,hell_skill:q.hell?skills[0]:0,enhanced_skill:0,effects:[]};
    const want=affixGroups(q);
    const identity=JSON.stringify({...JSON.parse(seedSearchIdentity),legal:true,
      ...(pc30001?{mode_mask:q.mode_mask}:{}),item_id:hit.item_id,rarity:q.rarity,level:q.level,plus:q.plus,
      difficulty:q.difficulty,progress,hell:q.hell,want});
    const effects=hit.slots.filter(s=>s.effect_id!==EMPTY_EFFECT).map((s,i)=>({effect_id:s.effect_id,value:s.value,
      roll:s.roll,star:s.star,role:hit.roles[i]}));
    const candidate={seed:hit.seed,candidate_digest:hit.candidate_digest,set_bonus_plus:hit.set_bonus_plus,
      effects:effects as EquipmentSeeds["outcomes"][number]["effects"]};
    const result:EquipmentSeeds={item_id:hit.item_id,rarity:hit.rarity,level:hit.level,plus:hit.plus,hell:q.hell,
      generation_context:q.hell?"hell_conversion_zero_flags":"reward_zero_flags",generation_level:q.level,difficulty:q.difficulty,
      progress,hell_skills:skills,seeds:covered,empty:0,matches:1,outcomes:[candidate]};
    resetSlotEditGuards();clearDockNotice();setSelected(NEW_SLOT);setModded(false);setWeaponPending(null);
    setNewItem(item);setDraft(draftOf(item));setDropMask(q.mode_mask??1);setDifficulty(q.difficulty);
    setAdoptedRows(rows);
    setWanted(want.map((ids,i)=>({key:"affix-"+i,ids:[...ids],original:Object.freeze([...ids])})));
    adopting.current=identity===seedSearchIdentity?null:identity;
    dispatchSeed({type:"adopt",owner:affixOwner(q),identity,requestId:++seedRequestId.current,result,candidateDigest:hit.candidate_digest});
  }
  const chooseNewItem = (itemId: number) => {
    // Start at the highest level the character's equipment has reached.
    const level = Math.max(0, ...(character?.equipment ?? []).map(entry => entry.level)) || 170;
    const item: EquipmentFieldsWithEnhanced = {
      slot_index: NEW_SLOT,
      item_id: itemId,
      appearance_id: itemId,
      quantity: 1,
      level,
      level_before_forge: level,
      plus: 0,
      familiarity: 0,
      inventory_key: 0,
      seed: 0,
      rarity: 4,
      hell: false,
      hell_skill: 0,
      enhanced_skill: 0,
      effects: [],
    };
    resetSlotEditGuards();
    setNewItem(item);
    setDraft(draftOf(item));
    clearDockNotice();
  };
  /** Load a saved favorite into the add editor; its values are kept, so it starts in 魔改. */
  const chooseFavorite = (favorite: EquipmentFavorite) => {
    const item: CharacterEquipment & EnhancedSkillFields = {
      slot_index: NEW_SLOT,
      item_id: favorite.item_id,
      appearance_id: favorite.item_id,
      quantity: 1,
      level: favorite.level,
      level_before_forge: favorite.level_before_forge,
      plus: favorite.plus,
      familiarity: 0,
      inventory_key: 0,
      seed: 0,
      rarity: favorite.rarity,
      hell: favorite.hell,
      hell_skill: favorite.hell_skill,
      enhanced_skill: !favorite.hell && favorite.rarity >= 5 ? favorite.enhanced_skill ?? 0 : 0,
      effects: favorite.effects.map((effect, index) => ({ index, ...effect })) as CharacterEquipment["effects"],
    };
    resetSlotEditGuards();
    setNewItem(item);
    setDraft(draftOf(item));
    setModded(true);
    clearDockNotice();
  };
  /** Copy pieces as a loadout code (#16). */
  const copyHint = (action: string) => localize(action) + "\n" + localize("按住 Shift 复制旧版可读的分享码。");
  const copyLoadout = async (pieces: LoadoutPiece[], what: string, legacy: boolean) => {
    try {
      await copyText(encodeLoadout(pieces, legacy ? "legacy" : "compact"));
      setMessage("已复制" + what + "的配装码（" + pieces.length + " 件）。别人可以在“添加新装备 → 收藏”里粘贴导入。");
    } catch (error) {
      setMessage(errorText(error, "equipment"));
    }
  };
  /** Check a pasted code against the shipped tables and save its pieces as favorites. */
  const importLoadout = () => {
    try {
      const pieces = decodeLoadout(loadoutCode);
      const unknownItem = pieces.find(piece => !ADDABLE_IDS.has(piece.item_id));
      if (unknownItem) throw new Error("配装码里有本工具不认识的装备（" + hex(unknownItem.item_id) + "），可能来自更新的游戏版本。请更新工具后再导入。");
      const unknownEffect = pieces.flatMap(piece => piece.effects).find(effect => effect.effect_id !== EMPTY_EFFECT && !effectNames.has(effect.effect_id));
      if (unknownEffect) throw new Error("配装码里有本工具不认识的词条（" + hex(unknownEffect.effect_id) + "），可能来自更新的游戏版本。请更新工具后再导入。");
      const { added, existing } = importEquipmentFavorites(pieces);
      setLoadoutCode("");
      setMessage(added
        ? "已导入 " + added + " 件装备到收藏" + (existing ? "，另有 " + existing + " 件已经在收藏里" : "") + "。可以点“全部加入清单”一次加入，或点一件装备在右侧调整后再加入。"
        : "这些装备已经都在收藏里了。");
    } catch (error) {
      setMessage(errorText(error, "equipment"));
    }
  };
  /** Queue every listed favorite using its saved fields. */
  const queueFavorites = (favorites: EquipmentFavorite[]) => {
    try {
      if (queue.length + favorites.length > ADD_LIMIT)
        throw new Error("待添加清单最多 " + ADD_LIMIT + " 件，现在还能加入 " + Math.max(0, ADD_LIMIT - queue.length) + " 件。请用搜索缩小范围，或先写入存档再继续。");
      const entries = favorites.map(favorite => {
        const effects = favorite.effects.map((effect, index) => ({ ...effect, index }))
          .filter(effect => effect.effect_id !== EMPTY_EFFECT);
        if (favorite.rarity > 5 || effects.some(effect => effect.effect_id > 0xffff))
          throw new Error(itemCatalog[String(favorite.item_id)]?.[0] + " 的数值无法写入存档，请点它在右侧检查。");
        const request: NewEquipmentRequest = {
          item_id: favorite.item_id,
          level: Math.max(1, favorite.level),
          plus: favorite.plus,
          rarity: favorite.rarity,
          ...(favorite.hell ? { hell: true, hell_skill: favorite.hell_skill } : {}),
          ...(pc30001 && !favorite.hell && favorite.rarity >= 5 && (favorite.enhanced_skill ?? 0) > 0 ? { enhanced_skill: favorite.enhanced_skill } : {}),
          effects: effects.map(effect => queuedEffect(effect.index, effect.effect_id, effect.value, effect.star)),
        };
        return { key: ++queueKey.current, request, modded: true };
      });
      if (plan) throw Error("请先写入或放弃当前修改计划。");
      setQueue([...queue, ...entries]);
      const omittedSkill = !pc30001 && favorites.some(favorite => (favorite.enhanced_skill ?? 0) > 0);
      setMessage("已把 " + entries.length + " 件装备加入待添加清单（魔改）。确认无误后点“生成修改计划”。" +
        (omittedSkill ? " 当前游戏版本不支持强化武技，加入清单时已省略收藏中的强化武技。" : ""));
    } catch (error) {
      setMessage(errorText(error, "equipment"));
    }
  };
  const quantityText = (stack?: CharacterItem) => (stack ? (stack.quantity == null ? "1" : String(stack.quantity)) : "—");

  const pinButton = (kind: "item", key: string, name: string, pinned: ReadonlySet<string>) => (
    <button type="button" className={"pin-toggle" + (pinned.has(key) ? " active" : "")} aria-pressed={pinned.has(key)}
      aria-label={(pinned.has(key) ? "取消收藏" : "收藏") + name} title={pinned.has(key) ? "取消收藏" : "收藏：总是排在最上面"}
      onClick={event => { event.stopPropagation(); togglePinned(kind, key); }}>
      <StarIcon filled={pinned.has(key)} />
    </button>
  );
  rowActions.current = {
    select: selectEquipment,
    favorite: entry => {
      if (equipmentDirty && entry.slot_index !== selected) { showDockNotice({ tone: "info", text: "右侧有未应用的修改，请先应用或放弃。" }); return; }
      const pending = staged(entry.slot_index);
      const base = entry.slot_index === selected && draft ? draft : pending?.draft ?? draftOf(entry);
      const nextModded = !!pending?.modded || base.set_bonus_plus_intent === "explicit_clear" || preferredModdedRef.current;
      if (entry.slot_index !== selected) resetSlotEditGuards();
      setSelected(entry.slot_index);
      setModded(nextModded);
      setNewItem(null);
      setDraft({
        ...base, favorite: !base.favorite, locked: base.favorite ? base.locked : true,
        set_bonus_plus_intent: nextModded ? base.set_bonus_plus_intent : setBonusPlusIntentOnModeChange(base.set_bonus_plus_intent, false),
      });
    },
  };
  const equipmentList = section === "edit" && tab === "equipment" && (
    <>
      <div className="character-filters">
        <div className="character-search">
          <input value={query} onChange={event => setQuery(event.target.value)} placeholder="搜索物品名称或词条" />
          <select value={verdictFilter} onChange={event => setVerdictFilter(event.target.value)} aria-label="判定">
            <option value="">全部判定</option>
            {VERDICT_ORDER.map(value => (
              <option key={value} value={value}>{VERDICT_LABEL[value]}（{verdictCounts[value] ?? 0}）</option>
            ))}
          </select>
          <label className="pinned-filter">
            <input type="checkbox" checked={equipmentPinnedOnly} onChange={event => setEquipmentPinnedOnly(event.target.checked)} />
            只看收藏
          </label>
          <span className="equipment-range">{filtered.length} / {character?.equipment.length ?? 0}</span>
          {pc30001 && character && (("save_id" in character && characterMatchesSave) || "process_id" in character) && (
            <EquipmentBatchBar key={"save_id" in character ? character.save_id + character.source_sha256 : character.process_id}
              source={"save_id" in character ? { save_id: character.save_id, source_sha256: character.source_sha256 } : { process_id: character.process_id }}
              disabled={busy || !!save?.plan || !!save?.uncertainOperationId || authority.reviewRequired || (character.mode === "live" && looksLikeTitlePlaceholder(character))}
              busy={setBusy}
              item={id => {
                const name = itemCatalog[String(id)]?.[0];
                return name ? localizeName(name) ?? name : localize("未知物品");
              }}
              catalogName={id => {
                const name = effectNames.get(id);
                return name ? localizeName(name) ?? name : undefined;
              }}
              effect={id => {
                const name = effectNames.get(id);
                return name ? localizeName(name) ?? name : localize("未知词条");
              }}
              select={slot => { const entry = character.equipment.find(row => row.slot_index === slot); if (entry) selectEquipment(entry); }}
              prepared={next => { setTitleConfirmed(false); setPlan({ gear: new Map(), plan_id: next.plan_id, preview: next.preview }); }}
              refresh={() => { invalidateLiveSnapshot(); void load("live"); }} />
          )}
          {character?.mode === "save" && saveId && (
            <EquipmentUnlockModal key={saveId} mode="save" saveId={saveId}
              disabled={busy || !characterMatchesSave || !!save?.plan || !!save?.uncertainOperationId}
              onBusy={setBusy}
              onPrepared={next => {
                setTitleConfirmed(false);
                setPlan({ gear: new Map(), plan_id: next.plan_id, preview: next.preview });
              }} />
          )}
          {character?.mode === "live" && "process_id" in character && (
            <EquipmentUnlockModal key={character.process_id} mode="live" processId={character.process_id}
              backupPath={save?.selected?.path} backupBusy={!!save?.busy}
              disabled={busy || authority.reviewRequired || looksLikeTitlePlaceholder(character)}
              onBusy={setBusy} onSnapshotChanged={() => {
                invalidateLiveSnapshot();
                void load("live");
              }} />
          )}
          <button type="button" className="loadout-copy" data-action="copy-worn-loadout"
            disabled={!character?.equipment.some(entry => entry.worn)}
            title={copyHint("把当前穿戴中的全部装备复制成一段配装码，可以发给别人导入")} aria-keyshortcuts="Shift+Enter"
            onClick={event => copyLoadout(character!.equipment.filter(entry => entry.worn), "当前穿戴", event.shiftKey)}>复制穿戴配装码</button>
        </div>
      </div>
      <div className="character-table-wrap" ref={tableWrap}>
      <table className="equipment-table character-table">
        <thead>
          <tr><th>物品</th><th>类别</th>{sortHeader("level", "等级")}{sortHeader("rarity", "稀有度")}<th>判定</th><th className="pin-column"><span className="visually-hidden">收藏</span></th></tr>
        </thead>
        <tbody>
          {filtered.map(entry => <InventoryRow key={entry.slot_index} entry={entry} selected={entry.slot_index === selected}
            dirty={entry.slot_index === selected && equipmentDirty} staged={!!staged(entry.slot_index)} locale={locale} showIds={showIds} render={() => {
            const facets = facetsOf(entry.item_id, entry.type_class);
            const effects = entry.effects.filter(effect => effect.effect_id !== EMPTY_EFFECT).map(effect => effectText(effect.effect_id)).join(listSeparator());
            return (
              <tr key={entry.slot_index} data-row={"equipment-" + entry.slot_index}
                className={entry.slot_index === selected ? "selected" : ""} onClick={() => rowActions.current?.select(entry)}>
                <td className="character-item-cell">
                  <span className="character-item-name">
                    {itemLabel(entry.item_id)}
                    {entry.hell ? <span className="character-hell">地狱</span> : null}
                    {entry.worn ? <span className="character-worn" title="正在装备中，不能移除">装备中</span> : null}
                    {staged(entry.slot_index) && <span className="character-dirty">已加入计划</span>}
                    {entry.slot_index === selected && equipmentDirty ? <span className="character-dirty" title="右侧有未应用的修改">未应用</span> : null}
                    {showIds ? <small> #{entry.slot_index}</small> : null}
                  </span>
                  <span className="character-item-effects" title={effects}>{renderColoredEffectList(entry.effects)}</span>
                </td>
                <td className="character-kind">{[facets.type || facets.major, facets.school].filter(Boolean).join(" · ")}</td>
                <td className="character-num">{entry.level}{entry.plus ? <small> +{entry.plus}</small> : null}</td>
                <td className={"character-num item-tone rarity-" + entry.rarity}><RarityMark rarity={entry.rarity} /></td>
                <td>{verdictCell(entry, false, true)}</td>
                <td className="pin-column">
                  {entry.locked ? <LockMark /> : null}
                  <button type="button" className={"pin-toggle" + (entry.favorite ? " active" : "")} aria-pressed={!!entry.favorite}
                    aria-label={(entry.favorite ? "移出喜好项目" : "加入喜好项目") + itemText(entry.item_id)}
                    title={entry.favorite ? "游戏里的喜好项目。点一下在右侧草稿里移出（保护保留）" : "在右侧草稿里加入游戏的喜好项目，同时加上保护"}
                    onClick={event => {
                      event.stopPropagation();
                      rowActions.current?.favorite(entry);
                    }}>
                    <StarIcon filled={!!entry.favorite} />
                  </button>
                </td>
              </tr>
            );
          }} />)}
        </tbody>
      </table>
      </div>
    </>
  );

  const itemList = section !== "edit" || tab !== "items" ? null : character?.items == null ? (
    <p className="character-empty">道具区域没有通过布局校验，暂时无法读取。装备和精华不受影响。</p>
  ) : (
    <>
      <div className="character-filters">
        <div className="character-search">
          <input value={itemQuery} onChange={event => setItemQuery(event.target.value)} placeholder="搜索道具名称" />
          <label className="pinned-filter">
            <input type="checkbox" checked={itemPinnedOnly} onChange={event => setItemPinnedOnly(event.target.checked)} />
            只看收藏
          </label>
          <span className="equipment-range">{filteredItems.length} / {itemRows.length}</span>
        </div>
      </div>
      <div className="character-table-wrap" ref={tableWrap}>
      <table className="equipment-table character-table">
        <thead>
          <tr><th>道具</th><th>类别</th><th>持有</th><th>仓库</th><th className="pin-column"><span className="visually-hidden">收藏</span></th></tr>
        </thead>
        <tbody>
          {filteredItems.map(entry => {
            const [a, b] = itemGroups(entry.item_id, null);
            return (
              <tr key={entry.item_id} data-row={"items-" + entry.item_id}
                className={entry.item_id === selectedItem ? "selected" : ""} onClick={() => selectItem(entry)}>
                <td className="character-item-name">{itemLabel(entry.item_id)}</td>
                <td className="character-kind">{SINGLE_KIND_MAJORS.has(a) ? a : b || a}</td>
                <td className="character-num">{quantityText(entry.held)}</td>
                <td className="character-num">{quantityText(entry.storage)}</td>
                <td className="pin-column">{pinButton("item", String(entry.item_id), itemText(entry.item_id), pinnedItems)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      </div>
    </>
  );

  const shownFavorites = equipmentFavorites
    .filter(favorite => !addQuery.trim() || (itemCatalog[String(favorite.item_id)]?.[0] ?? "").includes(addQuery.trim()));
  const addList = section === "add" && mode === "save" && (
    <>
      <div className="character-filters">
        <div className="character-search">
          <input value={addQuery} onChange={event => setAddQuery(event.target.value)} placeholder="搜索装备名称，例如 八尺琼勾玉" />
          <span className="equipment-range">{showsFavorites ? shownFavorites.length : addCandidates.length} 件</span>
        </div>
      </div>
      {showsFavorites && (
        <div className="loadout-import">
          <input value={loadoutCode} onChange={event => setLoadoutCode(event.target.value)} data-field="loadout-code"
            onKeyDown={event => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing && event.nativeEvent.keyCode !== 229) importLoadout();
            }}
            placeholder="粘贴配装码（N3E 开头）" aria-label="配装码" />
          <button type="button" data-action="import-loadout" disabled={!loadoutCode.trim()} onClick={importLoadout}>导入</button>
          <button type="button" data-action="copy-favorites-loadout" disabled={!equipmentFavorites.length}
            title={copyHint("把收藏里的全部装备复制成一段配装码")} aria-keyshortcuts="Shift+Enter"
            onClick={event => copyLoadout(equipmentFavorites, "全部收藏", event.shiftKey)}>复制全部收藏</button>
          <button type="button" data-action="queue-favorites" disabled={!shownFavorites.length || busy}
            title="把下面列出的收藏装备全部以魔改方式加入待添加清单"
            onClick={() => queueFavorites(shownFavorites)}>全部加入清单</button>
        </div>
      )}
      {showsFavorites ? (
      <div className="character-table-wrap" ref={tableWrap}>
        <table className="equipment-table character-table">
          <thead>
            <tr><th>收藏的装备</th><th>等级</th><th>稀有度</th><th></th></tr>
          </thead>
          <tbody>
            {shownFavorites.map(favorite => (
              <tr key={favorite.key} className={newItem && favoriteKey(newItem) === favorite.key ? "selected" : ""} onClick={() => chooseFavorite(favorite)}>
                <td className="character-item-cell">
                  <span className="character-item-name">{itemLabel(favorite.item_id)}{favorite.hell ? <span className="character-hell">地狱</span> : null}</span>
                  <span className="character-item-effects" title={favorite.effects.filter(effect => effect.effect_id !== EMPTY_EFFECT).map(effect => effectText(effect.effect_id)).join(listSeparator())}>{renderColoredEffectList(favorite.effects)}</span>
                </td>
                <td className="character-num">{favorite.level}{favorite.plus ? <small> +{favorite.plus}</small> : null}</td>
                <td className={"character-num item-tone rarity-" + favorite.rarity}><RarityMark rarity={favorite.rarity} /></td>
                <td className="favorite-actions"><button type="button" className="loadout-copy-one" aria-label="复制配装码" title={copyHint("复制这件装备的配装码")} aria-keyshortcuts="Shift+Enter"
                  onClick={event => { event.stopPropagation(); void copyLoadout([favorite], "这件装备", event.shiftKey); }}>码</button><button type="button" className="character-queue-remove" aria-label="移除收藏"
                  onClick={event => { event.stopPropagation(); removeEquipmentFavorite(favorite.key); }}>×</button></td>
              </tr>
            ))}
          </tbody>
        </table>
        {equipmentFavorites.length === 0 && <p className="character-empty">在“修改已有物品”里选中一件装备，点名称旁的 ☆ 即可收藏；也可以在上面粘贴别人分享的配装码。收藏的装备可以在这里添加到任何角色。</p>}
      </div>
      ) : (
      <div className="character-table-wrap" ref={tableWrap}>
        <table className="equipment-table character-table">
          <thead>
            <tr><th>装备</th><th>类别</th></tr>
          </thead>
          <tbody>
            {addCandidates.map(item => (
              <tr key={item.id} data-row={"add-" + item.id}
                className={newItem?.item_id === item.id ? "selected" : ""} onClick={() => chooseNewItem(item.id)}>
                <td className="character-item-name">{nameLabel(item.name)}{showIds ? <small> {hex(item.id)}</small> : null}</td>
                <td className="character-kind">{[item.type || item.major, item.school].filter(Boolean).join(" · ")}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {addCandidates.length === 0 && <p className="character-empty">没有匹配的装备</p>}
      </div>
      )}
    </>
  );

  const addHint = (
    <p className="character-empty">
      在左侧列表中点选要添加的装备。“合法”按游戏发放物品的规则生成，不包含敌人或地区掉落加成：选等级、稀有度和周目，挑想要的词条后查找，再选一个结果；“魔改”可以随意填写词条和数值。设置好后加入待添加清单，可以一次添加多件。
    </p>
  );

  /** The waiting list and the button that turns it into one plan. */
  const queuePanel = queue.length ? (
    <section className="character-plan character-queue">
      <h3>待添加清单（{queue.length} / {ADD_LIMIT}）</h3>
      <ul className="character-plan-lines">
        {queue.map(entry => (
          <li key={entry.key} data-equipment-request={JSON.stringify(entry.request)}
            data-seeded-candidate={entry.candidate ? JSON.stringify(entry.candidate) : undefined}>
            {itemLabel(entry.request.item_id)}（Lv.{entry.request.level}，稀有度 {entry.request.rarity}
            {entry.request.hell ? "，地狱武器" : ""}
            {entry.request.seed != null ? "，第 " + entry.request.difficulty + " 周目生成" : ""}）
            {entry.request.hell ? <span> 地狱武技：{skillText(entry.request.hell_skill ?? 0)}</span> : null}
            {!entry.request.hell && (entry.request.enhanced_skill ?? 0) > 0 ? <span> 强化武技：{skillText(entry.request.enhanced_skill ?? 0)}</span> : null}
            {entry.modded ? <span className="character-unnatural">魔改</span> : <span className="character-muted">合法</span>}
            <button type="button" className="character-queue-remove" aria-label="从清单移除"
              onClick={() => setQueue(queue.filter(other => other.key !== entry.key))} disabled={busy || !!plan}>×</button>
          </li>
        ))}
      </ul>
      {staleQueue(save) && <p role="alert">清单中有其他存档的装备，或存档重新读取前加入的装备。请移除并重新核对。</p>}
      <button className="primary" onClick={planQueue} disabled={busy || !!plan || !!save?.busy || staleQueue(save)}>生成修改计划</button>
      <button onClick={() => setQueue([])} disabled={busy || !!plan}>清空</button>
    </section>
  ) : null;

  const seedSummary = !seedResult
    ? ""
    : seedResult.empty === seedResult.seeds
      ? "按现在的设置，这件装备在稀有度 " + seedResult.rarity + " 时无法生成有效装备：全部 " + seedResult.seeds + " 个种子得到的都是空装备。请换一个稀有度。"
      : seedResult.matches === 0
        ? "按现在的设置没有匹配：第 " + seedResult.difficulty + " 周目、稀有度 " + seedResult.rarity + " 时，没有任何种子能让这件装备同时带有所选的词条。可以减少词条，或换稀有度、周目后再查找。"
        : wanted.length
          ? localizeFormat("全部 {seeds} 个种子中，有 {matches} 个（{share}）同时带有所选词条。下面按随机词条的数值高低和星级列出前 {shown} 个，点选一个后加入清单。",
              { seeds: seedResult.seeds, matches: seedResult.matches, share: percent(seedResult.matches / seedResult.seeds), shown: seedResult.outcomes.length })
          : localizeFormat("按现在的设置，这件装备有 {matches} 种种子结果。下面按随机词条的数值高低和星级列出前 {shown} 个，点选一个后加入清单。",
              { matches: seedResult.matches, shown: seedResult.outcomes.length });
  const handleQuickTier = (nextRarity: 5, nextDropMask: DropMask) => {
    setDropMask(nextDropMask);
    if (!draft) return;
    const intent = pc30001
      ? setBonusPlusIntentOnRarityChange(draft.set_bonus_plus_intent, nextRarity)
      : draft.set_bonus_plus_intent;
    setDraft({ ...draft, rarity: String(nextRarity), set_bonus_plus_intent: intent });
  };
  const renderTierUnlockHint = (provide: () => Candidate[]) => {
    if (!pc30001) return undefined;
    return (searchQuery: string) => {
      const currentIds = new Set(provide().map(candidate => candidate.id));
      const hint = findHigherTierHint(searchQuery, currentIds, rarity, dropMask, catalogEffects,tierSnapshots);
      return hint ? <PickerUnlockHint hint={hint} disabled={busy} onQuickTier={handleQuickTier} /> : null;
    };
  };
  const seedPanel = seedMode && (
    <div className="seed-panel" data-seed-phase={currentSeedState?.phase ?? "idle"} aria-busy={currentSeedState?.phase === "searching"}>
      {templateNeedsSkillState && !Array.isArray(admittedSkills) ? (
        <p className="equipment-notes">没有从存档里读到技能状态，暂无法按词条查找这件饰品。可以重新读取存档，或切换到“魔改”添加。</p>
      ) : !generation ? (
        <p className="character-remove-note">没有从存档里读到周目和进度，不能按游戏规则生成。请点“重新读取”后再试；仍然不行的话，可以改用“魔改”添加。</p>
      ) : null}
      {pc30001 && (
        <TierGuidanceStrip rarity={rarity} dropMask={dropMask} disabled={busy} onQuickTier={handleQuickTier} />
      )}
      {seedSearchSupported && <div className="seed-want">
        <span className="seed-want-label">想要的词条（可不选，最多 7 个）</span>
        <div className="seed-want-chips">
          {wanted.map(entry => {
            const wantRarity = scrollEffectRarity(entry.ids[0]);
            return (
              <span
                key={entry.key}
                className="seed-chip affix-chip"
                data-affix-tier={wantRarity ? String(wantRarity.tier) : undefined}
              >
                {wantRarity && <span className="scroll-effect-rarity" data-color={wantRarity.color} aria-hidden="true" />}
                {entry.original ? wantedLabel(entry.original,adoptedRows,selectedOutcome?.effects) : pickerLabel(wantOptions.get(entry.key)?.candidate ?? { id: entry.ids[0] },candidateLabel,pickerScope(wantScope,candidateLabel,locale),showIds,activeValueContext).text}
                <button type="button" aria-label="移除" onClick={() => setWanted(wanted.filter(other => other.key !== entry.key))}>×</button>
              </span>
            );
          })}
          {wanted.length < 7 ? (
            <EffectPicker value="" candidates={wantScope} provideCandidates={wantCandidates} showIds={showIds} valueContext={activeValueContext} label={candidateLabel} onPick={pickWanted} accessibleName="点这里添加想要的词条" placeholder="点这里添加想要的词条" unlockHint={renderTierUnlockHint(wantCandidates)} />
          ) : null}
        </div>
      </div>}
      <div className="character-actions">
        <button className="primary" data-action="find-equipment-seeds" onClick={() => void findSeeds()}
          disabled={busy || currentSeedState?.phase === "searching" || !generation || !seedSearchSupported}>查找</button>
        {seedResult ? (
          <button data-action="queue-equipment-seed" onClick={addSeeded} disabled={busy || !selectedOutcome || !validSeedSkill || weaponDraftBlocked || !!fromUniversal&&!seedSearchSupported}>加入待添加清单</button>
        ) : null}
      </div>
      {currentSeedState?.phase === "error" ? <p className="character-remove-note" role="alert">{currentSeedState.message}</p> : null}
      {seedResult ? <p className="seed-summary">{fromUniversal?localize("已核对所选种子，搜索可能尚未完成。"):seedSummary}</p> : null}
      {seedResult?.outcomes.length ? (
        <div className="seed-results-box">
          <div className="seed-results-header">
            <span>{fromUniversal?localize("已选种子"):localizeFormat("匹配种子数 {matches} / {seeds}（点击下方种子卡片即可选中）", { matches: seedResult.matches, seeds: seedResult.seeds })}</span>
          </div>
          <ul className="seed-outcomes" role="listbox" aria-label="生成结果">
            {seedResult.outcomes.map(outcome => {
              const outcomeSetPlus = (outcome as Pc3SetBonusPlusField).set_bonus_plus;
              const outcomeHasSet = outcome.effects.some(effect => effect.role === "set");
              const showOutcomeSetPlus = typeof outcomeSetPlus === "boolean" && (outcomeSetPlus || setPlusEligible);
              return (
              <li key={outcome.candidate_digest}>
                <button type="button" role="option" aria-selected={selectedOutcome?.candidate_digest === outcome.candidate_digest}
                  data-candidate-digest={outcome.candidate_digest}
                  className={selectedOutcome?.candidate_digest === outcome.candidate_digest ? "chosen" : ""}
                  onClick={() => dispatchSeed({ type: "select", identity: seedSearchIdentity, candidateDigest: outcome.candidate_digest })}>
                  {outcome.effects.map((effect, index) => {
                    const effectTier = scrollEffectRarity(effect.effect_id);
                    return (
                    <span
                      key={index}
                      className={"seed-effect affix-rarity-ink" + (wanted.some(entry => entry.ids.includes(effect.effect_id)) ? " wanted" : "")}
                      data-affix-tier={effectTier ? String(effectTier.tier) : undefined}
                    >
                      {effectTier && <span className="scroll-effect-rarity" data-color={effectTier.color} aria-hidden="true" />}
                      {effect.star ? "✦ " : ""}{effectText(effect.effect_id)}
                      {effect.role === "set"
                        ? (showOutcomeSetPlus ? <small> · {setBonusPlusStatus(outcomeSetPlus === true)}</small> : null)
                        : effect.role === "grace" ? null : <small> {effect.value}</small>}
                    </span>
                    );
                  })}
                  {!outcomeHasSet && showOutcomeSetPlus &&
                    <small className="seed-id">{setBonusPlusStatus(outcomeSetPlus === true)}</small>}
                  {showIds ? <small className="seed-id">种子 {hex(outcome.seed)}</small> : null}
                </button>
              </li>
              );
            })}
          </ul>
        </div>
      ) : null}
    </div>
  );

  const dockNoticeBanner = dockNotice ? (
    <div className={`dock-notice dock-notice-${dockNotice.tone}`} role={dockNotice.tone === "error" ? "alert" : "status"}>
      <span className="dock-notice-icon" aria-hidden="true">{dockNotice.tone === "success" ? "✓" : dockNotice.tone === "error" ? "!" : "i"}</span>
      <span className="dock-notice-text">{dockNotice.text}</span>
      <button type="button" className="dock-notice-dismiss" aria-label="关闭" onClick={clearDockNotice}>×</button>
    </div>
  ) : null;

  const equipmentDetail = (section === "add" ? mode === "live" : tab !== "equipment") ? null : adding && !newItem ? addHint : row && draft ? (
    <div className={"character-detail item-tone rarity-" + (rarity ?? row.rarity)}>
      <div className="character-detail-head">
        <h3>
          {itemLabel(row.item_id)}
          <span className="character-level">{levelText(row.level, row.plus)}</span>
          {adding ? <span className="character-new">新增</span> : null}
          {row.hell ? <span className="character-hell">地狱</span> : null}
          {row.worn ? <span className="character-worn" title="正在装备中，不能移除">装备中</span> : null}
          {adding ? null : (() => {
            const saved = equipmentFavorites.some(favorite => favorite.key === favoriteKey(row));
            return (
              <button type="button" className="favorite-button equipment-favorite" aria-pressed={saved}
                aria-label={saved ? "取消收藏装备" : "收藏装备"} title={saved ? "取消收藏装备" : "收藏装备"}
                onClick={() => { try { setMessage(toggleEquipmentFavorite(row) ? "已收藏。可以在“添加新装备”的“收藏”里把它添加到任何角色。" : "已取消收藏。"); } catch (error) { setMessage(errorText(error, "equipment")); } }}>
                <StarIcon filled={saved} />
              </button>
            );
          })()}
          {adding ? null : (
            <button type="button" className="loadout-copy-one" data-action="copy-equipment-code"
              title={copyHint("复制这件装备的配装码（按存档里的数值，不含右侧未应用的修改）")} aria-keyshortcuts="Shift+Enter"
              onClick={event => void copyLoadout([row], "这件装备", event.shiftKey)}>复制配装码</button>
          )}
        </h3>
        {adding ? null : <span className={"character-draft-state" + (equipmentDirty ? " changed" : "")}
          data-draft-state={equipmentDirty ? "changed" : "unchanged"}>{equipmentDirty ? "有未应用的修改" : "尚未修改"}</span>}
        {adding ? null : verdictCell(row, true)}
        <div className="character-edit-modes" role="tablist">
          <button className={!modded ? "active" : ""} onClick={() => changeEquipmentMode(false)}>{adding ? "合法" : "合法修改"}</button>
          <button className={modded ? "active" : ""} onClick={() => changeEquipmentMode(true)}>魔改</button>
        </div>
        <RarityMark rarity={rarity ?? row.rarity} />
      </div>
      {!adding && mode === "save" && pc30001 && characterMatchesSave && character && "save_id" in character &&
        (row as GraceCharacterEquipment).grace_candidate === true && (
          <GraceSeeker
            key={[character.save_id, character.source_sha256, row.slot_index].join(":")}
            row={row as GraceCharacterEquipment}
            title={itemLabel(row.item_id)}
            busy={busy}
            effectText={effectText}
            saveId={character.save_id}
            digest={character.source_sha256}
          />
        )}
      <p className="equipment-notes">
        {pc30001 && modded ? "魔改允许自定义词条和数值，结果可能无法自然获得。" : modded
          ? "魔改：任何词条、任何数值都可以填写，不受游戏生成规则约束，结果可能无法自然获得。同名词条后面的〔〕注明它会出现在哪类装备的哪种位置，以及它的数值（稀有度 4、等级 180 时）；“非装备掉落”表示掉落的装备上不会出现。"
          : adding
            ? "合法：按游戏发放物品的规则生成，不包含敌人或地区掉落加成。选好词条后搜索全部 65536 个种子；“无匹配”仅表示当前周目、进度和稀有度下没有符合条件的结果。选中的装备会按种子生成后写入存档。"
            : "合法修改：每个位置只列出这件装备能自然出现的词条，数值填在合法范围内。"}
      </p>
      {adding && rules && !rules.known ? (
        <p className="character-remove-note">这件物品不在游戏的装备表里，不能添加。请换一件（名字相同的物品可能有多个，其中一个是书籍或关键道具）。</p>
      ) : null}
      <div className="character-fields">
        {FIELD_LABEL.filter(([key]) => !adding || key === "level" || key === "plus" || key === "rarity").map(([key, label]) => {
          const field = key as Pc3BoundField;
          const bounds = pc30001 ? pc3LegalRange(field, rarity ?? 0, rules?.familiarity_cap) : null;
          const value = draftBounds?.[field];
          const outsideLegalRange = bounds && value != null && (value < bounds.min || value > bounds.max);
          const conflictKey = field === "level_before_forge" ? null : field;
          const fieldConflict = conflictKey ? headerConflicts[conflictKey] : false;
          const fieldReasons = conflictKey ? headerConflicts[`${conflictKey}Reasons` as const] : [];
          return <label
            key={key}
            className={fieldConflict ? "field-conflict" : undefined}
            data-conflict={fieldConflict ? "true" : undefined}
            data-field-name={field}
            title={fieldConflict && fieldReasons.length ? fieldReasons.join("\n") : undefined}
          >
            <span>{label}</span>
            <input inputMode={field === "familiarity" ? "decimal" : "numeric"} value={draft[field]} onChange={event => {
              const value = event.target.value;
              const newRarity = key === "rarity" ? parseAmount(value, 255) : null;
              const clearEnhanced = pc30001 && newRarity !== null && newRarity < 5 && draft.enhanced_skill > 0;
              if (clearEnhanced) setEnhancedClearReason("rarity");
              const intent = pc30001 && key === "rarity"
                ? setBonusPlusIntentOnRarityChange(draft.set_bonus_plus_intent, newRarity)
                : draft.set_bonus_plus_intent;
              setDraft({ ...draft, [key]: value, set_bonus_plus_intent: intent, ...(clearEnhanced ? { enhanced_skill: 0 } : {}) });
            }} />
            {pc30001 && <small className="character-muted">{field === "familiarity"
              ? bounds ? localizeFormat("合法上限：{max}", { max: familiarityText(bounds.max) }) : "合法上限待确认"
              : PC3_RANGE_LABELS[field]}</small>}
            {fieldConflict && fieldReasons.length > 0 && conflictKey !== "rarity" && (
              <small className="field-conflict-note" role="alert">{fieldReasons[0]}</small>
            )}
            {pc30001 && outsideLegalRange && !fieldConflict && <small className="character-remove-note">
              {modded && !adding ? PC3_OUT_OF_RANGE : "超出合法范围"}
            </small>}
          </label>;
        })}
        {seedMode && seedSearchSupported && generation ? (
          <label>
            <span>周目</span>
            <select value={difficulty ?? generation.difficulty} onChange={event => setDifficulty(Number(event.target.value))}>
              {generation.difficulties.map(entry => (
                <option key={entry.difficulty} value={entry.difficulty}>
                  {localize(journeyLabel(entry.difficulty))}{entry.difficulty === generation.difficulty ? localize("（当前）") : ""}
                </option>
              ))}
            </select>
          </label>
        ) : null}
      </div>
      {pc30001 && (
        <div className="character-drop-row">
          <DropMode
            value={dropMask}
            onChange={setDropMask}
            disabled={busy}
            conflict={headerConflicts.dropRule}
            conflictReason={headerConflicts.dropRuleReasons[0]}
            showReason={false}
          />
        </div>
      )}
      {(() => {
        const hasSetRowRendered = !seedMode && matchingSet && (setPlusEligible || storedSetPlus);
        const showFallbackSetPlus = pc30001 && !rules?.soul_core && !hasSetRowRendered && (
          (storedSetPlus || setPlusIntent === "explicit_enable")
          || setPlusDowngraded
          || headerConflicts.setBonusPlus
        );
        if (!showFallbackSetPlus) return null;
        return (
          <div
            className={"character-set-plus-slot character-set-plus-fallback" + (headerConflicts.setBonusPlus ? " field-conflict" : "")}
            data-conflict={headerConflicts.setBonusPlus ? "true" : undefined}
            title={headerConflicts.setBonusPlus ? headerConflicts.setBonusPlusReasons.join("\n") : undefined}
          >
            {!adding && (storedSetPlus || setPlusIntent === "explicit_enable") ? (
              <label className="character-toggle">
                <input type="checkbox" checked={setPlusControl.checked} disabled />
                {setBonusPlusStatus(setPlusControl.checked)}
              </label>
            ) : null}
            {!setPlusDowngraded && (!rulesResolved || !matchingSet) && <small role="alert">{localize("套装+ 待确认")}</small>}
            {eligibility === "unavailable" && <button type="button" disabled={busy} onClick={() => setRuleRetry(n => n + 1)}>{localize("重试")}</button>}
            {setPlusIntent === "explicit_enable" && <button type="button" disabled={busy} onClick={() => setDraft({ ...draft, set_bonus_plus_intent: "inherit_stored" })}>{localize("撤销")}</button>}
            {setPlusDowngraded && row.set_bonus_plus && <span className="character-muted">套装+ 将清除</span>}
            {headerConflicts.setBonusPlus && headerConflicts.setBonusPlusReasons[0] && (
              <small className="field-conflict-note" role="alert">{headerConflicts.setBonusPlusReasons[0]}</small>
            )}
          </div>
        );
      })()}
      {(() => {
        if (headerSummaryReasons.length === 0) return null;
        const summaryQuickAction = rowConflictStates.find(state => state.quickAction)?.quickAction;
        return (
          <div className="header-conflict-summary" role="alert">
            <span className="header-conflict-summary-text">{headerSummaryReasons[0]}</span>
            {summaryQuickAction && !modded && (
              <button
                type="button"
                className="tier-quick-chip"
                data-header-quick-tier={`R${summaryQuickAction.rarity}-${summaryQuickAction.dropMask}`}
                disabled={busy}
                onClick={() => handleQuickTier(summaryQuickAction.rarity, summaryQuickAction.dropMask)}
              >
                {localize(summaryQuickAction.label)}
              </button>
            )}
          </div>
        );
      })()}
      {!adding && (
        <div className="character-marks">
          <label className="character-toggle">
            <input type="checkbox" checked={draft.locked} onChange={event => setDraft({ ...draft, locked: event.target.checked })} />
            保护（游戏里不能卖掉或丢弃）
          </label>
          <label className="character-toggle">
            <input type="checkbox" checked={draft.favorite}
              onChange={event => setDraft({ ...draft, favorite: event.target.checked, locked: event.target.checked ? true : draft.locked })} />
            喜好项目（加入时同时保护，和游戏一致）
          </label>
        </div>
      )}
      {(() => {
        const [itemMajor, , subtype] = itemGroups(row.item_id, row.type_class);
        const melee = itemMajor === "武器" && !["弓", "火枪", "大炮", ""].includes(subtype);
        const enhancedList: readonly EnhancedSkillEntry[] = (rules as EnhancedRulesFields | null)?.enhanced_skills ?? [];
        const targetRarity = parseAmount(draft.rarity, 255) ?? 0;
        const canEnhanceProspective = canEditEnhancedSkill({ pc3: pc30001, hell: false, rarity: targetRarity, enhancedSkills: enhancedList });
        const showWeaponRow = seedMode
          ? !!(rules?.hell_capable || draft.hell || canEnhanceProspective || draft.enhanced_skill > 0 || enhancedClearReason)
          : !!(itemMajor === "武器" || rules?.hell_capable || draft.hell || canEnhanceProspective || draft.enhanced_skill > 0 || enhancedClearReason);
        if (!showWeaponRow) return null;
        const activeHellSkills = seedMode ? seedSkills : (rules?.hell_skills ?? []);
        const canEnableHell = !!rules?.hell_capable || (modded && !seedMode);
        const hellDisabledReason = !canEnableHell
          ? (!rules?.known ? "这件装备当前无法选择地狱武器或强化武技" : "这件装备不会自然成为地狱武器，只能在魔改模式下切换。")
          : undefined;
        const enhancedDisabledReason = !pc30001
          ? undefined
          : !canEnhanceProspective && draft.enhanced_skill === 0
            ? (melee && targetRarity === 4
              ? "普通近战武器达到稀有度 5 后可选择强化武技。"
              : "只有非地狱的稀有度 5 近战武器可携带强化武技。")
            : undefined;
        const transitionNotice = enhancedClearReason === "hell"
          ? "转换为地狱武器后，强化武技已从草稿中清除。"
          : enhancedClearReason === "rarity"
            ? "稀有度降到 5 以下后，强化武技已从草稿中清除。"
            : !seedMode && draft.hell && !row.hell
              ? "切换后第一个位置变为地狱词条，请在下方选择。"
              : seedMode && canEnhanceProspective && weaponDraft.kind === "enhanced"
                ? "种子搜索只筛选词条。所选强化武技会应用到生成的神宝普通近战武器。"
                : "";
        return (
          <WeaponSkillRow
            draft={weaponDraft}
            hellSkills={activeHellSkills}
            enhancedSkills={enhancedList}
            skillText={skillText}
            disabled={busy}
            hellDisabledReason={hellDisabledReason}
            enhancedDisabledReason={pc30001 ? enhancedDisabledReason : "只有非地狱的稀有度 5 近战武器可携带强化武技。"}
            seedMode={seedMode}
            statusNote={transitionNotice}
            statusTone={enhancedClearReason ? "warn" : "muted"}
            onModeChange={target => {
              const next = transitionWeaponMode({
                target,
                currentHell: draft.hell,
                currentHellSkill: draft.hell_skill,
                currentEnhancedSkill: draft.enhanced_skill,
                hellSkills: activeHellSkills,
                enhancedSkills: enhancedList,
                pc3: pc30001,
                rarity: targetRarity,
                seedMode,
                canEnableHell,
              });
              if (!next) return;
              if (next.clearedEnhancedReason) setEnhancedClearReason(next.clearedEnhancedReason);
              else if (next.mode === "enhanced") setEnhancedClearReason(null);
              setWeaponPending(next.pending);
              setDraft({
                ...draft,
                hell: next.hell,
                hell_skill: next.hellSkill,
                enhanced_skill: next.enhancedSkill,
              });
            }}
            onHellSkillChange={skill => {
              setWeaponPending(null);
              setDraft({ ...draft, hell: true, hell_skill: skill, enhanced_skill: 0 });
            }}
            onEnhancedSkillChange={skill => {
              setEnhancedClearReason(null);
              setWeaponPending(null);
              if (skill === null || skill === 0) {
                setDraft({ ...draft, hell: false, hell_skill: 0, enhanced_skill: 0 });
              } else {
                setDraft({ ...draft, hell: false, hell_skill: 0, enhanced_skill: skill });
              }
            }}
            onClearUnsupported={() => {
              setEnhancedClearReason(null);
              setWeaponPending(null);
              setDraft(draft.enhanced_skill > 0 ? { ...draft, enhanced_skill: 0 }
                : { ...draft, hell: false, hell_skill: 0, enhanced_skill: 0 });
            }}
          />
        );
      })()}
      {seedMode ? seedPanel : <>
      {pc30001 && !modded && (
        <TierGuidanceStrip rarity={rarity} dropMask={dropMask} disabled={busy} onQuickTier={handleQuickTier} />
      )}
      <table className="equipment-effects character-effects">
        <thead><tr><th>位置</th><th>词条</th><th>数值</th><th>合法范围</th></tr></thead>
        <tbody>
          {draft.effects.map((effect, index) => {
            const role = effectiveRoles?.[index];
            const slotValState = slotValueStates[index];
            const legal = slotValState?.kind === "ready" ? slotValState.entries.values : [];
            const chosen = legal.find(entry => String(entry.value) === effect.value.trim());
            const top = best(index);
            const id = parseEffectId(effect.id);
            const policy = valuePolicyFor(id);
            const showSetPlus = !policy.isEmpty && matchingSetRow(role, id, rules?.set_effect) && pc30001 && !rules?.soul_core && (setPlusEligible || storedSetPlus);
            const isSmithGraceSlot = !policy.isEmpty && (
              (pc30001 && role === "grace" && isBlacksmithOnlyGrace(id, rules))
              || Boolean(pc30001 && id === row?.effects[index]?.effect_id && rarity === row?.rarity
                && draft.hell === (row?.hell ?? false) && (row?.audit as (typeof row.audit & { info?: Finding[] }) | undefined)?.info?.some(
                finding => finding.code === "blacksmith_temperable_grace" && finding.slot === index,
              ))
            );
            const rollMismatch = rollRepair(row.audit, index, row.effects[index]?.effect_id, id, effect.value, effect.roll, legal);
            const slotReady = canUseMaxValue(slotValState);
            const effectiveStar = row && id !== null && id !== EMPTY_EFFECT
              ? markerOf(row, draft, index, keepsMarker(index), lookupInstalledStar(id, installedStarMap))
              : undefined;
            const slotCandidates = () => candidatesFor(index);
            const conflict = rowConflictStates[index];
            const hasRowConflict = !!(conflict?.effectConflict || conflict?.valueConflict);
            return (
              <tr
                key={index}
                className={hasRowConflict ? "character-effect-row-conflict" : undefined}
                data-conflict={hasRowConflict ? "true" : undefined}
              >
                <td>{role ? ROLE_LABEL[role] ?? role : "—"}</td>
                <td className={conflict?.effectConflict ? "is-conflict" : undefined} data-conflict={conflict?.effectConflict ? "true" : undefined}>
                  <EffectPicker value={effect.id} showIds={showIds} star={effectiveStar} indexedScope={modded ? allIndex : scopeFor(index).index} candidates={modded ? ALL_EFFECTS : scopeFor(index).rows} overrides={modded ? scopeFor(index).byId : undefined} provideCandidates={slotCandidates} valueContext={{ ...activeValueContext, appliedId: slotFamiliarityActive(index) ? row.effects[index]?.effect_id : undefined }} label={candidateLabel} accessibleName={localize("词条") + " " + (index + 1)} onPick={candidate => pickEffect(index, candidate)} unlockHint={!modded && !tierSnapshots.length ? renderTierUnlockHint(slotCandidates) : undefined} />
                  {pc30001 && modded && id !== null && id !== EMPTY_EFFECT && (
                    <span className="character-star-repair">
                      <button
                        type="button"
                        data-action="repair-star"
                        data-slot={index}
                        aria-pressed={!!effectiveStar}
                        title={localize("切换星号")}
                        onClick={() => toggleStarIntent(index)}
                      >
                        {effectiveStar ? localize("星号：开") : localize("星号：关")}
                      </button>
                      <button
                        type="button"
                        data-action="restore-star"
                        data-slot={index}
                        title={localize("恢复默认星号")}
                        onClick={() => restoreDefaultStar(index)}
                      >
                        {localize("恢复默认星号")}
                      </button>
                    </span>
                  )}
                  {isSmithGraceSlot && !conflict?.effectConflict && (
                    <div className="character-row-info-note" role="note" data-info-code="blacksmith_temperable_grace">
                      <span>{localize(FINDING_LABEL.blacksmith_temperable_grace)}</span>
                    </div>
                  )}
                  {conflict?.reasons && conflict.reasons.length > 0 && (
                    <div className="character-row-conflict-note" role="alert">
                      <span>{conflict.reasons.join("；")}</span>
                      {conflict.quickAction && !modded && (
                        <button
                          type="button"
                          className="tier-quick-chip"
                          data-row-quick-tier={`R${conflict.quickAction.rarity}-${conflict.quickAction.dropMask}`}
                          disabled={busy}
                          onClick={() => handleQuickTier(conflict.quickAction!.rarity, conflict.quickAction!.dropMask)}
                        >
                          {localize(conflict.quickAction.label)}
                        </button>
                      )}
                    </div>
                  )}
                </td>
                <td>
                  {policy.isEmpty ? null : (
                    <>
                      {showSetPlus && (
                        <div
                          className={"character-set-plus-slot" + (headerConflicts.setBonusPlus ? " field-conflict" : "")}
                          data-conflict={headerConflicts.setBonusPlus ? "true" : undefined}
                          title={headerConflicts.setBonusPlus ? headerConflicts.setBonusPlusReasons.join("\n") : undefined}
                        >
                          {adding ? <span>{setBonusPlusStatus(setPlusEligible)}</span> : (
                            <>
                              <label className="character-toggle">
                                <input
                                  type="checkbox"
                                  checked={setPlusControl.checked}
                                  disabled={setPlusControl.disabled}
                                  onChange={event => setDraft({
                                    ...draft,
                                    set_bonus_plus_intent: setBonusPlusIntentOnToggle(storedSetPlus, event.target.checked),
                                  })}
                                />
                                {setBonusPlusStatus(setPlusControl.checked)}
                              </label>
                              {setPlusDowngraded && row.set_bonus_plus && <span className="character-muted">套装+ 将清除</span>}
                            </>
                          )}
                          {headerConflicts.setBonusPlus && headerConflicts.setBonusPlusReasons[0] && (
                            <small className="field-conflict-note" role="alert">{headerConflicts.setBonusPlusReasons[0]}</small>
                          )}
                        </div>
                      )}
                      {policy.showNumericInput ? (
                        <span className={"character-value" + (conflict?.valueConflict ? " is-conflict" : "")} data-conflict={conflict?.valueConflict ? "true" : undefined}>
                          <input inputMode="numeric" value={effect.value} onChange={event => chooseValue(index, event.target.value)} />
                          {top && policy.allowMaximize && !modded ? (
                            <button
                              type="button"
                              disabled={!slotReady}
                              onClick={() => chooseValue(index, String(top.value))}
                            >
                              {localize("最高")}
                            </button>
                          ) : null}
                          {rollMismatch?.kind === "correct_value" && top && slotReady && (
                            <button type="button" data-action="correct-value" onClick={() => chooseValue(index, String(top.value))}>
                              {localize("更正数值")} → {top.value}
                            </button>
                          )}
                          {rollMismatch?.kind === "repair" && slotReady ? (
                            <button type="button" data-action="repair-roll" data-slot={index} onClick={() => setEffect(index, { roll: rollMismatch.roll })}>
                              {localize("修复数值评分")}
                            </button>
                          ) : null}
                          {policy.showModdedRawValueHint && (
                            <small className="character-muted character-raw-hint">{localize("此词条的原始数值可能被游戏忽略或重算")}</small>
                          )}
                        </span>
                      ) : !showSetPlus ? (
                        <span className="character-muted">—</span>
                      ) : null}
                    </>
                  )}
                </td>
                <td className="character-range">
                  {policy.isEmpty || !policy.showValueDetails ? null : slotValState?.kind === "loading" ? (
                    <small className="character-muted">{localize("加载中…")}</small>
                  ) : slotValState?.kind === "unavailable" ? (
                    <span className="character-unnatural">
                      <small>{localize("数值范围加载失败")}</small>{" "}
                      <button
                        type="button"
                        data-action="retry-slot-values"
                        data-slot={index}
                        onClick={() => retrySlotValues(index)}
                      >
                        {localize("重试")}
                      </button>
                    </span>
                  ) : !legal.length ? null : (
                    <>
                      {rangeText(legal[0].value, legal[legal.length - 1].value)}
                      {chosen
                        ? <small>{" · 前 " + percent(chosen.top_fraction)}</small>
                        : <small className="character-unnatural">{" · 非自然值"}</small>}
                      {rollMismatch ? <small className="character-unnatural">{" · " + localize("数值评分异常")}</small> : null}
                    </>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {unslottedDraftNotes.length > 0 && (
        <ul className="character-findings">{unslottedDraftNotes.map(note => <li key={note}>{note}</li>)}</ul>
      )}
      {markerNotes.length > 0 && (
        <ul className="character-marker-notes">{markerNotes.map(note => <li key={note}>{note}</li>)}</ul>
      )}
      </>}
      {adding && !seedMode ? (
        <div className="equipment-dock-stack">
          {dockNoticeBanner}
          <div className="character-actions">
            <button onClick={maximize} disabled={busy || !values.some(Boolean)}>全部取理论最高</button>
            <button className="primary" data-action="queue-manual-equipment" onClick={applyEquipment} disabled={busy || !rules?.known || weaponDraftBlocked}>
              {modded ? "加入待添加清单（魔改）" : "加入待添加清单"}
            </button>
          </div>
        </div>
      ) : null}
      {adding ? (
        <p className="equipment-notes">
          新装备会放进存档里的空位，按游戏自己的方式分配物品编号，并带有“新”标记。清单里的装备会一起生成一份修改计划，核对后点“写入存档”才会真正写入。
        </p>
      ) : null}
      {adding ? null : <>
      <div className="character-actions">
        <button onClick={maximize} disabled={busy || !values.some(Boolean)}>全部取理论最高</button>
        <button className="danger" onClick={() => { setRemoveNote(""); removeDialog.current?.showModal(); }}
          disabled={busy || (character?.mode === "live" && !!row.worn)}
          title={character?.mode === "live" && row.worn ? "这件装备正在装备中，请先在游戏里卸下" : undefined}>移除</button>
      </div>
      <div className="equipment-dock-stack">
        {dockNoticeBanner}
        <div className="character-actions equipment-dock">
          <strong>{localizeFormat("已改 {count} 项", {count: changedFields})}</strong>
          <button onClick={revertEquipmentDraft} disabled={busy || !changedFields}>取消</button>
          <button className="primary" onClick={applyEquipment} disabled={busy || weaponDraftBlocked || pendingSetUnverified}>{mode === "save" ? staged(row.slot_index) ? "更新计划" : "加入修改计划" : modded ? "写入魔改" : "应用修改"}</button>
        </div>
      </div>
      {character?.mode === "live" && row.worn && (
        <p className="equipment-notes">这件装备正在装备中，要移除请先在游戏里卸下；卸不下来的话，可以切换到“修改存档文件”移除。</p>
      )}
      {removeNote && <p className="character-remove-note">{removeNote}</p>}
      <dialog ref={removeDialog} className="remove-dialog">
        <header>
          <h2>移除装备</h2>
          <button aria-label="关闭" onClick={() => removeDialog.current?.close()}>×</button>
        </header>
        <div className="modal-body">
          {character?.mode === "live" ? (
            <>
              <p>确定要从游戏里移除「{itemLabel(row.item_id)}」（Lv.{row.level}）吗？</p>
              <p>移除后它会立即从游戏的装备栏里消失，无法恢复。到神社存档后，这个改动才会写进存档文件。</p>
              <p className="muted">正在装备中的物品不能移除。</p>
            </>
          ) : (
            <>
              <p>确定要从存档里移除「{itemLabel(row.item_id)}」（Lv.{row.level}）吗？</p>
              {row.worn && <p>它正在装备中，移除时会一并从装备栏卸下。</p>}
              <p>点“确认移除”后会先生成修改计划；核对后点“写入存档”才会真正写入。{"写入前会自动备份原存档，游戏停在标题界面即可，无需关闭。"}</p>
            </>
          )}
          <div className="character-actions">
            <button onClick={() => removeDialog.current?.close()}>取消</button>
            <button className="danger" onClick={removeEquipment}>确认移除</button>
          </div>
        </div>
      </dialog>
      </>}
      <p className="equipment-notes">
        数值按游戏内部单位填写，例如百分比词条 15 表示 1.5%。“前 X%”表示自然生成时得到这个值或更好值的概率。
      </p>
    </div>
  ) : (
    <>
      {dockNoticeBanner}
      <p className="character-empty empty-state">在左侧列表中点选一件装备，这里会显示它的词条和修改选项。</p>
    </>
  );

  const itemDetail = section === "edit" && tab === "items" && itemRow ? (
    <div className="character-detail">
      <div className="character-detail-head">
        <h3>{itemLabel(itemRow.item_id)}</h3>
        <span className={"character-draft-state" + (itemDirty ? " changed" : "")}
          data-draft-state={itemDirty ? "changed" : "unchanged"}>{itemDirty ? "有未应用的修改" : "尚未修改"}</span>
        <span className="character-muted">{itemGroups(itemRow.item_id, null).slice(0, SINGLE_KIND_MAJORS.has(itemGroups(itemRow.item_id, null)[0]) ? 1 : 2).filter(Boolean).join(" · ")}</span>
      </div>
      {itemRow.item_id === SHURA_BLOOD_JADE_ITEM_ID && (
        <aside className="equipment-notes" role="note">
          <p>{localize("在此修改修罗血玉石只会改变道具数量，不会增加战界恩惠可用额度或累计获得数量。请前往「人物编辑 → 修罗血玉」，使用「增加修罗血玉」同步更新。")}</p>
          {onOpenShuraJade && (authority.reviewRequired || blocksNavigation()) &&
            <p id="jade-navigation-help">{localize("请先应用或放弃草稿，处理清单和修改计划，并核对未完成的写入。")}</p>}
          {onOpenShuraJade && (
            <button type="button" disabled={busy || authority.reviewRequired || blocksNavigation()}
              aria-describedby={authority.reviewRequired || blocksNavigation() ? "jade-navigation-help" : undefined}
              onClick={() => { if (!busy && !authority.reviewRequired && !blocksNavigation()) onOpenShuraJade(mode); }}>
              {localize("前往「修罗血玉」同步修改")}
            </button>
          )}
        </aside>
      )}
      <div className="character-fields">
        {(["held", "storage"] as const).map(container => {
          const stack = itemRow[container];
          return (
            <label key={container}>
              <span>{CONTAINER_LABEL[container]}数量</span>
              {stack && stack.quantity != null ? (
                <input inputMode="numeric" value={itemDraft[container]}
                  onChange={event => setItemDraft({ ...itemDraft, [container]: event.target.value })} />
              ) : (
                <span className="character-muted character-no-stack">{stack ? "固定为 1" : "没有这条记录"}</span>
              )}
            </label>
          );
        })}
      </div>
      <p className="equipment-notes">
        只修改已有的记录，不会新增：持有或仓库里没有这件道具时，对应一栏不能填写。游戏里各道具有自己的携带上限，超出的数量可能被游戏自动调整。
      </p>
      <div className="character-actions">
        <button className="primary" onClick={applyItems} disabled={busy}>{mode === "save" ? "生成修改计划" : "写入游戏"}</button>
        {itemDirty ? <button onClick={() => setItemDraft(itemDraftOf(itemRow))} disabled={busy}>还原</button> : null}
      </div>
    </div>
  ) : (
    <p className="character-empty empty-state">在左侧列表中点选一件道具，这里可以修改它的持有数量和仓库数量。</p>
  );

  const planPanel = plan ? (
    <section className="character-plan character-save-plan" ref={planRef}>
      <h3>修改计划{plan.gear.size > 0 && <small> · {plan.gear.size} 件装备</small>}</h3>
      <div className="character-plan-details">
        <ul className="character-plan-lines">{planLines(plan.preview).map((line, index) => <li key={index}>{line}</li>)}</ul>
      </div>
      <div className="character-plan-footer">
        {planChanged && <p role="status">修改内容已变化，请重新核对。</p>}
        <label className="character-toggle character-title-confirm">
          <input data-action="confirm-character-plan" type="checkbox" checked={titleConfirmed} disabled={busy || !!save?.busy || planChanged || !!save?.pendingDiscard} onChange={event => setTitleConfirmed(event.target.checked)} />
          {"游戏已回到标题界面"}
        </label>
        <p className="equipment-notes">游戏在读档状态下会自己保存，写入的内容会被覆盖或被拒绝。写入后进游戏重新读取这个存档即可看到。</p>
        <div className="character-plan-actions">
          <button data-action="commit-character-plan" className="primary" onClick={commitPlan} disabled={busy || !!save?.busy || !!save?.pendingDiscard || !titleConfirmed || save?.plan?.plan_id !== plan.plan_id || planChanged}>写入存档</button>
          <button data-action="discard-character-plan" onClick={() => void run(async () => {
            setTitleConfirmed(false);
            if (!await saveSession!.discardReviewed("character", plan.plan_id)) return;
            resetSlotEditGuards();
            if (row && plan.gear.size) setDraft(draftOf(row));
            setPlan(null);
            setTitleConfirmed(false);
          })} disabled={busy || !!save?.busy}>放弃</button>
        </div>
      </div>
    </section>
  ) : null;

  const refusal = liveReceipt?.state === "rejected" && liveReceipt.detail
    ? publicError(liveReceipt.detail, "equipment") : "";
  const characterControls = <>
    <div className="page-bar">
      <div className="character-sections with-loadouts" role="group" aria-label="功能">
        <button type="button" aria-pressed={section === "edit"} className={section === "edit" ? "active" : ""}
          title="装备的词条与数值、道具数量、精华与金钱"
          onClick={() => chooseSection("edit")} disabled={busy}>
          修改已有物品<small>装备的词条与数值、道具数量、精华与金钱</small>
        </button>
        <button type="button" aria-pressed={section === "add"} className={section === "add" ? "active" : ""}
          title="像游戏掉落一样生成一件新装备，或自由魔改"
          onClick={() => chooseSection("add")} disabled={busy}>
          添加新装备<small>像游戏掉落一样生成一件新装备，或自由魔改</small>
        </button>
        <button type="button" aria-pressed={section === "loadout"} className={section === "loadout" ? "active" : ""}
          title="用装备优化器挑搭配，查看、导出或补齐配装物品"
          onClick={() => chooseSection("loadout")} disabled={busy}>
          配装<small>用装备优化器挑搭配，查看、导出或补齐配装物品</small>
        </button>
      </div>
      <div className="character-toolbar">
        <div className="character-modes" role="tablist">
          <button className={mode === "live" ? "active" : ""} onClick={() => switchMode("live")} disabled={busy}>游戏内实时修改</button>
          <button className={mode === "save" ? "active" : ""} onClick={() => switchMode("save")} disabled={busy}>修改存档文件</button>
        </div>
        <button onClick={() => requestDeparture(equipmentOwners, () => {
          if (mode === "save" && (dirty || dirtyCurrencies || queue.length || plan)) retireSaveEdits("refresh");
          if (section === "add" && mode === "live") void refreshLiveAddSources();
          else if (section !== "loadout") void load();
          else if (mode === "live") reloadLoadout();
          else void saveSession!.refresh().catch(e => setMessage(errorText(e)));
        }, setMessage)} disabled={busy || (section === "add" && mode === "live" && !!save?.busy) || (mode === "save" && (!save?.selected || !!save.uncertainOperationId))}>
          重新读取
        </button>
        {section !== "loadout" && mode === "live" && character && (
          <button className={follow ? "active" : ""} onClick={() => { setFollow(!follow); setFollowNote(""); }}>
            {follow ? "停止跟随" : "跟随游戏内选中"}
          </button>
        )}
        {section !== "loadout" && character && (
          <div className="character-currencies">
            {(["amrita", "gold"] as const).map(key => (
              <label key={key}>
                <span>{CURRENCY_LABEL[key]}</span>
                <input inputMode="numeric" value={currencyDraft[key]} onChange={event => setCurrencyDraft({ ...currencyDraft, [key]: event.target.value })} />
                <button onClick={() => applyCurrency(key)} disabled={busy}>修改</button>
              </label>
            ))}
          </div>
        )}
      </div>
      {section !== "loadout" && <p className="character-hint">
        {mode === "live"
          ? "直接修改正在运行的游戏，需要先读档进入游戏。修改后到神社存档即可保存。"
          : "修改存档文件，写入时让游戏停在标题界面即可，无需关闭。写入前会自动备份原存档。"}
        {follow && followNote ? <span className="character-follow-note">{followNote}</span> : null}
      </p>}
      {mode === "save" && <SavePicker compact refresh={false} redact={section === "loadout"} />}
    </div>
      {character?.mode === "live" && looksLikeTitlePlaceholder(character) && (
        <Notice
          tone="warning"
          text="游戏可能还停在标题界面：现在读到的是标题画面背后的占位角色（没有精华和金钱，装备全是 1 级）。请先读档进入游戏，再点“重新读取”。如果已经读档进入游戏，可以忽略这条提示。"
        />
      )}
      {!(mode === "save" && save?.error && message && stripErrorPrefix(save.error) === stripErrorPrefix(message)) && (
        <Notice text={message} subject="equipment" />
      )}
      {!save?.error && <UseSupportPrompt result={message} />}
      {section === "loadout" ? (
        <LoadoutPanel key={JSON.stringify([mode,saveId,loadoutEpoch,resourceEpoch])} mode={mode} save={save} effects={effectNames}
          optimizerRequested={optimizerVisit.phase === "waiting"} onOptimizerOpened={clearOptimizerRequest} onUseSave={() => switchMode("save")} />
      ) : section === "add" && mode === "live" ? (
        <LiveEquipmentAdd hasPageRefresh refreshEpoch={liveAddRefreshEpoch} onBusy={setBusy} onDraft={setLiveAddDraft} />
      ) : character && section === "add" ? (
        <div className="character-body">
          <CategoryRail counts={ADD_COUNTS} pick={addPick} onPick={setAddPick}>
            <RailRow id={FAVORITES_MAJOR} label={FAVORITES_MAJOR} count={equipmentFavorites.length} active={showsFavorites}
              onClick={() => setAddPick({ category: FAVORITES_MAJOR, type: "" })} />
          </CategoryRail>
          <section className="character-list">
            <UniversalEquipmentSearch target="save" difficulty={generation?.difficulty} locked={busy||!!plan||!!save?.uncertainOperationId}
              onAdopt={adoptAffix}>{addList}</UniversalEquipmentSearch>
          </section>
          <aside className="character-side">
            {planPanel}
            {queuePanel}
            {equipmentDetail}
          </aside>
        </div>
      ) : character && (
        <div className="character-body">
          <CategoryRail counts={ownedCounts} pick={pick} active={tab === "equipment"}
            onPick={next => { setTab("equipment"); setPick(next); }}>
            <h3>道具</h3>
            <RailRow id="items" label="全部道具" count={itemRows.length} active={tab === "items" && !itemMajor}
              onClick={() => { setTab("items"); setItemMajor(""); }} />
            {itemMajors.map(([group, count]) => (
              <RailRow key={group} id={"items/" + group} label={group} count={count} active={tab === "items" && itemMajor === group}
                onClick={() => { setTab("items"); setItemMajor(group); }} />
            ))}
          </CategoryRail>
          <section className="character-list">
            {tab === "equipment" ? equipmentList : itemList}
          </section>
          <aside className="character-side">
            {planPanel}
            {tab === "equipment" ? equipmentDetail : itemDetail}
          </aside>
        </div>
      )}
  </>;

  return (
    <main className="equipment-page character-page">
      {mode === "live" && liveReceipt && (
        <div className="character-edit-result" data-live-result={liveReceipt.state} data-readback={liveReceipt.readback}>
          <Notice subject="equipment" technical={liveReceipt.detail} dismissible={false}
            explanation={refusal.endsWith(FAILURE_ADVICE) ? undefined : refusal}
            tone={liveReceipt.state === "verified" ? "success" : liveReceipt.state === "rejected" ? "error" : "warning"}
            text={liveReceipt.state === "verified"
              ? liveReceipt.target.equipment?.remove
                ? "已从游戏中移除。在游戏里切换一下菜单页即可看到它消失；到神社存档即可保存到存档文件。"
                : "已写入游戏。到神社存档即可保存到存档文件。"
              : liveReceipt.state === "rejected"
                ? "本次修改被拒绝，没有写入游戏。"
                : "本次写入结果不确定。请先核对游戏中的数值，不要重复写入。"} />
          {liveReceipt.readback === "failed" ? (
            <div className="character-draft-review" role="alert">
              <span>未能重新读取角色。旧数据已暂停编辑，重试只会读取，不会再次写入。</span>
              <button disabled={busy} onClick={() => switchMode("save")}>修改存档文件</button>
              <button disabled={busy} data-action="retry-character-read"
                onClick={() => void run(() => readLiveResult(liveReceipt))}>重新读取</button>
            </div>
          ) : liveReceipt.readback !== "reading" && (
            <button className="character-result-dismiss" type="button" aria-label="关闭"
              onClick={() => setLiveReceipt(null)}>×</button>
          )}
        </div>
      )}
      {reviewLiveDraft && (
        <div className="character-draft-review">
          <Notice tone="warning" text="之前读取的角色数据已过期，实时写入已停止。可查看或复制未应用的修改，放弃草稿后可重新读取。" />
          <button data-action="copy-stale-live-draft" onClick={() => void copyText(JSON.stringify({
            currencies: currencyDraft,
            equipment: row && draft ? { slot_index: row.slot_index, item_id: row.item_id, draft } : null,
            item: itemRow ? { item_id: itemRow.item_id, draft: itemDraft } : null,
          }, null, 2)).catch(error => setMessage(errorText(error, "equipment")))}>复制未应用的修改</button>
          <button data-action="discard-stale-live-draft" disabled={busy} onClick={discardAndReloadLiveDraft}>重新读取实时状态（放弃草稿）</button>
        </div>
      )}
      <fieldset className="character-controls" aria-label="角色编辑" disabled={readBlocked || reviewLiveDraft}>
        {characterControls}
      </fieldset>
    </main>
  );
}
