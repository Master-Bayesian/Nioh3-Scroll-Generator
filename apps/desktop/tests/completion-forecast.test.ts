import assert from "node:assert/strict";
import { test } from "node:test";
import {
  branchOf, CACHE_LIMIT, CompletionForecast, FIRST_ROUNDS, MAX_ROUNDS,
  type Choice, type Prediction,
} from "../../workshop/completion-forecast";

function root(attempts = 7) {
  const bytes = Buffer.alloc(232);
  bytes[51] = attempts;
  bytes[225] = 0xc1;
  return bytes.toString("hex");
}

// The synthetic tree always offers seven slots. Only a hidden byte near
// the tail distinguishes siblings, even when their visible effects match.
function step(hex: string): Prediction {
  const bytes = Buffer.from(hex, "hex");
  const counter = bytes.readUInt16LE(12);
  const attempts = bytes[51];
  assert.ok(attempts > 0);
  const candidates = Array.from({ length: 7 }, (_, slot) => ({
    slot, effect_id: 90 + slot, value: counter, roll: slot * 10,
  }));
  const branches = ([null, 0, 1, 2, 3, 4, 5, 6] as Choice[]).map(choice => {
    const next = Buffer.from(bytes);
    next.writeUInt16LE(counter + 1, 12);
    next[51]--;
    next[220 + counter] = choice === null ? 0 : choice + 1;
    return { choice, painting_effect: null, record_hex: next.toString("hex") };
  });
  return {
    ordinary_completion_only: true, reveal_status: "unknown", seed: 1, counter, pity: 0, attempts,
    candidates, painting: { eligible: false, threshold: 0, success: false, draw: 0 }, branches,
  } as Prediction;
}

function setup(attempts = 7) {
  const calls: string[] = [];
  const host = { context: "A", get: async (record: string) => step(record) };
  const engine = new CompletionForecast(root(attempts), async () => ({
    context: host.context,
    predict: async record => { calls.push(record); return host.get(record); },
  }));
  return { engine, calls, host };
}

test("the default forecast is a single exact path and replenishment needs an explicit choice", async () => {
  const { engine, calls } = setup(7);
  await engine.start();
  assert.equal(engine.snapshot().outcome, "complete");
  assert.equal(calls.length, FIRST_ROUNDS);
  assert.equal(calls[0], root());
  for (const [index, row] of engine.snapshot().rows.slice(0, -1).entries()) {
    assert.equal(branchOf(row).record_hex, calls[index + 1]);
  }
  await engine.extend();
  assert.equal(calls.length, 7);
  assert.equal(engine.snapshot().outcome, "depleted");
  await engine.extend();
  assert.equal(calls.length, 7);
  await engine.extend(true);
  assert.equal(calls.length, MAX_ROUNDS);
  const rows = engine.snapshot().rows;
  assert.deepEqual(rows.map(row => row.extra), [...Array(7).fill(false), true, true, true]);
  for (let i = 7; i < MAX_ROUNDS; i++) {
    const copy = Buffer.from(branchOf(rows[i - 1]).record_hex, "hex");
    assert.equal(copy[51], 0);
    copy[51] = 1;
    assert.equal(copy.toString("hex"), calls[i]);
  }
  engine.visit(MAX_ROUNDS - 1);
  await engine.extend(true);
  await engine.compare();
  assert.equal(calls.length, MAX_ROUNDS);
});

test("one remaining attempt stays real and no-attempt simulations are separate", async () => {
  for (const remaining of [0, 1]) {
    const { engine, calls } = setup(remaining);
    await engine.start();
    await engine.compare();
    assert.equal(calls.length, remaining);
    assert.equal(engine.snapshot().outcome, "depleted");
    if (!remaining) await engine.start(true);
    else await engine.extend(true);
    assert.equal(calls.length, FIRST_ROUNDS);
    assert.equal(engine.snapshot().rows.filter(row => row.extra).length, FIRST_ROUNDS - remaining);
    assert.equal(root(remaining).slice(102, 104), remaining ? "01" : "00");
  }
});

