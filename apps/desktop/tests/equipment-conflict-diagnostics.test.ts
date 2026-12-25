import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  effectTierRequirement,
  graceOnlyInTierPools,
  formatAffixSlotMismatchReason,
  formatDisabledOptionReason,
  isHeldPurifiedGrace,
  resolveEffectiveSlotRoles,
  type TierRuleSnapshot,
} from "../../workshop/equipment-conflict-diagnostics";
import { DropMode } from "../../workshop/DropMode";

const GOZU_GRACE_ID = 20120;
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

test("PC 3.0.2.0 / 3.1.1.0 Grace mode words constrain each R5 switch on eligible equipment", () => {
  // check_catalog Chinese effect rows, mode_word & 7. R5-only snapshots isolate the mask gate.
  const rows = [
    [10671, "藏王权现的恩宠", 1],
    [60894, "爱宕权现的恩宠", 1],
    [20207, "地藏菩萨的恩宠", 4],
    [20120, "牛头天王的恩宠", 4],
    [25939, "天照大神的恩宠", 7],
  ] as const;
  const dir = process.env.NIOH3_PC3_CATALOG_TEST_DIR;
  if (dir) {
    const { effects } = JSON.parse(readFileSync(join(dir, "zh-CN.json"), "utf8"));
    for (const [id, name, word] of rows) {
      const effect = effects[id];
      assert.deepEqual([effect.id, effect.name, effect.mode_word & 7, effect.raw_rarity_tier], [id, name, word, 5]);
    }
  }
  const masks = [1, 2, 4] as const;
  const tiers = masks.map(dropMask => ({
    rarity: 5, dropMask, graces: rows.filter(([, , word]) => word & dropMask).map(([id]) => id),
  }));
  for (const [id, name, word] of rows) {
    for (const mask of masks) {
      for (const rarity of [4, 5]) {
        assert.equal(effectTierRequirement(id, name, rarity, mask, []), null);
        const req = effectTierRequirement(id, name, rarity, mask, tiers);
        if (rarity === 5 && (word & mask)) {
          assert.equal(req, null);
          continue;
        }
        assert.ok(req?.authoritative && req.quickAction);
        assert.deepEqual(req.allowedMasks, masks.filter(m => word & m));
        assert.equal(req.quickAction.dropMask, word === 7 ? mask : word);
        assert.equal(effectTierRequirement(id, name, req.quickAction.rarity, req.quickAction.dropMask, tiers), null);
      }
    }
  }
});

test("random slots reject Grace-only effects before offering a tier switch", () => {
  const id = 10671;
  const tiers = [{ rarity: 5, dropMask: 1, graces: [id] }] as const;
  assert.ok(graceOnlyInTierPools(id, tiers));
  for (const pool of ["random_pool", "skill_pool"]) {
    assert.equal(graceOnlyInTierPools(id, [{ ...tiers[0], [pool]: [{ effect_id: id }] }]), false);
  }
  const result = formatAffixSlotMismatchReason({
    effectId: id, effectName: "藏王权现的恩宠", slotRole: "random", usedCount: 1, roleCap: 5,
    currentRarity: 4, currentDropMask: 4, tierSnapshots: tiers,
  });
  assert.match(result.message, /仅出现在恩宠槽位/);
  assert.equal(result.tierReq, null);
});

