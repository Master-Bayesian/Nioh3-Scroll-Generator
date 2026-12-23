import { installedEffects } from "../tauri/pc30001-data";
import { dropTierLabel, type DropMask } from "./DropMode";
import { localize, localizeFormat } from "./presentation";
import type { TierQuickAction } from "./equipment-tier-guidance";

export interface TierRuleSnapshot {
  index?: ReadonlyMap<number,boolean>;
  rarity: number;
  dropMask: DropMask;
  roles?: readonly string[] | null;
  innate?: readonly number[] | null;
  set_effect?: number | null;
  graces?: readonly number[] | null;
  random_pool?: readonly { effect_id: number }[] | null;
  skill_pool?: readonly { effect_id: number }[] | null;
  hell_pool?: readonly { effect_id: number }[] | null;
}

export interface EffectTierRequirement {
  minRarity: number | null;
  allowedMasks: DropMask[];
  isGrace: boolean;
  isDepthOnly: boolean;
  requiredLabel: string;
  authoritative: boolean;
  quickAction?: TierQuickAction;
}

export interface HeaderFieldConflicts {
  rarity: boolean;
  rarityReasons: string[];
  dropRule: boolean;
  dropRuleReasons: string[];
  level: boolean;
  levelReasons: string[];
  plus: boolean;
  plusReasons: string[];
  familiarity: boolean;
  familiarityReasons: string[];
  setBonusPlus: boolean;
  setBonusPlusReasons: string[];
}

export interface RowConflictState {
  effectConflict: boolean;
  valueConflict: boolean;
  reasons: string[];
  quickAction?: TierQuickAction;
}

const GRACE_NAME_PATTERN = /恩宠|grace|恩寵/i;
const DEPTH_NAME_PATTERN = /深奥|深处|depth|深層|深処/i;

function snapshotContainsEffect(snapshot: TierRuleSnapshot, effectId: number): { found: boolean; isGrace: boolean } {
  if (snapshot.index) return {found: snapshot.index.has(effectId), isGrace: snapshot.index.get(effectId) === true};
  if (snapshot.graces?.includes(effectId)) return { found: true, isGrace: true };
  if (snapshot.innate?.includes(effectId)) return { found: true, isGrace: false };
  if (snapshot.set_effect === effectId) return { found: true, isGrace: false };
  if (snapshot.random_pool?.some(entry => entry.effect_id === effectId)) return { found: true, isGrace: false };
  if (snapshot.skill_pool?.some(entry => entry.effect_id === effectId)) return { found: true, isGrace: false };
  if (snapshot.hell_pool?.some(entry => entry.effect_id === effectId)) return { found: true, isGrace: false };
  return { found: false, isGrace: false };
}

export function formatTierRequirementLabel(minRarity: number | null, allowedMasks: readonly DropMask[]): string {
  const uniqueMasks = ([1, 2, 4] as const).filter(mask => allowedMasks.includes(mask));
  const maskLabel = uniqueMasks.length === 0 || uniqueMasks.length === 3
    ? ""
    : uniqueMasks.includes(1)
      ? uniqueMasks.map(mask => localize(dropTierLabel(mask))).join(" / ")
      : uniqueMasks.length === 1
        ? localize(dropTierLabel(uniqueMasks[0]))
        : `${localize(dropTierLabel(2))} / ${localize(dropTierLabel(4))}`;
  const rarityLabel = minRarity === null
    ? ""
    : minRarity >= 5
      ? localize("稀有度 5")
      : localizeFormat("稀有度 {rarity}+", { rarity: minRarity });
  if (rarityLabel && maskLabel) return `${rarityLabel} · ${maskLabel}`;
  return rarityLabel || maskLabel || localize("更高稀有度 / 掉落规则");
}

function quickActionFor(minRarity: number | null, allowedMasks: readonly DropMask[]): TierQuickAction | undefined {
  if (minRarity !== null && minRarity > 5) return undefined;
  const targetRarity: 5 = 5;
  if (allowedMasks.includes(4) && !allowedMasks.includes(2) && !allowedMasks.includes(1)) {
    return { rarity: targetRarity, dropMask: 4, label: "切到 R5 · 深处" };
  }
  if (allowedMasks.includes(2) && !allowedMasks.includes(1)) {
    return { rarity: targetRarity, dropMask: 2, label: "切到 R5 · 战界" };
  }
  if (minRarity === 5) {
    return { rarity: targetRarity, dropMask: allowedMasks.includes(4) ? 4 : allowedMasks.includes(2) ? 2 : 1, label: allowedMasks.includes(4) && !allowedMasks.includes(1) ? "切到 R5 · 深处" : "切到 R5" };
  }
  return undefined;
}

