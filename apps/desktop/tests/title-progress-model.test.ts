import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { publicCurrentJob, requirePublicJob } from "../src/public-operation-jobs";
import type { PublicOperationJob } from "../src/operations-api";
import { OperationController } from "../src/operation-controller";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  assertNever, canSubmit, clearMatching, editorChoice, editRequest, matchesPreview, predictedAward,
  reconcileTitleHint, retain, retainedId, shortcut, terminal, titleReducer, titleStorageKey, validTarget,
  type ActiveRow, type Enhanced, type Projection, type Receipt, type TitleEvent, type TitleState,
} from "../../workshop/title-progress-model";
import { TitleProjection } from "../../workshop/TitleProgressEditor";

const row: ActiveRow = { id:1, kind:0, key:3, category_id:50152, count:"9", availability:"present",
  threshold:10, fame:30, acquisition:"absent", editable:true, read_only_reason:null, max_target:"20", max_delta:"11" };
const source: Enhanced = { edit_version:1, process_id:42, process_birth:"123", owner_binding:"c".repeat(64),
  snapshot_id:"a".repeat(64), prestige_snapshot_id:"b".repeat(64), preview:null, ranks:[],
  titles:[row, {...row,id:2,threshold:20}] };
const plan: Projection = { kind:0,key:3,review_id:"d".repeat(64),category_id:50152,current:"9",target:"20",
  before:{fame:1240,rank:24,earned:1400,spent:1100,available:300},
  expected:{fame:1250,rank:25,earned:1500,spent:1100,available:400},fame_delta:10,earned_delta:100,
  siblings:source.titles.map(t=>({id:t.id,threshold:t.threshold,before:"absent",after:"acquired",
    nominal_fame:30,credited_fame:t.id===1?10:0})) };
const id = "55555555-5555-4555-8555-555555555555";
const receipt: Receipt = {...source,operation_id:id,plan,state:"verified",outcome:"applied",error:null};
const start:TitleState = {kind:"Browsing"};
const open:TitleEvent = {type:"open",row,source,generation:1};
const draft = titleReducer(titleReducer(start,open),{type:"input",target:"20",composing:false});
if (draft.kind !== "Draft") throw Error("expected draft");
const preview = titleReducer(draft,{type:"preview",selection:draft});
const reply:TitleEvent = {type:"reply",selection:draft,response:{...source,preview:plan}};
const reviewed = titleReducer(titleReducer(preview,reply),{type:"review"});

test("canonical ASCII and exact worker bounds reject normalization, huge numbers and over-delta", () => {
  for (const value of ["", "0", "9","010"," 10","10 ","+10","-10","1e1","10.0","１0","1,0","10\n","21","9".repeat(5000)])
    assert.equal(validTarget(value,row),false,value);
  assert.ok(validTarget("10",row) && validTarget("20",row));
  assert.equal(validTarget("20",{...row,max_delta:"3"}),false);
  assert.equal(validTarget("10",{...row,count:"18446744073709551615"}),false);
});

test("shortcuts use the next unmet tier or a single partial increase", () => {
  assert.deepEqual(shortcut({...row,count:"10"},source.titles),{target:"20",gap:"0"});
  assert.deepEqual(shortcut({...row,kind:2,threshold:20,max_target:"12",max_delta:"3"},source.titles),{target:"12",gap:"8"});
});

test("IME suppresses preview and stale generations, changed owners, keys and partial sibling sets fail closed", () => {
  if (draft.kind !== "Draft") throw Error();
  const ime = titleReducer(draft,{type:"input",target:"20",composing:true});
  if (ime.kind !== "Draft") throw Error();
  assert.equal(titleReducer(ime,{type:"preview",selection:ime}),ime);
  const next = titleReducer(preview,{type:"input",target:"20",composing:false});
  if (next.kind !== "Draft") throw Error();
  const later = titleReducer(next,{type:"preview",selection:next});
  assert.equal(titleReducer(later,reply),later);
  const reopened = titleReducer(titleReducer(titleReducer(preview,{type:"cancel"}),open),{type:"input",target:"20",composing:false});
  if (reopened.kind !== "Draft") throw Error();
  const repeated = titleReducer(reopened,{type:"preview",selection:reopened});
  assert.equal(titleReducer(repeated,reply),repeated);
  for (const patch of [{owner_binding:"x"},{process_birth:"1"},{process_id:1},{snapshot_id:"x"},{prestige_snapshot_id:"x"}])
    assert.equal(matchesPreview(draft,{...source,...patch,preview:plan}),false);
  for (const patch of [{kind:2 as const},{key:2},{category_id:19338 as const},{target:"19"},{siblings:plan.siblings.slice(1)}])
    assert.equal(matchesPreview(draft,{...source,preview:{...plan,...patch}}),false);
  assert.equal(titleReducer(titleReducer(preview,{type:"cancel"}),reply).kind,"Browsing");
});

