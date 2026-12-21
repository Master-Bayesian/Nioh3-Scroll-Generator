import assert from "node:assert/strict";
import { test } from "node:test";
import type { Item } from "../../../packages/contracts/equipment-batch";
import { emptyFilter, matches, starEffectOptions } from "../../workshop/equipment-batch-model";

const MELEE_STAR = 0x101;
const GOLD_STAR = 0x102;
const DROP_STAR = 0x103;
const DUP_A = 0x201;
const DUP_B = 0x202;

const names = new Map<number, string>([
  [MELEE_STAR, "近距离攻击伤害"],
  [GOLD_STAR, "获得金钱"],
  [DROP_STAR, "物品掉落率"],
  [DUP_A, "重复星标词条"],
  [DUP_B, "重复星标词条"],
]);

function makeItem(slot: number, effects: { effect_id: number; star: boolean; value?: number }[]): Item {
  return {
    container: "bag",
    slot,
    item_id: 100 + slot,
    record_ref: {
      container: "bag",
      slot,
      item_id: 100 + slot,
      inventory_key: 1000 + slot,
      serial: String(slot),
      record_sha256: "a".repeat(64),
    },
    class: "armor",
    rarity: 5,
    locked: true,
    favorite: false,
    equipped: false,
    level: 190,
    plus: 10,
    set_bonus_plus: false,
    hell: false,
    enhanced_skill: 0,
    defiled: false,
    has_star: effects.some(e => e.star),
    grace_id: null,
    set_id: null,
    legality: "natural",
    effects: effects.map(e => ({ effect_id: e.effect_id, star: e.star, value: e.value ?? 50 })),
  };
}

const text = () => "测试装备";

const fixtureItems: Item[] = [
  makeItem(0, [{ effect_id: MELEE_STAR, star: true }]),
  makeItem(1, [{ effect_id: GOLD_STAR, star: true }]),
  makeItem(2, [
    { effect_id: GOLD_STAR, star: true },
    { effect_id: MELEE_STAR, star: true },
  ]),
  makeItem(3, [{ effect_id: GOLD_STAR, star: false }]),
  makeItem(4, [
    { effect_id: DROP_STAR, star: true },
    { effect_id: MELEE_STAR, star: false },
  ]),
  makeItem(5, [
    { effect_id: DUP_A, star: true },
    { effect_id: DUP_B, star: true },
  ]),
];

test("emptyFilter has empty star effect filter lists and matches every item", () => {
  assert.deepEqual(emptyFilter.includeStarEffects, []);
  assert.deepEqual(emptyFilter.excludeStarEffects, []);
  const matched = fixtureItems.filter(row => matches(row, emptyFilter, text));
  assert.equal(matched.length, fixtureItems.length);
});

test("includeStarEffects keeps items with ANY selected star effect and ignores non-star same IDs", () => {
  const onlyGoldStar = fixtureItems.filter(row =>
    matches(row, { ...emptyFilter, includeStarEffects: [GOLD_STAR] }, text),
  );
  assert.deepEqual(onlyGoldStar.map(r => r.slot), [1, 2]);

  const goldOrDropStar = fixtureItems.filter(row =>
    matches(row, { ...emptyFilter, includeStarEffects: [GOLD_STAR, DROP_STAR] }, text),
  );
  assert.deepEqual(goldOrDropStar.map(r => r.slot), [1, 2, 4]);
});

test("excludeStarEffects removes items with ANY excluded star effect and ignores non-star same IDs", () => {
  const noMeleeStar = fixtureItems.filter(row =>
    matches(row, { ...emptyFilter, excludeStarEffects: [MELEE_STAR] }, text),
  );
  // Slot 4 has MELEE_STAR with star=false so it MUST remain included!
  assert.deepEqual(noMeleeStar.map(r => r.slot), [1, 3, 4, 5]);
});

test("combined include + exclude keeps ✦ 近距离攻击伤害 safe while targeting ✦ 获得金钱", () => {
  const junkGold = fixtureItems.filter(row =>
    matches(row, {
      ...emptyFilter,
      includeStarEffects: [GOLD_STAR],
      excludeStarEffects: [MELEE_STAR],
    }, text),
  );
  // Slot 1 has ✦ 获得金钱 only. Slot 2 has both so it is excluded. Slot 3 has non-star 获得金钱 so excluded.
  assert.deepEqual(junkGold.map(r => r.slot), [1]);
});

test("starEffectOptions counts unique items per star effect, ignores non-stars, and disambiguates duplicate names", () => {
  const options = starEffectOptions(fixtureItems, id => names.get(id));
  assert.equal(options.find(o => o.id === GOLD_STAR)?.count, 2);
  assert.equal(options.find(o => o.id === GOLD_STAR)?.label, "获得金钱");
  assert.equal(options.find(o => o.id === MELEE_STAR)?.count, 2);
  assert.equal(options.find(o => o.id === MELEE_STAR)?.label, "近距离攻击伤害");
  assert.equal(options.find(o => o.id === DROP_STAR)?.count, 1);
  assert.equal(options.find(o => o.id === DUP_A)?.label, `重复星标词条 [#${DUP_A}]`);
  assert.equal(options.find(o => o.id === DUP_B)?.label, `重复星标词条 [#${DUP_B}]`);
  assert.equal(new Set(options.map(o => o.label)).size, options.length);
});

test("star effect options reset cleanly across containers", () => {
  const storehouseItem: Item = {
    ...makeItem(0, [{ effect_id: DROP_STAR, star: true }]),
    container: "storehouse",
  };
  const all = [...fixtureItems, storehouseItem];
  const bagOpts = starEffectOptions(all.filter(r => r.container === "bag"), id => names.get(id));
  const storeOpts = starEffectOptions(all.filter(r => r.container === "storehouse"), id => names.get(id));
  assert.equal(bagOpts.length, 5);
  assert.deepEqual(storeOpts.map(o => ({ id: o.id, count: o.count })), [{ id: DROP_STAR, count: 1 }]);
});
