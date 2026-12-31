import { strict as assert } from "node:assert";
import { test } from "node:test";
import { parseRecent, RECENT_LIMIT, RECENT_SHOWN, recentIn, withRecent } from "../../workshop/recent-effects";

test("The newest choice comes first, appears once and the list stays bounded", () => {
  let ids: readonly number[] = [];
  for (let id = 1; id <= RECENT_LIMIT + 5; id++) ids = withRecent(ids, id);
  assert.equal(ids.length, RECENT_LIMIT);
  assert.equal(ids[0], RECENT_LIMIT + 5);
  ids = withRecent(ids, 10);
  assert.equal(ids[0], 10);
  assert.equal(ids.filter(id => id === 10).length, 1);
  assert.equal(withRecent(ids, 0xffffffff), ids, "an empty slot is not a choice");
});

test("Only entries the slot already allows are offered, in recent order", () => {
  const rows = [{ id: 1, tag: "a" }, { id: 2, disabledReason: "no" }, { id: 3 }, { id: 4 }];
  assert.deepEqual(recentIn([4, 2, 9, 1], rows).map(row => row.id), [4, 1]);
  assert.equal(recentIn([1], rows)[0], rows[0], "the scope's own candidate is kept");
  const many = Array.from({ length: RECENT_LIMIT }, (_, id) => ({ id }));
  assert.equal(recentIn(many.map(row => row.id), many).length, RECENT_SHOWN);
});

test("Damaged storage falls back to an empty or cleaned list", () => {
  assert.deepEqual(parseRecent(null), []);
  assert.deepEqual(parseRecent("{bad"), []);
  assert.deepEqual(parseRecent('{"a":1}'), []);
  assert.deepEqual(parseRecent('[5,"6",5,-1,1.5,null,4294967295,7]'), [5, 7]);
});
