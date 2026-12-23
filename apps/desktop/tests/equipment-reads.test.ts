import test from "node:test";
import assert from "node:assert/strict";
import { ReadQueue, projectSelection, canUseLegacy } from "../../workshop/equipment-reads";
import { sessionRead, requireReportSource } from "../src/session-reads";
import { createDiagnosticInvoker } from "../src/invoke-with-diagnostics";
import { collisionIndex, formatEffectLabel } from "../../workshop/effect-disambiguation";
import type {
  EquipmentDefinitions,
  EquipmentSelection,
  SelectionRequest,
} from "../../../packages/contracts/equipment-selection";

const current = () => true;

test("equal reads share transport across independent owners, abandon queued stale work and prefer selection", async () => {
  const queue = new ReadQueue();
  const calls: string[] = [];
  let live = true,
    queued = true;
  let release!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const load = (key: string) => async () => {
    calls.push(key);
    await gate;
    return key;
  };
  const stale = queue.read("a", () => live, load("a"));
  const other = queue.read("b", current, load("b"));
  const obsolete = queue.read("obsolete", () => queued, load("obsolete"));
  const check = assert.rejects(obsolete, /OBSOLETE_READ/);
  live = false;
  queued = false;
  const joined = queue.read("a", current, load("duplicate"));
  const prefetch = queue.read("prefetch", current, load("prefetch"), false);
  const foreground = queue.read("c", current, load("c"));
  assert.deepEqual(calls, ["a", "b"]);
  release();
  await Promise.all([check, assert.rejects(stale, /OBSOLETE_READ/), other, joined, prefetch, foreground]);
  assert.deepEqual(calls, ["a", "b", "c", "prefetch"]);
  assert.equal(await queue.read("a", current, load("again")), "a");
});

test("transient overload waits for drain, retries once and never caches failures", async () => {
  const queue = new ReadQueue();
  let attempts = 0;
  let release!: () => void;
  const slow = queue.read(
    "slow",
    current,
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      }),
  );
  const result = queue.read("selection", current, async () => {
    attempts++;
    throw Error("TOO_MANY_REQUESTS");
  });
  const failed = assert.rejects(result, /TOO_MANY_REQUESTS/);
  await new Promise((resolve) => setTimeout(resolve, 130));
  assert.equal(attempts, 1);
  release();
  await slow;
  await failed;
  assert.equal(attempts, 2);
  assert.equal(await queue.read("selection", current, async () => 7), 7);
  let permanent = 0;
  await assert.rejects(
    queue.read("bad", current, async () => {
      permanent++;
      throw Error("INVALID_SELECTION_SLOT");
    }),
  );
  assert.equal(permanent, 1);
});

test("read caches are bounded by role and type", async () => {
  const queue = new ReadQueue();
  for (const [priority, limit] of [
    [true, 24],
    [false, 256],
  ] as const) {
    for (let i = 0; i <= limit; i++) await queue.read(String(i), current, async () => i, priority);
    assert.equal(await queue.read("0", current, async () => -1, priority), -1);
    assert.equal(await queue.read(String(limit), current, async () => -1, priority), limit);
  }
});

test("save report snapshots are single flight, refreshable and isolated", async () => {
  const report = sessionRead<number>();
  let reads = 0;
  const read = async () => ++reads;
  assert.deepEqual(await Promise.all([report.read("first", read), report.read("first", read)]), [1, 1]);
  assert.equal(await report.read("first", read, true), 2);
  assert.equal(await report.read("second", read), 3);
  report.clear();
  assert.equal(await report.read("second", read), 4);
  assert.equal(await report.read("", read), 5);
  assert.equal(await report.read("", read), 6);
});

