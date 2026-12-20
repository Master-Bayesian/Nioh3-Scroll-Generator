import assert from "node:assert/strict";
import {test} from "node:test";
import type {ShuraJadeValues} from "../../../packages/contracts/player-editor";
import rules from "../../../packages/contracts/shura-jade-rules.json";
import extension from "../../../packages/contracts/player-editor-extension.json";
import localeData from "../../workshop/ui-locales.json";
import {jadeGainAvailability, jadeGainMessages, jadeProgress, previewJadeGain} from "../../workshop/shura-jade-model";

const before: ShuraJadeValues = {
  owned: true, quantity: 54, count_a: 224, count_b: 224, stat: "224",
  unlocked: false, notification_pending: false, paid: 150, available: 74, ...jadeProgress(224),
};

test("Set 2 gains exactly seven across all four balances and sets the notification", () => {
  const result = previewJadeGain(before, "7");
  assert.equal(result.kind, "preview");
  if (result.kind !== "preview") return;
  const after = result.after;
  assert.deepEqual([after.quantity, after.count_a, after.count_b, after.stat], [61, 231, 231, "231"]);
  assert.deepEqual([after.available, after.cumulative_tier, after.next_threshold, after.attack_bonus, after.defense_bonus],
    [81, 22, 257, 33, 33]);
  assert.equal(after.notification_pending, true);
  assert.equal(before.notification_pending, false);
  const pending = previewJadeGain({...before, notification_pending: true}, "7");
  assert.equal(pending.kind === "preview" && pending.after.notification_pending, true);
});

test("raw acquisition count can exceed the final tier threshold", () => {
  const result = previewJadeGain({...before, quantity: 0, count_b: 9998}, "5");
  assert.equal(result.kind, "preview");
  if (result.kind !== "preview") return;
  assert.deepEqual([result.after.quantity, result.after.count_b, result.after.cumulative_tier,
    result.after.next_threshold, result.after.attack_bonus, result.after.defense_bonus], [5, 10003, 100, null, 150, 150]);
  for (const [count, tier] of [[206, 20], [207, 21], [230, 21], [231, 22], [256, 22], [257, 23], [9998, 99], [9999, 100]]) {
    assert.equal(jadeProgress(count).cumulative_tier, tier);
  }
});

test("gain refuses missing evidence and never clamps a proposed delta", () => {
  for (const [change, code] of [
    [{quantity: null}, "JADE_STACK_ABSENT"],
    [{quantity: 9998}, "JADE_HELD_CAPACITY"],
    [{paid: null}, "JADE_LEDGER_UNAVAILABLE"],
    [{count_a: 149}, "JADE_BUDGET_UNDERFLOW"],
    [{stat: null}, "JADE_STAT_UNAVAILABLE"],
    [{notification_pending: null}, "JADE_NOTIFICATION_UNAVAILABLE"],
    [{count_a: rules.availableCap + 150}, "JADE_OVERFLOW"],
    [{count_b: 2 ** 32 - 1}, "JADE_OVERFLOW"],
    [{stat: "18446744073709551615"}, "JADE_OVERFLOW"],
  ] as const) {
    const result = previewJadeGain({...before, ...change}, "5");
    assert.equal(result.kind === "blocked" && result.code, code);
  }
  assert.deepEqual(jadeGainAvailability({...before, quantity: 9998}), {kind: "ready", maximum: 1});
  assert.deepEqual(previewJadeGain({...before, quantity: 9998}, "5"),
    {kind: "blocked", code: "JADE_HELD_CAPACITY", maximum: 1});
});

test("wire decimal bounds agree with the shared gain rules", () => {
  for (const branch of extension.requests.filter(request =>
    ["save.shura_jade_prepare", "runtime.shura_jade_edit"].includes(request.properties.method.const))) {
    const schema = branch.properties.params.oneOf?.[1]?.properties.delta;
    assert.ok(schema);
    const pattern = new RegExp(schema.pattern);
    for (const value of [rules.minDelta, rules.maxDelta]) assert.match(String(value), pattern);
    for (const value of [rules.minDelta - 1, rules.maxDelta + 1]) assert.doesNotMatch(String(value), pattern);
  }
});

test("gain refusal messages resolve in English and Japanese", () => {
  const copy = localeData.ui as Record<string, string[]>;
  for (const message of Object.values(jadeGainMessages)) {
    assert.equal(copy[message]?.length, 2, message);
    assert.ok(copy[message].every(translation => translation.trim() && translation !== message), message);
  }
});
