import React from "react";
import type {SkillCategory, SkillItemKind, SkillReward} from "../desktop/src/skill-capacity-api";
import {currentLocale, localize, localizeFormat} from "./presentation";
import {sourceLabels, type ShopPlaythrough, type Target} from "./skill-capacity-model";

export const categories: Record<SkillCategory, string> = {common: "共通", samurai: "武士", ninja: "忍者"};
const items: Record<SkillCategory, Record<SkillItemKind, string>> = {
  common: {scroll: "武人传书", note: "武人手记"},
  samurai: {scroll: "武士传书", note: "武士手记"},
  ninja: {scroll: "忍者传书", note: "忍者手记"},
};
export const itemName = (reward: Omit<SkillReward, "count">) => items[reward.category][reward.item_type];

export function Reward({reward}: {reward: SkillReward}) {
  return <span className="capacity-reward" data-category={reward.category}>
    <span>{itemName(reward)}</span> ×{reward.count}
  </span>;
}

export function targetLabel(target: Target, region: string) {
  const args = {
    source: localize(sourceLabels[target.source]), region: localize(region), reward: localize(itemName(target.reward)),
    count: target.reward.count, status: localize(target.completed ? "已领取" : "未领取"),
  };
  return target.kind === "point"
    ? localizeFormat("{region}，{source}，{reward} ×{count}，{status}，坐标 {x}, {z}", {
      ...args, x: Math.round(target.point.x), z: Math.round(target.point.z),
    })
    : localizeFormat("{region}，{source}第 {tier} 阶，{reward} ×{count}，{status}", {...args, tier: target.tier});
}

const playthroughLabels = ["一周目", "二周目", "三周目", "四周目"] as const;
export const shopPlaythroughLabel = (count: ShopPlaythrough) => currentLocale() === "zh-CN"
  ? playthroughLabels[count - 1] : localizeFormat(`${count}周目`, {});

export function shopSharedHeading(count: ShopPlaythrough) {
  return localizeFormat("久远之隙 · {playthrough}", {playthrough: shopPlaythroughLabel(count)});
}

export function shopRegionLabel(era: string | null, region: string | null) {
  if (era && region && era !== region) {
    return localizeFormat("{era} · {region}", {era: localize(era), region: localize(region)});
  }
  return localize(region ?? era ?? "久远之隙");
}