test("compact values reject mismatched mask, familiarity, duplicate slot and revision", () => {
  const params: SelectionRequest = {
    item_id: 7,
    rarity: 5,
    level: 190,
    hell: false,
    mode_mask: 1,
    adding: false,
    familiarity: 1,
    slots: [
      { index: 0, effect_id: 4, original_id: 4, original_applied: true },
      { index: 2, effect_id: 4, original_id: 5, original_applied: true },
    ],
  };
  const defs: EquipmentDefinitions = {
    definitions_revision: "epoch",
    starred_effect_ids: [],
    definition_ids: { supported: [4], grace: [], set: [], fixed_zero: [] },
  };
  const result: EquipmentSelection = {
    definitions_revision: "epoch",
    familiarity_active: false,
    rules: {
      item_id: 7,
      known: true,
      rarity: 5,
      level: 190,
      hell: false,
      mode_mask: 1,
      familiarity_cap: 99900,
    },
    pools: { random: [], skill: [], hell: [] },
    comparison: { random: [], skill: [], hell: [], grace: [[8, 32]] },
    slots: [
      { index: 2, effect_id: 4, familiarity_active: false, state: "unavailable" },
      { index: 0, effect_id: 4, familiarity_active: true, state: "unavailable" },
    ],
  };
  const view = projectSelection(params, result, defs);
  assert.deepEqual(
    view.tiers.map((t) => t.graces),
    [[], [], [], [], [], [8]],
  );
  for (const edit of [
    (r: EquipmentSelection) => {
      r.rules.mode_mask = 2;
    },
    (r: EquipmentSelection) => {
      r.definitions_revision = "wrong";
    },
    (r: EquipmentSelection) => {
      r.slots[0].familiarity_active = true;
    },
    (r: EquipmentSelection) => {
      r.slots[0] = r.slots[1];
    },
    (r: EquipmentSelection) => {
      r.slots.pop();
    },
    (r: EquipmentSelection) => {
      r.comparison.grace[0][1] = 64;
    },
  ]) {
    const bad = structuredClone(result);
    edit(bad);
    assert.throws(() => projectSelection(params, bad, defs));
  }
});

test("routine diagnostics never serialize payloads and do not wait for the log sink", async () => {
  const logs: string[] = [];
  let serialized = false;
  const value = {
    slots: [{ private: "raw" }],
    path: "secret",
    toJSON() {
      serialized = true;
      throw Error("do not serialize");
    },
  };
  const invoke = createDiagnosticInvoker(async (channel, input) => {
    if (channel === "review:log") {
      logs.push(String(input));
      return new Promise(() => {});
    }
    return value;
  }, 50);
  for (const op of [
    "equipment_selection",
    "equipment_rules",
    "equipment_definitions",
    "effect_values",
    "character",
    "inventory",
    "backups",
    "skill_capacity",
    "equipment_seeds",
  ]) {
    assert.equal(await invoke("operations:execute", { method: "save." + op, params: value }), value);
  }
  assert.equal(serialized, false);
  assert.equal(logs.length, 9);
  assert.doesNotMatch(logs.join(""), /raw|private|secret|payload|truncated/);
});

test("tier-only ties use stable ordinals and matching numeric intervals appear once", () => {
  for (const name of ["刺击伤害", "空中攻击伤害", "近距离攻击伤害（无伤）"]) {
    const rows = [2, 1, 2].map((id) => ({ id, name, min: 107, max: 113, star: true }));
    const scope = collisionIndex(rows, (x) => x.name);
    for (const id of [1, 2]) {
      const entry = scope.resolve(id, { getMeta: (key) => ({ raw_rarity_tier: key + 2 }) });
      assert.equal(entry?.ordinal, "#" + id);
      for (const decoration of ["（107–113）", " (107 - 113)", " 107–113"]) {
        const label = formatEffectLabel("✦ " + name + decoration, entry);
        assert.equal(label.details, "#" + id);
        assert.equal(label.primary, "✦ " + name + decoration);
      }
      for (const decoration of ["（-107–113）", "（107–113%）", "（107–112）", "（1107–113）"])
        assert.ok(formatEffectLabel(name + decoration, entry).primary.endsWith("（107–113）"));
    }
  }
});

test("delayed unsupported method cannot demote a sibling compact success", async () => {
  let capability: "unknown" | "compact" = "unknown";
  let live = true;
  const delayed = Promise.reject(Error("UNKNOWN_METHOD")).catch(error => canUseLegacy(capability, live, error));
  capability = "compact";
  live = false;
  assert.equal(await delayed, false);
  assert.equal(canUseLegacy("compact", true, "UNSUPPORTED_METHOD"), false);
  assert.equal(canUseLegacy("unknown", false, "UNKNOWN_METHOD"), false);
  assert.equal(canUseLegacy("unknown", true, "INVALID_REQUEST"), false);
  assert.equal(canUseLegacy("unknown", true, "UNKNOWN_METHOD"), true);
});

test("capacity never caches a report for a different inventory digest", async () => {
  const reports = sessionRead<{source_sha256:string}>();
  const expected = "a".repeat(64);
  const load = (digest: string) => reports.read(expected, async () => requireReportSource({source_sha256:digest},expected));
  await assert.rejects(load("b".repeat(64)), /SOURCE_STALE/);
  assert.equal((await load(expected)).source_sha256,expected);
});
