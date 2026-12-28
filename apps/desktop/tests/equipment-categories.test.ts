import assert from "node:assert/strict";
import test from "node:test";
import { ADD_CATALOG, ADD_COUNTS, CATEGORIES, EVERYTHING, SET_MAJOR, categoryOf, countCategories, matchesPick } from "../../workshop/equipment-facets";

test("every equipment item is reachable through exactly one category row", () => {
  assert.equal(ADD_COUNTS.total, ADD_CATALOG.length);
  const seen = new Map<number, number>();
  for (const { category, count, types } of ADD_COUNTS.rows) {
    const shown = ADD_CATALOG.filter(item => matchesPick(item.id, item, { category, type: "" }));
    assert.equal(shown.length, count, category);
    for (const [type, amount] of types)
      assert.equal(ADD_CATALOG.filter(item => matchesPick(item.id, item, { category, type })).length, amount, category + "/" + type);
    if (category !== SET_MAJOR) for (const item of shown) seen.set(item.id, (seen.get(item.id) ?? 0) + 1);
  }
  assert.equal(seen.size, ADD_CATALOG.length);
  assert.ok([...seen.values()].every(times => times === 1));
  assert.ok(ADD_CATALOG.every(item => matchesPick(item.id, item, EVERYTHING)));
});

test("categories follow the school of weapons, armor and accessories", () => {
  const of = (major: string, type: string, school = "") => categoryOf({ major, type, school });
  assert.deepEqual(
    [of("武器", "盾矛"), of("武器", "忍刀"), of("武器", "忍盾矛"), of("武器", "弓"), of("武器", "")],
    ["武士武器", "忍者武器", "忍者武器", "远程武器", "其他装备"]);
  assert.deepEqual(
    [of("防具", "头部", "忍者"), of("防具", "头部"), of("饰品", "通用饰品"), of("饰品", "装备"), of("魂核", ""), of("其他", "")],
    ["忍者防具", "其他装备", "通用饰品", "其他装备", "魂核", "其他装备"]);
  assert.deepEqual(countCategories([]), { total: 0, rows: [] });
  assert.ok(ADD_COUNTS.rows.every(row => row.category === SET_MAJOR || CATEGORIES.includes(row.category)));
});