test("a branch comparison expands only direct children and a choice preserves the exact prefix", async () => {
  const { engine, calls } = setup();
  await engine.start();
  const original = engine.snapshot().rows;
  engine.visit(1);
  const children = original[1].prediction.branches.map(b => b.record_hex);
  await engine.compare();
  assert.equal(calls.length, 5 + 7);
  assert.equal(engine.snapshot().alternatives.length, 8);
  assert.deepEqual(calls.slice(5), children.slice(1));
  await engine.compare();
  assert.equal(calls.length, 12);
  await engine.choose(4);
  const changed = engine.snapshot().rows;
  assert.equal(changed[0], original[0]);
  assert.equal(changed[1].choice, 4);
  assert.equal(changed[2].choice, null);
  assert.equal(calls.length, 14);
  assert.equal(calls[12], branchOf(changed[2]).record_hex);
  assert.notEqual(calls[12], branchOf(original[2]).record_hex);
  const count = calls.length;
  engine.undo();
  assert.equal(engine.snapshot().rows, original);
  assert.equal(engine.snapshot().focus, 1);
  assert.equal(calls.length, count);
  await engine.choose(99);
  engine.visit(99);
  assert.equal(engine.snapshot().rows, original);
  assert.equal(engine.snapshot().focus, 1);
});

test("six undo entries, bounded LRU and no simultaneous reads across repeated changes", async () => {
  const { engine, calls, host } = setup();
  let outstanding = 0, peak = 0;
  host.get = async hex => {
    peak = Math.max(peak, ++outstanding);
    await Promise.resolve();
    outstanding--;
    return step(hex);
  };
  await engine.start();
  await engine.extend();
  await engine.extend(true);
  for (let i = 0; i < 80; i++) {
    engine.visit(i % 8);
    const before = calls.length;
    await Promise.all([engine.compare(), engine.compare(), engine.choose(1)]);
    assert.ok(calls.length - before <= 8);
    const from = calls.length;
    await engine.choose(i % 7);
    assert.ok(calls.length - from <= MAX_ROUNDS - 1 - (i % 8));
    assert.ok(engine.cacheSize <= CACHE_LIMIT);
    assert.equal(engine.snapshot().rows.length, MAX_ROUNDS);
  }
  assert.equal(engine.cacheSize, CACHE_LIMIT);
  assert.equal(peak, 1);
  for (let i = 0; i < 6; i++) {
    assert.ok(engine.snapshot().canUndo);
    engine.undo();
  }
  assert.equal(engine.snapshot().canUndo, false);
});

test("stop drains the single pending call without appending it or starting its suffix", async () => {
  const { engine, host, calls } = setup();
  let finish: (() => void) | undefined;
  host.get = async record => {
    if (calls.length === 2) await new Promise<void>(resolve => { finish = resolve; });
    return step(record);
  };
  const work = engine.start();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(engine.snapshot().rows.length, 1);
  engine.stop();
  assert.equal(engine.snapshot().activity, "stopping");
  assert.ok(finish);
  finish();
  await work;
  assert.equal(engine.snapshot().outcome, "stopped");
  assert.equal(calls.length, 2);
  assert.equal(engine.snapshot().rows.length, 1);
  assert.equal(engine.cacheSize, 1);
  await engine.extend();
  assert.equal(engine.snapshot().rows.length, FIRST_ROUNDS);
});

test("a failed or stale successor keeps the prefix and context changes invalidate even cached paths", async () => {
  const { engine, host, calls } = setup();
  host.get = async record => {
    const value = step(record);
    if (calls.length === 3) {
      const stale = value.branches[1];
      assert.ok(stale);
      stale.record_hex = record;
    }
    return value;
  };
  await engine.start();
  assert.equal(engine.snapshot().rows.length, 2);
  assert.equal(engine.snapshot().outcome, "error");
  assert.equal(engine.cacheSize, 2);
  await engine.extend();
  assert.equal(engine.snapshot().rows.length, 5);
  await engine.choose(3);
  assert.ok(engine.snapshot().canUndo);
  host.context = "B";
  await engine.compare();
  assert.equal(engine.snapshot().rows.length, 0);
  assert.equal(engine.cacheSize, 0);
  assert.equal(engine.snapshot().canUndo, false);
  assert.match(String(engine.snapshot().error), /CONTEXT_CHANGED/);
  await engine.start();
  assert.equal(engine.snapshot().outcome, "complete");
});
