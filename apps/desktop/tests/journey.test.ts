import assert from "node:assert/strict";
import test from "node:test";
import { journeyLabel, scrollJourneyLabel, UNCONFIRMED_JOURNEY } from "../../workshop/journey";

test("save difficulties read as playthroughs", () => {
  assert.deepEqual([1, 2, 3, 4].map(journeyLabel), ["一周目", "二周目", "三周目", "四周目"]);
  assert.equal(journeyLabel(5), UNCONFIRMED_JOURNEY);
});

test("Calamity Scrolls are never called a fifth playthrough", () => {
  assert.equal(scrollJourneyLabel(4), "四周目");
  assert.equal(scrollJourneyLabel(5), "四周目 · 战界绘卷");
});
