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

test('enhanced bonus tags and hints reflect all three R4 bonus kinds', () => {
  assert.equal(enhancedBonusShortTag('damage_50'), '+50%');
  assert.equal(enhancedBonusShortTag('secondary_20'), '+20%');
  assert.equal(enhancedBonusShortTag('hell_override_no_extra'), '+0%');
  assert.match(enhancedBonusHintKey('damage_50'), /\+50%/);
  assert.match(enhancedBonusHintKey('secondary_20'), /\+20%/);
  assert.match(enhancedBonusHintKey('hell_override_no_extra'), /\+0%/);
});

test('favoriteKey stays backward-compatible when enhanced_skill is absent or zero', () => {
  const base = { item_id: 0x8d5b, level: 200, plus: 0, rarity: 5, hell: false, hell_skill: 0, effects: [] };
  assert.equal(favoriteKey(base), favoriteKey({ ...base, enhanced_skill: 0 }));
  assert.notEqual(favoriteKey(base), favoriteKey({ ...base, enhanced_skill: 0x91b3 }));
  // Hell items ignore enhanced_skill in their key.
  const hell = { ...base, hell: true, hell_skill: 0x3435 };
  assert.equal(favoriteKey(hell), favoriteKey({ ...hell, enhanced_skill: 0x91b3 }));
});
