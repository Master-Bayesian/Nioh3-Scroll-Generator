import { test } from "node:test";
import assert from "node:assert/strict";
import {
  settled,
  resolveDefaults,
  shouldFollow,
  played,
  losesFilters,
  rememberGeneration,
} from "../../workshop/scroll-defaults";
import { SaveSession, type SaveSessionState } from "../src/save-session";
import type { Query } from "../../workshop/model";
test("journey presets use played evidence, never infer depth or research profiles", () => {
  for (const version of [2, 3] as const) {
    const table =
      version === 3
        ? [
            [3, 4, 200],
            [1, 3, 150],
            [2, 3, 160],
            [3, 3, 170],
            [4, 4, 190],
            [5, 4, 200],
          ]
        : [
            [3, 4, 180],
            [1, 3, 150],
            [2, 3, 160],
            [3, 4, 180],
            [3, 4, 180],
            [3, 4, 180],
          ];
    for (const highest of [0, 1, 2, 3, 4, 5, 6, NaN, -1, 1.5]) {
      const [ng, rarity, level] = table[highest] ?? table[0];
      assert.deepEqual(
        resolveDefaults(version, { highest }, () => true),
        { ng, rarity, level, ...(version === 3 ? { calamityExtra: false } : {}) },
      );
    }
    assert.equal(
      resolveDefaults(version, { summary: 2 }, () => false),
      undefined,
    );
    assert.equal(resolveDefaults(version, { summary: 2 }, (p) => p.ng === 3)?.ng, 3);
  }
  assert.equal(played({ difficulty: 2, difficulties: [{ difficulty: 4, progress: [2, 0, 0, 2] }] }), 4);
  assert.equal(played({ difficulty: 2, difficulties: [{ difficulty: 5, progress: [0, 0, 0, 0] }] }), 2);
  assert.equal(played({ difficulties: [] }), undefined);
  assert.equal(played({ difficulty: 2, difficulties: [{ difficulty: 4, progress: [2, 0, 0, 3] }] }), undefined);
});
test("settled evidence is source-bound and manual, restored, sample and stale owners ignore follow", () => {
  const inventory = { save_id: "B", snapshot_id: "S", source_sha256: "a".repeat(64) };
  const state = {
    selected: { save_id: "B", summary: { playthrough: 2 } },
    inventory,
    selectionEpoch: 2,
  } as SaveSessionState;
  rememberGeneration({ ...inventory, generation: { difficulty: 4 } });
  assert.equal(resolveDefaults(3, settled(state)!.evidence, () => true)?.ng, 4);
  rememberGeneration({ ...inventory, save_id: "A", generation: { difficulty: 5 } });
  assert.equal(resolveDefaults(3, settled(state)!.evidence, () => true)?.ng, 2);
  for (const patch of [
    { selected: null },
    { inventory: null },
    { busy: true },
    { inventory: { ...inventory, save_id: "A" } },
    { inventory: { ...inventory, source_sha256: "" } },
  ])
    assert.equal(settled({ ...state, ...patch } as SaveSessionState), undefined);
  for (const kind of ["manual", "restored"] as const) assert.equal(shouldFollow({ kind }, 3), false);
  for (const epoch of [1, 2, 3])
    assert.equal(shouldFollow({ kind: "following", selectionEpoch: 2 }, epoch), epoch === 3);
  assert.equal(shouldFollow({ kind: "waiting" }, 2, false), false);
  assert.equal(shouldFollow({ kind: "waiting" }, 2), true);
  const q = { effects: [], rules: [], terrains: [], graces: [], enemies: [] } as unknown as Query;
  for (const key of Object.keys(q)) assert.ok(losesFilters({ ...q, [key]: [1] }, q));
});

test("only a terminal unreadable new selection supplies a one-time fallback", async () => {
  const session = new SaveSession({execute:async()=>{throw Error("unreadable")},prepareInstall:async()=>{throw Error()}});
  const select = (save_id:string) => session.select({save_id} as Parameters<SaveSession["select"]>[0]);
  await assert.rejects(select("A"));
  await assert.rejects(select("B"));
  const failed = settled(session.getSnapshot())!;
  assert.ok(shouldFollow({kind:"following",selectionEpoch:1}, failed.epoch));
  assert.equal(resolveDefaults(3,failed.evidence,()=>true)?.ng,3);
  assert.equal(shouldFollow({kind:"following",selectionEpoch:failed.epoch},failed.epoch),false);
  await assert.rejects(session.refresh());
  assert.equal(settled(session.getSnapshot()),undefined);
  await assert.rejects(select("B"));
  assert.equal(settled(session.getSnapshot()),undefined);
});
