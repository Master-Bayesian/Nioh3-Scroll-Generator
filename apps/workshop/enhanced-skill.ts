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
      return "该武技伤害 +50%（标准强化武技加成）";
    case "secondary_20":
      return "副通道 +20%，无额外 +50% HP 伤害";
    case "hell_override_no_extra":
      return "可自然掉落，但会被地狱武技判定覆盖（额外战斗加成 +0%）";
  }
}
