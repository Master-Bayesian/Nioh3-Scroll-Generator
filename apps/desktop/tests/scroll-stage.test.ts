import assert from "node:assert/strict";
import { test } from "node:test";
import { initialScrollStage, type Sample } from "../../workshop/model";
import { resolveStage } from "../../workshop/scroll-stage";

const upgrade = (finishingEffects?: unknown[]) =>
  ({ masterpieceUpgrade: { finishingEffects } }) as unknown as Sample;
const repaint = { revisionPrediction: {} } as unknown as Sample;
const plain = {} as Sample;

test("until the player chooses, a card opens on the view the search matched", () => {
  for (const sample of [upgrade([]), repaint, plain])
    assert.equal(resolveStage(sample, undefined), initialScrollStage(sample));
});

test("one choice applies to every card that has the view", () => {
  for (const sample of [upgrade([]), upgrade([]), repaint])
    for (const choice of ["first_clear", "revision"] as const)
      assert.equal(resolveStage(sample, choice), choice);
});

test("a card without the chosen view keeps its own", () => {
  const bare = upgrade(undefined);
  assert.equal(resolveStage(bare, "finishing_touches"), initialScrollStage(bare));
  assert.equal(resolveStage(plain, "revision"), initialScrollStage(plain));
});
