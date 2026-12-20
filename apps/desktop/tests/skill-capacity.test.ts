import assert from "node:assert/strict";
import {test} from "node:test";
import {skillMapPoints, type SkillMarkerStatus, type SkillPoint} from "../src/skill-capacity-api";

test("a placed marker remains clearable after collection and report refresh", () => {
  const point: SkillPoint = {
    object_id: 44, era: "战国", kind: "pickup", x: 300.2, z: 400.3,
    category: "common", item_type: "scroll", count: 1,
    opened: false, strict_confirmed: false, flag_present: null, ng_states: null,
  };
  const era = 0x96;
  assert.deepEqual(skillMapPoints([point], point.era, era).missing, [point]);
  const live: SkillMarkerStatus = {
    eras: [era], uncertain: false, markers: [{era, icon_id: 21655, x: 300, z: 400, owned: true}],
  };
  assert.ok(skillMapPoints([point], point.era, era, live).owned.has(point.object_id));

  const collected = {...point, opened: true, strict_confirmed: true};
  const refreshed = skillMapPoints([collected], point.era, era, live);
  assert.deepEqual(refreshed.missing, []);
  assert.deepEqual([...refreshed.owned.values()], [collected]);

  live.markers = [{era, icon_id: 21655, x: 300, z: 400, owned: false}];
  assert.equal(skillMapPoints([collected], point.era, era, live).owned.size, 0);
});
