import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { LoadoutDetail, LoadoutExclusion, LoadoutReview } from "../../../packages/contracts/loadout";
import type { SaveInventory, SavePlan } from "../../../packages/contracts/protected-responses";
import { SaveSession } from "../src/save-session";
import { canPrepare, coverageText, exclusionReasonText, exclusions, exportName, portableText, reduceLoadout, reviewParams, reviewTotals, type State } from "../../workshop/loadout-model";
import { localize, setUiLocale } from "../../workshop/presentation";

const review:LoadoutReview = {
  review_ref:"a".repeat(64),expires_in_seconds:20,blocked:false,unsupported:["r03"],unchanged:["r03"],
  eligible_families:["equipment","scroll"],counts:{matched:0,missing:2,eligible:2,ambiguous:0,storage:0},
  rows:[
    {ref:"r01",status:"missing",exclusion:null,eligible:"equipment",choices:[],audit:"replayed"},
    {ref:"r02",status:"missing",exclusion:null,eligible:"scroll",choices:[],audit:"replayed"},
    {ref:"r03",status:"unsupported",exclusion:null,eligible:null,choices:[],audit:"unknown"},
  ],
  write_readiness:{
    empty_preset_slots:[0,1,2],occupied_positions_count:3,resolved_held_count:0,
    resolved_storage_count:0,resolved_scroll_count:0,already_locked_count:0,to_lock_count:0,
    preset_ready:false,preset_blockers:["missing_items"],equip_ready:false,equip_blockers:["unsupported_feature"],
  },
};
const checking:State = {phase:"checking",generation:1};
const reviewed = reduceLoadout(checking,{type:"review",generation:1,result:review,now:0});

test("a new choice invalidates the token and retains intent until the matching generation returns",()=>{
  const uncertain:LoadoutReview = {...review,rows:[...review.rows,
    {ref:"r04",status:"ambiguous",exclusion:null,eligible:null,choices:["a","b"],audit:"unknown"}]};
  const initial = reduceLoadout(checking,{type:"review",generation:1,result:uncertain,now:0});
  assert.equal(canPrepare(initial,1),false);
  const next = reduceLoadout(initial,{type:"check",generation:2,family:"equipment"});
  assert.deepEqual(next,{phase:"checking",generation:2,prior:{family:"equipment",refs:["r01"]}});
  assert.equal(reduceLoadout(next,{type:"review",generation:1,result:review,now:1}),next);
  assert.equal(reduceLoadout(next,{type:"failed",generation:1,message:"late"}),next);
  assert.ok(canPrepare(reduceLoadout(next,{type:"review",generation:2,result:review,now:1}),2));
});

test("single-family selections exclude duplicates, unsupported and unrelated items",()=>{
  for (const refs of [["r01","r02"],["r01","r01"],["r03"],["r04"]] as const)
    assert.equal(reduceLoadout(reviewed,{type:"select",family:"equipment",refs:[...refs]}),reviewed);
  assert.equal(reduceLoadout(reviewed,{type:"select",family:"scroll",refs:["r02"]}),reviewed);
  const next = reduceLoadout(reviewed,{type:"check",generation:2,family:"scroll"});
  const scoped = reduceLoadout(next,{type:"review",generation:2,result:review,now:0});
  assert.ok("refs" in scoped && !scoped.refs.length);
  const selected = reduceLoadout(scoped,{type:"select",family:"scroll",refs:["r02"]});
  assert.ok("refs" in selected && selected.family==="scroll");
  assert.deepEqual(selected.refs,["r02"]);
  assert.equal(canPrepare(selected,20000),false);
  assert.equal(canPrepare(reduceLoadout(selected,{type:"select",family:"scroll",refs:[]}),1),false);
});

