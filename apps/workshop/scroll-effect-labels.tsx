import React from "react";
import { installedEffects, installedLevelCurve, installedRollWindows } from "../tauri/pc30001-data";
import { currentLocale, localize } from "./presentation";
import {
  affixTierInfo,
  disambiguateEffects,
  JOURNEY_LABELS,
} from "./effect-disambiguation";

type EffectName = { id: string | number; name: string };

export function scrollEffectName({ id, name }: EffectName): string {
  return installedEffects.get(Number(id))?.names[currentLocale()] ?? localize(name);
}

export function scrollEffectJourney(id: number): string | undefined {
  const journey = installedEffects.get(id)?.journey_start;
  return journey == null ? undefined : JOURNEY_LABELS[journey];
}

export function scrollEffectMetadata(
  effects: readonly EffectName[],
  showIds = false,
  level?: number,
  rarity?: number,
) {
  const items = effects.map((effect) => ({
    id: Number(effect.id),
    name: scrollEffectName(effect),
  }));
  const disambiguated = disambiguateEffects(items, {
    level, rarity, rollWindows: installedRollWindows,
    familiar: false,
    accessory: false,
    levelCurve: installedLevelCurve,
    showIds,
    alwaysShowJourney: true,
    translate: localize,
    getMeta: (id) => installedEffects.get(id),
  });
  const metadata = new Map<number, string>();
  for (const [id, entry] of disambiguated) {
    if (entry.isDuplicate && entry.text) {
      metadata.set(id, entry.text);
    }
  }
  return metadata;
}

// PC 3.0.1.0/3.0.2.0 effect rows select these six rarity tiers at +0x24.
// Read only installed, identified effect rows and leave unrecognized values unmarked.
export function scrollEffectRarity(id: EffectName["id"]) {
  const tier = installedEffects.get(Number(id))?.raw_rarity_tier;
  return affixTierInfo(tier) ?? undefined;
}

export function ScrollEffectLabel({ effect, metadata, showTierCode = false, children }: {
  effect: EffectName;
  metadata?: string;
  showTierCode?: boolean;
  children?: React.ReactNode;
}) {
  const rarity = scrollEffectRarity(effect.id);
  const rarityLabel = rarity ? localize(rarity.label) : undefined;
  return <span className="scroll-effect-label">
    <span
      className="scroll-effect-title affix-rarity-ink"
      data-affix-tier={rarity ? String(rarity.tier) : undefined}
    >
      {rarity && <span className="scroll-effect-rarity" data-color={rarity.color}
        role="img" title={rarityLabel} aria-label={rarityLabel} />}
      {showTierCode && rarity && <span className="affix-tier-badge">{rarity.code}</span>}
      {children}{React.createElement(React.Fragment, null, scrollEffectName(effect))}
    </span>
    {metadata && <>{" "}<span className="scroll-effect-meta">{metadata}</span></>}
  </span>;
}
