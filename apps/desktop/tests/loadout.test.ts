import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { decodeShareCode, encodeLoadoutShareCode, encodeSingleItemShareCode } from "../src/loadout-share-code";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { draftStorageKey, LoadoutDrafts, needsDraftSave } from "../../workshop/loadout-drafts";
import type {
  LoadoutDetail, LoadoutEquipBlocker, LoadoutEquipPreview, LoadoutExclusion,
  LoadoutPresetBlocker, LoadoutPresetPreview, LoadoutReview, LocalId,
} from "../../../packages/contracts/loadout";
import type { OperationReceipt, ProtectedJob, SaveInventory, SavePlan } from "../../../packages/contracts/protected-responses";
import { isSavePreIntentRefusal, matchesInstalledSave, saveGateway, saveReceiptFacts, SaveSession } from "../src/save-session";
import { OperationController, OperationJobFailureError } from "../src/operation-controller";
import type { OperationsApi, ProtectedResult, PublicOperationJob } from "../src/operations-api";
import {
  bonusSets, rewardGroups, copyShareFrame, collectSets, combineRaw, effectKey, equipScope, importPermissions, legalityLabels, legalityReasons, shareErrors,
  canPrepare, canPrepareEquip, canPreparePreset, coverageText, defaultWriteMode,
  directEquipCounts, equipBlockerText, equipBlockers, equipPrepareParams, equipReviewBlockers, exclusionReasonText,
  exclusions, exportName, markerRepairedText, parseLoadoutPackage, portableText, presetBlockerText, presetBlockers, readCachedDrafts,
  presetNameIssueText, presetNameLimit, presetNameUtf16Length, presetPrepareParams, reduceLoadout,
  allItems, inventoryNotes, nextBatch, reviewParams, reviewTotals, suggestedExportName, validatePresetName, type State,
} from "../../workshop/loadout-model";
import { loadoutError, publicError } from "../../workshop/public-errors";
import { localize, setUiLocale } from "../../workshop/presentation";

const review:LoadoutReview = {
  review_ref:"a".repeat(64),expires_in_seconds:20,blocked:false,unsupported:["r03"],unchanged:["r03"],
  eligible_families:["equipment","scroll"],counts:{matched:0,missing:2,eligible:2,ambiguous:0,storage:0},
  rows:[
    {ref:"r01",status:"missing",exclusion:null,eligible:"equipment",choices:[],legality:"unknown_legality",legality_reasons:[],audit:"replayed"},
    {ref:"r02",status:"missing",exclusion:null,eligible:"scroll",choices:[],legality:"unknown_legality",legality_reasons:[],audit:"replayed"},
    {ref:"r03",status:"unsupported",exclusion:null,eligible:null,choices:[],legality:"unknown_legality",legality_reasons:[],audit:"unknown"},
  ],
  write_readiness:{
    empty_preset_slots:[0,1,2],occupied_positions_count:3,resolved_held_count:0,
    resolved_storage_count:0,resolved_scroll_count:0,already_locked_count:0,to_lock_count:0,
    preset_ready:false,preset_blockers:["missing_items"],equip_all_ready:false,equip_all_blockers:["unsupported_feature"],equip_ready:false,equip_blockers:["unsupported_feature"],
  },
};
const checking:State = {phase:"checking",generation:1};
const reviewed = reduceLoadout(checking,{type:"review",generation:1,result:review,now:0});

test("a new choice invalidates the token and retains intent until the matching generation returns",()=>{
  const uncertain:LoadoutReview = {...review,rows:[...review.rows,
    {ref:"r04",status:"ambiguous",exclusion:null,eligible:null,choices:["a","b"],legality:"unknown_legality",legality_reasons:[],audit:"unknown"}]};
  const initial = reduceLoadout(checking,{type:"review",generation:1,result:uncertain,now:0});
  assert.equal(canPrepare(initial,1),false);
  const next = reduceLoadout(initial,{type:"check",generation:2});
  assert.deepEqual(next,{phase:"checking",generation:2,prior:["r01","r02"].map(ref=>({ref,audit:"replayed",legality:"unknown_legality"}))});
  assert.equal(reduceLoadout(next,{type:"review",generation:1,result:review,now:1}),next);
  assert.equal(reduceLoadout(next,{type:"failed",generation:1,message:"late"}),next);
  assert.ok(canPrepare(reduceLoadout(next,{type:"review",generation:2,result:review,now:1}),2));
});

test("one click selects both families, writes split into batches and manual builds require that click", () => {
  const rows: LoadoutReview["rows"] = Array.from({ length: 24 }, (_, i) => ({
    ...review.rows[0], ref: ("r" + String(i + 1).padStart(2, "0")) as LocalId, audit: "modded",
  }));
  const many: LoadoutReview = {
    ...review, rows: [...rows, rows[0], { ...review.rows[1], ref: "r25" }],
    counts: { ...review.counts, missing: 25, eligible: 24 },
  };
  const initial = reduceLoadout({ phase: "checking", generation: 1 }, { type: "review", generation: 1, result: many, now: 0 });
  assert.ok(initial.phase === "reviewed");
  // The natural scroll starts selected. Manual gear never does.
  assert.deepEqual(initial.refs, ["r25"]);
  const all = allItems(many);
  assert.deepEqual([all.refs.length, all.manual, all.illegal], [24, 23, 0]);
  const selected = reduceLoadout(initial, { type: "select", refs: all.refs });
  assert.ok(canPrepare(selected, 1) && selected.phase === "reviewed");
  const first = nextBatch(many, selected.refs);
  assert.deepEqual([first.family, first.refs.length, first.writes], ["equipment", 16, 3]);
  assert.deepEqual(nextBatch(many, ["r25"]), { family: "scroll", refs: ["r25"], writes: 1 });
});

test("the picks a write leaves over return in the next review only with unchanged evidence", () => {
  const manual = { ...review.rows[0], audit: "modded" as const };
  const both: LoadoutReview = { ...review, rows: [manual, review.rows[1]] };
  const start = reduceLoadout({ phase: "checking", generation: 1, allowEquip: true }, { type: "review", generation: 1, result: both, now: 0 });
  let state = reduceLoadout(start, { type: "select", refs: ["r01", "r02"] });
  state = reduceLoadout(state, { type: "prepare", now: 1, kind: "items" });
  state = reduceLoadout(state, { type: "prepared", planId: "p", expires: 100, prepared: { kind: "items", family: "scroll", refs: ["r02"] } });
  state = reduceLoadout(reduceLoadout(state, { type: "acknowledge", value: true }), { type: "commit", now: 2 });
  // An unknown outcome must not lose the rest of the selection.
  state = reduceLoadout(reduceLoadout(state, { type: "uncertain" }), { type: "recover" });
  state = reduceLoadout(state, { type: "done", generation: 1, message: "ok", canChainEquip: true });
  assert.ok(state.phase === "done");
  assert.deepEqual(state.remaining?.map(pick => pick.ref), ["r01"]);
  const again = reduceLoadout(state, { type: "chain", generation: 2, allowPreset: false, allowEquip: true });
  const after = (row: LoadoutReview["rows"][number]) => {
    const next = reduceLoadout(again, { type: "review", generation: 2, result: { ...review, rows: [row] }, now: 3 });
    return next.phase === "reviewed" ? next.refs : null;
  };
  assert.deepEqual(after(manual), ["r01"]);
  assert.deepEqual(after({ ...manual, legality: "illegal_modded" }), []);
});

test("direct equip keeps the worn scroll while the new one is still sealed", () => {
  const styles = (gear: LocalId | null, scroll: LocalId | null) => [0, 1].map(i => ({ positions: [
    { code: 0, ref: i ? null : gear }, { code: 15, ref: i ? null : scroll },
  ] }));
  const pkg = { styles: styles("r01", "r02"), records: [{ ref: "r01", kind: "equipment" }, { ref: "r02", kind: "scroll" }] } as unknown as Parameters<typeof directEquipCounts>[0];
  const active = { styles: styles("r09", "r08") } as unknown as Parameters<typeof directEquipCounts>[2];
  const kept = directEquipCounts(pkg, [], active, new Set<LocalId>(["r02"]));
  assert.deepEqual([kept.positions, kept.cleared, kept.scrolls], [2, 0, { min: 0, max: 1 }]);
  const none = directEquipCounts(pkg, [], { styles: styles("r09", null) } as unknown as Parameters<typeof directEquipCounts>[2], new Set<LocalId>(["r02"]));
  assert.deepEqual([none.positions, none.cleared, none.scrolls], [1, 0, { min: 0, max: 0 }]);
});

test("unread banks, existing unrevealed scrolls and reserved records stay distinct", () => {
  const rows: LoadoutReview["rows"] = [
    { ...review.rows[0], status: "unsupported", exclusion: "ineligible", eligible: null },
    { ...review.rows[1], status: "unsupported", exclusion: "reserved", eligible: null },
    { ...review.rows[2], status: "unverified_coverage", exclusion: "unverified_coverage" },
    { ...review.rows[2], ref: "r04", status: "same_source_identity" },
    { ...review.rows[2], ref: "r05", status: "unsupported", exclusion: "ineligible" },
  ];
  const current = { ...review, rows };
  const notes = inventoryNotes(current, [
    { ref: "r01", kind: "scroll" }, { ref: "r02", kind: "scroll" }, { ref: "r05", kind: "equipment" },
  ]);
  assert.deepEqual([...notes.pending], ["r01"]);
  assert.deepEqual([...notes.unread], ["r03"]);
  for (const row of [rows[0], rows[2]]) {
    assert.equal(defaultWriteMode({
      ...current, rows: [row], counts: { ...review.counts, eligible: 0, missing: 0 },
    }, true, true), "items");
  }
  assert.equal(reviewTotals(current, { refs: [] }).matched, 1);
});

test("selections exclude duplicates, unsupported and unrelated items",()=>{
  for (const refs of [["r01","r01"],["r03"],["r04"]] as const)
    assert.equal(reduceLoadout(reviewed,{type:"select",refs:[...refs]}),reviewed);
  const selected = reduceLoadout(reviewed,{type:"select",refs:["r02"]});
  assert.ok("refs" in selected);
  assert.deepEqual(selected.refs,["r02"]);
  assert.equal(canPrepare(selected,20000),false);
  assert.equal(canPrepare(reduceLoadout(selected,{type:"select",refs:[]}),1),false);
});