test("re-review retains only an eligible explicit subset and never adds manual or new items",()=>{
  const empty=reduceLoadout(reviewed,{type:"select",family:"equipment",refs:[]});
  const changed:LoadoutReview={...review,rows:[...review.rows,{...review.rows[0],ref:"r04",audit:"modded"}]};
  for (const initial of [empty,reviewed]) {
    const next=reduceLoadout(initial,{type:"check",generation:2,family:"equipment"});
    const result=reduceLoadout(next,{type:"review",generation:2,result:changed,now:0});
    assert.ok("refs" in result && "refs" in initial);
    assert.deepEqual(result.refs,initial.refs);
    assert.equal(reduceLoadout(result,{type:"review",generation:1,result:review,now:1}),result);
  }
});

test("family changes clear selection and scoped rechecks preserve scroll opt-outs",()=>{
  const next=reduceLoadout(reviewed,{type:"check",generation:2,family:"scroll"});
  const scoped=reduceLoadout(next,{type:"review",generation:2,result:review,now:0});
  assert.ok("refs" in scoped);
  assert.equal(scoped.family,"scroll");
  const reply=reduceLoadout(reduceLoadout(scoped,{type:"check",generation:3,family:"scroll"}),
    {type:"review",generation:3,result:review,now:5});
  assert.ok("refs" in reply);
  assert.equal(reply.family,"scroll");
  assert.deepEqual(reply.refs,[]);
  const repeated={...review,rows:[...review.rows,review.rows[1]]};
  assert.deepEqual(reviewTotals(repeated,reply),{matched:0,storage:0,ambiguous:0,eligible:1,selected:0,unchanged:3,excluded:1});
  assert.equal(reviewTotals(repeated,{family:"scroll",refs:["r02"]}).unchanged,2);
});

test("expired or unacknowledged plans cannot commit and recovery never replays",()=>{
  const preparing = reduceLoadout(reviewed,{type:"prepare",now:10});
  const plan = reduceLoadout(preparing,{type:"prepared",planId:"p",expires:100});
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
  await session.discard();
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
  const params = {review_ref:review.review_ref,preset_index:4,preset_name:"Build 5",lock_referenced_items:true as const};
  await assert.rejects(session.prepareLoadoutPreset({...target,snapshot_id:"old"},params),/STALE/);
  const prepared = await session.prepareLoadoutPreset(target,params);
  assert.equal(prepared.kind,"edit");
  assert.equal(prepared.preview.loadout_preset.preset_index,4);
  await assert.rejects(session.prepareLoadoutPreset(target,params),/REVIEWED_PLAN_REQUIRED/);
  await session.discard();
  assert.deepEqual(calls,["save.inventory","save.operations","save.prepare_loadout_preset","save.discard"]);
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
  const tsvSrc = readFileSync(new URL("../../workshop/ui-translations.tsv", import.meta.url), "utf8");
  const localesRaw = readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8");
  assert.equal(panelSrc.includes("氏族"), false, "LoadoutPanel.tsx must not contain 氏族");
  assert.equal(tsvSrc.includes("氏族"), false, "ui-translations.tsv must not contain 氏族");
  assert.equal(localesRaw.includes("氏族"), false, "ui-locales.json must not contain 氏族");
  assert.ok(panelSrc.includes("已记录的武家庇佑栏位（含空栏）"));
  // Shrine preset shortcuts with item_id != null and count === null must not append per-slot unavailable text
  assert.doesNotMatch(panelSrc, /k\.count === null \? <small> \{unavailable\}<\/small>/);
  assert.match(panelSrc, /k\.count !== null && " ×" \+ k\.count/);

  const locales = JSON.parse(localesRaw) as { ui: Record<string, [string, string]> };
  assert.ok(locales.ui["已记录的武家庇佑栏位（含空栏）"]);
  const unavail = coverageText.unavailable_shortcuts;
  const counts = coverageText.shortcut_counts_unavailable;
  assert.notEqual(unavail, counts);
  assert.ok(locales.ui[unavail] && locales.ui[counts]);
  assert.notEqual(locales.ui[unavail][0], locales.ui[counts][0]);
  assert.notEqual(locales.ui[unavail][1], locales.ui[counts][1]);
});
