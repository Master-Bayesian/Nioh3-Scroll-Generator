import assert from "node:assert/strict";
import test from "node:test";
import { computeEffectPickerPlacement, intersectVerticalBounds } from "../../workshop/EffectPicker";

test("opens upward near the bottom of .character-side and clamps to available space", () => {
  const result = computeEffectPickerPlacement({
    inputRect: { top: 580, bottom: 612, width: 240, height: 32 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(result.outOfBounds, false);
  assert.equal(result.placement.upward, true);
  assert.equal(result.placement.maxHeight, 349);
  const listTop = 580 - 2 - result.placement.maxHeight;
  assert.ok(listTop >= 218.19);
});

test("flips downward or shrinks maxHeight after scrolling .character-side down", () => {
  // Partial scroll (~100px): still upward, shrunk to stay strictly below container top.
  const partial = computeEffectPickerPlacement({
    inputRect: { top: 480, bottom: 512, width: 240, height: 32 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(partial.outOfBounds, false);
  assert.equal(partial.placement.upward, true);
  assert.equal(partial.placement.maxHeight, 249);
  assert.ok(480 - 2 - partial.placement.maxHeight >= 218.19);

  // Deeper scroll (~175px): flips downward and stays above the equipment dock.
  const deeper = computeEffectPickerPlacement({
    inputRect: { top: 405, bottom: 437, width: 240, height: 32 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(deeper.outOfBounds, false);
  assert.equal(deeper.placement.upward, false);
  assert.equal(deeper.placement.maxHeight, 223);
  assert.ok(437 + 2 + deeper.placement.maxHeight <= 670);
});

test("clamps below 120px instead of forcing an overflowing minimum height", () => {
  const tight = computeEffectPickerPlacement({
    inputRect: { top: 250, bottom: 282, width: 240, height: 32 },
    parentRect: { top: 200, bottom: 360 },
    dockTop: 350,
    viewportHeight: 400,
  });
  assert.equal(tight.outOfBounds, false);
  assert.equal(tight.placement.upward, false);
  assert.equal(tight.placement.maxHeight, 58);
  assert.ok(282 + 2 + tight.placement.maxHeight <= 350);

  const ultraTight = computeEffectPickerPlacement({
    inputRect: { top: 224, bottom: 256, width: 240, height: 32 },
    parentRect: { top: 200, bottom: 290 },
    dockTop: 284,
    viewportHeight: 320,
  });
  assert.equal(ultraTight.outOfBounds, false);
  assert.equal(ultraTight.placement.upward, false);
  assert.equal(ultraTight.placement.maxHeight, 18);
  assert.ok(256 + 2 + ultraTight.placement.maxHeight <= 284);
});

test("marks input out of bounds once scrolled completely past topBound or bottomBound", () => {
  const above = computeEffectPickerPlacement({
    inputRect: { top: 180, bottom: 212, width: 240, height: 32 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(above.outOfBounds, true);

  const belowDock = computeEffectPickerPlacement({
    inputRect: { top: 668, bottom: 700, width: 240, height: 32 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(belowDock.outOfBounds, true);
});

test("returns safe default placement when element rect is empty", () => {
  const zero = computeEffectPickerPlacement({
    inputRect: { top: 0, bottom: 0, width: 0, height: 0 },
    parentRect: { top: 218.19, bottom: 710 },
    dockTop: 670,
    viewportHeight: 720,
  });
  assert.equal(zero.outOfBounds, false);
  assert.deepEqual(zero.placement, { upward: false, maxHeight: 360 });
});

test("intersects nested clipping section bounds and flips upward with maxHeight 338", () => {
  const work = { top: 50, bottom: 850 };
  const section = { top: 200, bottom: 600 };
  const parentRect = intersectVerticalBounds([work, section]);
  assert.deepEqual(parentRect, { top: 200, bottom: 600 });
  const result = computeEffectPickerPlacement({
    inputRect: { top: 550, bottom: 582, width: 240, height: 32 },
    parentRect,
    viewportHeight: 900,
  });
  assert.equal(result.outOfBounds, false);
  assert.equal(result.placement.upward, true);
  assert.equal(result.placement.maxHeight, 338);
});