test("re-review retains only an eligible explicit subset and never adds manual or new items",()=>{
  const empty=reduceLoadout(reviewed,{type:"select",refs:[]});
  const changed:LoadoutReview={...review,rows:[...review.rows,{...review.rows[0],ref:"r04",audit:"modded"}]};
  for (const initial of [empty,reviewed]) {
    const next=reduceLoadout(initial,{type:"check",generation:2});
    const result=reduceLoadout(next,{type:"review",generation:2,result:changed,now:0});
    assert.ok("refs" in result && "refs" in initial);
    assert.deepEqual(result.refs,initial.refs);
    assert.equal(reduceLoadout(result,{type:"review",generation:1,result:review,now:1}),result);
  }
});

test("rechecks preserve opt-outs and totals count each item once",()=>{
  const cleared=reduceLoadout(reviewed,{type:"select",refs:[]});
  const reply=reduceLoadout(reduceLoadout(cleared,{type:"check",generation:3}),
    {type:"review",generation:3,result:review,now:5});
  assert.ok("refs" in reply);
  assert.deepEqual(reply.refs,[]);
  const repeated={...review,rows:[...review.rows,review.rows[1]]};
  assert.deepEqual(reviewTotals(repeated,reply),{matched:0,storage:0,ambiguous:0,eligible:2,selected:0,unchanged:3,excluded:1});
  assert.equal(reviewTotals(repeated,{refs:["r02"]}).unchanged,2);
});

test("expired or unacknowledged plans cannot commit and recovery never replays",()=>{
  const preparing = reduceLoadout(reviewed,{type:"prepare",now:10});
  assert.equal(reduceLoadout(preparing,{type:"prepared",planId:"p",expires:100}),preparing);
  const plan = reduceLoadout(preparing,{type:"prepared",planId:"p",expires:100,prepared:{kind:"items",family:"equipment",refs:["r01"]}});
  assert.equal(reduceLoadout(plan,{type:"commit",now:20}),plan);
  const ready = reduceLoadout(plan,{type:"acknowledge",value:true});
  assert.equal(reduceLoadout(ready,{type:"commit",now:100}),ready);
  const sent = reduceLoadout(ready,{type:"commit",now:25});
  assert.equal(sent.phase,"committing");
  const unknown = reduceLoadout(sent,{type:"uncertain"});
  assert.equal(unknown.phase,"uncertain");
  assert.equal(reduceLoadout(unknown,{type:"commit",now:30}),unknown);
  assert.equal(reduceLoadout(unknown,{type:"done",generation:1,message:"late"}),unknown);
  const recovering = reduceLoadout(unknown,{type:"recover"});
  assert.equal(reduceLoadout(recovering,{type:"done",generation:1,message:"ok"}).phase,"done");
});

test("safe export excludes private envelope, source name and unexpected nested keys",()=>{
  const detail = {selection:{kind:"preset",index:5},name:"secret",snapshot_ref:"secret",
    package:{schema:"nioh3-loadout/v1",account_id:"secret",origin:"shrine",character:{level:200,path:"secret"},
      records:[{ref:"r01",serial:"secret",fields:{level:200,owner:"secret"}}]}} as unknown as LoadoutDetail;
  const text = portableText(detail);
  assert.doesNotMatch(text,/secret|serial|account_id|snapshot_ref/);
  assert.equal(JSON.parse(text).records[0].fields.level,200);
  assert.equal(exportName,"nioh3-loadout-v1.json");
});

const target:SaveInventory = {save_id:"target",snapshot_id:"generation",source_sha256:"c".repeat(64),account_id:"test",entries:[],empty_slots:10};
test("Live cannot import even when a save exists, duplicate keys survive for the worker",()=>{
  const input = '{"a":1,"a":2}';
  assert.throws(()=>reviewParams("live",target,input,[]),/UNSUPPORTED/);
  assert.throws(()=>reviewParams("save",null,input,[]),/UNSUPPORTED/);
  assert.throws(()=>reviewParams("save",target,"界".repeat(350000),[]),/PACKAGE/);
  assert.equal(reviewParams("save",target,input,[]).package,input);
});

function emptyLoadout() {
  return {
    schema: "nioh3-loadout/v1", game: "Nioh3", build: "3.1.1.0", origin: "active", coverage: [],
    character: { level: 1, attributes: [1, 2, 3, 4, 5, 6, 7] },
    styles: ["samurai", "ninja"].map(style => ({
      style, guardian_id: 0,
      positions: [0, 1, 13, 4, 5, 6, 7, 8, 9, 10, 15].map(code => ({ code, ref: null })),
      shortcuts: Array.from({ length: 16 }, () => ({ item_id: null, count: null })),
    })),
    cores: Array.from({ length: 8 }, (_, slot) => ({ slot, polarity: slot < 2 ? "yang" : "yin", ref: null })),
    records: [],
    configuration: { bindings: [], controls: [], skills: [], prestige: [], allocations: [], benefits: [] },
  };
}

test("draft persistence checks readback, preserves the original text and retries against the same baseline", () => {
  const blank = { id: "previous", name: "Earlier", updatedAt: 1, pkg: null, rawJson: null };
  const rawJson = "  " + JSON.stringify(emptyLoadout()) + "\n";
  const next = { id: "next", name: "Local", updatedAt: 2, rawJson, pkg: parseLoadoutPackage(rawJson) };
  const key = draftStorageKey;
  for (const issue of ["denied", "quota", "silent", "verify"] as const) {
    const values = new Map([[key, JSON.stringify([blank])]]);
    let failing = true;
    let writes = 0;
    const store = {
      getItem(k: string) {
        if (failing && (issue === "denied" || (issue === "verify" && writes))) throw Error("denied");
        return values.get(k) ?? null;
      },
      setItem(k: string, v: string) {
        writes++;
        if (failing && issue === "quota") throw new DOMException("quota", "QuotaExceededError");
        if (failing && issue === "silent") return;
        values.set(k, v);
      },
    };
    const cache = new LoadoutDrafts(() => store);
    assert.equal(writes, 0);
    assert.equal(needsDraftSave(cache.snapshot()), false);
    cache.edit(rows => [next, ...rows]);
    assert.equal(cache.snapshot().phase, "failed");
    assert.equal(needsDraftSave(cache.snapshot()), true);
    assert.equal(cache.snapshot().drafts[0]?.rawJson, rawJson);
    if (issue !== "verify") assert.equal(values.get(key), JSON.stringify([blank]));
    failing = false;
    cache.retry();
    assert.equal(cache.snapshot().phase, "saved");
    assert.equal(needsDraftSave(cache.snapshot()), false);
    const reopened = new LoadoutDrafts(() => store);
    assert.deepEqual(reopened.snapshot().drafts, [next, blank]);
    const persisted = JSON.parse(values.get(key)!);
    assert.equal("pkg" in persisted[0], false);
    assert.equal(persisted[0].rawJson, rawJson);
    assert.equal(persisted[1].pkg, null);
    if (issue === "verify") assert.equal(writes, 1);
  }
});

test("opening damaged drafts is passive and neither recovery nor edits overwrite a newer writer", () => {
  const blank = { id: "ok", name: "Known", updatedAt: 1, rawJson: null, pkg: null };
  const fresh = { ...blank, id: "fresh" };
  const key = draftStorageKey;
  const archive = key + "-unreadable";
  for (const original of ["{bad", "null", JSON.stringify([null, blank, { id: "invalid" }])]) {
    const values = new Map([[key, original]]);
    const store = { getItem: (k: string) => values.get(k) ?? null, setItem: (k: string, v: string) => { values.set(k, v); } };
    const cache = new LoadoutDrafts(() => store);
    assert.equal(cache.snapshot().phase, "failed");
    assert.equal(needsDraftSave(cache.snapshot()), false);
    assert.deepEqual([...values], [[key, original]]);
    const readable = cache.snapshot().drafts;
    cache.edit(rows => [fresh, ...rows]);
    assert.equal(values.get(archive), original);
    assert.equal(cache.snapshot().phase, "saved");
    assert.deepEqual(new LoadoutDrafts(() => store).snapshot().drafts, [fresh, ...readable]);
    const other = JSON.stringify([{...blank, name:"Other window"}]);
    values.set(key, other);
    cache.edit(rows => rows.filter(d => d.id !== "fresh"));
    cache.retry();
    assert.equal(values.get(key), other);
    assert.deepEqual(cache.snapshot(), {phase:"failed", issue:"changed", changed:true, drafts:readable});
  }
});

test("draft hydration isolates malformed entries and derives the displayed package from the original standalone text", () => {
  const pkg = emptyLoadout();
  const rawJson = "  " + JSON.stringify(pkg).replace('"level":1', '"level":2,"level":1') + "\n";
  const draft = { id: "one", name: "Original", updatedAt: 1, rawJson, pkg: { character: null } };
  const blank = { ...draft, id: "blank", rawJson: null, pkg: null };
  const broken = [
    null, { package: pkg }, { ...pkg, package: pkg }, { ...pkg, character: undefined },
    { ...pkg, character: { level: 2, attributes: {} } }, { ...pkg, styles: [] },
    { ...pkg, styles: [{ ...pkg.styles[0], positions: [null] }, pkg.styles[1]] },
    { ...pkg, cores: [...pkg.cores.slice(0, 7), { slot: 7, polarity: "yin", ref: "r01" }] },
    { ...pkg, records: [null] }, { ...pkg, coverage: [{}] }, { ...pkg, configuration: null },
    { ...pkg, styles: [...pkg.styles].reverse() },
  ];
  for (const value of broken) assert.throws(() => parseLoadoutPackage(JSON.stringify(value)), /LOADOUT_PACKAGE/);
  assert.throws(() => parseLoadoutPackage("{"), /LOADOUT_PACKAGE/);
  assert.throws(() => parseLoadoutPackage(" ".repeat(1 << 20) + rawJson), /LOADOUT_PACKAGE/);
  assert.deepEqual(readCachedDrafts({ drafts: [draft] }), []);
  const restored = readCachedDrafts([
    null, { ...draft, name: {} }, { ...draft, rawJson: null, pkg }, { ...draft, rawJson: "{" },
    ...broken.map(value => ({ ...draft, rawJson: JSON.stringify(value), pkg })),
    draft, { ...draft, name: "duplicate" }, blank,
  ]);
  assert.deepEqual(restored, [{ ...draft, pkg }, blank]);
  assert.equal(reviewParams("save", target, restored[0].rawJson!, []).package, rawJson);
});

