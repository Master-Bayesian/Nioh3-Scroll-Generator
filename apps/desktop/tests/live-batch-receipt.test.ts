import assert from "node:assert/strict";
import test from "node:test";
import outcomes from "../../../packages/contracts/live-add-outcomes.json";
import type { LiveBatch } from "../../../packages/contracts/protected-responses";
import {
  batchReport,
  pendingChild,
  childCheck,
  decodeMarker,
  markerKey,
  readMarker,
  retainBatch,
  retireMarker,
} from "../../workshop/live-batch-receipt";

const id = (index: number) => "10000000-0000-4000-a000-" + String(index).padStart(12, "0");
const ref = { batch_id: id(20), plan_digest: "b".repeat(64) };
const keys = ["first", "second", "third"];
const prepared: LiveBatch = {
  ...ref,
  state: "prepared",
  count: 3,
  verified_count: 0,
  child_operation_ids: [],
};
const partial = {
  ...prepared,
  state: "partial" as const,
  verified_count: 1,
  child_operation_ids: [id(1)],
  item_states: ["verified", "not_started", "not_started"],
};
function storage(raw: string | null = null) {
  const data = new Map<string, string>();
  if (raw !== null) data.set(markerKey, raw);
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => {
      data.set(key, value);
    },
    removeItem: (key: string) => {
      data.delete(key);
    },
  };
}

test("new and old matching reminders survive remount; unusable key order cannot check a cart", () => {
  const memory = storage();
  const marker = retainBatch(prepared, keys, memory);
  assert.deepEqual(decodeMarker(readMarker(memory)), marker);
  assert.throws(() => retainBatch(prepared, keys, memory));
  const old = decodeMarker(JSON.stringify({ ...ref, keys }));
  assert.equal(old.kind, "owned");
  const onlyId = decodeMarker(JSON.stringify(ref));
  assert.ok(onlyId.kind === "owned" && onlyId.keys === null);
  for (const invalid of [null, 123, {}, ["a", "a"], [42]]) {
    const bad = decodeMarker(JSON.stringify({ ...ref, keys: invalid }));
    assert.ok(bad.kind === "owned" && bad.keys === null);
  }
  assert.throws(() => retainBatch(prepared, keys.slice(0, 1), storage()));
  assert.throws(() => retainBatch(prepared, ["a", "a", "b"], storage()));
  assert.throws(() => retainBatch(prepared, keys, { ...storage(), setItem() {} }));
  assert.throws(() =>
    retainBatch(prepared, keys, {
      ...storage(),
      setItem() {
        throw Error("quota");
      },
    }),
  );
  assert.equal(
    decodeMarker(
      readMarker({
        getItem() {
          throw Error("denied");
        },
      }),
    ).kind,
    "unavailable",
  );
});

test("only an explicitly retired damaged marker is archived; a concurrent replacement wins", () => {
  for (const value of [
    "",
    "broken",
    "[]",
    "null",
    "true",
    "{}",
    JSON.stringify({ ...ref, version: 8 }),
    JSON.stringify({ ...ref, batch_id: "not-an-id" }),
    JSON.stringify({ batch_id: id(1) }),
  ]) {
    const store = storage(value),
      original = decodeMarker(readMarker(store));
    assert.equal(original.kind, "damaged");
    assert.equal(readMarker(store), value);
    assert.equal(
      retireMarker(original, {
        ...store,
        setItem() {
          throw Error("quota");
        },
      }),
      false,
    );
    assert.equal(readMarker(store), value);
    store.setItem(markerKey, JSON.stringify(ref));
    assert.equal(retireMarker(original, store), false);
    assert.equal(readMarker(store), JSON.stringify(ref));
    store.setItem(markerKey, value);
    assert.equal(retireMarker(original, store), true);
    assert.equal(readMarker(store), null);
    assert.equal(store.getItem(markerKey + "-invalid"), value);
  }
});

test("cancellation and refusal partition each index; the retry selection excludes rejected or unverified items", () => {
  const result = batchReport(partial, ref, keys);
  assert.deepEqual(result.verified, ["first"]);
  assert.deepEqual(result.remainder, ["second", "third"]);
  assert.equal(result.unresolved, false);
  const start = batchReport({ ...prepared, state: "cancelled" }, ref, keys);
  assert.deepEqual(start.remainder, keys);
  for (const state of ["rejected", "unresolved"]) {
    const batch = {
      ...partial,
      child_operation_ids: [id(1), id(2)],
      item_states: ["verified", state, "not_started"],
    };
    const report = batchReport(batch, ref, keys);
    assert.equal(report.unresolved, state === "unresolved");
    assert.deepEqual(report.verified, ["first"]);
    assert.deepEqual(report.remainder, ["third"]);
  }
  const legacy = batchReport(
    { ...prepared, state: "partial", child_operation_ids: [id(1)], verified_count: 1 },
    ref,
    keys,
  );
  assert.deepEqual(legacy.items, ["verified", "unresolved", "unresolved"]);
  assert.equal(legacy.unresolved, true);
  assert.deepEqual(legacy.remainder, []);
  assert.deepEqual(batchReport(partial, ref, ["first"]).verified, []);
});

test("foreign, incomplete and contradictory responses cannot retire the reminder", () => {
  for (const patch of [
    { batch_id: id(2) },
    { plan_digest: "e".repeat(64) },
    { count: 2 },
    { count: 201 },
    { verified_count: 0 },
    { verified_count: 4 },
    { state: "complete" },
    { state: "prepared" },
    { state: "unknown" },
    { child_operation_ids: [] },
    { child_operation_ids: [id(1), id(1)] },
    { item_states: ["verified", "not_started", "rejected"] },
    { item_states: ["verified", "verified", "unresolved"] },
    { item_states: "verified" },
    { item_states: ["verified", "undocumented", "not_started"] },
  ])
    assert.throws(() => batchReport({ ...partial, ...patch } as LiveBatch, ref, keys));
});

test("only a matching uncertain child is recoverable, including after a receipt changes", () => {
  const report = batchReport({ ...partial, child_operation_ids: [id(1), id(2)],
    item_states: ["verified", "unresolved", "not_started"] } as LiveBatch, ref, keys);
  assert.equal(pendingChild(report), id(2));
  const expected: Record<string, string> = {
    uncertain: "recoverable", dispatched_unverified: "manual",
    prepared: "refresh", preparing_preview: "refresh", preview_completed: "refresh",
    cancelled: "refresh", verified: "refresh", rejected_before_dispatch: "refresh",
    rejected_before_insertion: "refresh", rejected_after_preview: "refresh",
  };
  assert.deepEqual([...outcomes.operation].sort(), Object.keys(expected).sort());
  for (const state of [...outcomes.operation, "unrecognized"]) {
    const disposition = childCheck(id(2), { operation_id: id(2), state });
    assert.deepEqual(disposition, { kind: expected[state] ?? "refresh", operationId: id(2) });
    assert.throws(() => childCheck(id(2), { operation_id: id(12), state }));
  }
  assert.equal(pendingChild(batchReport(partial, ref, keys)), undefined);
  const legacy = { ...prepared, state: "partial" as const, verified_count: 1, child_operation_ids: [id(1)] };
  assert.equal(pendingChild(batchReport(legacy, ref, keys)), undefined);
  assert.equal(batchReport(legacy, ref, keys).unresolved, true);
});
