import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { installPC30001, type GameData, type GameLanguage } from "../../tauri/pc30001-data";
import { scrollEffectMetadata } from "../../workshop/scroll-effect-labels";
import locales from "../../workshop/ui-locales.json";

function makeFixture(locale: GameLanguage): GameData {
  const items: GameData["items"] = {};
  for (let i = 0; i < 3785; i++) {
    const id = i === 0 ? 0xdd82 : i === 1 ? 0xd523 : i;
    items[id] = { id, name: `${locale} item ${id}`, mode: 18, category: 0, subtype: 0, school: 0, set_id: 0, core: false, placeholder: false };
  }
  const effects: GameData["effects"] = {};
  const special = new Map<number, { name: string; journey_start: number | null }>([
    [0x1355, { name: `${locale} Spirit Force Charge`, journey_start: 1 }],
    [0x2ad6, { name: `${locale} Spirit Force Charge`, journey_start: 4 }],
    [0x190a, { name: `${locale} Onmyo Damage`, journey_start: 1 }],
    [0x190b, { name: `${locale} Onmyo Damage`, journey_start: 1 }],
    [0x0044, { name: `${locale} Attack Bonus`, journey_start: null }],
    [0x23e8, { name: `${locale} Attack Bonus`, journey_start: null }],
  ]);
  let index = 0;
  for (const [id, meta] of special) {
    effects[id] = {
      id,
      name: meta.name,
      argument: null,
      group: 0,
      category: 0,
      star: false,
      raw_rarity_tier: 2,
      journey_start: meta.journey_start,
      scroll_special: false,
      scroll_weights: [100],
    };
    index++;
  }
  for (let id = 0x4000; index < 3997; id++, index++) {
    effects[id] = {
      id,
      name: `${locale} effect ${id}`,
      argument: null,
      group: 0,
      category: 0,
      star: false,
      raw_rarity_tier: 0,
      journey_start: 1,
      scroll_special: false,
      scroll_weights: [100],
    };
  }
  return {
    locale,
    items,
    effects,
    terrain_effect_names: { 36: `${locale} crucible` },
    levels: { first: 1, last: 1, displayed: [350] },
    possessed_keys: [81],
    rules: [{ id: 82, name: `${locale} rule`, qualifier: "", presentation: { kind: "percent", value: 5 }, suffix: "+5%" }],
    enemies: [{ id: 81, name: `${locale} enemy` }],
  };
}

test("scrollEffectMetadata hides raw hex codes when showIds is false", () => {
  installPC30001(makeFixture("zh-CN"), makeFixture("en-US"), makeFixture("ja-JP"));

  // Distinct journey_start: only journey scope shown, zero hex codes.
  const distinct = scrollEffectMetadata([
    { id: 0x1355, name: "zh-CN Spirit Force Charge" },
    { id: 0x2ad6, name: "zh-CN Spirit Force Charge" },
  ], false);
  assert.deepEqual([...distinct.entries()], [
    [0x1355, "一周目起"],
    [0x2ad6, "四周目起"],
  ]);
  for (const label of distinct.values()) {
    assert.doesNotMatch(label, /\b(?:1355|2AD6)\b/i);
  }

  // Same journey_start: human-readable non-hex ordinals (#1, #2).
  const sameJourney = scrollEffectMetadata([
    { id: 0x190a, name: "zh-CN Onmyo Damage" },
    { id: 0x190b, name: "zh-CN Onmyo Damage" },
  ]);
  assert.deepEqual([...sameJourney.entries()], [
    [0x190a, "一周目起 · #1"],
    [0x190b, "一周目起 · #2"],
  ]);
  for (const label of sameJourney.values()) {
    assert.doesNotMatch(label, /190[AB]/i);
  }

  // Missing journey_start: non-hex ordinals (#1, #2).
  const missingJourney = scrollEffectMetadata([
    { id: 0x0044, name: "zh-CN Attack Bonus" },
    { id: 0x23e8, name: "zh-CN Attack Bonus" },
  ], false);
  assert.deepEqual([...missingJourney.entries()], [
    [0x0044, "#1"],
    [0x23e8, "#2"],
  ]);
  for (const label of missingJourney.values()) {
    assert.doesNotMatch(label, /0044|23E8/i);
  }
});

test("scrollEffectMetadata includes hex codes when showIds is true", () => {
  installPC30001(makeFixture("zh-CN"), makeFixture("en-US"), makeFixture("ja-JP"));

  const withIds = scrollEffectMetadata([
    { id: 0x1355, name: "zh-CN Spirit Force Charge" },
    { id: 0x2ad6, name: "zh-CN Spirit Force Charge" },
    { id: 0x190a, name: "zh-CN Onmyo Damage" },
    { id: 0x190b, name: "zh-CN Onmyo Damage" },
    { id: 0x0044, name: "zh-CN Attack Bonus" },
    { id: 0x23e8, name: "zh-CN Attack Bonus" },
  ], true);
  assert.deepEqual([...withIds.entries()], [
    [0x1355, "一周目起 · 1355"],
    [0x2ad6, "四周目起 · 2AD6"],
    [0x190a, "一周目起 · 190A"],
    [0x190b, "一周目起 · 190B"],
    [0x0044, "0044"],
    [0x23e8, "23E8"],
  ]);
});

test("ScrollCard R5 revision tooltip interpolates paintingSlot in all locales", () => {
  const source = readFileSync(new URL("../../workshop/ScrollCard.tsx", import.meta.url), "utf8");
  const key = "添画第 {paint} 次成功，不洗词条预测第 {slot} 槽。";
  assert.ok(source.includes(key));
  assert.ok(source.includes("slot: revision.paintingSlot"));
  assert.doesNotMatch(source, /不洗词条预测第\s*7\s*槽/);
  const entry = (locales.ui as Record<string, string[]>)[key];
  assert.ok(entry && entry.length === 2);
  for (const template of [key, ...entry]) {
    assert.ok(template.includes("{paint}"), `missing {paint} in ${template}`);
    assert.ok(template.includes("{slot}"), `missing {slot} in ${template}`);
    assert.doesNotMatch(template, /7/);
  }
});