test("review is exclusive with points and a predicted title requires fresh consent even at the cap", () => {
  assert.deepEqual(editorChoice(start,50152),{kind:"points",category:50152});
  assert.deepEqual(editorChoice(reviewed,null),{kind:"title"});
  assert.deepEqual(editorChoice(titleReducer(reviewed,{type:"cancel"}),null),{kind:"none"});
  assert.equal(canSubmit(reviewed),false);
  assert.equal(titleReducer(reviewed,{type:"submit",id}),reviewed);
  const accepted = titleReducer(reviewed,{type:"consent",checked:true});
  assert.ok(canSubmit(accepted));
  assert.equal(editRequest(accepted,id).method,"runtime.title_progress_edit");
  assert.equal(canSubmit(titleReducer(titleReducer(accepted,{type:"back"}),{type:"review"})),false);
  assert.ok(predictedAward({...plan,fame_delta:0}));
  assert.equal(predictedAward({...plan,siblings:plan.siblings.map(s=>({...s,after:s.before}))}),false);
});

test("server projection renders every sibling, cap credit, rank, earned, available and unchanged spend", () => {
  const html = renderToStaticMarkup(createElement(TitleProjection,{plan,name:n=>"Sibling "+n}));
  for (const part of ["Sibling 1","Sibling 2","1240 → 1250","24 → 25","1400 → 1500","300 → 400","1100","+10","+0","30"])
    assert.ok(html.includes(part),part);
});

test("submit, loss, persistent recovery fence and exact settlement never replay", () => {
  const submitted = titleReducer(titleReducer(reviewed,{type:"consent",checked:true}),{type:"submit",id});
  assert.equal(submitted.kind,"Submitting");
  const lost = titleReducer(submitted,{type:"check",id});
  const pending = titleReducer(lost,{type:"pending",id});
  for (const event of [open,{type:"cancel"},{type:"submit",id},{type:"load",enabled:true}] as TitleEvent[])
    assert.equal(titleReducer(pending,event),pending);
  const checking = titleReducer(pending,{type:"check",id});
  assert.equal(titleReducer(checking,{type:"settle",receipt:{...receipt,operation_id:"other"}}),checking);
  assert.equal(titleReducer(checking,{type:"settle",receipt}).kind,"Settled");
  assert.equal(titleReducer({kind:"ReadOnly"},open).kind,"ReadOnly");
  assert.throws(()=>assertNever("unknown" as never));
});

test("only a global status can replace a corrupt title reference, preserving a concurrent or pending ID", () => {
  const data = new Map<string,string>();
  const storage = {getItem:(key:string)=>data.get(key)??null,setItem:(key:string,value:string)=>data.set(key,value),
    removeItem:(key:string)=>data.delete(key)} as unknown as Storage;
  const none = {state:"none",operation_id:null} as const;
  const pending = {...receipt, state:"attempted",outcome:null,error:null} as const;
  for (const damaged of ["", "broken", "{}", "null"]) {
    storage.setItem(titleStorageKey,damaged);
    assert.throws(()=>reconcileTitleHint(storage,{state:"none",operation_id:id}));
    assert.equal(storage.getItem(titleStorageKey),damaged);
    assert.equal(reconcileTitleHint(storage,none),null);
    assert.equal(storage.getItem(titleStorageKey+"-invalid"),damaged);
    assert.equal(storage.getItem(titleStorageKey),null);
    storage.setItem(titleStorageKey,damaged);
    assert.equal(reconcileTitleHint(storage,pending),id);
    assert.equal(reconcileTitleHint(storage,none),id);
    assert.equal(retainedId(storage),id);
  }
  storage.setItem(titleStorageKey,"broken");
  assert.throws(()=>reconcileTitleHint({...storage,setItem:()=>{throw Error("quota");}},none));
  assert.equal(storage.getItem(titleStorageKey),"broken");
  const changed = {...storage,setItem:(key:string,value:string)=>{
    storage.setItem(key,value); storage.setItem(titleStorageKey,id);
  }};
  assert.throws(()=>reconcileTitleHint(changed,none));
  assert.equal(retainedId(storage),id);
});

