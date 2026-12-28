import assert from "node:assert/strict";
import test from "node:test";
import { initialQuery, primaryAllowed, type Query } from "../../workshop/model";
import type { Pool } from "../../workshop/installed-catalog";
import { conditionsElsewhere, droppedConditions, otherScopes, relaxations, type Scope } from "../../workshop/search-scope";

const here: Scope = { ng: 3, rarity: 3, calamityExtra: false };
const pool = (names: string[]): Pool => ({
  effects: names.map((name) => ({ id: name, name })),
  graces: [], graceRoster: [], enemies: [], rules: [], terrains: [],
}) as unknown as Pool;
const effect = (id: string, roll = 0) =>
  ({ id, name: "effect-" + id, choiceId: id, mode: 0, roll, cross: false, allowed_positions: [1, 2] }) as Query["effects"][number];

test("scopes are offered from the smallest change upwards", () => {
  const scopes = otherScopes(here);
  assert.equal(scopes.length, 17);
  assert.ok(!scopes.some((s) => s.ng === 3 && s.rarity === 3));
  assert.deepEqual(scopes.slice(0, 5).map((s) => s.rarity), [3, 3, 3, 3, 3]);
  const both = scopes.findIndex((s) => s.ng !== 3 && s.rarity !== 3);
  const rarityOnly = scopes.map((s) => s.ng).lastIndexOf(3);
  assert.ok(rarityOnly < both);
});

test("a missing condition names the nearest scope and is listed once", () => {
  const lookup = (s: Scope) =>
    pool(s.ng === 4 && s.rarity === 3 ? ["a", "b"] : s.ng >= 4 ? ["a", "b", "c"] : ["a"]);
  const missing = conditionsElsewhere("effects", here, lookup);
  assert.deepEqual(missing.map((m) => [m.name, m.scope.ng, m.scope.rarity]), [["b", 4, 3], ["c", 5, 3]]);
});

test("no pool means no claims about other scopes", () => {
  assert.deepEqual(conditionsElsewhere("effects", here, () => undefined), []);
});

test("dropped conditions are named", () => {
  const before = { ...initialQuery(), effects: [effect("1"), effect("2")], graces: ["9"] };
  const after = { ...before, effects: [before.effects[0]], graces: [] };
  assert.deepEqual(droppedConditions(before, after, () => "grace-9"), ["effect-2", "grace-9"]);
  assert.deepEqual(droppedConditions(before, before, () => undefined), []);
});

test("each relaxation changes one thing and stays searchable", () => {
  const q: Query = { ...initialQuery(), effects: [effect("1", 90), effect("2")], graces: ["9"], capacities: [7] };
  const steps = relaxations(q, () => "grace-9");
  assert.deepEqual(steps.map((s) => s.label), ["不限数值", "不限定第一条词条", "不限挑战次数", "去掉恩宠", "去掉词条"]);
  assert.equal(steps.at(-1)!.subject, "effect-2");
  for (const step of steps) {
    assert.ok(primaryAllowed(step.query));
    assert.notDeepEqual(step.query, q);
  }
  assert.deepEqual(relaxations(initialQuery(), () => undefined), []);
});
