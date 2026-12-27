import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  canEditEnhancedSkill,
  enhancedBonusHintKey,
  enhancedBonusShortTag,
  type EnhancedSkillEntry,
} from '../../workshop/enhanced-skill';
import { favoriteKey } from '../../workshop/equipment-favorites';

const sampleSkills: EnhancedSkillEntry[] = [
  { skill: 0x91b3, bonus_kind: 'damage_50' },
  { skill: 0xb953, bonus_kind: 'secondary_20' },
  { skill: 0x0606, bonus_kind: 'hell_override_no_extra' },
];

test('canEditEnhancedSkill gates strictly on PC3, non-Hell, R5, and non-empty family pool', () => {
  assert.equal(canEditEnhancedSkill({ pc3: true, hell: false, rarity: 5, enhancedSkills: sampleSkills }), true);
  assert.equal(canEditEnhancedSkill({ pc3: false, hell: false, rarity: 5, enhancedSkills: sampleSkills }), false);
  assert.equal(canEditEnhancedSkill({ pc3: true, hell: true, rarity: 5, enhancedSkills: sampleSkills }), false);
  assert.equal(canEditEnhancedSkill({ pc3: true, hell: false, rarity: 4, enhancedSkills: sampleSkills }), false);
  assert.equal(canEditEnhancedSkill({ pc3: true, hell: false, rarity: 5, enhancedSkills: [] }), false);
  assert.equal(canEditEnhancedSkill({ pc3: true, hell: false, rarity: 5 }), false);
});

test('enhanced bonus tags and hints reflect all three R4/R5 bonus kinds', () => {
  assert.equal(enhancedBonusShortTag('damage_50'), '+50%');
  assert.equal(enhancedBonusShortTag('secondary_20'), '+20%');
  assert.equal(enhancedBonusShortTag('hell_override_no_extra'), '+0%');
  assert.equal(
    enhancedBonusHintKey('damage_50'),
    '该武技物理与属性 HP 伤害 +50%（独立乘区，不随爱用度变化）',
  );
  assert.equal(
    enhancedBonusHintKey('secondary_20'),
    '精力伤害 +20%（含妖怪精力上限削减，不增加 HP 伤害）',
  );
  assert.equal(
    enhancedBonusHintKey('hell_override_no_extra'),
    '可自然掉落，但会被地狱武技判定覆盖（额外战斗加成 +0%）',
  );
});

test('favoriteKey stays backward-compatible when enhanced_skill is absent or zero', () => {
  const base = { item_id: 0x8d5b, level: 200, plus: 0, rarity: 5, hell: false, hell_skill: 0, effects: [] };
  assert.equal(favoriteKey(base), favoriteKey({ ...base, enhanced_skill: 0 }));
  assert.notEqual(favoriteKey({...base,level_before_forge:180}), favoriteKey({...base,level_before_forge:190}));
  assert.notEqual(favoriteKey(base), favoriteKey({ ...base, enhanced_skill: 0x91b3 }));
  // Hell items ignore enhanced_skill in their key.
  const hell = { ...base, hell: true, hell_skill: 0x3435 };
  assert.equal(favoriteKey(hell), favoriteKey({ ...hell, enhanced_skill: 0x91b3 }));
});
