import test from "node:test";
import assert from "node:assert/strict";
import { previewKey, removePreviews } from "../../workshop/preview-removal";

const cards = ["1", "2", "3", "4", "5"].map(seed => ({ seed, rarity: 4 as const }));
function remove(index: number, ...seeds: string[]) {
  const next = removePreviews(cards, index, new Set(seeds.map(seed => previewKey({ seed, rarity: 4 }))));
  return [next.results.map(card => card.seed).join(""), next.index, next.results[next.index]?.seed];
}

test("removing the viewed card shows the next one", () => {
  assert.deepEqual(remove(0, "1"), ["2345", 0, "2"]);
  assert.deepEqual(remove(3, "4"), ["1235", 3, "5"]);
});
test("removing the last card shows the new last one", () => {
  assert.deepEqual(remove(4, "5"), ["1234", 3, "4"]);
});
test("removing other cards keeps the viewed one in front", () => {
  assert.deepEqual(remove(3, "1", "2", "5"), ["34", 1, "4"]);
});
test("removing several cards with the viewed one shows the next kept card", () => {
  assert.deepEqual(remove(2, "1", "3", "4"), ["25", 1, "5"]);
});
test("removing every card leaves the first position", () => {
  assert.deepEqual(remove(3, "1", "2", "3", "4", "5"), ["", 0, undefined]);
});
test("the same ID at another rarity is a different card", () => {
  const next = removePreviews(cards, 0, new Set([previewKey({ seed: "1", rarity: 5 })]));
  assert.equal(next.results.length, 5);
});
