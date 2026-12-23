import React from "react";
import { dropTierLabel, type DropMask } from "./DropMode";
import { localize, localizeFormat } from "./presentation";
import {effectTierRequirement, type TierRuleSnapshot} from "./equipment-conflict-diagnostics";
import { hex } from "./EffectPicker";

export type TierGuidanceKind =
  | "locked_normal_low"
  | "locked_low_rarity"
  | "locked_normal_r5"
  | "war_realm_r5"
  | "depths_r5";

export interface TierQuickAction {
  rarity: 5;
  dropMask: DropMask;
  label: string;
}

export interface TierGuidanceInfo {
  kind: TierGuidanceKind;
  summary: string;
  actions: TierQuickAction[];
}

export const QUICK_SWITCH_WAR_REALM: TierQuickAction = {
  rarity: 5,
  dropMask: 2,
  label: "切到 R5 · 战界",
};

export const QUICK_SWITCH_DEPTHS: TierQuickAction = {
  rarity: 5,
  dropMask: 4,
  label: "切到 R5 · 深处",
};

/**
 * Pure state machine describing which Grace/drop-tier affixes are unlocked at
 * the current `(rarity, dropMask)` pair and which 1-click upgrades are offered.
 */
export function tierGuidanceInfo(rarity: number | null, dropMask: DropMask): TierGuidanceInfo {
  const safeRarity = rarity ?? 0;
  const tier = dropTierLabel(dropMask);
  if (safeRarity < 5 && dropMask === 1) {
    return {
      kind: "locked_normal_low",
      summary: localizeFormat("当前为 {tier} · R{rarity}，部分神宝恩宠与战界/深处词条未解锁", {
        tier: localize(tier),
        rarity: safeRarity,
      }),
      actions: [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS],
    };
  }
  if (safeRarity < 5 && dropMask > 1) {
    return {
      kind: "locked_low_rarity",
      summary: localizeFormat("当前为 {tier} · R{rarity}，部分神宝恩宠与高阶词条需先切到 R5", {
        tier: localize(tier),
        rarity: safeRarity,
      }),
      actions: dropMask === 2 ? [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS] : [QUICK_SWITCH_DEPTHS],
    };
  }
  if (safeRarity >= 5 && dropMask === 1) {
    return {
      kind: "locked_normal_r5",
      summary: localize("当前为 普通 · R5，战界/深处词条与新恩宠尚未解锁"),
      actions: [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS],
    };
  }
  if (safeRarity >= 5 && dropMask === 2) {
    return {
      kind: "war_realm_r5",
      summary: localize("当前为 战界 · R5（修罗 ≤20），已解锁战界词条；深处词条需切到深处"),
      actions: [QUICK_SWITCH_DEPTHS],
    };
  }
  return {
    kind: "depths_r5",
    summary: localize("当前为 深处 · R5（修罗 >20），已解锁全部战界与深处词条"),
    actions: [],
  };
}

export interface HigherTierMatch {
  id: number;
  name: string;
  requiredLabel: string;
  targetDropMask: DropMask;
}

export interface HigherTierHint {
  matches: HigherTierMatch[];
  totalCount: number;
  actions: TierQuickAction[];
}

const GRACE_PATTERN = /恩宠|grace|恩寵/i;
const DEPTH_PATTERN = /深奥|深处|depth|深層|深処/i;

/**
 * Inspect the full catalog for effects matching `query` that are excluded from
 * the current picker pool while the player is below `R5 · 深处`.
 *
 * This never overrides backend legality validation; it only explains that
 * raising rarity / drop tier may unlock the searched Grace or affix.
 */
