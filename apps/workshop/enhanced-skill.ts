import {installedSkillNames} from "../tauri/pc30001-data";
import {localize} from "./presentation";

export function pc3SkillText(id: number): string {
  return installedSkillNames.get(id) || localize("未命名武技") + " 0x" +
    id.toString(16).toUpperCase().padStart(4, "0");
}

export type EnhancedSkillBonusKind =
  | "damage_50"
  | "secondary_20"
  | "hell_override_no_extra";

export interface EnhancedSkillEntry {
  skill: number;
  bonus_kind: EnhancedSkillBonusKind;
}

export interface EnhancedSkillFields {
  enhanced_skill?: number;
}

export interface EnhancedRulesFields {
  enhanced_skills?: EnhancedSkillEntry[];
}

export function canEditEnhancedSkill(params: {
  pc3: boolean;
  hell: boolean;
  rarity: number;
  enhancedSkills?: readonly EnhancedSkillEntry[];
}): boolean {
  return (
    params.pc3 &&
    !params.hell &&
    params.rarity >= 5 &&
    Array.isArray(params.enhancedSkills) &&
    params.enhancedSkills.length > 0
  );
}

export function enhancedBonusShortTag(kind: EnhancedSkillBonusKind): string {
  switch (kind) {
    case "damage_50":
      return "+50%";
    case "secondary_20":
      return "+20%";
    case "hell_override_no_extra":
      return "+0%";
  }
}

export function enhancedBonusHintKey(kind: EnhancedSkillBonusKind): string {
  switch (kind) {
    case "damage_50":
      return "该武技物理与属性 HP 伤害 +50%（独立乘区，不随爱用度变化）";
    case "secondary_20":
      return "精力伤害 +20%（含妖怪精力上限削减，不增加 HP 伤害）";
    case "hell_override_no_extra":
      return "可自然掉落，但会被地狱武技判定覆盖（额外战斗加成 +0%）";
  }
}