/**
 * Resolve the exact rarity and drop-rule requirement for an equipment affix or Grace
 * using authoritative `equipment_rules` comparison snapshots when available, and
 * falling back to installed metadata only before those snapshots arrive.
 */
export function effectTierRequirement(
  effectId: number,
  effectName: string,
  currentRarity: number | null,
  currentDropMask: DropMask,
  tierSnapshots: readonly TierRuleSnapshot[],
): EffectTierRequirement | null {
  if (tierSnapshots.length > 0) {
    const matches: { rarity: number; dropMask: DropMask; isGrace: boolean }[] = [];
    for (const snapshot of tierSnapshots) {
      const hit = snapshotContainsEffect(snapshot, effectId);
      if (hit.found) matches.push({ rarity: snapshot.rarity, dropMask: snapshot.dropMask, isGrace: hit.isGrace });
    }
    if (matches.length > 0) {
      const minRarity = Math.min(...matches.map(entry => entry.rarity));
      const allowedMasks = ([1, 2, 4] as const).filter(mask =>
        matches.some(entry => entry.dropMask === mask && (currentRarity === null || entry.rarity <= Math.max(currentRarity, minRarity))),
      );
      const isGrace = matches.some(entry => entry.isGrace);
      const isDepthOnly = allowedMasks.length === 1 && allowedMasks[0] === 4;
      const needsHigherRarity = currentRarity !== null && currentRarity < minRarity;
      const needsHigherMask = allowedMasks.length > 0 && !allowedMasks.includes(currentDropMask);
      if (needsHigherRarity || needsHigherMask) {
        const requiredLabel = formatTierRequirementLabel(minRarity, allowedMasks);
        return {
          minRarity,
          allowedMasks,
          isGrace,
          isDepthOnly,
          requiredLabel,
          authoritative: true,
          quickAction: quickActionFor(minRarity, allowedMasks),
        };
      }
      return null;
    }
  }

  // Fallback before comparison snapshots finish loading (never overrides authoritative rules).
  const installed = installedEffects.get(effectId);
  const localized = localize(effectName);
  const isGrace = GRACE_NAME_PATTERN.test(effectName) || GRACE_NAME_PATTERN.test(localized);
  const isDepth = DEPTH_NAME_PATTERN.test(effectName) || DEPTH_NAME_PATTERN.test(localized);
  const metaMinRarity = installed && installed.raw_rarity_tier >= 4 && installed.raw_rarity_tier <= 5
    ? installed.raw_rarity_tier
    : null;
  if (isGrace) {
    const minRarity = metaMinRarity ?? 5;
    const allowedMasks: DropMask[] = isDepth ? [4] : [2, 4];
    const needsHigherRarity = currentRarity !== null && currentRarity < minRarity;
    const needsHigherMask = !allowedMasks.includes(currentDropMask);
    if (needsHigherRarity || needsHigherMask) {
      return {
        minRarity,
        allowedMasks,
        isGrace: true,
        isDepthOnly: isDepth,
        requiredLabel: formatTierRequirementLabel(minRarity, allowedMasks),
        authoritative: false,
        quickAction: quickActionFor(minRarity, allowedMasks),
      };
    }
  }
  if (metaMinRarity !== null && currentRarity !== null && currentRarity < metaMinRarity) {
    const allowedMasks: DropMask[] = isDepth ? [4] : [1, 2, 4];
    return {
      minRarity: metaMinRarity,
      allowedMasks,
      isGrace: false,
      isDepthOnly: isDepth,
      requiredLabel: formatTierRequirementLabel(metaMinRarity, allowedMasks),
      authoritative: false,
      quickAction: quickActionFor(metaMinRarity, allowedMasks),
    };
  }
  return null;
}

/**
 * Produce a concrete human-readable explanation for why an affix/Grace does not
 * naturally belong at `slotIndex`, replacing cryptic generic position errors.
 */
