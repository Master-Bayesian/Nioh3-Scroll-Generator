import assert from "node:assert/strict";
import { test } from "node:test";
import { scrollValueClassification as classify } from "../../workshop/scroll-value-classification";

const range = (min: number) => Array.from({ length: 71 - min }, (_, i) => min + i);
const values = new Map([[3, range(54)], [4, range(62)], [5, range(66)]]);
const lookup = (rarity: number) => values.get(rarity);

test("effect 27627 at level 170 prefers the highest matching rarity", () => {
  assert.deepEqual(classify(58, 4, lookup), { kind: "inherited", sourceRarity: 3 });
  assert.deepEqual(classify(62, 5, lookup), { kind: "inherited", sourceRarity: 4 });
  assert.deepEqual(classify(58, 5, lookup), { kind: "inherited", sourceRarity: 3 });
  for (const rarity of [3, 4, 5]) {
    for (const raw of [53, 71]) assert.deepEqual(classify(raw, rarity, lookup), { kind: "non_native" });
    assert.deepEqual(classify(70, rarity, r => { assert.equal(r, rarity); return lookup(r); }), { kind: "native" });
  }
});

test("missing ranges defer warnings and never skip a possible higher source", () => {
  for (const missing of [3, 4, 5]) {
    assert.deepEqual(classify(58, 5, r => r === missing ? undefined : lookup(r)), { kind: "pending" });
  }
  assert.deepEqual(classify(53, 4, r => r === 4 ? lookup(r) : undefined), { kind: "pending" });
  assert.deepEqual(classify(65, 4, r => r === 4 ? [62, 70] : lookup(r)), { kind: "inherited", sourceRarity: 3 });
});
