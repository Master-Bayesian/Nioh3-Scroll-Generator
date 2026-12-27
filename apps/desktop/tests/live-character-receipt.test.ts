import assert from "node:assert/strict";
import test from "node:test";
import type { LiveCharacter } from "../../../packages/contracts/protected-responses";
import { liveEditReceipt, planLiveRebase, rebaseCurrencies, type LiveEditTarget } from "../../workshop/live-character-receipt";

const before: LiveCharacter = {
  source: "runtime", process_id: 301, game_version: "3.1.1.0", currencies: { amrita: 100, gold: 500 },
  equipment_slots: 2, equipment: [{ slot_index: 0, item_id: 123, record_sha256: "a".repeat(64) }] as LiveCharacter["equipment"],
  items: [{ container: "held", slot_index: 4, item_id: 42, quantity: 10, limit: 99, record_sha256: "b".repeat(64) }],
};
const draft = { level: 50 };
const view = { currencyDraft: { amrita: "801", gold: "702" }, selected: 0, draft, equipmentDirty: true,
  selectedItem: 42, itemDraft: { held: "12", storage: "" } };
const target: LiveEditTarget = { currencies: { amrita: "801" }, equipment: null, itemId: null, items: {} };

test("only a correlated receipt determines the outcome, never the value on readback", () => {
  for (const state of ["verified", "rejected", "uncertain"] as const) {
    const outcome = { state, process_id: 301, currencies: [], equipment: [], error: null };
    const exact = liveEditReceipt(outcome, 301, 3, target);
    assert.equal(exact.state, state);
    assert.equal(exact.readback, "reading");
    assert.equal(liveEditReceipt(outcome, 302, 3, target).state, "uncertain");
  }
  assert.equal(liveEditReceipt(null, 301, 3, target).state, "uncertain");
});

test("a readback refreshes only clean or submitted fields and preserves a later amount", () => {
  const next = { ...before, currencies: { amrita: 801, gold: 701 } };
  assert.deepEqual(planLiveRebase(before, next, target, view),
    { kind: "current", currencies: { amrita: "801", gold: "702" }, keepEquipment: true, quantities: { held: "12" } });
  assert.deepEqual(rebaseCurrencies(before.currencies, before.currencies, view.currencyDraft, target.currencies),
    { amrita: "100", gold: "702" });
  assert.deepEqual(rebaseCurrencies(before.currencies, next.currencies, { amrita: "900", gold: "500" }, target.currencies),
    { amrita: "900", gold: "701" });
});

test("old equipment and stack drafts cannot move to reused slots or another process", () => {
  for (const changed of [
    { process_id: 302 }, { game_version: "different" }, { equipment: [] }, { items: [] },
    { equipment: [{ ...before.equipment[0], record_sha256: "c".repeat(64) }] },
    { equipment: [{ ...before.equipment[0], item_id: 125 }] },
    { items: [{ ...before.items![0], slot_index: 5 }] },
    { items: [{ ...before.items![0], record_sha256: "d".repeat(64) }] },
  ]) assert.equal(planLiveRebase(before, { ...before, ...changed }, target, view).kind, "stale");
});

test("a submitted record may change, but a newer unsent draft still requires matching provenance", () => {
  const changed = { ...before, equipment: [], items: [] };
  const sent = { ...target, equipment: { slot: 0, draft, remove: true }, itemId: 42, items: { held: "12" } };
  assert.equal(planLiveRebase(before, changed, sent, view).kind, "current");
  assert.equal(planLiveRebase(before, changed, sent, { ...view, draft: { level: 49 } }).kind, "stale");
  assert.equal(planLiveRebase(before, changed, sent, { ...view, itemDraft: { held: "14", storage: "" } }).kind, "stale");
  assert.equal(planLiveRebase(before, changed, { ...sent, itemId: 44 }, view).kind, "stale");
});
