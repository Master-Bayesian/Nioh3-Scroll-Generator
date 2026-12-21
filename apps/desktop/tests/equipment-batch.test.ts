import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { publicError, errorText } from "../../workshop/public-errors";
import { Ajv } from "ajv";
import type { Item } from "../../../packages/contracts/equipment-batch";
import { applyOnce, defaultPolicy, identityOptions, emptyFilter, matches, inverted, selectRows, toggle } from "../../workshop/equipment-batch-model";

const ref = { container: "bag", slot: 2, item_id: 22, inventory_key: 90, serial: "12", record_sha256: "a".repeat(64) } as const;
const item: Item = { ...ref, record_ref: ref, class: "armor", rarity: 4, locked: true, favorite: false, equipped: false,
  level: 10, plus: 3, set_bonus_plus: true, hell: false, enhanced_skill: 0, defiled: true, has_star: true,
  grace_id: null, set_id: null, legality: "unverified", effects: [] };
const text = () => "Armor Defense";
test("OR rarity, AND traits and dimensions, inclusive and open ranges", () => {
  const filter = { ...emptyFilter, query: "DEFENSE", rarities: [4,5], locked: "true", favorite: "false", minLevel: "10", maxPlus: "3", legality: "unverified" };
  assert.ok(matches(item, { ...filter, traits: ["defiled", "has_star"] }, text));
  for (const patch of [{ level: 9 }, { plus: 4 }, { rarity: 3 }, { locked: false }, { favorite: true }]) {
    assert.ok(!matches({ ...item, ...patch }, filter, text));
  }
  assert.ok(!matches(item, { ...filter, traits: ["has_star", "hell"] }, text));
  assert.ok(!matches({ ...item, equipped: null }, { ...filter, equipped: "false" }, text));
  assert.ok(inverted({ ...filter, maxLevel: "9" }));
  assert.ok(inverted({ ...filter, minPlus: "4" }));
  assert.ok(!inverted(filter));
  assert.deepEqual(toggle(toggle([4], 5), 4), [5]);
});
test("selection includes offscreen rows and preserves hidden selections on inversion", () => {
  const rows = Array.from({length: 4000}, (_,slot) => ({ ...item,slot }));
  const selected = selectRows(new Set(), rows, false);
  assert.equal(selected.size,4000);
  const changed = selectRows(selected, rows.slice(0,3), true);
  assert.equal(changed.size,3997);
  assert.ok(changed.has(3999));
  assert.equal(selected.size,4000);
});
test("the extension never admits arbitrary addresses, masks, bytes or an unconfirmed apply", () => {
  const extension = JSON.parse(readFileSync("packages/contracts/equipment-batch-extension.json","utf8"));
  const validate = new Ajv().compile({ oneOf: extension.requests });
  const params = { process_id: 42, process_birth: "1", snapshot_id: "b".repeat(64), operation_id: "00000000-0000-0000-0000-000000000000",
    action: "unlock", policy: { exclude_equipped: true, exclude_favorites: true }, targets: [ref], confirmed: true };
  const request = { protocol: 1, id: "batch", method: "runtime.apply_equipment_batch", params };
  assert.ok(validate(request));
  for (const extra of [{address:1},{mask:4},{bytes:"aa"},{slot:-1},{container:"other"}]) {
    assert.ok(!validate({ ...request, params: { ...params, targets: [{ ...ref, ...extra }] } }));
  }
  assert.ok(!validate({ ...request, params: { ...params, confirmed:false } }));
});

for (const [code, guidance] of [
  ["EQUIPMENT_BATCH_STALE_TARGET", /刷新后重新选择/],
  ["CHECKPOINT_REFUSED", /备份目录/],
  ["OPERATION_REJECTED", /操作没有完成/],
  ["OPERATION_REJECTED: D:/Studio/backups/equipment-batch-001: Access is denied. (os error 5)", /没有权限读写这个文件/],
] as const) {
  test(code + " is final before dispatch", async () => {
    let reads = 0;
    const result = await applyOnce("id", 1, async () => { throw new Error(code); },
      async () => { reads++; }, e => publicError(errorText(e)), () => false);
    assert.equal(result.state, "rejected");
    assert.match(result.message, guidance);
    assert.equal(reads, 0);
  });
}

test("lost or incomplete apply reads status once without replay", async () => {
  for (const state of ["verified", "rejected", "uncertain", "missing", "offline"]) {
    let writes = 0, reads = 0;
    const result = await applyOnce("id", 1, async () => {
      writes++;
      if (state !== "missing") throw new Error(state === "verified" ? "OPERATION_REJECTED: Unknown operation job" : "transport lost");
    }, async () => {
      reads++;
      if (state === "offline") throw new Error("offline");
      if (state !== "missing") return { equipment_batch: { operation_id: "id", state, verified_unlocked: 1 } };
    }, String, () => false);
    assert.equal(result.state, ["missing", "offline"].includes(state) ? "uncertain" : state);
    assert.deepEqual([writes, reads], [1, 1]);
  }
});

for (const name of ["Shared", undefined]) {
  test("Grace and Set selection preserves IDs for " + (name ?? "missing names"), () => {
    const rows = [0, 2, 3].map(id => ({ ...item, slot: id, grace_id: id, set_id: 3 - id }));
    for (const key of ["grace_id", "set_id"] as const) {
      const options = identityOptions(rows, key, id => id === 3 ? "Unique" : name);
      assert.equal(new Set(options.map(o => o.label)).size, 3);
      assert.equal(options.find(o => o.id === 3)?.label, "Unique");
      for (const row of rows) {
        const filter = { ...emptyFilter, [key === "grace_id" ? "graceId" : "setId"]: row[key] };
        assert.deepEqual([...selectRows(new Set(), rows.filter(r => matches(r, filter, text)), false)], [row.slot]);
      }
    }
  });
}

for (const action of ["unlock", "lock", "favorite", "unfavorite"] as const) {
  test(action + " requires a new review to include worn Bag equipment", () => {
    const worn = { ...item, equipped: true, locked: action === "unlock", favorite: action === "unfavorite" };
    const policy = defaultPolicy("bag", action);
    const review = (p: typeof policy) => [worn].filter(r => !(p.exclude_equipped && r.equipped)
      && !(p.exclude_favorites && r.favorite)
      && (action === "unlock" || action === "lock" ? r.locked !== (action === "lock") : r.favorite !== (action === "favorite")));
    assert.equal(policy.exclude_favorites, action === "unlock");
    assert.equal(defaultPolicy("storehouse", action).exclude_equipped, false);
    assert.deepEqual(review(policy), []);
    assert.deepEqual(review({ ...policy, exclude_equipped: false }), [worn]);
  });
}