test("storage must round-trip before submission and only matching terminal receipts release ownership", () => {
  const data = new Map<string,string>();
  const storage = {getItem:(k:string)=>data.get(k)??null,setItem:(k:string,v:string)=>data.set(k,v),
    removeItem:(k:string)=>data.delete(k)} as unknown as Storage;
  assert.throws(()=>retain({...storage,setItem:()=>{}},id));
  retain(storage,id);
  assert.equal(data.get(titleStorageKey),id);
  assert.throws(()=>retain(storage,id.replace("5555","4444")));
  clearMatching(storage,{...receipt,operation_id:"other"});
  clearMatching(storage,{state:"none",operation_id:id});
  for (const state of ["prepared","attempted","uncertain"] as const)
    assert.equal(terminal(state === "uncertain" ? {...receipt,state,outcome:null,error:"TITLE_PROGRESS_DISPATCH_UNCERTAIN"} : {...receipt,state,outcome:null}),false);
  assert.equal(retainedId(storage),id);
  for (const state of ["verified","rejected","expired","recovered"] as const) {
    retain(storage,id);
    clearMatching(storage,state === "expired" ? {...receipt,state,outcome:"unknown"} :
      state === "rejected" ? {...receipt,state,outcome:"not_applied",error:"TITLE_PROGRESS_CANCELLED"} : {...receipt,state});
    assert.equal(retainedId(storage),null);
  }
});

test("a lost refusal survives remount until the worker seals this UUID or supplies its late receipt", () => {
  const data = new Map<string,string>();
  const storage = {getItem:(k:string)=>data.get(k)??null,setItem:(k:string,v:string)=>data.set(k,v),
    removeItem:(k:string)=>data.delete(k)} as unknown as Storage;
  for (const terminalReceipt of [receipt,{state:"not_admitted",operation_id:id,outcome:"not_applied"} as const]) {
    retain(storage,id);
    const remount = {...storage};
    clearMatching(remount,{state:"none",operation_id:id});
    clearMatching(remount,{state:"not_admitted",operation_id:"other",outcome:"not_applied"});
    assert.equal(retainedId(remount),id);
    clearMatching(remount,terminalReceipt);
    assert.equal(retainedId(remount),null);
  }
});

test("only edit and recover jobs are adopted by the runtime observer", async () => {
  const job = {job_id:"job-1",state:"running",sequence:1,cancellable:false,progress:null,result:null,error:null} as const;
  for (const kind of ["runtime.title_progress_snapshot","runtime.title_progress_status"]) {
    const forged = {...job,kind} as PublicOperationJob;
    assert.throws(()=>requirePublicJob(forged),/PRIVATE_OPERATION_JOB/);
    assert.equal(publicCurrentJob(forged).job,null);
  }
  for (const kind of ["runtime.title_progress_edit","runtime.title_progress_recover"] as const) {
    const running = {...job,kind};
    const result: {title_progress_edit:Receipt} = {title_progress_edit:receipt};
    const completed = {...running,state:"completed",sequence:2,result} as const;
    let submits = 0;
    const observer = new OperationController("runtime",{
      execute:async()=>{ throw Error("unexpected replay"); },
      current:async()=>publicCurrentJob(running),
      snapshot:async()=>requirePublicJob(completed),
      cancel:async()=>{ throw Error("unexpected cancel"); },
    },1);
    assert.deepEqual(await observer.run(async()=>{ submits++; return requirePublicJob(running); }),result);
    assert.equal(submits,1);
  }
});