test("FB-03: purified 5-affix R5 Crucible weapon resolves slot 5 as Grace and admits held purified_r4_grace without relaxing non-qualifying items", () => {
  const staticR5Roles = ["hell", "random", "random", "random", "random", "grace"] as const;
  const purifiedAudit = {
    natural: true,
    verdict: "natural",
    findings: [],
    info: [{ code: "crucible_r5_purification_five_affixes" }],
  };

  // Qualifying R5 Crucible weapon (e.g. Yamatai Sword 0xED80 / Grudge Sword & Shield 0x98D8)
  const effective = resolveEffectiveSlotRoles({
    adding: false,
    rulesRoles: staticR5Roles,
    rowRarity: 5,
    rowHell: true,
    draftRarity: 5,
    draftHell: true,
    audit: purifiedAudit,
  });
  assert.deepEqual(effective, ["hell", "random", "random", "random", "grace"]);

  // Explicit authoritative audit.roles is honored when present
  const fromAuditRoles = resolveEffectiveSlotRoles({
    adding: false,
    rulesRoles: staticR5Roles,
    rowRarity: 5,
    rowHell: true,
    draftRarity: 5,
    draftHell: true,
    audit: { ...purifiedAudit, roles: ["hell", "random", "random", "random", "grace"] },
  });
  assert.deepEqual(fromAuditRoles, ["hell", "random", "random", "random", "grace"]);

  // Non-qualifying controls keep static 6-slot rules.roles
  for (const override of [
    { adding: true },
    { rowRarity: 4, draftRarity: 4 },
    { draftRarity: 4 },
    { rowHell: false, draftHell: false },
    { draftHell: false },
    { audit: { natural: false, verdict: "unnatural", findings: [{ code: "not_in_pool" }], info: [{ code: "crucible_r5_purification_five_affixes" }] } },
    { audit: { natural: true, verdict: "natural", findings: [], info: [] } },
  ]) {
    const roles = resolveEffectiveSlotRoles({
      adding: false,
      rulesRoles: staticR5Roles,
      rowRarity: 5,
      rowHell: true,
      draftRarity: 5,
      draftHell: true,
      audit: purifiedAudit,
      ...override,
    });
    assert.deepEqual(roles, staticR5Roles, JSON.stringify(override));
  }

  // Held purified_r4_grace (Grace of Jurojin 0xB24F) admitted ONLY when unchanged on Grace slot of natural R5 item
  const JUROJIN_GRACE = 0xb24f;
  assert.equal(isHeldPurifiedGrace({
    adding: false,
    slotRole: "grace",
    effectId: JUROJIN_GRACE,
    savedEffectId: JUROJIN_GRACE,
    rowRarity: 5,
    rowHell: true,
    draftRarity: 5,
    draftHell: true,
    audit: purifiedAudit,
    isKnownGrace: true,
  }), true);

  for (const override of [
    { adding: true },
    { slotRole: "random" as const },
    { effectId: 0x4eef },
    { draftRarity: 4 },
    { draftHell: false },
    { isKnownGrace: false },
    { audit: { natural: false, verdict: "unnatural", findings: [{ code: "not_in_pool" }] } },
  ]) {
    assert.equal(isHeldPurifiedGrace({
      adding: false,
      slotRole: "grace",
      effectId: JUROJIN_GRACE,
      savedEffectId: JUROJIN_GRACE,
      rowRarity: 5,
      rowHell: true,
      draftRarity: 5,
      draftHell: true,
      audit: purifiedAudit,
      isKnownGrace: true,
      ...override,
    }), false, JSON.stringify(override));
  }

  // Copy for crucible_r5_purification_five_affixes has zero "待实机核实" across all 3 locales
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  const key = "符合游戏原生的地狱武器净化异常（已知游戏 Bug）：R4 升至 R5 时仅保留 5 条词条且恩宠位于第 5 槽，其他检查均通过。";
  assert.ok(locales.ui[key], "Missing 3-locale translation for crucible_r5_purification_five_affixes");
  assert.doesNotMatch(key, /待实机核实/);
  assert.doesNotMatch(locales.ui[key][0], /pending/i);
  assert.doesNotMatch(locales.ui[key][1], /確認待ち/);

  // Copy for crucible_r5_five_effect_window has zero pending-verification copy across all 3 locales
  const windowKey = "这件 5 词条神宝地狱武器未同时满足原生净化异常的全部条件，暂无法确认其来源。";
  assert.ok(locales.ui[windowKey], "Missing 3-locale translation for crucible_r5_five_effect_window");
  assert.doesNotMatch(windowKey, /待实机核实/);
  assert.doesNotMatch(locales.ui[windowKey][0], /verification is pending|pending/i);
  assert.doesNotMatch(locales.ui[windowKey][1], /実機確認待ち|確認待ち/);
});
