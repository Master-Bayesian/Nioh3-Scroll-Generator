import assert from "node:assert/strict";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  effectTierRequirement,
  formatAffixSlotMismatchReason,
  formatDisabledOptionReason,
  type TierRuleSnapshot,
} from "../../workshop/equipment-conflict-diagnostics";
import { DropMode } from "../../workshop/DropMode";

const GOZU_GRACE_ID = 25941;
const AMATERASU_GRACE_ID = 25939;

const SNAPSHOTS: TierRuleSnapshot[] = [
  { rarity: 4, dropMask: 1, roles: ["innate", "random", "random", "random", "grace"], graces: [] },
  { rarity: 4, dropMask: 2, roles: ["innate", "random", "random", "random", "grace"], graces: [] },
  { rarity: 4, dropMask: 4, roles: ["innate", "random", "random", "random", "grace"], graces: [] },
  { rarity: 5, dropMask: 1, roles: ["innate", "random", "random", "random", "random", "grace"], graces: [AMATERASU_GRACE_ID] },
  { rarity: 5, dropMask: 2, roles: ["innate", "random", "random", "random", "random", "grace"], graces: [AMATERASU_GRACE_ID] },
  { rarity: 5, dropMask: 4, roles: ["innate", "random", "random", "random", "random", "grace"], graces: [AMATERASU_GRACE_ID, GOZU_GRACE_ID] },
];

test("diagnoses R5 Depths-only Grace on R4 armor with concrete rarity and drop-rule reasons", () => {
  const r4Depths = formatAffixSlotMismatchReason({
    effectId: GOZU_GRACE_ID,
    effectName: "牛头天王的恩宠",
    slotRole: undefined,
    usedCount: 6,
    roleCap: 5,
    currentRarity: 4,
    currentDropMask: 4,
    tierSnapshots: SNAPSHOTS,
  });
  assert.equal(r4Depths.requiresHigherRarity, true);
  assert.equal(r4Depths.requiresHigherDropMask, false);
  assert.equal(r4Depths.message, "牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前稀有度为 4）");
  assert.deepEqual(r4Depths.tierReq?.quickAction, { rarity: 5, dropMask: 4, label: "切到 R5 · 深处" });

  const r4Normal = formatAffixSlotMismatchReason({
    effectId: GOZU_GRACE_ID,
    effectName: "牛头天王的恩宠",
    slotRole: undefined,
    usedCount: 6,
    roleCap: 5,
    currentRarity: 4,
    currentDropMask: 1,
    tierSnapshots: SNAPSHOTS,
  });
  assert.equal(r4Normal.requiresHigherRarity, true);
  assert.equal(r4Normal.requiresHigherDropMask, true);
  assert.equal(r4Normal.message, "牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前稀有度为 4，掉落规则为 普通）");

  const r5Normal = formatAffixSlotMismatchReason({
    effectId: GOZU_GRACE_ID,
    effectName: "牛头天王的恩宠",
    slotRole: "grace",
    usedCount: 6,
    roleCap: 6,
    currentRarity: 5,
    currentDropMask: 1,
    tierSnapshots: SNAPSHOTS,
  });
  assert.equal(r5Normal.requiresHigherRarity, false);
  assert.equal(r5Normal.requiresHigherDropMask, true);
  assert.equal(r5Normal.message, "牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前为 普通）");

  assert.equal(effectTierRequirement(GOZU_GRACE_ID, "牛头天王的恩宠", 5, 4, SNAPSHOTS), null);
});

test("formats dimmed unavailable option reasons for conflicts, duplicates, tiers, and roles", () => {
  assert.equal(
    formatDisabledOptionReason("conflict_group", { slotNumber: 2, otherName: "近距离攻击伤害" }),
    "与第 2 槽「近距离攻击伤害」同组冲突，不能同时存在",
  );
  assert.equal(
    formatDisabledOptionReason("category_limit_zero", {}),
    "该装备当前无法自然出现此类词条",
  );
  assert.equal(
    formatDisabledOptionReason("duplicate", { slotNumber: 1 }),
    "该词条已在第 1 槽存在",
  );
  assert.equal(
    formatDisabledOptionReason("higher_tier", { requiredLabel: "稀有度 5 · 深处", currentRarity: 4, currentDropMask: 1 }),
    "仅在 稀有度 5 · 深处 掉落（当前为 R4 · 普通）",
  );
  assert.equal(
    formatDisabledOptionReason("slot_role", { isGrace: true }),
    "该词条仅出现在恩宠槽位",
  );
});

test("category_limit_zero translates cleanly and CharacterEditor guards overflow.other", async () => {
  const { readFileSync } = await import("node:fs");
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  assert.deepEqual(locales.ui["该装备当前无法自然出现此类词条"], [
    "This equipment cannot naturally roll effects in this category",
    "この装備ではこの系統の特殊効果は自然に出現しません",
  ]);
  const src = readFileSync(new URL("../../workshop/CharacterEditor.tsx", import.meta.url), "utf8");
  assert.match(src, /function categoryOverflow\([^)]*\): \{ limit: number; other: number \| undefined \} \| undefined/);
  assert.match(src, /if \(overflow\.limit === 0 \|\| overflow\.other === undefined\)/);
  assert.match(src, /formatDisabledOptionReason\("category_limit_zero", \{\}\)/);
});

test("DropMode renders red-frame conflict markers when a Grace requires a higher drop tier", () => {
  const html = renderToStaticMarkup(
    React.createElement(DropMode, {
      value: 1,
      onChange: () => {},
      conflict: true,
      conflictReason: "牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前为 普通）",
    }),
  );
  assert.match(html, /class="drop-rule field-conflict"/);
  assert.match(html, /data-conflict="true"/);
  assert.match(html, /field-conflict-note/);
  assert.match(html, /牛头天王的恩宠仅在 稀有度 5 · 深处 掉落/);

  const compactHtml = renderToStaticMarkup(
    React.createElement(DropMode, {
      value: 1,
      onChange: () => {},
      conflict: true,
      conflictReason: "牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前为 普通）",
      showReason: false,
    }),
  );
  assert.match(compactHtml, /class="drop-rule field-conflict"/);
  assert.match(compactHtml, /title="牛头天王的恩宠仅在 稀有度 5 · 深处 掉落（当前为 普通）"/);
  assert.doesNotMatch(compactHtml, /field-conflict-note/);
});