export function findHigherTierHint(
  query: string,
  currentIds: ReadonlySet<number>,
  rarity: number | null,
  dropMask: DropMask,
  allEffects: readonly { id: number; name: string }[],
  tiers: readonly TierRuleSnapshot[] = [],
): HigherTierHint | null {
  const needle = query.trim().toLowerCase();
  if (!needle) return null;
  const safeRarity = rarity ?? 0;
  if (safeRarity >= 5 && dropMask === 4) return null;

  const matches: HigherTierMatch[] = [];
  let needsWarRealm = false;
  let needsDepths = false;
  let totalCount = 0;

  for (const entry of allEffects) {
    if (currentIds.has(entry.id)) continue;
    const localized = localize(entry.name);
    const haystack = (entry.name + " " + localized + " " + hex(entry.id)).toLowerCase();
    if (!haystack.includes(needle)) continue;
    if (tiers.length) {
      const requirement = effectTierRequirement(entry.id,entry.name,rarity,dropMask,tiers);
      if (!requirement?.authoritative || !requirement.quickAction) continue;
      const targetDropMask = requirement.quickAction.dropMask;
      needsWarRealm ||= targetDropMask === 2;
      needsDepths ||= targetDropMask === 4;
      totalCount++;
      if (matches.length < 4) matches.push({...entry,requiredLabel:requirement.requiredLabel,targetDropMask});
      continue;
    }
    totalCount++;
    const isGrace = GRACE_PATTERN.test(entry.name) || GRACE_PATTERN.test(localized);
    const isDepth = DEPTH_PATTERN.test(entry.name) || DEPTH_PATTERN.test(localized);
    const targetDropMask: DropMask = isDepth || dropMask === 2 ? 4 : 2;
    if (isGrace && dropMask === 1) {
      needsWarRealm = true;
      needsDepths = true;
    } else if (targetDropMask === 4) {
      needsDepths = true;
    } else {
      needsWarRealm = true;
    }
    if (matches.length < 4) {
      matches.push({
        id: entry.id,
        name: entry.name,
        requiredLabel: isDepth || dropMask === 2 ? "需 R5 · 深处" : isGrace ? "需 R5 · 战界 / 深处" : "需 R5 · 战界",
        targetDropMask,
      });
    }
  }

  if (totalCount === 0) return null;
  const actions: TierQuickAction[] = [];
  if (needsWarRealm && (safeRarity < 5 || dropMask < 2)) actions.push(QUICK_SWITCH_WAR_REALM);
  if ((needsDepths || actions.length === 0) && (safeRarity < 5 || dropMask < 4)) actions.push(QUICK_SWITCH_DEPTHS);
  return { matches, totalCount, actions };
}

/** Compact inline strip above affix / wanted-effect pickers with 1-click tier switches. */
export function TierGuidanceStrip({ rarity, dropMask, disabled, onQuickTier }: {
  rarity: number | null;
  dropMask: DropMask;
  disabled?: boolean;
  onQuickTier: (rarity: 5, dropMask: DropMask) => void;
}) {
  const info = tierGuidanceInfo(rarity, dropMask);
  const unlocked = info.kind === "depths_r5";
  return (
    <div className={"tier-guidance-strip" + (unlocked ? " is-unlocked" : "")} role="status" aria-live="polite">
      <span className="tier-guidance-text">{info.summary}</span>
      {info.actions.length > 0 && (
        <div className="tier-guidance-actions">
          {info.actions.map(action => (
            <button
              key={`${action.rarity}-${action.dropMask}`}
              type="button"
              className="tier-quick-chip"
              data-quick-tier={`R${action.rarity}-${action.dropMask}`}
              disabled={disabled}
              onClick={() => onQuickTier(action.rarity, action.dropMask)}
            >
              {action.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Hint block rendered inside an open EffectPicker dropdown when matches live at higher tiers. */
export function PickerUnlockHint({ hint, disabled, onQuickTier }: {
  hint: HigherTierHint;
  disabled?: boolean;
  onQuickTier: (rarity: 5, dropMask: DropMask) => void;
}) {
  return (
    <li className="effect-picker-unlock" role="presentation">
      <div className="effect-picker-unlock-title">提高稀有度或掉落规则可解锁</div>
      <ul className="effect-picker-unlock-list">
        {hint.matches.map(match => (
          <li key={match.id}>
            <span className="effect-picker-unlock-name">{localize(match.name)}</span>
            <small className="effect-picker-unlock-req">{localize(match.requiredLabel)}</small>
          </li>
        ))}
        {hint.totalCount > hint.matches.length && (
          <li className="effect-picker-unlock-more">
            {localizeFormat("另有 {count} 项可能匹配", { count: hint.totalCount - hint.matches.length })}
          </li>
        )}
      </ul>
      <div className="effect-picker-unlock-actions">
        {hint.actions.map(action => (
          <button
            key={`${action.rarity}-${action.dropMask}`}
            type="button"
            className="tier-quick-chip"
            data-picker-quick-tier={`R${action.rarity}-${action.dropMask}`}
            disabled={disabled}
            onMouseDown={event => event.preventDefault()}
            onClick={() => onQuickTier(action.rarity, action.dropMask)}
          >
            {action.label}
          </button>
        ))}
      </div>
    </li>
  );
}