test("Boundary 1: kind=1 event rows and kind=2 zero-count existing defeat rows flow through validTarget, shortcut, preview, and editRequest", () => {
  const eventRow: ActiveRow = {
    id: 101,
    kind: 1,
    key: 42,
    category_id: 50152,
    count: "0",
    availability: "present",
    threshold: 1,
    fame: 40,
    acquisition: "unacquired",
    editable: true,
    read_only_reason: null,
    max_target: "1",
    max_delta: "1",
  };
  const zeroDefeatRow: ActiveRow = {
    id: 202,
    kind: 2,
    key: 901,
    category_id: 19338,
    count: "0",
    availability: "present",
    threshold: 10,
    fame: 30,
    acquisition: "unacquired",
    editable: true,
    read_only_reason: null,
    max_target: "3",
    max_delta: "3",
  };
  const enhanced: Enhanced = {
    ...source,
    titles: [eventRow, zeroDefeatRow],
  };

  // kind=1 event row bounds & shortcut
  assert.equal(validTarget("0", eventRow), false);
  assert.equal(validTarget("1", eventRow), true);
  assert.equal(validTarget("2", eventRow), false);
  assert.deepEqual(shortcut(eventRow, [eventRow]), { target: "1", gap: "0" });

  const eventPlan: Projection = {
    kind: 1,
    key: 42,
    review_id: "e".repeat(64),
    category_id: 50152,
    current: "0",
    target: "1",
    before: { fame: 100, rank: 4, earned: 200, spent: 50, available: 150 },
    expected: { fame: 140, rank: 6, earned: 300, spent: 50, available: 250 },
    fame_delta: 40,
    earned_delta: 100,
    siblings: [{ id: 101, threshold: 1, before: "unacquired", after: "acquired", nominal_fame: 40, credited_fame: 40 }],
  };
  const eventDraft = titleReducer(
    titleReducer({ kind: "Browsing" }, { type: "open", source: enhanced, row: eventRow, generation: 1 }),
    { type: "input", target: "1", composing: false },
  );
  assert.equal(eventDraft.kind, "Draft");
  if (eventDraft.kind !== "Draft") throw Error("expected event draft");
  assert.equal(matchesPreview(eventDraft, { ...enhanced, preview: eventPlan }), true);
  const eventPreview = titleReducer(eventDraft, { type: "preview", selection: eventDraft });
  const eventReviewed = titleReducer(
    titleReducer(eventPreview, { type: "reply", selection: eventDraft, response: { ...enhanced, preview: eventPlan } }),
    { type: "review" },
  );
  const eventConsented = titleReducer(eventReviewed, { type: "consent", checked: true });
  assert.equal(canSubmit(eventConsented), true);
  if (!canSubmit(eventConsented)) throw Error("expected submittable event");
  const eventReq = editRequest(eventConsented, id);
  assert.equal(eventReq.method, "runtime.title_progress_edit");
  assert.equal(eventReq.params.kind, 1);
  assert.equal(eventReq.params.key, 42);
  assert.equal(eventReq.params.target, "1");

  // kind=2 zero-count existing defeat row bounds & shortcut
  assert.equal(validTarget("0", zeroDefeatRow), false);
  assert.equal(validTarget("1", zeroDefeatRow), true);
  assert.equal(validTarget("3", zeroDefeatRow), true);
  assert.equal(validTarget("4", zeroDefeatRow), false);
  assert.deepEqual(shortcut(zeroDefeatRow, [zeroDefeatRow]), { target: "3", gap: "7" });

  const defeatPlan: Projection = {
    kind: 2,
    key: 901,
    review_id: "f".repeat(64),
    category_id: 19338,
    current: "0",
    target: "3",
    before: { fame: 100, rank: 4, earned: 200, spent: 50, available: 150 },
    expected: { fame: 100, rank: 4, earned: 200, spent: 50, available: 150 },
    fame_delta: 0,
    earned_delta: 0,
    siblings: [{ id: 202, threshold: 10, before: "unacquired", after: "unacquired", nominal_fame: 30, credited_fame: 0 }],
  };
  const defeatDraft = titleReducer(
    titleReducer({ kind: "Browsing" }, { type: "open", source: enhanced, row: zeroDefeatRow, generation: 2 }),
    { type: "input", target: "3", composing: false },
  );
  assert.equal(defeatDraft.kind, "Draft");
  if (defeatDraft.kind !== "Draft") throw Error("expected defeat draft");
  assert.equal(matchesPreview(defeatDraft, { ...enhanced, preview: defeatPlan }), true);
  const defeatPreview = titleReducer(defeatDraft, { type: "preview", selection: defeatDraft });
  const defeatReviewed = titleReducer(
    titleReducer(defeatPreview, { type: "reply", selection: defeatDraft, response: { ...enhanced, preview: defeatPlan } }),
    { type: "review" },
  );
  // No predicted award -> submittable immediately without consent checkbox!
  assert.equal(canSubmit(defeatReviewed), true);
  if (!canSubmit(defeatReviewed)) throw Error("expected submittable defeat");
  const defeatReq = editRequest(defeatReviewed, id);
  assert.equal(defeatReq.method, "runtime.title_progress_edit");
  assert.equal(defeatReq.params.kind, 2);
  assert.equal(defeatReq.params.key, 901);
  assert.equal(defeatReq.params.target, "3");
});