test("direct equip counts actual clears by style and bank, including a core-only target and an empty save", () => {
  const requested = parseLoadoutPackage(JSON.stringify(emptyLoadout()));
  const active = structuredClone(requested);
  active.styles[0].positions[0].ref = "r01";
  active.styles[1].positions[0].ref = "r01";
  active.styles[1].positions[10].ref = "r02";
  requested.cores[0].ref = "r01";
  const clear = directEquipCounts(requested, [], active);
  assert.deepEqual(clear, { positions: 0, cleared: 3, held: 0, storage: 0, scroll: 0,
    equipment: { min: 2, max: 2 }, scrolls: { min: 1, max: 1 } });
  const empty = directEquipCounts(requested, [], requested);
  assert.deepEqual(equipReviewBlockers(["missing_items", "coverage_incomplete"], empty), ["no_changes", "coverage_incomplete"]);
  assert.deepEqual(equipReviewBlockers(["no_changes"], empty), ["no_changes"]);
  requested.styles[0].positions[0].ref = "r02";
  requested.styles[1].positions[1].ref = "r03";
  const mixed = directEquipCounts(requested, [], active);
  assert.equal(mixed.positions, 2);
  assert.equal(mixed.cleared, 2);
  assert.deepEqual(mixed.equipment, { min: 2, max: 3 });
  assert.deepEqual(mixed.scrolls, { min: 1, max: 1 });
  assert.deepEqual(equipReviewBlockers(["missing_items"], mixed), ["missing_items"]);
});

const reference = { save_id: target.save_id, account_id: "test", path: "fixture", save_slot: 0 };
const deletePlan: SavePlan = { kind: "delete", plan_id: "intent", save_id: target.save_id,
  source_sha256: target.source_sha256, expires_in_seconds: 60, preview: {slots:[0]} };
const refusal = { code: "SAVE_PRE_INTENT_REFUSED", message: "Could not read the selected save" };
const failedCommit: PublicOperationJob = { job_id: "commit-job", kind: "save.commit", state: "failed",
  sequence: 2, cancellable: false, progress: null, result: null, error: refusal };

function observedSave(commit: () => Promise<ProtectedResult>, snapshot: () => Promise<PublicOperationJob> = async () => failedCommit,
  plan: SavePlan = deletePlan) {
  const calls: string[] = [];
  const completed = (kind: ProtectedJob["kind"], result: ProtectedJob["result"]): ProtectedJob => ({
    kind, result, job_id: "read-" + calls.length, state: "completed", error: null,
    sequence: 1, cancellable: false, progress: null,
  });
  const api: Pick<OperationsApi, "execute" | "prepareInstall" | "current" | "snapshot" | "cancel"> = {
    execute: async command => {
      calls.push(command.method);
      if (command.method === "save.inventory") return completed(command.method, target);
      if (command.method === "save.operations") return completed(command.method, { operations: [] });
      if (command.method === "save.prepare_delete") return completed(command.method, plan);
      if (command.method === "save.discard") return completed(command.method, { discarded: true });
      if (command.method === "save.commit" || command.method === "save.operation") {
        assert.equal(command.params.plan_id, plan.plan_id);
        return commit();
      }
      throw Error("Unexpected command " + command.method);
    },
    prepareInstall: async () => { throw Error("unexpected install"); },
    current: async () => ({ job: null, busy: false }),
    snapshot, cancel: async () => { throw Error("unexpected cancel"); },
  };
  const observer = new OperationController("save", api, 1);
  const session = new SaveSession(saveGateway(api, observer));
  return { session, observer, calls };
}

test("only a matching original failed commit can release the fence without reusing the plan", async () => {
  const running = { ...failedCommit, state: "running" as const, sequence: 1, error: null };
  for (const mode of ["raw", "wrong job", "wrong kind", "recovered", "consumed", "refused"]) {
    let polls = 0;
    const { session, observer, calls } = observedSave(async () => {
      if (mode === "raw") return Promise.reject("SAVE_PRE_INTENT_REFUSED: lost reply");
      if (mode === "wrong job" || mode === "recovered") return running;
      if (mode === "wrong kind") return { ...failedCommit, kind: "save.operation" };
      if (mode === "consumed") return { ...failedCommit,
        error: { code: "OPERATION_FAILED", message: "Plan expired; prepare a new plan" } };
      return failedCommit;
    }, async () => {
      if (mode === "recovered") {
        if (++polls === 1) throw Error("lost snapshot");
        return failedCommit;
      }
      return { ...failedCommit, job_id: "other-job" };
    });
    try {
      await session.select(reference);
      const { plan_id } = await session.prepareDelete([0]);
      const refused = mode === "refused";
      await assert.rejects(session.commit(plan_id), (error: unknown) => {
        if (mode === "raw" || mode === "wrong job" || mode === "recovered") {
          assert.equal(observer.getSnapshot().phase, "interrupted");
          assert.ok(!(error instanceof OperationJobFailureError));
        } else {
          assert.ok(error instanceof OperationJobFailureError);
          assert.equal(error.jobId, failedCommit.job_id);
          assert.equal(error.operationId, plan_id);
          assert.equal(error.recovered, false);
          assert.equal(isSavePreIntentRefusal(error, "different-plan"), false);
        }
        return isSavePreIntentRefusal(error, plan_id) === refused;
      });
      assert.equal(session.getSnapshot().plan, null);
      assert.equal(session.getSnapshot().receipt, null);
      assert.equal(session.getSnapshot().inventory, null);
      if (mode === "recovered") {
        await observer.recover();
        await assert.rejects(observer.waitForResult(), (error: unknown) =>
          error instanceof OperationJobFailureError && error.recovered &&
          error.operationId === plan_id && error.code === refusal.code && !isSavePreIntentRefusal(error, plan_id));
      }
      assert.equal(session.getSnapshot().uncertainOperationId, refused ? null : plan_id);
      if (refused) {
        await session.refresh();
        await assert.rejects(session.commit(plan_id), /REVIEWED_PLAN_REQUIRED/);
        await session.prepareDelete([0]);
      } else {
        await assert.rejects(session.commit(plan_id), /UNCERTAIN_OPERATION/);
        await assert.rejects(session.prepareDelete([0]), /UNCERTAIN_OPERATION/);
      }
      assert.equal(calls.filter(method => method === "save.commit").length, 1);
      assert.equal(calls.includes("save.operation"), false);
    } finally { observer.dispose(); }
  }
});

test("unstructured transport errors stay fenced after refresh and an unknown receipt", async () => {
  for (const reason of [
    "SAVE_PRE_INTENT_REFUSED: Could not read the selected save",
    "SAVE_PRE_INTENT_REFUSED: Could not create operation directory",
    "OPERATION_FAILED: SAVE_PRE_INTENT_REFUSED: wrapped transport detail",
    "SAVE_PRE_INTENT_REFUSED_EXTRA: not the code",
    "OPERATION_FAILED: Could not write intent temporary file",
    "Unknown operation ID",
    "lost reply",
  ]) {
    let commits = 0;
    const session = new SaveSession({
      prepareInstall: async () => { throw Error("unexpected install"); },
      execute: async (command, id) => {
        if (command.method === "save.inventory") return target;
        if (command.method === "save.operations") return { operations: [] };
        if (command.method === "save.prepare_delete") return deletePlan;
        assert.equal(id, deletePlan.plan_id);
        if (command.method === "save.commit") { commits++; throw Error(reason); }
        if (command.method === "save.operation") throw Error("Unknown operation ID");
        throw Error("Unexpected command " + command.method);
      },
    });
    await session.select(reference);
    const { plan_id } = await session.prepareDelete([0]);
    await assert.rejects(session.commit(plan_id), { message: reason });
    await session.refresh();
    await assert.rejects(session.recoverReceipt(), /Unknown operation ID/);
    assert.equal(session.getSnapshot().uncertainOperationId, plan_id);
    await assert.rejects(session.prepareDelete([0]), /UNCERTAIN_OPERATION/);
    assert.equal(commits, 1);
  }
});

test("a wrong plan kind is discarded before it can become a reviewed deletion", async () => {
  const { session, observer, calls } = observedSave(async () => failedCommit, undefined, { ...deletePlan, kind: "edit" });
  try {
    await session.select(reference);
    const observed: SavePlan[] = [];
    session.subscribe(() => { const plan = session.getSnapshot().plan; if (plan) observed.push(plan); });
    await assert.rejects(session.prepareDelete([0]), /SAVE_PLAN_IDENTITY_MISMATCH/);
    assert.deepEqual(observed, []);
    assert.equal(calls.at(-1), "save.discard");
    assert.equal(calls.includes("save.commit"), false);
  } finally { observer.dispose(); }
});

test("the real gateway tolerates absent or null receipt details without inventing installation proof", async () => {
  for (const status of ["committed", "executing", "unknown"] as const) {
    for (const payload of [{}, { details: null }]) {
      let inspections = 0;
      const { session, observer, calls } = observedSave(async () => {
        const lookup = inspections++ > 0;
        const result = { operation_id: deletePlan.plan_id, save_id: target.save_id, warning: null,
          commit_status: lookup ? "committed" : status, ...payload } as unknown as OperationReceipt;
        return { ...failedCommit, kind: lookup ? "save.operation" : "save.commit", state: "completed",
          job_id: lookup ? "receipt-job" : "commit-job", error: null, result };
      });
      try {
        await session.select(reference);
        const { plan_id } = await session.prepareDelete([0]);
        const receipt = await session.commit(plan_id);
        assert.equal(receipt.commit_status, status);
        assert.equal(matchesInstalledSave(receipt, target), false);
        assert.equal(session.getSnapshot().uncertainOperationId, status === "committed" ? null : plan_id);
        if (status !== "committed") {
          assert.equal(matchesInstalledSave(await session.recoverReceipt(), target), false);
          assert.equal(session.getSnapshot().uncertainOperationId, null);
        }
        assert.equal(calls.filter(method => method === "save.commit").length, 1);
      } finally { observer.dispose(); }
    }
  }
});

