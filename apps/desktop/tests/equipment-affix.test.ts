import assert from "node:assert/strict";
import { test } from "node:test";
import {
  decodeAffix,
  liveAllowed,
  matchesPreview,
  validHit,
  validAffixQuery,
  affixOwner, ownsAffix,
  type AffixHit,
  type AffixQuery,
  type Projection,
} from "../../../packages/contracts/equipment-affix";
import { createDiagnosticInvoker } from "../src/invoke-with-diagnostics";
import { requirePublicJob } from "../src/public-operation-jobs";
import type { AffixJob } from "../../../packages/contracts/equipment-affix";

const projection: Projection = {
  item_id: 171,
  seed: 352,
  level: 190,
  plus: 3,
  rarity: 4,
  set_bonus_plus: false,
  slots: Array.from({ length: 7 }, (_, index) => ({
    index,
    effect_id: index ? 4294967295 : 15,
    roll: index ? 0 : 73,
    marker: 0,
    flags: index ? 0 : 4,
    value: index ? 0 : 705,
    star: !index,
  })),
};
const hit: AffixHit = { ...projection, quality: 273, candidate_digest: "f".repeat(64), roles: ["random"] };
const query: AffixQuery = {
  save_id: "save",
  snapshot_id: "snapshot",
  source_sha256: "A".repeat(64),
  context_digest: "b".repeat(64),
  target: "live",
  version: "3.0.2.0",
  revision: 1,
  action: "search",
  major: "weapon",
  rarity: 4,
  level: 190,
  plus: 3,
  difficulty: 4,
  hell: false,
  mode_mask: 1,
  want: [[14, 15], [15]],
  set_plus: "any",
};
const page = {
  advanced: true,
  job_id: "owned",
  query,
  progress: [1, 2, 3, 3],
  generation_context: "reward_zero_flags",
  termination: "pass_limit",
  cursor: "next",
  choices: [],
  graces: [],
  rows: [{ item_id: 171, covered: 4096, empty: 0, matches: 1, hell_skills: [], outcomes: [hit] }],
  counts: {
    scope: 1,
    excluded: 0,
    unsupported: 0,
    blocked: 0,
    pending: 1,
    exhausted: 0,
    matched: 1,
    scanned: 4096,
    total: 65536,
    elapsed_ms: 21,
    unknown: 0,
    placeholders: 0,
  },
};
test("affix decoder checks identity, closed fields, limits, overlapping OR groups and physical slots", () => {
  const frame = { equipment_affix: page };
  assert.equal(decodeAffix(frame, "owned", query).rows.length, 1);
  const query311: AffixQuery = { ...query, version: "3.1.1.0" };
  assert.equal(
    decodeAffix({ equipment_affix: { ...page, query: query311 } }, "owned", query311).rows.length,
    1,
  );
  assert.equal(liveAllowed(query311, hit), true);
  assert.equal(liveAllowed({ ...query311, rarity: 5 }, { ...hit, rarity: 5 }), false);
  assert.throws(() => decodeAffix(frame, "foreign", query));
  const extra = { ...query, enhanced_skill: 42 };
  assert.equal(validAffixQuery(extra), false);
  assert.throws(() => decodeAffix({ equipment_affix: { ...page, query: extra } }, "owned", query));
  for (const patch of [
    { mode_mask: 4 },
    { revision: 3 },
    { version: "3.0.1.0" },
    { want: [[17]] },
    { hell: true },
    { path: "x" },
  ]) {
    assert.throws(() =>
      decodeAffix({ equipment_affix: { ...page, query: { ...query, ...patch } } }, "owned", query),
    );
  }
  assert.throws(() =>
    decodeAffix({ equipment_affix: { ...page, rows: Array(101).fill(page.rows[0]) } }, "owned", query),
  );
  for (const bad of [
    { mode_mask: 1 },
    { grace_mask: 1 },
    { seed: 65536 },
    { roles: [] },
    { slots: hit.slots.slice(1) },
    { candidate_digest: "x" },
    { record_hex: "forbidden" },
  ]) {
    assert.equal(validHit({ ...hit, ...bad }), false);
  }
  const job = { kind: "save.equipment_affix_search" } as AffixJob;
  assert.equal(requirePublicJob(job), job);
  assert.equal(liveAllowed(query, hit), true);
  for (const change of [{ mode_mask: 2 as const }, { hell: true }, { major: "core" as const }, { level: 180 }]) {
    assert.equal(liveAllowed({ ...query, ...change }, hit), false);
  }
});
test("live comparison binds operation, plan, all seven slots and every stored field", () => {
  const digest = "a".repeat(64);
  const comparison = { ...projection, operation_id: "operation", plan_digest: digest, enhanced_skill: 0 };
  const matches = (v: unknown) => matchesPreview(hit, v, "operation", digest);
  assert.ok(matches(comparison));
  assert.equal(matches(null), false);
  for (const patch of [
    { mode_mask: 1 },
    { grace_mask: 1 },
    { operation_id: "foreign" },
    { plan_digest: "b".repeat(64) },
    { item_id: 30 },
    { level: 192 },
    { plus: 9 },
    { enhanced_skill: 42 },
    { seed: 0 },
    { rarity: 3 },
    { set_bonus_plus: true },
  ])
    assert.equal(matches({ ...comparison, ...patch }), false);
  for (const patch of [
    { star: false },
    { marker: 64 },
    { roll: 72 },
    { value: 704 },
    { effect_id: 16 },
    { flags: 2 },
    { index: 1 },
  ])
    assert.equal(
      matches({ ...comparison, slots: [{ ...projection.slots[0], ...patch }, ...projection.slots.slice(1)] }),
      false,
    );
});
test("affix dispatch and cancel log summaries without source, cursor, groups or results", async () => {
  const logs: string[] = [];
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      logs.push(String(value));
      return null;
    }
    return {
      job_id: "owned",
      kind: "save.equipment_affix_search",
      state: "completed",
      result: { equipment_affix: page },
    };
  });
  await invoke("operations:execute", { method: "save.equipment_affix_search", params: query });
  await invoke("operations:cancel", { role: "save", jobId: "owned" });
  assert.ok(logs.length > 0 && Buffer.byteLength(logs.join("")) < 4096);
  assert.doesNotMatch(logs.join(""), /source_sha256|candidate_digest|cursor|want|snapshot_id|record_hex/);
});

