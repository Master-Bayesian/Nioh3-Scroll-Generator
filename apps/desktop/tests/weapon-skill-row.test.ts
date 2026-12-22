import assert from "node:assert/strict";
import test from "node:test";
import locales from "../../workshop/ui-locales.json";
import {
  activeWeaponMode,
  deriveWeaponSkillDraft,
  isWeaponSkillDraftBlocking,
  transitionWeaponMode,
} from "../../workshop/WeaponSkillRow";
import type { EnhancedSkillEntry } from "../../workshop/enhanced-skill";

const enhancedList: EnhancedSkillEntry[] = [
  { skill: 0x91b3, bonus_kind: "damage_50" },
  { skill: 0xb953, bonus_kind: "secondary_20" },
  { skill: 0x0606, bonus_kind: "hell_override_no_extra" },
];
const hellSkills = [0x3435, 0x3436];

test("normal mode clears hell, hell skill and enhanced skill atomically", () => {
  const fromHell = transitionWeaponMode({
    target: "normal",
    currentHell: true,
    currentHellSkill: 0x3435,
    currentEnhancedSkill: 0x91b3,
    hellSkills,
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    canEnableHell: true,
  });
  assert.deepEqual(fromHell, {
    mode: "normal",
    hell: false,
    hellSkill: 0,
    enhancedSkill: 0,
    pending: null,
    seededAuto: false,
    clearedEnhancedReason: null,
  });
});

test("hell mode clears enhanced skill atomically and keeps valid current or first skill", () => {
  const fromEnhanced = transitionWeaponMode({
    target: "hell",
    currentHell: false,
    currentHellSkill: 0,
    currentEnhancedSkill: 0x91b3,
    hellSkills,
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    canEnableHell: true,
  });
  assert.ok(fromEnhanced);
  assert.equal(fromEnhanced.hell, true);
  assert.equal(fromEnhanced.hellSkill, 0x3435);
  assert.equal(fromEnhanced.enhancedSkill, 0);
  assert.equal(fromEnhanced.pending, null);
  assert.equal(fromEnhanced.clearedEnhancedReason, "hell");

  const seedHell = transitionWeaponMode({
    target: "hell",
    currentHell: false,
    currentHellSkill: 0,
    currentEnhancedSkill: 0,
    hellSkills,
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    seedMode: true,
    canEnableHell: true,
  });
  assert.equal(seedHell?.hellSkill, 0);
  assert.equal(seedHell?.pending, null);

  const blocked = transitionWeaponMode({
    target: "hell",
    currentHell: false,
    currentHellSkill: 0,
    currentEnhancedSkill: 0,
    hellSkills,
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    canEnableHell: false,
  });
  assert.equal(blocked, null);
});

test("direct hell -> enhanced switch clears hell fields and requires listed choice in editor", () => {
  const switched = transitionWeaponMode({
    target: "enhanced",
    currentHell: true,
    currentHellSkill: 0x3435,
    currentEnhancedSkill: 0,
    hellSkills,
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    canEnableHell: true,
  });
  assert.ok(switched);
  assert.equal(switched.hell, false);
  assert.equal(switched.hellSkill, 0);
  assert.equal(switched.enhancedSkill, 0);
  assert.equal(switched.pending, "enhanced");
  assert.equal(switched.seededAuto, false);

  const draft = deriveWeaponSkillDraft({
    hell: switched.hell,
    hellSkill: switched.hellSkill,
    enhancedSkill: switched.enhancedSkill,
    pending: switched.pending,
  });
  assert.equal(draft.kind, "enhanced_pending");
  assert.equal(activeWeaponMode(draft), "enhanced");
  assert.equal(isWeaponSkillDraftBlocking(draft), true);
});

test("live add enhanced switch defaults to seeded_auto and never blocks submit", () => {
  const switched = transitionWeaponMode({
    target: "enhanced",
    currentHell: false,
    currentHellSkill: 0,
    currentEnhancedSkill: 0,
    hellSkills: [],
    enhancedSkills: enhancedList,
    pc3: true,
    rarity: 5,
    allowSeededAuto: true,
    canEnableHell: false,
  });
  assert.ok(switched);
  assert.equal(switched.seededAuto, true);
  assert.equal(switched.pending, null);
  const draft = deriveWeaponSkillDraft({
    hell: false,
    hellSkill: 0,
    enhancedSkill: 0,
    pending: null,
    seededAuto: true,
    allowSeededAuto: true,
  });
  assert.equal(draft.kind, "seeded_auto");
  assert.equal(isWeaponSkillDraftBlocking(draft), false);
});

test("imported hell+enhanced conflict blocks submit and exposes warning state", () => {
  const draft = deriveWeaponSkillDraft({
    hell: true,
    hellSkill: 0x3435,
    enhancedSkill: 0x91b3,
    pending: null,
  });
  assert.equal(draft.kind, "imported_conflict");
  assert.equal(isWeaponSkillDraftBlocking(draft), true);
});

test("all unified weapon row labels are translated in all three locales", () => {
  const ui: Record<string, string[]> = locales.ui;
  for (const label of [
    "普通",
    "地狱武器",
    "强化武技",
    "地狱武技",
    "由种子决定",
    "无",
    "请选择武技",
    "实时添加暂不支持直接生成地狱武器，请在存档编辑器中调整或使用合法掉落",
    "这件装备当前无法选择地狱武器或强化武技",
    "清除强化武技",
    "武器模式",
    "武技",
  ]) {
    assert.ok(ui[label]?.length === 2 && ui[label].every(Boolean), `Missing locale entry: ${label}`);
  }
});