test("commit and settlement share terminal facts, but only a clean matching installation can continue", () => {
  const details = { core_outcome: "committed", installed_sha256: target.source_sha256.toUpperCase(), backup_id: "backup" };
  const direct: OperationReceipt = {
    operation_id: "items", save_id: target.save_id, commit_status: "committed", warning: null, details,
  };
  const settled = { ...direct, details: { ...details, resolution: "proven", resolution_message: "Output verified" } };
  assert.deepEqual(saveReceiptFacts(settled), { ...saveReceiptFacts(direct), proven: true });
  assert.equal(saveReceiptFacts(settled).hasWarning, false);
  for (const receipt of [direct, settled]) {
    assert.equal(matchesInstalledSave(receipt, target), true);
    assert.equal(matchesInstalledSave(receipt, null), false);
    assert.equal(matchesInstalledSave(receipt, { ...target, save_id: "other" }), false);
    assert.equal(matchesInstalledSave(receipt, { ...target, source_sha256: "d".repeat(64) }), false);
    assert.equal(matchesInstalledSave({ ...receipt, warning: "Ledger update failed" }, target), false);
    for (const change of [{ installed_sha256: undefined }, { installed_sha256: "partial" }, { backup_id: " " },
      { core_outcome: undefined }, { core_outcome: "uncertain" }]) {
      assert.equal(matchesInstalledSave({ ...receipt, details: { ...receipt.details, ...change } }, target), false);
    }
    for (const status of ["executing", "unknown", "not_committed", "committed_with_warning", "acknowledged"] as const) {
      const other = { ...receipt, commit_status: status };
      assert.equal(matchesInstalledSave(other, target), false);
      if (status === "executing" || status === "unknown") {
        assert.equal(saveReceiptFacts(other).installedSha256, null);
        assert.equal(saveReceiptFacts(other).backupId, null);
      }
    }
  }
});

test("SaveSession pins generation, discards without writing and recovers the original ID once",async()=>{
  const calls:string[] = [];
  const plan:SavePlan = {kind:"edit",plan_id:"plan",save_id:target.save_id,source_sha256:target.source_sha256,
    expires_in_seconds:60,preview:{loadout:{family:"equipment",count:1,selected_refs:["r01"]}}};
  const session = new SaveSession({
    prepareInstall:async()=>{throw Error("unexpected");},
    execute:async(command,id)=>{
      calls.push(command.method);
      if (command.method === "save.inventory") return target;
      if (command.method === "save.operations") return {operations:[]};
      if (command.method === "save.prepare_loadout_items") {
        assert.equal(command.params.source_sha256,target.source_sha256);
        return plan;
      }
      if (command.method === "save.discard") return {discarded:true};
      if (command.method === "save.commit") {
        assert.equal(id,plan.plan_id);
        throw Error("lost reply");
      }
      if (command.method === "save.operation") {
        assert.equal(id,plan.plan_id);
        return {save_id:target.save_id,operation_id:plan.plan_id,commit_status:"committed",warning:null,details:{}};
      }
      throw Error("unexpected operation: "+command.method);
    },
  });
  await session.select({save_id:target.save_id,path:"fixture",account_id:"test",save_slot:2});
  const params = {review_ref:review.review_ref,family:"equipment" as const,selected_refs:["r01" as const]};
  await assert.rejects(session.prepareLoadoutItems({...target,snapshot_id:"old"},params),/STALE/);
  await session.prepareLoadoutItems(target,params);
  await session.discardReviewed("loadout", session.getReview()!.planId);
  await session.prepareLoadoutItems(target,params);
  assert.deepEqual(calls,["save.inventory","save.operations","save.prepare_loadout_items","save.discard","save.prepare_loadout_items"]);
  await assert.rejects(session.commit(plan.plan_id),/lost reply/);
  assert.equal(session.getSnapshot().uncertainOperationId,plan.plan_id);
  await assert.rejects(session.commit(plan.plan_id),/UNCERTAIN_OPERATION/);
  assert.equal((await session.recoverReceipt()).commit_status,"committed");
  assert.deepEqual(calls.slice(-2),["save.commit","save.operation"]);
});

test("SaveSession.prepareLoadoutPreset pins generation, enforces edit kind and verifies preview echo",async()=>{
  const calls:string[] = [];
  const plan:SavePlan = {kind:"edit",plan_id:"preset-plan",save_id:target.save_id,source_sha256:target.source_sha256,
    expires_in_seconds:60,preview:{loadout_preset:{
      preset_index:4,preset_name:"Build 5",positions_written:5,distinct_items:5,
      held_items:3,storage_items:1,scroll_items:1,items_newly_locked:4,
      items_already_locked:1,profile_source:"target_save",
    }}};
  const session = new SaveSession({
    prepareInstall:async()=>{throw Error("unexpected");},
    execute:async(command)=>{
      calls.push(command.method);
      if (command.method === "save.inventory") return target;
      if (command.method === "save.operations") return {operations:[]};
      if (command.method === "save.prepare_loadout_preset") {
        assert.equal(command.params.lock_referenced_items,true);
        assert.equal(command.params.source_sha256,target.source_sha256);
        return plan;
      }
      if (command.method === "save.discard") return {discarded:true};
      throw Error("unexpected operation: "+command.method);
    },
  });
  await session.select({save_id:target.save_id,path:"fixture",account_id:"test",save_slot:2});
  const params = {review_ref:review.review_ref,preset_index:4,preset_name:"  Build 5  ",lock_referenced_items:true as const};
  await assert.rejects(session.prepareLoadoutPreset({...target,snapshot_id:"old"},params),/STALE/);
  const prepared = await session.prepareLoadoutPreset(target,params);
  assert.equal(prepared.kind,"edit");
  assert.equal(prepared.preview.loadout_preset.preset_index,4);
  assert.equal(prepared.preview.loadout_preset.preset_name,"Build 5");
  await assert.rejects(session.prepareLoadoutPreset(target,params),/REVIEWED_PLAN_REQUIRED/);
  await session.discardReviewed("loadout", session.getReview()!.planId);
  // L3 defense-in-depth: mismatched preset_name echo must be rejected and discarded.
  await assert.rejects(
    session.prepareLoadoutPreset(target,{...params,preset_name:"Different Name"}),
    /SAVE_PLAN_IDENTITY_MISMATCH/,
  );
  assert.equal(session.getSnapshot().plan,null);
  assert.deepEqual(calls,[
    "save.inventory","save.operations","save.prepare_loadout_preset","save.discard",
    "save.prepare_loadout_preset","save.discard",
  ]);
});

const ALL_EXCLUSIONS: readonly LoadoutExclusion[] = [
  "reserved",
  "ineligible",
  "other_family",
  "unverified_coverage",
  "capacity_full",
  "scroll_modified_from_drop",
  "scroll_preview_failed",
  "scroll_install_mismatch",
  "equipment_builder_rejected",
  "equipment_equivalence_mismatch",
  "unsupported_item",
];

