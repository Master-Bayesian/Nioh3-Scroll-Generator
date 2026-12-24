import assert from "node:assert/strict";
import { test } from "node:test";
import { publicCurrentJob, requirePublicJob } from "../src/public-operation-jobs";
import type { PublicOperationJob } from "../src/operations-api";
import { OperationController } from "../src/operation-controller";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  assertNever, canSubmit, clearMatching, editorChoice, editRequest, matchesPreview, predictedAward,
  retain, retainedId, shortcut, terminal, titleReducer, titleStorageKey, validTarget,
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
