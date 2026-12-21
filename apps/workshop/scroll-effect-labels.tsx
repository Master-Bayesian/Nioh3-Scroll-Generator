import React from "react";
import { installedEffects } from "../tauri/pc30001-data";
import { currentLocale, localize } from "./presentation";

type EffectName = { id: string | number; name: string };

export function scrollEffectName({ id, name }: EffectName): string {
  return installedEffects.get(Number(id))?.names[currentLocale()] ?? localize(name);
}

const journeyLabels: Record<number, string> = {
  1: "一周目起",
  3: "三周目起",
  4: "四周目起",
};

export function scrollEffectJourney(id: number): string | undefined {
  const journey = installedEffects.get(id)?.journey_start;
  return journey == null ? undefined : journeyLabels[journey];
}

export function scrollEffectMetadata(effects: readonly EffectName[], showIds = false) {
  const idsByName = new Map<string, Set<number>>();
  for (const effect of effects) {
    const name = scrollEffectName(effect);
    const ids = idsByName.get(name) ?? new Set<number>();
    ids.add(Number(effect.id));
    idsByName.set(name, ids);
  }

  const metadata = new Map<number, string>();
  for (const ids of idsByName.values()) {
    if (ids.size < 2) continue;
    const sortedIds = [...ids].sort((a, b) => a - b);
    if (showIds) {
      for (const id of sortedIds) {
        const scope = scrollEffectJourney(id);
        const code = id.toString(16).toUpperCase().padStart(4, "0");
        metadata.set(id, scope ? scope + " · " + code : code);
      }
      continue;
    }
    const idsByScope = new Map<string, number[]>();
    for (const id of sortedIds) {
      const scope = scrollEffectJourney(id) ?? "";
      const group = idsByScope.get(scope) ?? [];
      group.push(id);
      idsByScope.set(scope, group);
    }
    for (const [scope, group] of idsByScope) {
      if (group.length === 1) {
        metadata.set(group[0], scope || "#1");
      } else {
        group.forEach((id, index) => {
          const ordinal = "#" + (index + 1);
          metadata.set(id, scope ? scope + " · " + ordinal : ordinal);
        });
      }
    }
  }
  return metadata;
}

const rarityColors = [
  { color: "white", label: "稀有度 · 白色" },
  { color: "yellow", label: "稀有度 · 黄色" },
  { color: "blue", label: "稀有度 · 蓝色" },
  { color: "purple", label: "稀有度 · 紫色" },
  { color: "green", label: "稀有度 · 绿色" },
  { color: "orange", label: "稀有度 · 橙色" },
];

// PC 3.0.1.0 effect rows select these rarity text tiers at RVA 0x2167928.
// Read only installed, identified effect rows and leave unrecognized values unmarked.
export function scrollEffectRarity(id: EffectName["id"]) {
  const tier = installedEffects.get(Number(id))?.raw_rarity_tier;
  return tier === undefined ? undefined : rarityColors[tier];
}

export function ScrollEffectLabel({ effect, metadata, children }: {
  effect: EffectName;
  metadata?: string;
  children?: React.ReactNode;
}) {
  const rarity = scrollEffectRarity(effect.id);
  return <span className="scroll-effect-label">
    <span className="scroll-effect-title">
      {rarity && <span className="scroll-effect-rarity" data-color={rarity.color}
        role="img" title={rarity.label} aria-label={rarity.label} />}
      {children}{React.createElement(React.Fragment, null, scrollEffectName(effect))}
    </span>
    {metadata && <>{" "}<span className="scroll-effect-meta">{metadata}</span></>}
  </span>;
}
