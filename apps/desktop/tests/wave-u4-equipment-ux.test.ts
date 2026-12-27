import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { DROP_TIER_OPTIONS, DropMode, dropTierLabel } from "../../workshop/DropMode";
import {
  findHigherTierHint,
  QUICK_SWITCH_NORMAL_R5,
  QUICK_SWITCH_DEPTHS,
  QUICK_SWITCH_WAR_REALM,
  tierGuidanceInfo,
} from "../../workshop/equipment-tier-guidance";
import { effectTierRequirement } from "../../workshop/equipment-conflict-diagnostics";
import { errorText, publicError } from "../../workshop/public-errors";

const repoFile = (path: string) => new URL("../../../" + path, import.meta.url);
const readSource = (path: string) => readFileSync(repoFile(path), "utf8");

test("DropMode renders three prominent radio boxes for normal, calamity, and depths", () => {
  assert.deepEqual(
    DROP_TIER_OPTIONS.map(option => [option.mask, option.label]),
    [[1, "普通"], [2, "战界"], [4, "深处"]],
  );
  assert.equal(dropTierLabel(1), "普通");
  assert.equal(dropTierLabel(2), "战界");
  assert.equal(dropTierLabel(4), "深处");

  const html = renderToStaticMarkup(
    React.createElement(DropMode, { value: 2, onChange: () => {} }),
  );
  assert.match(html, /role="radiogroup"/);
  assert.match(html, /aria-label="掉落规则"/);
  assert.match(html, /aria-checked="false"[^>]*data-drop-mask="1"/);
  assert.match(html, /aria-checked="true"[^>]*data-drop-mask="2"/);
  assert.match(html, /aria-checked="false"[^>]*data-drop-mask="4"/);
  assert.match(html, /drop-rule-box active/);
  assert.match(html, />普通</);
  assert.match(html, />战界</);
  assert.match(html, />深处</);
});

test("errorText and publicError adapt preview mismatch wording for equipment vs scroll", () => {
  const raw = "Error: CANDIDATE_REJECTED: Native builder output differs from reviewed record";
  const eq = errorText(new Error(raw), "equipment");
  const sc = errorText(new Error(raw), "scroll");
  assert.equal(
    eq,
    "装备构造结果未通过核对。请先查看本次添加状态，结果未确认前不要重复添加。",
  );
  assert.match(publicError(raw, "scroll"), /游戏生成的绘卷与预期不一致/);
  assert.equal(sc, raw);
  assert.doesNotMatch(eq, /绘卷/);

  // Custom fallback strings remain supported when not equal to "scroll" | "equipment".
  assert.equal(errorText(undefined, "核对失败"), "核对失败");
  assert.equal(errorText(undefined, "自定义提示", "equipment"), "自定义提示");

  const locales = JSON.parse(readSource("apps/workshop/ui-locales.json")) as {
    ui: Record<string, [string, string]>;
  };
  assert.deepEqual(locales.ui[eq], [
    "The equipment build result failed verification. Check this addition's status first and do not add again until the result is confirmed.",
    "装備の構築結果が確認に通りませんでした。まず今回の追加状態を確認し、結果が確定するまで重複して追加しないでください。",
  ]);

  // Equipment conflict / infeasible wording also replaces scroll terminology.
  const infeasible = publicError(
    "INVALID_REQUEST: the selected effect combination has no solution in the native generation structure: 0x2614 and 0x6CE3 belong to native conflict groups",
    "equipment",
  );
  assert.match(infeasible, /同一件装备/);
  assert.doesNotMatch(infeasible, /绘卷/);
});

test("tier guidance offers one-click R5 upgrades and unlock-on-search hints", () => {
  const normalR4 = tierGuidanceInfo(4, 1);
  assert.equal(normalR4.kind, "locked_normal_low");
  assert.deepEqual(normalR4.actions, [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS]);

  const normalR5 = tierGuidanceInfo(5, 1);
  assert.equal(normalR5.kind, "locked_normal_r5");
  assert.deepEqual(normalR5.actions, [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS]);

  const warR5 = tierGuidanceInfo(5, 2);
  assert.equal(warR5.kind, "war_realm_r5");
  assert.deepEqual(warR5.actions, [QUICK_SWITCH_DEPTHS]);

  const depthsR5 = tierGuidanceInfo(5, 4);
  assert.equal(depthsR5.kind, "depths_r5");
  assert.deepEqual(depthsR5.actions, []);

  const catalog = [
    { id: 25939, name: "天照大神的恩宠" },
    { id: 11014, name: "咒之深奥" },
    { id: 1, name: "近距离攻击伤害" },
  ];
  const currentIds = new Set([1]);
  assert.equal(findHigherTierHint("天照", currentIds, 4, 1, catalog), null);

  const depthHint = findHigherTierHint("深奥", currentIds, 5, 2, catalog);
  assert.ok(depthHint);
  assert.equal(depthHint.matches[0].requiredLabel, "需 R5 · 深处");
  assert.deepEqual(depthHint.actions, [QUICK_SWITCH_DEPTHS]);

  // Already unlocked at R5 Depths -> no hint shown.
  assert.equal(findHigherTierHint("天照", currentIds, 5, 4, catalog), null);
});