type Catalog = {
  ranks: Enhanced["ranks"];
  titles: Pick<ActiveRow, "id" | "kind" | "key" | "category_id" | "threshold" | "fame">[];
};
function titleCatalog(suffix: string): Catalog {
  return JSON.parse(readFileSync(new URL(
    "../../../crates/nioh3-runtime/src/title_progress_" + suffix + ".json", import.meta.url), "utf8"));
}

for (const [version, suffix] of [["3.0.2.0", "30002"], ["3.1.1.0", "30101"]] as const) {
  test("PC " + version + " catalog event, present zeroes, missing node and sealed review identity", () => {
    const base = titleCatalog("catalog"), extra = titleCatalog(suffix);
    const ranks = [...base.ranks, ...extra.ranks], defs = [...base.titles, ...extra.titles];
    assert.equal(ranks.length, 26);
    assert.equal(defs.length, 477);
    const budget = (fame: number) => {
      const band = ranks.filter(r => r.fame <= fame).at(-1)!;
      return { fame, rank: band.level, earned: band.points, spent: 50, available: band.points - 50 };
    };
    assert.equal(budget(100).rank, 4);
    const definition = (kind: 1 | 2, key: number) => {
      const matches = defs.filter(t => t.kind === kind && t.key === key);
      assert.equal(matches.length, 1);
      const { id, category_id, threshold, fame } = matches[0];
      return { id, category_id, threshold, fame, key };
    };
    const present = { count: "0", availability: "present", acquisition: "unacquired",
      editable: true, read_only_reason: null } as const;
    const event: ActiveRow = { ...definition(1, 101), ...present, kind: 1, max_target: "1", max_delta: "1" };
    const defeat: ActiveRow = { ...definition(2, 57764), ...present, kind: 2, max_target: "1", max_delta: "1" };
    const partial: ActiveRow = { ...definition(2, 38347), ...present, kind: 2, max_target: "3", max_delta: "3" };
    const insertion: ActiveRow = { ...partial, kind: 2, availability: "absent", count: null,
      editable: true, max_target: "3", max_delta: "3" };
    for (const value of ["1", "2", "3"]) assert.ok(validTarget(value, insertion));
    for (const value of ["0", "01", "-1", "4"]) assert.ok(!validTarget(value, insertion));
    const missing: Enhanced["titles"][number] = { ...definition(2, 12342), kind: 2, availability: "absent",
      count: null, acquisition: "unacquired", editable: false, read_only_reason: "absent_defeat_entry_unverified",
      max_target: null, max_delta: null };
    const snapshot: Enhanced = { ...source, process_id: Number(suffix), ranks,
      titles: [event, defeat, partial, missing], snapshot_id: suffix.padStart(64, "0") };
    assert.deepEqual(snapshot.titles.map(t => [t.id, t.threshold, t.fame, t.editable]),
      [[27265, 1, 20, true], [19133, 1, 8, true], [52438, 20, 24, true], [927, 50, 17, false]]);
    assert.equal(missing.count, null);
    assert.equal(missing.max_target, null);

    for (const [active, fame, target, credit, afterRank] of [
      [event, 100, "1", 20, 5], [event, 1250, "1", 0, 25],
      [defeat, 100, "1", 8, 5], [partial, 100, "3", 0, 4], [insertion, 100, "3", 0, 4],
    ] as const) {
      const gained = Number(target) >= active.threshold;
      const before = budget(fame), expected = budget(fame + credit);
      assert.equal(expected.rank, afterRank);
      assert.deepEqual(shortcut(active, [active]), { target, gap: gained ? "0" : "17" });
      assert.equal(validTarget(String(Number(target) + 1), active), false);
      const projection: Projection = {
        kind: active.kind, key: active.key, category_id: active.category_id,
        current: "0", target, review_id: String(active.key).padStart(64, "d"),
        siblings: [{ id: active.id, threshold: active.threshold, before: "unacquired",
          after: gained ? "acquired" : "unacquired", nominal_fame: active.fame, credited_fame: credit }],
        before, expected, fame_delta: credit, earned_delta: expected.earned - before.earned,
      };
      const origin = active === insertion ? { ...snapshot, titles: [event, defeat, insertion, missing] } : snapshot;
      const selection = titleReducer(titleReducer(start, { type: "open", source: origin, row: active, generation: 1 }),
        { type: "input", target, composing: false });
      if (selection.kind !== "Draft") throw Error("Expected current draft");
      const response = { ...origin, preview: projection };
      assert.ok(matchesPreview(selection, response));
      assert.ok(!matchesPreview(selection, { ...response, preview: { ...projection, key: missing.key } }));
      assert.ok(!matchesPreview(selection, { ...response, titles: [missing] }));
      assert.ok(!matchesPreview(selection, { ...response, preview: { ...projection, current: "1" } }));
      const preview = titleReducer(selection, { type: "preview", selection });
      if (active === insertion) {
        const refreshed = { ...snapshot, preview: projection };
        assert.ok(!matchesPreview(selection, refreshed));
        const stale = titleReducer(preview, { type: "reply", selection, response: refreshed });
        if (stale.kind !== "Draft") throw Error("Expected stale draft");
        assert.ok(stale.error);
        assert.equal(stale.plan, undefined);
        assert.equal(titleReducer(stale, { type: "review" }), stale);
      }
      const review = titleReducer(titleReducer(preview, { type: "reply", selection, response }), { type: "review" });
      assert.equal(predictedAward(projection), gained);
      assert.equal(canSubmit(review), !gained);
      const ready = gained ? titleReducer(review, { type: "consent", checked: true }) : review;
      if (!canSubmit(ready)) throw Error("Expected confirmed title review");
      const request = editRequest(ready, id);
      const { process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id } = snapshot;
      const identity = { process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id };
      assert.deepEqual(request, { method: "runtime.title_progress_edit", params: {
        ...identity, kind: active.kind, key: active.key, target, operation_id: id,
        review_id: projection.review_id, confirmed: true,
      } });
      const data = new Map<string, string>();
      const storage = { getItem: (key: string) => data.get(key) ?? null,
        setItem: (key: string, value: string) => data.set(key, value),
        removeItem: (key: string) => data.delete(key) } as unknown as Storage;
      retain(storage, id);
      const lost: Receipt = { ...identity, operation_id: id, plan: projection, state: "uncertain",
        outcome: null, error: "TITLE_PROGRESS_DISPATCH_UNCERTAIN" };
      clearMatching(storage, lost);
      const remount = titleReducer(start, { type: "check", id: retainedId(storage) });
      assert.deepEqual(remount, { kind: "Checking", id });
      const recovered = { ...lost, state: "recovered", outcome: "applied", error: null } as const;
      assert.equal(titleReducer(remount, { type: "settle", receipt: recovered }).kind, "Settled");
      clearMatching(storage, recovered);
      assert.equal(retainedId(storage), null);
    }
  });
}