test("FB-05/06: all 11 closed LoadoutExclusion codes localize cleanly across zh-CN, en-US, and ja-JP with zero raw enum keys", () => {
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  assert.equal(Object.keys(exclusions).length, 11);
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = { documentElement: { lang: "zh-CN" } };
  try {
    for (const code of ALL_EXCLUSIONS) {
      const zh = exclusionReasonText(code);
      assert.ok(locales.ui[zh], `Missing translation for exclusion ${code}: ${zh}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const text = localize(zh);
        assert.ok(text.length > 0, `${locale} ${code} empty`);
        assert.notEqual(text, code, `${locale} leaked raw enum key ${code}: ${text}`);
        assert.doesNotMatch(text, /[a-z]+_[a-z]+/, `${locale} leaked snake_case key: ${text}`);
      }
    }
    // Unexpected runtime value falls back cleanly without leaking raw enum key
    const fallback = exclusionReasonText("unexpected_future_code" as LoadoutExclusion);
    assert.equal(fallback, exclusions.unsupported_item);
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }
});

test("FB-07: zero 氏族 mistranslation remains, 武家庇佑 copy exists across 3 locales, and shortcut coverage copy is distinct", () => {
  const panelSrc = readFileSync(new URL("../../workshop/LoadoutPanel.tsx", import.meta.url), "utf8");
  const reviewSrc = readFileSync(new URL("../../workshop/LoadoutReview.tsx", import.meta.url), "utf8");
  const tsvSrc = readFileSync(new URL("../../workshop/ui-translations.tsv", import.meta.url), "utf8");
  const localesRaw = readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8");
  assert.equal(panelSrc.includes("氏族"), false, "LoadoutPanel.tsx must not contain 氏族");
  assert.equal(reviewSrc.includes("氏族"), false, "LoadoutReview.tsx must not contain 氏族");
  assert.equal(tsvSrc.includes("氏族"), false, "ui-translations.tsv must not contain 氏族");
  assert.equal(localesRaw.includes("氏族"), false, "ui-locales.json must not contain 氏族");
  assert.ok(reviewSrc.includes("武家庇佑"));
  assert.ok(panelSrc.includes("coverageText[code]"));

  const locales = JSON.parse(localesRaw) as { ui: Record<string, [string, string]> };
  assert.ok(locales.ui["已记录的武家庇佑栏位（含空栏）"]);
  const unavail = coverageText.unavailable_shortcuts;
  const counts = coverageText.shortcut_counts_unavailable;
  assert.notEqual(unavail, counts);
  assert.ok(locales.ui[unavail] && locales.ui[counts]);
  assert.notEqual(locales.ui[unavail][0], locales.ui[counts][0]);
  assert.notEqual(locales.ui[unavail][1], locales.ui[counts][1]);
});

test("PR #78: 84/84 soul-core-onmyo.json matches PC 3.1.1.0 metadata and LoadoutPanel enforces explicit modal & no raw ID fallbacks", () => {
  const onmyo = JSON.parse(
    readFileSync(new URL("../../workshop/soul-core-onmyo.json", import.meta.url), "utf8"),
  ) as { schema: string; game_version: string; provenance: string; cores: Record<string, { yin_item_id: number; yang_item_id: number }> };
  assert.equal(onmyo.schema, "nioh3-soul-core-onmyo/v1");
  assert.equal(onmyo.game_version, "3.1.1.0");
  assert.match(onmyo.provenance, /PC 3\.1\.1\.0 archive_03\.bin ord 216/);
  assert.equal(Object.keys(onmyo.cores).length, 84);
  assert.deepEqual(onmyo.cores["25807"], { yin_item_id: 0, yang_item_id: 0 });
  assert.deepEqual(onmyo.cores["5397"], { yin_item_id: 35242, yang_item_id: 38979 });

  const panelSrc = readFileSync(new URL("../../workshop/LoadoutPanel.tsx", import.meta.url), "utf8");
  assert.match(panelSrc, /type PanelModal = \{ kind: "none" \} \| \{ kind: "effects" \} \| \{ kind: "import" \}/);
  assert.ok(panelSrc.includes("allowPreparePreset:"));
  assert.ok(!panelSrc.includes("待映射阴阳符"), "LoadoutPanel.tsx must not show 待映射阴阳符");
  assert.doesNotMatch(panelSrc, /`#\$\{(?:fixedSetId|ef\.effect_id|record\.item_id|rec\.item_id)\}`/);
  assert.doesNotMatch(panelSrc, /localeCompare\([^)]*"zh-CN"\)/);
});

const ALL_PRESET_BLOCKERS: readonly LoadoutPresetBlocker[] = [
  "coverage_incomplete",
  "ambiguous_matches",
  "missing_items",
  "ineligible_items",
  "storehouse_capacity",
  "no_empty_preset_slot",
  "empty_loadout",
  "unsupported_feature",
];

const presetReadyReview: LoadoutReview = {
  ...review,
  blocked: false,
  unsupported: [],
  unchanged: ["r01", "r02"],
  eligible_families: [],
  counts: { matched: 1, missing: 0, storage: 1, ambiguous: 0, eligible: 0 },
  rows: [
    { ref: "r01", status: "equivalent_local_recipe", exclusion: null, eligible: null, choices: [], legality:"unknown_legality",legality_reasons:[],audit: "natural" },
    { ref: "r02", status: "storage_only", exclusion: null, eligible: null, choices: [], legality:"unknown_legality",legality_reasons:[],audit: "natural" },
  ],
  write_readiness: {
    empty_preset_slots: [3, 7, 19],
    occupied_positions_count: 2,
    resolved_held_count: 1,
    resolved_storage_count: 1,
    resolved_scroll_count: 0,
    already_locked_count: 1,
    to_lock_count: 1,
    preset_ready: true,
    preset_blockers: [],
    equip_all_ready:false,equip_all_blockers:["unsupported_feature"],equip_ready:false,
    equip_blockers: ["unsupported_feature"],
  },
};

const presetPreviewFixture: LoadoutPresetPreview = {
  preset_index: 3,
  preset_name: "Shrine Build",
  positions_written: 2,
  distinct_items: 2,
  held_items: 1,
  storage_items: 1,
  scroll_items: 0,
  items_newly_locked: 1,
  items_already_locked: 1,
  profile_source: "target_save",
};

test("Module A preset name validation enforces <=32 UTF-16 units and rejects control, bidi, and surrogate chars", () => {
  assert.deepEqual(validatePresetName(""), { ok: true, normalized: "", utf16Length: 0 });
  assert.deepEqual(validatePresetName("   "), { ok: true, normalized: "", utf16Length: 0 });
  assert.deepEqual(validatePresetName("  稻荷神 1  "), { ok: true, normalized: "稻荷神 1", utf16Length: 5 });
  assert.equal(presetNameUtf16Length("  Build  "), 5);
  assert.deepEqual(validatePresetName("配".repeat(presetNameLimit)), {
    ok: true,
    normalized: "配".repeat(32),
    utf16Length: 32,
  });
  assert.deepEqual(validatePresetName("配".repeat(33)), {
    ok: false,
    issue: "too_long",
    utf16Length: 33,
  });
  for (const bad of [
    "a\0b",
    "a\tb",
    "a\nb",
    "a\rb",
    "a\x1fb",
    "a\x7fb",
    "a\u0085b",
    "a\u009fb",
    "a\u061cb",
    "a\u200eb",
    "a\u200fb",
    "a\u2028b",
    "a\u2029b",
    "a\u202eb",
    "a\u2066b",
    "a\u2069b",
    "\ufeffBuild",
    "Fire🔥",
    "Lone\uD800High",
    "Lone\uDC00Low",
  ]) {
    assert.equal(validatePresetName(bad).ok, false, `expected rejection for ${JSON.stringify(bad)}`);
    const res = validatePresetName(bad);
    assert.equal(res.ok ? null : res.issue, "forbidden_char", `expected forbidden_char for ${JSON.stringify(bad)}`);
  }

  assert.deepEqual(
    presetPrepareParams(review.review_ref, { presetIndex: 3, presetName: "  Shrine Build  " }),
    {
      review_ref: review.review_ref,
      preset_index: 3,
      preset_name: "Shrine Build",
      lock_referenced_items: true,
    },
  );
  assert.throws(() => presetPrepareParams(review.review_ref, { presetIndex: null, presetName: "ok" }), /LOADOUT_REFERENCE/);
  assert.throws(() => presetPrepareParams(review.review_ref, { presetIndex: 20, presetName: "ok" }), /LOADOUT_REFERENCE/);
  assert.throws(() => presetPrepareParams(review.review_ref, { presetIndex: -1, presetName: "ok" }), /LOADOUT_REFERENCE/);
  assert.throws(() => presetPrepareParams(review.review_ref, { presetIndex: 3, presetName: "Bad🔥" }), /LOADOUT_PRESET_NAME_INVALID/);
});

test("Module A default mode selection and all 8 preset_blockers localize across zh-CN, en-US, and ja-JP", () => {
  assert.equal(defaultWriteMode(presetReadyReview, true), "preset");
  assert.equal(defaultWriteMode(presetReadyReview, false), "items");
  assert.equal(defaultWriteMode(review, true), "items");
  const fullSlotsReview: LoadoutReview = {
    ...presetReadyReview,
    write_readiness: {
      ...presetReadyReview.write_readiness,
      empty_preset_slots: [],
      preset_ready: false,
      preset_blockers: ["no_empty_preset_slot"],
    },
  };
  assert.equal(defaultWriteMode(fullSlotsReview, true), "preset");

  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  assert.equal(Object.keys(presetBlockers).length, 8);
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = { documentElement: { lang: "zh-CN" } };
  try {
    for (const blocker of ALL_PRESET_BLOCKERS) {
      const zh = presetBlockerText(blocker);
      assert.ok(locales.ui[zh], `Missing translation for preset blocker ${blocker}: ${zh}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const text = localize(zh);
        assert.ok(text.length > 0);
        assert.notEqual(text, blocker);
        assert.doesNotMatch(text, /[a-z]+_[a-z]+/);
        assert.equal(text.includes("氏族"), false);
      }
      const blockedReview: LoadoutReview = {
        ...presetReadyReview,
        write_readiness: {
          ...presetReadyReview.write_readiness,
          empty_preset_slots: blocker === "no_empty_preset_slot" ? [] : [3],
          preset_ready: false,
          preset_blockers: [blocker],
        },
      };
      const blockedState = reduceLoadout(
        { phase: "checking", generation: 1, allowPreset: true },
        { type: "review", generation: 1, result: blockedReview, now: 0, allowPreset: true },
      );
      assert.equal(canPreparePreset(blockedState, 10), false, `blocker ${blocker} must prevent preset prepare`);
    }
    for (const issue of ["too_long", "forbidden_char"] as const) {
      const zh = presetNameIssueText(issue);
      assert.ok(locales.ui[zh], `Missing translation for name issue ${issue}: ${zh}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const text = localize(zh);
        assert.ok(text.length > 0 && text !== issue);
      }
    }
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }
});

test("Module A preset prepare -> edit/tab invalidates plan -> commit -> recovery lifecycle", () => {
  const initial = reduceLoadout(
    { phase: "checking", generation: 1, allowPreset: true },
    { type: "review", generation: 1, result: presetReadyReview, now: 0, allowPreset: true },
  );
  assert.equal(initial.phase, "reviewed");
  assert.equal(initial.mode, "preset");
  assert.equal(initial.preset.presetIndex, 3);
  assert.equal(canPreparePreset(initial, 10), true);

  // Invalid slot or invalid name blocks prepare
  assert.equal(reduceLoadout(initial, { type: "preset", presetIndex: 5 }), initial);
  const badName = reduceLoadout(initial, { type: "preset", presetName: "Bad🔥" });
  assert.equal(canPreparePreset(badName, 10), false);
  const named = reduceLoadout(badName, { type: "preset", presetName: "Shrine Build" });
  assert.equal(canPreparePreset(named, 10), true);

  // Prepare -> Prepared
  const preparing = reduceLoadout(named, { type: "prepare", now: 10, kind: "preset" });
  assert.equal(preparing.phase, "preparing");
  const prepared = reduceLoadout(preparing, {
    type: "prepared",
    planId: "preset-plan-1",
    expires: 1000,
    prepared: { kind: "preset", preview: presetPreviewFixture },
  });
  assert.equal(prepared.phase, "prepared");
  assert.equal(prepared.acknowledged, false);
  assert.equal(reduceLoadout(prepared, { type: "commit", now: 20 }), prepared);

  // Editing name, slot, or switching tab invalidates the prepared plan immediately
  const afterNameEdit = reduceLoadout(prepared, { type: "preset", presetName: "Edited" });
  assert.equal(afterNameEdit.phase, "reviewed");
  assert.equal(afterNameEdit.reviewConsumed, true);
  assert.equal(afterNameEdit.preset.presetName, "Edited");

  const afterSlotEdit = reduceLoadout(prepared, { type: "preset", presetIndex: 7 });
  assert.equal(afterSlotEdit.phase, "reviewed");
  assert.equal(afterSlotEdit.reviewConsumed, true);
  assert.equal(afterSlotEdit.preset.presetIndex, 7);

  const afterTabSwitch = reduceLoadout(prepared, { type: "mode", mode: "items" });
  assert.equal(afterTabSwitch.phase, "reviewed");
  assert.equal(afterTabSwitch.reviewConsumed, true);
  assert.equal(afterTabSwitch.mode, "items");

  // Acknowledge -> Commit -> Uncertain -> Recover -> Done (no chaining after preset write)
  const acked = reduceLoadout(prepared, { type: "acknowledge", value: true });
  assert.equal(reduceLoadout(acked, { type: "commit", now: 1000 }), acked);
  const committing = reduceLoadout(acked, { type: "commit", now: 50 });
  assert.equal(committing.phase, "committing");
  assert.equal(committing.commitKind, "preset");
  const uncertain = reduceLoadout(committing, { type: "uncertain" });
  assert.equal(uncertain.phase, "uncertain");
  assert.equal(uncertain.commitKind, "preset");
  const recovering = reduceLoadout(uncertain, { type: "recover" });
  assert.equal(recovering.phase, "recovering");
  const done = reduceLoadout(recovering, { type: "done", generation: 1, message: "written", canChainPreset: true });
  assert.equal(done.phase, "done");
  assert.equal(done.commitKind, "preset");
  assert.equal(done.canChainPreset, false);
});

test("Module A items commit -> Refresh & continue to preset write -> preset chaining", () => {
  const start = reduceLoadout(reduceLoadout(
    { phase: "checking", generation: 1, allowPreset: true },
    { type: "review", generation: 1, result: review, now: 0, allowPreset: true },
  ), { type: "select", refs: ["r01"] });
  assert.ok(start.phase === "reviewed");
  assert.equal(start.mode, "items");
  const preparing = reduceLoadout(start, { type: "prepare", now: 10, kind: "items" });
  const prepared = reduceLoadout(preparing, {
    type: "prepared",
    planId: "items-plan-1",
    expires: 1000,
    prepared: { kind: "items", family: "equipment", refs: ["r01"] },
  });
  const committed = reduceLoadout(
    reduceLoadout(reduceLoadout(prepared, { type: "acknowledge", value: true }), { type: "commit", now: 20 }),
    { type: "done", generation: 1, message: "added", canChainPreset: true },
  );
  assert.equal(committed.phase, "done");
  assert.equal(committed.commitKind, "items");
  assert.equal(committed.canChainPreset, true);

  const chained = reduceLoadout(committed, { type: "chain", generation: 2, allowPreset: true });
  assert.equal(chained.phase, "checking");
  assert.equal(chained.generation, 2);
  const landed = reduceLoadout(chained, { type: "review", generation: 2, result: presetReadyReview, now: 30, allowPreset: true });
  assert.equal(landed.phase, "reviewed");
  assert.equal(landed.mode, "preset");
  assert.equal(landed.preset.presetIndex, 3);
  assert.equal(canPreparePreset(landed, 35), true);

  // Warning/non-chainable done state refuses chain
  const warningDone = reduceLoadout(
    reduceLoadout(reduceLoadout(prepared, { type: "acknowledge", value: true }), { type: "commit", now: 20 }),
    { type: "done", generation: 1, message: "warning", canChainPreset: false },
  );
  assert.equal(reduceLoadout(warningDone, { type: "chain", generation: 2, allowPreset: true }), warningDone);
});

test("Module B Scope 1 is wired in Workshop UI, zero 氏族 remains, and export allowlist stays closed", () => {
  const reviewSrc = readFileSync(new URL("../../workshop/LoadoutReview.tsx", import.meta.url), "utf8");
  const panelSrc = readFileSync(new URL("../../workshop/LoadoutPanel.tsx", import.meta.url), "utf8");
  const modelSrc = readFileSync(new URL("../../workshop/loadout-model.ts", import.meta.url), "utf8");
  assert.match(panelSrc, /importPermissions/);
  assert.match(reviewSrc, /prepareLoadoutEquip/);
  assert.match(modelSrc, /save\.prepare_loadout_equip/);
  for (const src of [reviewSrc, panelSrc, modelSrc]) {
    assert.equal(src.includes("氏族"), false, "loadout sources must not contain 氏族");
  }
  const detail = {
    selection: { kind: "preset", index: 3 },
    write_readiness: presetReadyReview.write_readiness,
    preset_name: "SECRET_PRESET_NAME",
    package: {
      schema: "nioh3-loadout/v1",
      preset_name: "SECRET_PRESET_NAME",
      write_readiness: { empty_preset_slots: [0] },
      origin: "shrine",
      character: { level: 200 },
      records: [{ ref: "r01", fields: { level: 200 } }],
    },
  } as unknown as LoadoutDetail;
  const text = portableText(detail);
  assert.doesNotMatch(text, /SECRET_PRESET_NAME|write_readiness|empty_preset_slots/);

  // L4: preset & direct-equip recovery/commit copy and ja-JP Storehouse label (蔵) exist in locales.
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  for (const key of [
    "未确认预设写入成功，请重新读取存档。",
    "已提交预设写入但未收到回执；切勿重复写入预设，请先检查或重新读取存档。",
    "已直接应用装备与绘卷到当前穿戴。请重新载入存档确认效果。",
    "未确认直接应用成功，请重新读取存档。",
    "已提交直接应用但未收到回执；切勿重复写入，请先检查或重新读取存档。",
    "仓库{suffix}",
  ]) {
    assert.ok(locales.ui[key]?.length === 2 && locales.ui[key].every(Boolean), `missing locale key: ${key}`);
  }
  assert.equal(locales.ui["仓库{suffix}"][1], "蔵{suffix}");
  assert.equal(locales.ui["仓库"][1], "倉庫");
});

test("Module B Scope 1: canPrepareEquip, equipBlockerText (3 locales), reduceLoadout equip lifecycle, and SaveSession.prepareLoadoutEquip", async () => {
  const equipPreviewFixture: LoadoutEquipPreview = {
    positions_written: 3,
    equipment_changed: 1,
    scrolls_changed: 1,
    hell_bindings_updated: 0,
    active_melee_clamped: false,
    soul_cores_untouched: true,
  };
  const equipReadyReview: LoadoutReview = {
    ...presetReadyReview,
    counts: { ...presetReadyReview.counts, matched: 2, storage: 0 },
    rows: presetReadyReview.rows.map(row => ({ ...row, status: "equivalent_local_recipe" as const })),
    write_readiness: {
      ...presetReadyReview.write_readiness,
      empty_preset_slots: [],
      occupied_positions_count: 3,
      resolved_scroll_count: 1,
      resolved_storage_count: 0,
      preset_ready: false,
      preset_blockers: ["no_empty_preset_slot"],
      equip_ready: true,
      equip_blockers: [],
    },
  };

  // All 8 closed equip blockers have non-empty 3-locale copy and zero Han in en-US
  const allEquipBlockers: LoadoutEquipBlocker[] = [
    "coverage_incomplete",
    "ambiguous_matches",
    "missing_items",
    "ineligible_items",
    "items_in_storage",
    "equip_incompatible",
    "no_changes",
    "unsupported_feature",
  ];
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = { documentElement: { lang: "zh-CN" } };
  try {
    for (const blocker of allEquipBlockers) {
      assert.equal(equipBlockerText(blocker), equipBlockers[blocker]);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const localized = localize(equipBlockerText(blocker));
        assert.ok(localized.length > 0 && localized !== blocker, `${locale} ${blocker}`);
        if (locale === "en-US") {
          assert.doesNotMatch(localized, /[\u4e00-\u9fff]/, `Han bleed in en-US for ${blocker}: ${localized}`);
        }
        assert.equal(localized.includes("氏族"), false);
      }
    }
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }

  assert.equal(defaultWriteMode(equipReadyReview, false, true), "equip");
  assert.equal(defaultWriteMode(equipReadyReview, true, true), "equip");
  assert.deepEqual(equipPrepareParams("a".repeat(64)), { review_ref: "a".repeat(64) });

  // Direct equip counts strictly exclude Soul Core positions (22..30) and Storage Soul Cores.
  const coreRef = "r23" as LocalId;
  const scrollRef = "r11" as LocalId;
  const heldRef = "r01" as LocalId;
  const samplePkg = {
    styles: [
      { positions: [{ code: 0, ref: heldRef }, { code: 15, ref: scrollRef }] },
      { positions: [{ code: 0, ref: heldRef }, { code: 15, ref: null }] },
    ],
    cores: [{ ref: coreRef }],
    records: [
      { ref: heldRef, kind: "equipment" },
      { ref: scrollRef, kind: "scroll" },
      { ref: coreRef, kind: "soul_core" },
    ],
  } as unknown as Parameters<typeof directEquipCounts>[0];
  const sampleRows = [
    { ref: heldRef, status: "same_source_identity" },
    { ref: scrollRef, status: "same_source_identity" },
    { ref: coreRef, status: "storage_only" },
  ] as unknown as LoadoutReview["rows"];
  const counts = directEquipCounts(samplePkg, sampleRows, samplePkg);
  assert.deepEqual(counts, {
    positions: 3, held: 1, storage: 0, scroll: 1, cleared: 0,
    equipment: { min: 0, max: 2 }, scrolls: { min: 0, max: 1 },
  });

  // Reducer lifecycle: review -> equip mode -> prepare -> tab switch invalidates -> re-prepare -> commit -> uncertain -> recover -> done
  const initial = reduceLoadout(
    { phase: "checking", generation: 1, allowPreset: true, allowEquip: true },
    { type: "review", generation: 1, result: equipReadyReview, now: 0, allowPreset: true, allowEquip: true },
  );
  assert.equal(initial.phase, "reviewed");
  assert.equal(initial.mode, "equip");
  assert.equal(canPrepareEquip(initial, 10), true);
  assert.equal(canPrepareEquip(initial, 300_000), false);

  // Disabled allowEquip blocks mode switch & prepare
  const noEquipCap = reduceLoadout(
    { phase: "checking", generation: 1, allowPreset: true, allowEquip: false },
    { type: "review", generation: 1, result: equipReadyReview, now: 0, allowPreset: true, allowEquip: false },
  );
  assert.equal(canPrepareEquip(noEquipCap, 10), false);
  assert.equal(reduceLoadout(noEquipCap, { type: "mode", mode: "equip" }), noEquipCap);

  const preparing = reduceLoadout(initial, { type: "prepare", now: 10, kind: "equip" });
  assert.equal(preparing.phase, "preparing");
  const prepared = reduceLoadout(preparing, {
    type: "prepared",
    planId: "equip-plan-1",
    expires: 1000,
    prepared: { kind: "equip", preview: equipPreviewFixture },
  });
  assert.equal(prepared.phase, "prepared");
  assert.equal(prepared.acknowledged, false);
  assert.equal(reduceLoadout(prepared, { type: "commit", now: 20 }), prepared);

  // Tab switch from prepared invalidates plan & marks reviewConsumed
  const switched = reduceLoadout(prepared, { type: "mode", mode: "items" });
  assert.equal(switched.phase, "reviewed");
  assert.equal(switched.reviewConsumed, true);
  assert.equal(switched.mode, "items");

  const acked = reduceLoadout(prepared, { type: "acknowledge", value: true });
  const committing = reduceLoadout(acked, { type: "commit", now: 50 });
  assert.equal(committing.phase, "committing");
  assert.equal(committing.commitKind, "equip");
  const uncertain = reduceLoadout(committing, { type: "uncertain" });
  assert.equal(uncertain.phase, "uncertain");
  assert.equal(uncertain.commitKind, "equip");
  const recovering = reduceLoadout(uncertain, { type: "recover" });
  const done = reduceLoadout(recovering, { type: "done", generation: 1, message: "equipped", canChainPreset: true, canChainEquip: true });
  assert.equal(done.phase, "done");
  assert.equal(done.commitKind, "equip");
  assert.equal(done.canChainPreset, false);
  assert.equal(done.canChainEquip, false);

  // Items commit -> canChainEquip when allowEquip is true (even without allowPreset)
  const itemsStart = reduceLoadout(reduceLoadout(
    { phase: "checking", generation: 1, allowPreset: false, allowEquip: true },
    { type: "review", generation: 1, result: review, now: 0, allowPreset: false, allowEquip: true },
  ), { type: "select", refs: ["r01"] });
  const itemsDone = reduceLoadout(
    reduceLoadout(
      reduceLoadout(
        reduceLoadout(
          reduceLoadout(itemsStart, { type: "prepare", now: 10, kind: "items" }),
          { type: "prepared", planId: "items-1", expires: 1000, prepared: { kind: "items", family: "equipment", refs: ["r01"] } },
        ),
        { type: "acknowledge", value: true },
      ),
      { type: "commit", now: 20 },
    ),
    { type: "done", generation: 1, message: "added", canChainPreset: false, canChainEquip: true },
  );
  assert.equal(itemsDone.phase, "done");
  assert.equal(itemsDone.canChainEquip, true);
  const chainedEquip = reduceLoadout(itemsDone, { type: "chain", generation: 2, allowPreset: false, allowEquip: true });
  assert.equal(chainedEquip.phase, "checking");
  const landedEquip = reduceLoadout(chainedEquip, { type: "review", generation: 2, result: equipReadyReview, now: 30, allowPreset: false, allowEquip: true });
  assert.equal(landedEquip.phase, "reviewed");
  assert.equal(landedEquip.mode, "equip");

  // With both capabilities, the refreshed readiness decides where to land.
  const both = reduceLoadout(reduceLoadout({ phase: "checking", generation: 1 },
    { type: "review", generation: 1, result: review, now: 0, allowPreset: true, allowEquip: true }), { type: "select", refs: ["r01"] });
  const adding = reduceLoadout(reduceLoadout(both, { type: "prepare", kind: "items", now: 10 }),
    { type: "prepared", planId: "items-both", expires: 1000, prepared: { kind: "items", family: "equipment", refs: ["r01"] } });
  const sent = reduceLoadout(reduceLoadout(adding, { type: "acknowledge", value: true }), { type: "commit", now: 20 });
  const finished = reduceLoadout(sent, { type: "done", generation: 1, message: "added", canChainPreset: true, canChainEquip: true });
  assert.equal(finished.phase, "done");
  assert.ok(finished.canChainPreset && finished.canChainEquip);
  const checkingAgain = reduceLoadout(finished, { type: "chain", generation: 2, allowPreset: true, allowEquip: true });
  const full = reduceLoadout(checkingAgain, { type: "review", generation: 2, result: equipReadyReview, now: 30 });
  assert.equal(full.phase, "reviewed");
  assert.equal(full.mode, "equip");
  const available = reduceLoadout(checkingAgain, { type: "review", generation: 2, now: 30,
    result: { ...equipReadyReview, write_readiness: { ...equipReadyReview.write_readiness,
      empty_preset_slots: [3, 7, 19], preset_ready: true, preset_blockers: [] } } });
  assert.equal(available.phase, "reviewed");
  assert.equal(available.mode, "preset");

  // Bad echoes must never become visible as a reusable plan, even while discarding.
  let preview: unknown = equipPreviewFixture;
  let discards = 0;
  const session = new SaveSession({
    prepareInstall: async () => { throw Error("unexpected"); },
    execute: async (command) => {
      if (command.method === "save.inventory") return target;
      if (command.method === "save.operations") return { operations: [] };
      if (command.method === "save.discard") { discards += 1; return { discarded: true }; }
      if (command.method === "save.prepare_loadout_equip") {
        assert.equal(command.params.save_id, target.save_id);
        assert.equal(command.params.source_sha256, target.source_sha256);
        return {
          plan_id: "equip-plan-" + discards,
          kind: "edit",
          save_id: target.save_id,
          source_sha256: target.source_sha256,
          expires_in_seconds: 300,
          preview: { loadout_equip: preview },
        } as unknown as SavePlan;
      }
      throw Error("unexpected method: " + command.method);
    },
  });
  await session.select({ save_id: target.save_id, account_id: target.account_id, path: "p", save_slot: 0 });
  const request = { review_ref: "a".repeat(64) };
  const goodPlan = await session.prepareLoadoutEquip(target, request, counts);
  assert.equal(goodPlan.plan_id, "equip-plan-0");
  assert.equal(goodPlan.preview.loadout_equip.soul_cores_untouched, true);
  await session.discardReviewed("loadout", session.getReview()!.planId);
  const all = { ...request, equip_scope: "equipment_scrolls_and_cores" as const };
  const expected = { ...counts, cores: { min: 1, max: 2 } };
  const coreOnly = { ...equipPreviewFixture, equipment_changed: 0, scrolls_changed: 0, positions_written: 5,
    soul_cores_untouched: false, soul_cores_changed: 1, prepared_onmyo_written: 2, serials_consumed: 2, seen_items_updated: 1 };
  preview = coreOnly;
  assert.equal((await session.prepareLoadoutEquip(target, all, expected)).preview.loadout_equip.soul_cores_untouched, false);
  await session.discardReviewed("loadout", session.getReview()!.planId);
  await assert.rejects(session.prepareLoadoutEquip(target, request, expected));
  for (const change of [{ positions_written: 4 }, { prepared_onmyo_written: 9 }, { soul_cores_changed: 3 },
    { seen_items_updated: -1 }, { serials_consumed: 1.5 }, { soul_cores_untouched: true, equipment_changed: 1, positions_written: 3 }]) {
    preview = { ...coreOnly, ...change };
    await assert.rejects(session.prepareLoadoutEquip(target, all, expected));
  }
  const empty = parseLoadoutPackage(JSON.stringify(emptyLoadout()));
  const active = structuredClone(empty);
  active.styles[0].positions[1].ref = "r01";
  active.styles[0].positions[10].ref = "r02";
  const clear = directEquipCounts(empty, [], active);
  preview = { ...equipPreviewFixture, positions_written: 0 };
  const clearPlan = await session.prepareLoadoutEquip(target, request, clear);
  assert.equal(clearPlan.preview.loadout_equip.equipment_changed + clearPlan.preview.loadout_equip.scrolls_changed, clear.cleared);
  await session.discardReviewed("loadout", session.getReview()!.planId);

  const exposed: string[] = [];
  const unsubscribe = session.subscribe(() => {
    const plan = session.getSnapshot().plan;
    if (plan) exposed.push(plan.plan_id);
  });
  for (const change of [
    { soul_cores_untouched: false }, { positions_written: 4 }, { equipment_changed: 1.5 },
    { equipment_changed: 3 }, { scrolls_changed: 2 }, { equipment_changed: 0, scrolls_changed: 0 },
    { hell_bindings_updated: -1 }, { hell_bindings_updated: 5889 },
  ]) {
    preview = { ...equipPreviewFixture, ...change };
    const before = discards;
    await assert.rejects(session.prepareLoadoutEquip(target, request, counts), /SAVE_PLAN_IDENTITY_MISMATCH/);
    assert.equal(discards, before + 1);
  }
  preview = { ...equipPreviewFixture, positions_written: 0, scrolls_changed: 0 };
  await assert.rejects(session.prepareLoadoutEquip(target, request, clear), /SAVE_PLAN_IDENTITY_MISMATCH/);
  unsubscribe();
  assert.deepEqual(exposed, []);
  assert.equal(session.getSnapshot().plan, null);
});

test("Wave 3D: markers_repaired notices, export filename helper, export error mapping, 3-locale parity, and zero CSS #hex", () => {
  assert.equal(suggestedExportName({ kind: "active" }), "nioh3-loadout-v1.json");
  assert.equal(suggestedExportName({ kind: "preset", index: 0 }), "nioh3-loadout-preset-1.json");
  assert.equal(suggestedExportName({ kind: "preset", index: 5 }), "nioh3-loadout-preset-6.json");
  assert.equal(suggestedExportName({ kind: "preset", index: 19 }), "nioh3-loadout-preset-20.json");
  assert.equal(suggestedExportName({ kind: "preset", index: 20 }), "nioh3-loadout-v1.json");
  assert.equal(suggestedExportName({ kind: "preset", index: -1 }), "nioh3-loadout-v1.json");

  const missingNote = markerRepairedText("missing");
  const matchedNote = markerRepairedText("equivalent_local_recipe");
  assert.equal(missingNote, "原件的隐藏标记异常，会去掉异常后重建");
  assert.equal(matchedNote, "原件的隐藏标记异常，已匹配到你持有的正常物品");
  assert.equal(markerRepairedText("storage_only"), matchedNote);
  assert.equal(markerRepairedText("ambiguous"), matchedNote);

  assert.equal(loadoutError("INVALID_LOADOUT_EXPORT"), "配装导出数据无效，请重新读取后再试。");
  assert.equal(loadoutError("EXPORTED_LOADOUT_NOT_FOUND"), "未找到最近导出的配装文件（可能已被移动或删除）。");
  assert.equal(publicError("INVALID_LOADOUT_EXPORT"), "配装导出数据无效，请重新读取后再试。");
  assert.equal(publicError("EXPORTED_LOADOUT_NOT_FOUND"), "未找到最近导出的配装文件（可能已被移动或删除）。");

  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = { documentElement: { lang: "zh-CN" } };
  try {
    for (const key of [
      "原件的隐藏标记异常，会去掉异常后重建",
      "原件的隐藏标记异常，已匹配到你持有的正常物品",
      "已导出配装文件：",
      "已导出配装文件：{filename}（浏览器下载文件夹）",
      "打开所在文件夹",
      "配装导出数据无效，请重新读取后再试。",
      "未找到最近导出的配装文件（可能已被移动或删除）。",
    ]) {
      assert.ok(locales.ui[key]?.length === 2, `Missing locale entry: ${key}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const text = localize(key);
        assert.ok(text.length > 0, `${locale} empty for ${key}`);
        assert.equal(text.includes("氏族"), false, `${locale} must not contain 氏族`);
      }
    }
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }

  const css = readFileSync(new URL("../../workshop/loadout.css", import.meta.url), "utf8");
  assert.doesNotMatch(css, /#[0-9a-fA-F]{3,8}\b/, "loadout.css must not contain hex color literals");
});

test("Archive 17 Japanese labels cover every marker and reward, including alias-free groups", () => {
  assert.equal(Object.keys(bonusSets).length, 103);
  assert.equal(Object.keys(rewardGroups).length, 354);
  const labels = [bonusSets, rewardGroups].map(table => Object.entries(table).map(([id, row]) => {
    assert.ok(row["ja-JP"].trim());
    assert.doesNotMatch(row["ja-JP"], /伤害|发动/);
    return [id, row["ja-JP"]];
  }));
  // PC 3.1.1.0 archive_17 members 395, 678 and 321, joined by message ID.
  assert.equal(createHash("sha256").update(JSON.stringify(labels)).digest("hex"),
    "606dc00d8fc3dbf9086ee6454a8ed93c18bd343a27c52ec33ae162166ece149b");
  assert.equal(rewardGroups[839]["ja-JP"], "冬月のダメージ");
  assert.equal(rewardGroups[1903]["ja-JP"], "陰陽術発動動作短縮");
});

test("Manual copy preserves the decoded full loadout and item when clipboard access fails", async () => {
  const pkg = parseLoadoutPackage(JSON.stringify(emptyLoadout()));
  const item = { build: pkg.build, position: 0, record: {
    ref: "r01", kind: "equipment", item_id: 171,
    fields: { level: 200, rarity: 5, seed: 1, plus: 10, appearance_id: 171, quantity: 1, level_before_forge: 200,
      familiarity: 0, hell: false, hell_skill: 0, enhanced_skill: 0, set_bonus_plus: false },
    effects: [null, null, null, null, null, null, null], coverage: [],
    audit: { status: "unverified", evidence_kind: "snapshot", reason_codes: ["local_audit_required"] },
  } } satisfies Parameters<typeof encodeSingleItemShareCode>[0];
  pkg.records.push(item.record);
  pkg.styles[0].positions[0].ref = item.record.ref;
  for (const [frame, expected] of [
    [await encodeLoadoutShareCode(pkg), { kind: "loadout", package: pkg }],
    [await encodeSingleItemShareCode(item), { kind: "item", ...item }],
  ] as const) {
    for (const clipboard of [undefined, { writeText: async () => { throw Error("Denied"); } }]) {
      const result = await copyShareFrame(frame, clipboard);
      assert.equal(result.kind, "manual");
      assert.ok(result.frame === frame);
      assert.deepEqual(await decodeShareCode(result.frame), expected);
    }
  }
});

test("Single item permissions suppress both writes, full scope requires capability and readiness", () => {
  const caps = ["prepare_items", "prepare_preset", "prepare_equip", "prepare_equip_with_cores"];
  assert.deepEqual(importPermissions(true, caps), {
    allowPrepare: true, allowPreparePreset: false, allowPrepareEquip: false, allowPrepareEquipWithCores: false,
  });
  const full = { ...review, write_readiness: { ...review.write_readiness, equip_all_ready: true, equip_all_blockers: [] } };
  assert.equal(equipScope(full, false), "equipment_and_scrolls");
  assert.equal(equipScope(review, true), "equipment_and_scrolls");
  const ready = { ...full, write_readiness: { ...full.write_readiness, equip_ready: true, equip_blockers: [] } };
  const response = { type: "review", result: ready, now: 1, allowEquip: true, coreCap: true } as const;
  const initial = reduceLoadout({ phase: "checking", generation: 0 }, { ...response, generation: 0 });
  assert.equal(initial.phase, "reviewed");
  assert.equal(initial.withCores, false);
  assert.equal(equipPrepareParams("ref", equipScope(ready, initial.withCores)).equip_scope, "equipment_and_scrolls");
  const checking = reduceLoadout(initial, { type: "check", generation: 1, includeCores: true });
  const optedIn = reduceLoadout(checking, { ...response, generation: 1 });
  assert.equal(optedIn.phase, "reviewed");
  assert.equal(equipPrepareParams("ref", equipScope(ready, optedIn.withCores)).equip_scope, "equipment_scrolls_and_cores");
});

test("Legality and share errors have complete translations and advisory status never removes eligibility", () => {
  const messages = JSON.parse(readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8")).ui;
  assert.deepEqual([legalityLabels, legalityReasons, shareErrors].map(m => Object.keys(m).length), [4, 18, 9]);
  assert.match(shareErrors.EQUIPMENT_CODE, /添加新装备/);
  for (const key of Object.values({ ...legalityLabels, ...legalityReasons, ...shareErrors })) {
    assert.ok(messages[key]?.every(Boolean), key);
  }
  for (const legality of Object.keys(legalityLabels) as (keyof typeof legalityLabels)[]) {
    const result = { ...review, rows: review.rows.map(row => ({ ...row, legality })) };
    const state = reduceLoadout({ phase: "checking", generation: 0 }, { type: "review", generation: 0, result, now: 0 });
    assert.ok(canPrepare(state, 1));
  }
});

test("Set banks preserve stronger duplicates, plus thresholds, Grace level scaling, aliases and maxima", () => {
  const items = JSON.parse(readFileSync(new URL("../../workshop/item-sets.json", import.meta.url), "utf8")).items;
  assert.equal(Object.keys(items).length, 407);
  for (const id of [64913,8271,44243,24309,61968,1921,42722,14866]) assert.equal(items[id], undefined);
  const gear = (id: number, item: number, level: number, plus = false, reduction = 0) => ({
    kind: "equipment", item_id: item, fields: { level, set_bonus_plus: plus },
    effects: [{ effect_id: id }, { effect_id: reduction }],
  } as unknown as Parameters<typeof collectSets>[0][number]);
  const bank = (...records: Parameters<typeof collectSets>[0]) => collectSets(records, new Map())[0];
  const susano = bank(gear(52840, 1, 220, true), gear(52840, 1, 180));
  assert.equal(susano.rewards[0].value, 334);
  assert.equal(susano.plusCount, 0);
  const reduced = bank(gear(52840, 1, 200, false, 39430), gear(52840, 2, 180, false, 21460));
  assert.equal(reduced.displayCount, 3);
  assert.equal(reduced.rewards[0].value, 340);
  assert.equal(bank(...Array.from({ length: 8 }, (_, i) => gear(52840, i, 150))).total, 7);
  assert.equal(collectSets([gear(29274, 24309, 200)], new Map()).length, 0);
  const east = Object.keys(items).map(Number).filter(id => items[id] === 34437);
  const warrior = (marked: number) => bank(...east.map((id, i) => gear(34437, id, 200, i < marked)));
  assert.equal(warrior(1).rewards.some(t => t.plus_only), false);
  assert.ok(warrior(6).rewards.some(t => t.plus_only && t.reward_group_id === 64986));
  const members = Object.keys(items).map(Number).filter(id => items[id] === 29274);
  const herald = (count: number, reduction = 0) => members.map((id, i) => gear(29274, id, 170, i < count, reduction));
  assert.equal(bank(...herald(4)).rewards.some(t => t.plus_only), false);
  assert.ok(bank(...herald(4, 21460)).rewards.some(t => t.plus_only && t.cross_style));
  assert.ok(bank(...herald(5)).rewards.some(t => t.reward_group_id === 45013 && t.value === 0));
  assert.equal(bank(...herald(0), gear(29274, members[0], 170, true)).plusCount, 0);
  const duplicate = bank(...herald(0), gear(29274, members[0], 180, true), gear(29274, members[0], 200));
  assert.deepEqual([duplicate.total, duplicate.plusCount], [6, 1]);
  assert.equal(effectKey(31480), -45494);
  assert.equal(effectKey(65407), -45494);
  assert.equal(combineRaw(effectKey(31480), 334, 15), 349);
  assert.equal(combineRaw(-893, 23, 11), 23);
});