test("LiveEquipmentAdd top review panel, bounded seed list, and arc.css color hygiene", () => {
  const liveAdd = readSource("apps/workshop/LiveEquipmentAdd.tsx");
  const statusIdx = liveAdd.indexOf("live-equipment-status-card");
  const layoutIdx = liveAdd.indexOf("live-equipment-layout");
  assert.ok(statusIdx > 0 && layoutIdx > statusIdx, "top status card must render above layout");
  assert.match(liveAdd, /data-action="new-equipment" className="primary"/);
  assert.match(liveAdd, /pendingAction==="prepare" \? "正在请求游戏生成预览…"/);
  assert.match(liveAdd, /scrollIntoView\(\{ behavior: "smooth", block: "nearest" \}\)/);

  const arc = readSource("apps/workshop/arc.css");
  assert.equal((arc.match(/#[0-9a-fA-F]{3,8}\b/g) || []).length, 0, "arc.css must contain zero hex colors");
  assert.match(arc, /\.seed-outcomes\{[^}]*max-height:280px[^}]*overflow-y:auto/);
  assert.match(arc, /\.live-equipment-prepare\{[^}]*position:sticky;bottom:0/);
  assert.match(arc, /\.live-equipment-add button\.primary/);
});

test("M2: seed lookup shows the top status card without a premature terminal reset button", () => {
  const liveAdd = readSource("apps/workshop/LiveEquipmentAdd.tsx");
  const seedSearch = readSource("apps/workshop/LiveEquipmentSeedSearch.tsx");
  assert.match(liveAdd, /type PendingAction = [^\n]*"seed_search"/);
  assert.match(liveAdd, /seed_search:\s*"正在按词条查找匹配种子，查找完成前下方表单已锁定"/);
  assert.match(liveAdd, /const showStatusCard = !!\(pendingAction \|\| busy \|\| operation \|\| result \|\| message \|\| recoveryMessage\);/);
  assert.match(liveAdd, /onSearching=\{value=>setPendingAction\(prev=>value\?"seed_search":prev==="seed_search"\?null:prev\)\}/);
  assert.match(liveAdd, /const settledOperation = !!operation && isSettledEquipmentAddResult\(result\);/);
  assert.match(liveAdd, /\{operation && \([\s\S]*?\{settledOperation && \([\s\S]*?data-action="new-equipment"/);
  assert.match(liveAdd, /if\(!settledOperation\|\|busy\|\|running\.current\)return;/);
  assert.match(seedSearch, /onSearching\?\.\(true\)/);
  assert.match(seedSearch, /callbacks\.current\.onSearching\?\.\(false\)/);
  const locales = JSON.parse(readSource("apps/workshop/ui-locales.json")) as {
    ui: Record<string, [string, string]>;
  };
  assert.ok(locales.ui["正在按词条查找匹配种子，查找完成前下方表单已锁定"]?.length === 2);
});

test("PC 3.0.2.0 / 3.1.1.0 Grace hints respect Normal, Depths and Hell restrictions", () => {
  const normal = [{ id: 10671, name: "藏王权现的恩宠" }, { id: 60894, name: "爱宕权现的恩宠" }];
  const depths = [{ id: 20207, name: "地藏菩萨的恩宠" }, { id: 20120, name: "牛头天王的恩宠" }];
  const catalog = [...normal, ...depths];
  for (const { id, name } of normal) {
    // Each equipment style admits only its own Normal-only Grace.
    const tiers = [{ rarity: 5, dropMask: 1, graces: [id] }] as const;
    for (const [rarity, mask] of [[4, 1], [5, 2], [5, 4]] as const) {
      const req = effectTierRequirement(id, name, rarity, mask, tiers);
      const hint = findHigherTierHint(name, new Set(), rarity, mask, catalog, tiers);
      assert.equal(req?.requiredLabel, "稀有度 5 · 普通");
      assert.deepEqual(req?.quickAction, { rarity: 5, dropMask: 1, label: "切到 R5 · 普通" });
      assert.equal(hint?.matches[0].requiredLabel, req.requiredLabel);
      assert.deepEqual(hint?.actions, [QUICK_SWITCH_NORMAL_R5]);
      assert.equal(findHigherTierHint(name, new Set([id]), rarity, mask, catalog, tiers), null);
    }
    assert.equal(effectTierRequirement(id, name, 5, 1, tiers), null);
    assert.equal(findHigherTierHint(name, new Set(), 5, 1, catalog, tiers), null);
  }

  const tiers = [{ rarity: 5, dropMask: 4, graces: depths.map(e => e.id) }] as const;
  for (const { id, name } of depths) {
    for (const [rarity, mask] of [[4, 1], [5, 1], [5, 2]] as const) {
      const req = effectTierRequirement(id, name, rarity, mask, tiers);
      const hint = findHigherTierHint(name, new Set(), rarity, mask, catalog, tiers);
      assert.equal(req?.requiredLabel, "稀有度 5 · 深处");
      assert.deepEqual(req?.quickAction, QUICK_SWITCH_DEPTHS);
      assert.equal(hint?.matches[0].requiredLabel, req.requiredLabel);
      assert.deepEqual(hint?.actions, [QUICK_SWITCH_DEPTHS]);
    }
    assert.equal(effectTierRequirement(id, name, 5, 4, tiers), null);
    assert.equal(findHigherTierHint(name, new Set(), 5, 4, catalog, tiers), null);
  }
  const hellTiers = [{ rarity: 5, dropMask: 4, graces: [20120] }] as const;
  assert.equal(findHigherTierHint("地藏", new Set(), 5, 1, catalog, hellTiers), null);
  const all = [...catalog, { id: 25939, name: "天照大神的恩宠" }];
  const masks = [1, 2, 4] as const;
  const amaterasu = masks.map(dropMask => ({ rarity: 5, dropMask, graces: [25939] }));
  for (const mask of masks) {
    for (const rarity of [4, 5]) {
      for (const { name } of all) {
        assert.equal(findHigherTierHint(name, new Set(), rarity, mask, all, []), null);
      }
      const hint = findHigherTierHint("天照", new Set(), rarity, mask, all, amaterasu);
      assert.deepEqual(hint?.actions.map(action => action.dropMask) ?? [], rarity === 4 ? [mask] : []);
      assert.equal(findHigherTierHint("天照", new Set(), rarity, mask, all,
        [...amaterasu, { rarity: 4, dropMask: mask, graces: [25939] }]), null);
    }
  }
  assert.equal(findHigherTierHint("unknown", new Set(), 4, 1, [{ id: -1, name: "unknown" }]), null);
});

test("every picker action unlocks a visible match across all seven mask combinations", () => {
  const catalog = [{ id: 99, name: "Test Grace" }];
  const masks = [1, 2, 4] as const;
  for (let word = 1; word <= 7; word++) {
    const tiers = masks.map(dropMask => ({ rarity: 5, dropMask, graces: word & dropMask ? [99] : [] }));
    for (const mask of masks) {
      for (const rarity of [4, 5]) {
        const hint = findHigherTierHint("Grace", new Set(), rarity, mask, catalog, tiers);
        if (rarity === 5 && (word & mask)) {
          assert.equal(hint, null);
          continue;
        }
        assert.ok(hint?.actions.length);
        if (word & mask) assert.deepEqual(hint.actions.map(a => a.dropMask), [mask]);
        if (word === 6 && mask === 1) assert.deepEqual(hint.actions, [QUICK_SWITCH_WAR_REALM, QUICK_SWITCH_DEPTHS]);
        for (const action of hint.actions) {
          assert.ok(word & action.dropMask);
          assert.equal(effectTierRequirement(99, "Test Grace", action.rarity, action.dropMask, tiers), null);
        }
      }
    }
  }
  const many = Array.from({ length: 5 }, (_, id) => ({ id, name: "Grace " + id }));
  const truncated = findHigherTierHint("Grace", new Set(), 4, 1, many, [
    { rarity: 5, dropMask: 1, graces: [0, 1, 2, 3] }, { rarity: 5, dropMask: 4, graces: [4] },
  ]);
  assert.equal(truncated?.totalCount, 5);
  assert.deepEqual(truncated.actions, [QUICK_SWITCH_NORMAL_R5]);
});

test("editor and live pickers exclude dimmed rows and respect slot-specific pools", () => {
  const editor = readSource("apps/workshop/CharacterEditor.tsx");
  const live = readSource("apps/workshop/LiveEquipmentSeedSearch.tsx");
  assert.ok(editor.includes("new Set(provide().map(candidate => candidate.id))"));
  assert.ok(live.includes("new Set(candidates().map(candidate => candidate.id))"));
  assert.ok(editor.includes("!tierSnapshots.length ? renderTierUnlockHint(slotCandidates)"));
  const rows = editor.slice(editor.indexOf("for (const id of tierPoolIds)"));
  assert.match(rows, /role === "random" && graceOnlyInTierPools.*?"slot_role".*?continue;.*?effectTierRequirement/s);
});