test("affix rejection and nested failed snapshots keep first failure without a path", async () => {
  const logs: string[] = [];
  const message = "SOURCE_STALE: D:/SENTINEL/123456/SAVEDATA.BIN";
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") return logs.push(String(value));
    if (channel === "operations:execute") throw Error(message);
    return {job:{job_id:"job-1",kind:"save.equipment_affix_search",state:"failed",sequence:2,
      progress:{phase:"scan"},error:{code:"SOURCE_STALE",message}}};
  });
  await assert.rejects(invoke("operations:execute", {method:"save.equipment_affix_search",params:query}));
  await invoke("operations:snapshot");
  await invoke("operations:snapshot");
  assert.equal(logs.filter(line => line.includes("[automatic-failure]")).length, 2);
  assert.match(logs.join(""), /SOURCE_STALE.*scan/);
  assert.doesNotMatch(logs.join(""), /SENTINEL|123456|SAVEDATA/);
});

test("queued universal requests remain bound to the verified save and snapshot", () => {
  const owner = affixOwner(query);
  assert.ok(ownsAffix(owner,query,query.version));
  for (const patch of [{save_id:"B"},{snapshot_id:"changed"},{source_sha256:"f".repeat(64)},{context_digest:"c".repeat(64)}])
    assert.equal(ownsAffix(owner,{...query,...patch},query.version),false);
  assert.equal(ownsAffix(owner,query,"2.0.2.0"),false);
  assert.equal(ownsAffix(owner,query,"3.1.1.0"),false);
  const owner311 = affixOwner({ ...query, version: "3.1.1.0" });
  assert.ok(ownsAffix(owner311, query, "3.1.1.0"));
  assert.equal(ownsAffix(owner311, query, "3.0.2.0"), false);
});
