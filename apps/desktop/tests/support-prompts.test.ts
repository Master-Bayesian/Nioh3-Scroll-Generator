import assert from "node:assert/strict";
import test from "node:test";
import {
  DAYS_BEFORE_PROMPT, PROMPT_INTERVAL_MS, USES_BEFORE_PROMPT,
  parseHistory, promptDue, withUse, type SupportHistory,
} from "../../workshop/support-prompts";

const day = (n: number) => new Date(2027, 0, n, 12);
const fresh = parseHistory(null);
function use(history: SupportHistory, count: number, on: Date) {
  for (let i = 0; i < count; i++) history = withUse(history, on);
  return history;
}

test("the line needs both enough uses and enough different days", () => {
  assert.equal(promptDue(use(fresh, 50, day(1)), day(1)), false);
  const threeDays = withUse(withUse(withUse(fresh, day(1)), day(2)), day(9));
  assert.equal(promptDue(threeDays, day(9)), false);
  const nine = use(threeDays, USES_BEFORE_PROMPT - 4, day(9));
  assert.equal(promptDue(nine, day(9)), false);
  assert.equal(promptDue(withUse(nine, day(9)), day(9)), true);
});

test("the line waits for the full interval after it was shown", () => {
  const ready = use(withUse(withUse(fresh, day(1)), day(2)), USES_BEFORE_PROMPT, day(3));
  assert.equal(ready.kind, "asking");
  if (ready.kind !== "asking") return;
  const shown = { ...ready, shownAt: day(3).getTime() };
  assert.equal(promptDue(shown, new Date(shown.shownAt + PROMPT_INTERVAL_MS - 1)), false);
  assert.equal(promptDue(shown, new Date(shown.shownAt + PROMPT_INTERVAL_MS)), true);
  // A clock set back never brings it back early.
  assert.equal(promptDue(shown, day(1)), false);
});

test("an opt-out survives a restart and every later use", () => {
  const stopped = parseHistory(JSON.stringify({ kind: "opted_out" }));
  assert.deepEqual(use(stopped, 100, day(20)), { kind: "opted_out" });
  assert.equal(promptDue(stopped, day(20)), false);
});

test("damaged history never asks, because it may have held an opt-out", () => {
  for (const text of ["", "{", "null", "[]", '{"kind":"asking"}', '{"kind":"asking","uses":-1,"days":[],"shownAt":null}',
    '{"kind":"asking","uses":10,"days":[1,2,3],"shownAt":null}', '{"kind":"other"}'])
    assert.equal(parseHistory(text).kind, "silent", text);
});

test("a stored history keeps only what the rule needs", () => {
  const history = use(use(use(use(fresh, 9, day(1)), 9, day(2)), 9, day(3)), 9, day(4));
  assert.deepEqual(parseHistory(JSON.stringify(history)), history);
  assert.equal(history.kind === "asking" && history.uses, USES_BEFORE_PROMPT);
  assert.equal(history.kind === "asking" && history.days.length, DAYS_BEFORE_PROMPT);
});
