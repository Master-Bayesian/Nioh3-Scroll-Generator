import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { Ajv } from "ajv";
import type { Item } from "../../../packages/contracts/equipment-batch";
import { emptyFilter, matches, inverted, selectRows, toggle } from "../../workshop/equipment-batch-model";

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