export function formatAffixSlotMismatchReason({
  effectId,
  effectName,
  slotRole,
  usedCount,
  roleCap,
  currentRarity,
  currentDropMask,
  tierSnapshots,
}: {
  effectId: number;
  effectName: string;
  slotRole: string | undefined;
  usedCount: number;
  roleCap: number | undefined;
  currentRarity: number | null;
  currentDropMask: DropMask;
  tierSnapshots: readonly TierRuleSnapshot[];
}): { message: string; tierReq: EffectTierRequirement | null; requiresHigherRarity: boolean; requiresHigherDropMask: boolean } {
  const name = localize(effectName);
  const tierReq = effectTierRequirement(effectId, effectName, currentRarity, currentDropMask, tierSnapshots);
  const curRarity = currentRarity ?? 0;
  const curMaskLabel = localize(dropTierLabel(currentDropMask));
  const requiresHigherRarity = !!tierReq && tierReq.minRarity !== null && curRarity < tierReq.minRarity;
  const requiresHigherDropMask = !!tierReq && tierReq.allowedMasks.length > 0 && !tierReq.allowedMasks.includes(currentDropMask);

  if (tierReq) {
    if (requiresHigherRarity && requiresHigherDropMask) {
      return {
        message: localizeFormat("{name}仅在 {req} 掉落（当前稀有度为 {rarity}，掉落规则为 {tier}）", {
          name,
          req: tierReq.requiredLabel,
          rarity: curRarity,
          tier: curMaskLabel,
        }),
        tierReq,
        requiresHigherRarity,
        requiresHigherDropMask,
      };
    }
    if (requiresHigherRarity) {
      return {
        message: localizeFormat("{name}仅在 {req} 掉落（当前稀有度为 {rarity}）", {
          name,
          req: tierReq.requiredLabel,
          rarity: curRarity,
        }),
        tierReq,
        requiresHigherRarity,
        requiresHigherDropMask,
      };
    }
    if (requiresHigherDropMask) {
      return {
        message: localizeFormat("{name}仅在 {req} 掉落（当前为 {tier}）", {
          name,
          req: tierReq.requiredLabel,
          tier: curMaskLabel,
        }),
        tierReq,
        requiresHigherRarity,
        requiresHigherDropMask,
      };
    }
  }

  if (slotRole === undefined && roleCap !== undefined && usedCount > roleCap) {
    return {
      message: localizeFormat("{name}超出当前稀有度的词条上限（{used}/{cap}，需提高至 R5 或删去多余词条）", {
        name,
        used: usedCount,
        cap: roleCap,
      }),
      tierReq: null,
      requiresHigherRarity: true,
      requiresHigherDropMask: false,
    };
  }

  const isGrace = GRACE_NAME_PATTERN.test(effectName) || GRACE_NAME_PATTERN.test(name);
  if (isGrace && slotRole !== "grace") {
    return {
      message: localizeFormat("{name}仅出现在恩宠槽位，不适用于当前位置", { name }),
      tierReq: null,
      requiresHigherRarity: false,
      requiresHigherDropMask: false,
    };
  }

  return {
    message: localizeFormat("{name}不适用于当前装备位置", { name }),
    tierReq: null,
    requiresHigherRarity: false,
    requiresHigherDropMask: false,
  };
}

/** Format a human-readable disabled reason for a dimmed picker option. */
export function formatDisabledOptionReason(
  kind: "conflict_group" | "category_capacity" | "category_limit_zero" | "duplicate" | "higher_tier" | "slot_role",
  detail: {
    slotNumber?: number;
    otherName?: string;
    requiredLabel?: string;
    currentRarity?: number | null;
    currentDropMask?: DropMask;
    isGrace?: boolean;
  },
): string {
  switch (kind) {
    case "conflict_group":
      return localizeFormat("与第 {slot} 槽「{name}」同组冲突，不能同时存在", {
        slot: detail.slotNumber ?? 0,
        name: localize(detail.otherName ?? ""),
      });
    case "category_capacity":
      return localizeFormat("与第 {slot} 槽「{name}」同类上限冲突，不能同时存在", {
        slot: detail.slotNumber ?? 0,
        name: localize(detail.otherName ?? ""),
      });
    case "category_limit_zero":
      return localize("该装备当前无法自然出现此类词条");
    case "duplicate":
      return localizeFormat("该词条已在第 {slot} 槽存在", {
        slot: detail.slotNumber ?? 0,
      });
    case "higher_tier":
      return localizeFormat("仅在 {req} 掉落（当前为 R{rarity} · {tier}）", {
        req: detail.requiredLabel ?? localize("更高稀有度 / 掉落规则"),
        rarity: detail.currentRarity ?? 0,
        tier: localize(dropTierLabel(detail.currentDropMask ?? 1)),
      });
    case "slot_role":
      return detail.isGrace
        ? localize("该词条仅出现在恩宠槽位")
        : localize("不适用于当前装备位置");
  }
}

export function createEmptyHeaderConflicts(): HeaderFieldConflicts {
  return {
    rarity: false,
    rarityReasons: [],
    dropRule: false,
    dropRuleReasons: [],
    level: false,
    levelReasons: [],
    plus: false,
    plusReasons: [],
    familiarity: false,
    familiarityReasons: [],
    setBonusPlus: false,
    setBonusPlusReasons: [],
  };
}
