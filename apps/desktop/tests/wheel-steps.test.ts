import assert from "node:assert/strict";
import { test } from "node:test";
import { wheelSteps } from "../../workshop/wheel-steps";

test("every notch of a fast spin counts, however close together", () => {
  const step = wheelSteps();
  const moved = Array.from({ length: 12 }, (_, i) => step(100, i * 5)).reduce((a, b) => a + b, 0);
  assert.equal(moved, 12);
});

test("one event that carries several notches moves several items", () => {
  assert.equal(wheelSteps()(300, 0), 3);
  assert.equal(wheelSteps()(-300, 0), -3);
});

test("small touchpad movement adds up; a pause or a turn starts over", () => {
  const step = wheelSteps();
  assert.deepEqual([step(12, 0), step(12, 16), step(12, 32)], [0, 0, 1]);
  assert.deepEqual([step(20, 48), step(20, 1000)], [0, 0]);
  assert.deepEqual([step(-20, 1010), step(-20, 1020)], [0, -1]);
});
