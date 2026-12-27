import test from "node:test";
import {mkdtemp, readFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import assert from "node:assert/strict";
import { installPC30001, installedEffects, installedSkillNames, scrollTitle, type GameData, type GameLanguage } from "../../tauri/pc30001-data";
import { candidateSample, formQuery, loadDesktopCatalog, previewSeed, workerQuery } from "../../workshop/desktop-bridge";
import { remembered } from "../../workshop/RuntimeCompatibility";
import { graceRestriction, hydrateCatalog, installedPool, scrollTypeLabel, terrainGroups, selectedTerrainGroups, standardBattleScroll, calamityScroll, normalShura, deepShura } from "../../workshop/installed-catalog";
import { initialQuery, initialScrollStage, matches, previewEffects, primaryAllowed, queryProblem, ruleValueLabel } from "../../workshop/model";
import { scrollEffectMetadata, scrollEffectRarity } from "../../workshop/scroll-effect-labels";
import { knownIdDeepShura, knownIdPreviewState } from "../../workshop/known-id-preview";
import { checkedFavoritePreview, needsFavoritePreview } from "../../workshop/favorite-preview";
import { searchStartParams } from "../../workshop/search-policy";
import { sampleKey, FavoritesStore } from "../src/favorites-store";
import labels from "../../workshop/ui-locales.json";
import catalog from "../../workshop/catalog.json";
import type { CandidateTransfer } from "../../../packages/contracts/responses";

test("a pending live write always needs review even with an exact saved fingerprint",()=>{
  const descriptor=Object.getOwnPropertyDescriptor(globalThis,"localStorage");
  const saved=new Map([["nioh3-compatibility-skip","3.0.1.0|abc"]]);
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:(key:string)=>saved.get(key)??null}});
  try{
    const fingerprint={code:"executable_sha256",actual:"abc",expected:"reference"};
    const pending={code:"live_write_acceptance_pending",actual:"pc_v3_00_01_live_write_unaccepted",expected:"verified_reference"};
    const report={game_version:"3.0.1.0",differences:[fingerprint,pending]};
    assert.equal(remembered(report),false);
    assert.equal(remembered({...report,differences:[fingerprint]}),false);
    saved.set("nioh3-compatibility-skip","3.0.2.0|abc");
    const pending302={code:"live_write_acceptance_pending",actual:"pc_v3_00_02_live_write_unaccepted",expected:"verified_reference"};
    const report302={game_version:"3.0.2.0",differences:[fingerprint,pending302]};
    assert.equal(remembered(report302),false);
    assert.equal(remembered({...report302,differences:[fingerprint]}),true);
    saved.set("nioh3-compatibility-skip","3.1.1.0|abc");
    const pending311={code:"live_write_acceptance_pending",actual:"pc_v3_01_01_live_write_unaccepted",expected:"verified_reference"};
    const report311={game_version:"3.1.1.0",differences:[fingerprint,pending311]};
    assert.equal(remembered(report311),false);
    assert.equal(remembered({...report311,differences:[fingerprint]}),true);
    const uiLabels = labels.ui as Record<string, string[]>;
    assert.equal(uiLabels["PC 3.01.01 尚未完成实机写入验收"]?.length, 2);
    assert.ok(uiLabels["PC 3.01.01 尚未完成实机写入验收"].every((t) => t.includes("3.01.01")));
    saved.set("nioh3-compatibility-skip","2.0.2.0|abc");
    assert.equal(remembered({...report,game_version:"2.0.2.0"}),false);
    assert.equal(remembered({game_version:"2.0.2.0",differences:[fingerprint]}),true);
  }finally{
    if(descriptor)Object.defineProperty(globalThis,"localStorage",descriptor);
    else Reflect.deleteProperty(globalThis,"localStorage");
  }
});

function fixture(locale: GameLanguage): GameData {
  const items:GameData["items"]={}, effects:GameData["effects"]={};
  for(let i=0;i<3785;i++){
    const id=i===0?0xdd82:i===1?0xd523:i;
    items[id]={id,name:locale+" item "+id,mode:18,category:0,subtype:0,school:0,set_id:0,core:false,placeholder:false};
  }
  for(let i=0;i<3997;i++){
    const id=i===0?0x5a80:i===31?0xae5a:i===32?0x3097:i;
    const ultimate=i===31||i===32;
    effects[id]={id,name:ultimate?locale+" Ultimate Skill":locale+" effect "+id,argument:null,group:ultimate?0x89de:0,category:0,star:ultimate,
      raw_rarity_tier:ultimate?4:id>=2 && id<=7?id-2:0,journey_start:i===32?4:i===31?3:1,scroll_special:i===0,scroll_weights:[100]};
  }
  return {locale,items,effects,terrain_effect_names:{36:locale+" crucible"},levels:{first:1,last:1,displayed:[350]},possessed_keys:[81],
    rules:[{id:82,name:locale+" rule",qualifier:"",presentation:{kind:"percent",value:5},suffix:locale==='ja-JP'?"＋5%":"+5%"}],
    enemies:[{id:81,name:locale+" enemy"}]};
}

test("selected terrain chips preserve exact-effect groups and partial IDs", () => {
  const crucible = { name: "The Crucible", ids: ["terrain:D4", "terrain:37", "terrain:74"] };
  const scorched = { name: "The Crucible + Scorched", ids: ["terrain:2D"] };
  const empty = { name: "No terrain effects", ids: ["terrain:8E", "terrain:A3"] };
  const groups = [crucible, scorched, empty];
  assert.deepEqual(selectedTerrainGroups(groups, []), []);
  assert.deepEqual(selectedTerrainGroups(groups, [...empty.ids, ...crucible.ids, ...scorched.ids]), [
    { ...empty, partial: false },
    { ...crucible, partial: false },
    { ...scorched, partial: false },
  ]);
  const selected = ["terrain:D4", ...scorched.ids, "terrain:74", "terrain:A3", "terrain:FF"];
  assert.deepEqual(selectedTerrainGroups(groups, selected), [
    { ...crucible, ids: ["terrain:D4", "terrain:74"], partial: true },
    { ...scorched, partial: false },
    { ...empty, ids: ["terrain:A3"], partial: true },
    { name: "terrain:FF", ids: ["terrain:FF"], partial: false },
  ]);
  assert.deepEqual(selected, ["terrain:D4", "terrain:2D", "terrain:74", "terrain:A3", "terrain:FF"]);
});

test("known ID depth follows the full seed without changing ordinary search settings", () => {
  assert.equal(knownIdDeepShura(5, false, 897778371), true);
  assert.equal(knownIdDeepShura(5, false, 42), false);
  assert.equal(knownIdDeepShura(5, true, 42), true);
  assert.equal(knownIdDeepShura(5, false, null), false);
  assert.equal(knownIdDeepShura(4, true, 897778371), false);
});

test("PC 3 pools, previews and favorites preserve installed identities",async()=>{
  assert.equal(initialQuery().level,180);
  assert.equal("revision" in workerQuery(initialQuery()),false);
  assert.equal('require_star_effect' in workerQuery({ ...initialQuery(), requireStarEffect: true }), false);
  installPC30001(fixture("zh-CN"),fixture("en-US"),fixture("ja-JP"));
  assert.equal(installedEffects.get(0xae5a)?.name, "zh-CN Ultimate Skill");
  assert.equal(installedEffects.get(0x3097)?.name, "zh-CN Ultimate Skill");
  const ultimateSkill = { id: 0xae5a, name: "zh-CN Ultimate Skill" };
  assert.deepEqual([...scrollEffectMetadata([ultimateSkill, ultimateSkill])], []);
  assert.deepEqual([...scrollEffectMetadata([ultimateSkill, { ...ultimateSkill, id: 0x3097 }])], [
    [0x3097, "四周目起"],
    [0xae5a, "三周目起"],
  ]);
  assert.deepEqual([...scrollEffectMetadata([ultimateSkill, { ...ultimateSkill, id: 0x3097 }], true)], [
    [0x3097, "四周目起 · 3097"],
    [0xae5a, "三周目起 · AE5A"],
  ]);
  assert.equal(installedEffects.get(0xae5a)?.raw_rarity_tier, 4);
  assert.equal(scrollEffectRarity(0xae5a)?.color, "green");
  assert.equal(scrollEffectRarity(0xffff), undefined);
  assert.deepEqual([2,3,4,5,6,7].map(id => scrollEffectRarity(id)?.color),
    ["white", "yellow", "blue", "purple", "green", "orange"]);
  assert.equal(ruleValueLabel(82,"50%"),"+5%");
  assert.equal(scrollTitle("82dd"),"zh-CN item "+0xdd82);
  assert.equal(scrollTitle("23d5"),"zh-CN item "+0xd523);
  const q={...initialQuery(),ng:5,rarity:5,revision:1 as const,calamityExtra:true};
  assert.equal(q.level,200);
  assert.equal(queryProblem(q,true),"");
  assert.ok(queryProblem({...q,level:0},true));
  assert.equal(queryProblem({...q,level:1},true),"");
  assert.ok(queryProblem({...q,level:201},true));
  const query=workerQuery(q);
  assert.equal(query.calamity_extra,true);
  assert.equal(Object.hasOwn(query, "require_star_effect"), false);
  const starred = workerQuery({ ...q, requireStarEffect: true });
  assert.deepEqual(starred, { ...query, require_star_effect: true });
  assert.equal(formQuery(searchStartParams({
    query: starred, contextDigest: "", resultCount: 1, allowCpuFallback: false,
  })).requireStarEffect, true);
  const restored=formQuery(searchStartParams({query,contextDigest:"",resultCount:1,allowCpuFallback:false}));
  assert.equal(restored.revision,1);
  assert.equal(restored.calamityExtra,true);
  const partialTerrain = ["terrain:D4"];
  const partialQuery = workerQuery({ ...q, terrains: partialTerrain });
  assert.deepEqual(partialQuery.terrain_selection_ids, partialTerrain);
  assert.deepEqual(formQuery(searchStartParams({
    query: partialQuery, contextDigest: "", resultCount: 1, allowCpuFallback: false,
  })).terrains, partialTerrain);
  const profile={playthrough:5 as const,revision:1 as const,calamity_extra:true,record_type:0xd523};
  const candidate={...profile,seed:0x3000002a,rarity:5,mode_mask:4,installable:true,
    candidate_id:"test",context_digest:"a".repeat(64),effects:[{slot:1,effect_id:11,metadata:0},
      {slot:5,effect_id:2,metadata:0x60000},{slot:6,effect_id:1,metadata:0x840000},
      {slot:7,effect_id:14,metadata:0x40000},{slot:8,effect_id:0xffffffff,metadata:0x40000}],
    auxiliary:{terrain:{value:42,display_effect_keys:[]},enemy_groups:[],special_rules:[]}};
  const calls: unknown[]=[];
  Object.defineProperty(globalThis,"window",{configurable:true,value:{
    nioh:{searchCatalog:async(rarity:number,locale:string,options:typeof profile)=>{
      calls.push([rarity,locale,options]);
      return {...options,context_digest:"a".repeat(64),mode_mask:options.calamity_extra?4:2,
        ordinary_effects:[{effect_id:1,name:"one",allowed_positions:[1,3]},{effect_id:0x5a80,name:"Guidance",allowed_positions:[2]}],
        grace_effects:options.calamity_extra?[{effect_id:2,name:"two"}]:[],
        grace_roster:[{effect_id:2,name:"two",profiles:[{record_type:0xd523,mode_mask:4,rarity:5}]}],
        enemy_options:[{lookup_key:81,name:"enemy",role:1}],special_rule_options:[{key:82,name:"rule"}],
        terrain_options:[{option_id:"terrain:2A",name:"无地形效果",aggregate:false,effect_keys:[]},
          {option_id:"terrain:A3",name:"无地形效果",aggregate:false,effect_keys:[]}]};
    }},
    review:{preview:async(params:unknown)=>{calls.push(params);return {candidate,reference_id:"test"};}}
  }});
  try{
    await loadDesktopCatalog(5,{...profile,calamity_extra:false});
    const catalog=await loadDesktopCatalog(5,profile);
    assert.throws(()=>hydrateCatalog(5,profile,{...catalog,revision:2}),/PC30001_CONTEXT_MISMATCH/);
    assert.throws(()=>hydrateCatalog(5,profile,{...catalog,ordinary_effects:[]}),/PC30001_CONTEXT_MISMATCH/);
    assert.throws(()=>hydrateCatalog(5,profile,{...catalog,terrain_options:[{...catalog.terrain_options![0],option_id:"bad:2A"}]}),/PC30001_TERRAIN_MISMATCH/);
    const sample=await previewSeed(42,5,200,true,"solo",5,profile);
    const digest = "a".repeat(64);
    const old = { ...sample, previewContext: undefined, searchStage: "first_clear" as const };
    const refreshedSample = { ...sample, backend: { ...sample.backend!, referenceId: undefined } };
    assert.equal(sample.previewContext, digest);
    assert(needsFavoritePreview(old, digest));
    assert(needsFavoritePreview(sample, "b".repeat(64)));
    assert(!needsFavoritePreview(sample, digest));
    assert(!needsFavoritePreview({ ...old, revision: undefined }, digest));
    assert(!needsFavoritePreview({ ...old, revision: 0 }, digest));
    const restored = checkedFavoritePreview(old, refreshedSample, digest);
    assert.equal(restored.searchStage, "first_clear");
    assert.equal(restored.backend?.referenceId, undefined);
    assert.equal(old.previewContext, undefined);
    for (const mismatch of [{ seed: "99" }, { level: 1 }, { record_type: 123 },
        { mode_mask: 2 }, { revision: 2 }, { backend: undefined }, { previewContext: "b".repeat(64) },
        { backend: { ...refreshedSample.backend, referenceId: "old" } }, { backend: { ...refreshedSample.backend, installable: false } }] as const) {
      assert.throws(() => checkedFavoritePreview(old, { ...refreshedSample, ...mismatch }, digest), /CONTEXT_MISMATCH/);
    }
    assert.equal(calls.length,3);
    assert.deepEqual(calls[2],{...profile,seed:42,rarity:5,level:200,retain:true});
    assert.equal(installedPool(5,5,false,1)?.graces.length,0);
    const pool=installedPool(5,5,true,1)!;
    assert.equal(pool.graces.length,1);
    assert.equal(pool.graceRoster[0].disabledReason,undefined);
    assert.equal(installedPool(5,5,false,1)?.graceRoster[0].disabledReason,"该恩宠无法在当前周目下自然生成");
    assert.deepEqual(terrainGroups(pool.terrains),[{name:"无地形效果",ids:["terrain:2A","terrain:A3"]}]);
    const effects=pool.effects.map(effect=>({...effect,mode:0,roll:0,cross:false}));
    assert.equal(primaryAllowed({...q,effects}),true);
    assert.equal(primaryAllowed({...q,effects,primaryCount:2}),false);
    assert.throws(()=>workerQuery({...q,effects:[...effects].reverse()}),/第 2 槽/);
    assert.deepEqual(workerQuery({...q,effects:[effects[1]],unrestricted:true}).effect_occurrences?.map(e=>e.scope),["any"]);
    assert.deepEqual(installedPool(5,5,true,1)?.enemies[0].possessedKeys,[81]);
    assert.equal(sample.effects[1].role,"恩宠");
    assert.deepEqual(sample.effects.map(e => e.star), [undefined, undefined, undefined, true]);
    assert.equal(matches(sample, { ...q, requireStarEffect: true }), true);
    assert.equal(matches({ ...sample, effects: sample.effects.slice(0, 3) }, { ...q, requireStarEffect: true }), false);
    assert.deepEqual(scrollTypeLabel({ng: 4}), {type: standardBattleScroll});
    assert.deepEqual(scrollTypeLabel({ng: 5}), {type: calamityScroll, tier: normalShura});
    assert.deepEqual(scrollTypeLabel(q), {type: calamityScroll, tier: deepShura});
    const savedHeader = { ...sample, playthrough: 4 };
    assert.deepEqual(scrollTypeLabel(savedHeader), {type: calamityScroll, tier: deepShura});
    assert.deepEqual(scrollTypeLabel({ ...savedHeader, mode_mask: undefined }), {type: calamityScroll, tier: deepShura});
    assert.deepEqual(scrollTypeLabel({ ...savedHeader, mode_mask: 2 }), {type: calamityScroll});
    assert.deepEqual(scrollTypeLabel({ ...savedHeader, mode_mask: 99 }), {type: calamityScroll});
    assert.equal(scrollTypeLabel({ ...savedHeader, record_type: 0xdead }), undefined);
    assert.equal(sample.terrainId,"terrain:2A");
    assert.equal(sample.backend?.installable,true);
    assert.equal(sampleKey(sample),"5:5:200:805306410:r1:m4:extra");
    assert.equal(sampleKey({seed:"42",rarity:4,revision:2,mode_mask:1}),"3:4:180:42");
    const transfer={...candidate,level:200} as unknown as CandidateTransfer;
    const path=join(await mkdtemp(join(tmpdir(),"pc30001-favorites-")),"favorites.json");
    const store=new FavoritesStore(path);
    await store.add(sample,transfer);
    assert.throws(()=>store.add(sample,{...transfer,mode_mask:2}),/FAVORITE_INVALID/);
    const saved=await new FavoritesStore(path).list();
    assert.equal(saved.length,1);
    assert.deepEqual(saved[0].transfer,transfer);
    assert.equal(saved[0].sample.backend,undefined);
    const state={origin:"known_id" as const,input:"42",candidateSeed:sample.seed,displayed:q,current:q,pending:false};
    assert.equal(knownIdPreviewState(state).kind,"current");
    const normal = { ...q, calamityExtra: false };
    const encoded = { ...state, input: sample.seed, displayed: normal, current: normal };
    assert.equal(knownIdPreviewState(encoded).kind, "current");
    assert.equal(knownIdPreviewState({ ...encoded, input: "42" }).kind, "stale");
    const changedFilter = { ...q, requireStarEffect: true };
    assert.equal(knownIdPreviewState({ ...state, current: changedFilter }).kind, "current");
    assert.equal(knownIdPreviewState({...state,current:{...q,revision:2}}).kind,"stale");
    assert.equal(knownIdPreviewState({...state,current:{...q,calamityExtra:false}}).kind,"stale");
    await assert.rejects(loadDesktopCatalog(5,{...profile,record_type:0xdd82}),/PC30001_CONTEXT_MISMATCH/);
    await assert.rejects(loadDesktopCatalog(5,{...profile,playthrough:4}),/PC30001_CONTEXT_MISMATCH/);
    assert.equal(installedPool(5,5,true,2),undefined);
    for(const bad of [{revision:2},{context_digest:"b".repeat(64)},{record_type:0xdd82},{effects:[]}]){
      assert.throws(()=>candidateSample({...candidate,...bad} as unknown as Parameters<typeof candidateSample>[0],200),/PC30001_CONTEXT_MISMATCH/);
    }
    await loadDesktopCatalog(4,profile);
    const r4=candidateSample({...candidate,rarity:4} as unknown as Parameters<typeof candidateSample>[0],200);
    assert.equal(r4.revision,1);
    const expanded = {...profile,revision:2 as const};
    await loadDesktopCatalog(4,expanded);
    const stageEffects = [11,12,13,14,1,45955].map((effect_id,i)=>({slot:i+1,effect_id,metadata:effect_id===1?0x840000:0}));
    const future = [11,12,13,14,45955,56096,2].map((effect_id,i)=>({
      slot:i+1,effect_id,metadata:effect_id===2?0x820000:0,roll_percent:i===4?93:96,
    }));
    const projected = {...candidate,...expanded,rarity:4,effects:stageEffects,
      masterpiece_grace_id:2,
      search_stage:"finishing_touches",
      masterpiece_upgrade:{finishing_attempts:2,painting_attempts:1,painting_slot:6,effects:future,
        finishing_effects:future.filter(e=>e.effect_id!==56096).map((e,i)=>({...e,slot:i+1}))},
    };
    const show = (input:unknown)=>candidateSample(input as Parameters<typeof candidateSample>[0],200);
    const predicted = show(projected);
    const stale = {...projected,masterpiece_upgrade:{...projected.masterpiece_upgrade,finishing_effects:undefined}};
    assert.throws(()=>show(stale),/PC30001_CONTEXT_MISMATCH/);
    const legacy = show({...stale,search_stage:undefined});
    assert.equal(initialScrollStage(legacy),"first_clear");
    assert.equal(previewEffects(legacy,"revision").length,7);
    assert.throws(()=>show({...projected,masterpiece_grace_id:3}),/PC30001_CONTEXT_MISMATCH/);
    const drift=structuredClone(projected);
    drift.masterpiece_upgrade.finishing_effects[0].roll_percent++;
    assert.throws(()=>show(drift),/PC30001_CONTEXT_MISMATCH/);
    const clean = [11,12,13,15,17,2].map((effect_id,i)=>({slot:i+1,effect_id,
      metadata:i===0?0x4000:i===5?0x20000:0,roll_percent:80}));
    const first = {replacement_slot:3,effects:clean.map(e=>e.slot===3?
      {...e,effect_id:14,metadata:0x40000}:e)};
    const fresh = {...candidate,effects:clean,first_clear:first};
    assert.equal(show(fresh).firstClearReplacement?.original.id,"13");
    assert.equal(show(fresh).effects[2].id,"14");
    assert.throws(()=>show({...fresh,search_stage:"revision"}),/PC30001_CONTEXT_MISMATCH/);
    assert.throws(()=>show({...fresh,first_clear:{...first,replacement_slot:1}}),/PC30001_CONTEXT_MISMATCH/);
    const wrong = structuredClone(first);
    wrong.effects[3].roll_percent++;
    assert.throws(()=>show({...fresh,first_clear:wrong}),/PC30001_CONTEXT_MISMATCH/);
    assert.equal(initialScrollStage(predicted),"finishing_touches");
    assert.deepEqual(previewEffects(predicted).map(e=>e.id),["11","12","13","14","45955","2"]);
    assert.equal(previewEffects(predicted, "revision").length,7);
    const targetQuery={...q,rarity:4,revision:2 as const,unrestricted:false,primaryCount:1,graces:["masterpiece:2"],
      effects:[{...effects[0],id:"11",roll:90,cross:false}]};
    assert.equal(matches(predicted,targetQuery),true);
    assert.equal(matches(predicted,{...targetQuery,graces:[]}),false);
    assert.equal(matches(predicted,{...targetQuery,effects:[{...targetQuery.effects[0],roll:97}]}),false);
    assert.equal(matches(predicted,{...targetQuery,effects:[...targetQuery.effects,{...effects[1],id:"56096",roll:0}]}),false);
    assert.equal(predicted.effects.length,6);
    assert.equal(predicted.effects[5].id,"45955");
    assert.equal(predicted.masterpieceUpgrade?.paintingSlot,6);
    assert.equal(predicted.masterpieceUpgrade?.effects[predicted.masterpieceUpgrade.paintingSlot-1].id,"56096");
    assert.equal(predicted.effects[4].role,"成长词条");
    assert.equal(predicted.masterpieceUpgrade?.effects[6].role,"恩宠");
    assert.deepEqual(predicted.masterpieceUpgrade?.effects.slice(4,6).map(e=>[e.id,e.roll]),
      [["45955",93],["56096",96]]);
    for(const locale of ["en-US","ja-JP"] as const){
      const names:Record<string,string>=labels.game[locale];
      assert.equal(names["zh-CN enemy"],locale+" enemy");
      assert.equal(names["zh-CN rule"],locale+" rule");
      assert.equal(names["zh-CN effect 2"],locale+" effect 2");
      assert.equal(installedEffects.get(0xae5a)?.names[locale], locale + " Ultimate Skill");
    }
  }finally{Reflect.deleteProperty(globalThis,"window");}
});

// Exercise the same installer and display assertions on hosts without a game catalog.
// The offline rows model template substitution, not the game's actual item roster.
function displayFixture(locale: GameLanguage, affixIds: number[]): GameData {
  const data = fixture(locale);
  const index = (["zh-CN", "en-US", "ja-JP"] as const).indexOf(locale);
  data.skills = {
    [0xccf6]: ["斩钉截铁（重）", "Swift Step (Heavy)", "斬釘截鉄（重）"][index],
    [0x5e25]: ["震霆（雷）", "Thunder Roar (Lightning)", "震霆（雷）"][index],
  };
  const argumentsById: Record<number, string[]> = {
    [0x35e8]: ["埋火", "Groundfire", "埋火"],
    [0x7436]: ["火药弹", "Gunpowder Bomb", "火薬玉"],
    [0xfcfb]: ["御神水", "Sacred Water", "御神水"],
    [0x9da5]: ["御神水", "Sacred Water", "御神水"],
  };
  const base = data.effects[2];
  for (const id of affixIds) {
    const argument = argumentsById[id]?.[index] ?? (locale + " subject " + id);
    data.effects[id] = { ...base, id, name: locale + " bonus {}", argument };
  }
  // Match the level and roll inputs from the effect disambiguation regression case.
  data.level_curve = Array.from({ length: 211 }, (_, i) => [0, 0, i * 20, 0, 0]);
  data.grade_roll_windows = Array<[number, number]>(6).fill([90, 100]);
  const params = { scale: 2, base: 0, lo: 50, hi: 100, upper20: false,
    fam_scale: 0, fam_base: 9, fam_hi: 0, acc_scale: 0, acc_base: 0, acc_lo: 0, acc_hi: 0 };
  for (const id of [0xa0a7, 0xd75f]) {
    data.effects[id] = { ...base, id, name: locale + " life drain",
      value_params: id === 0xa0a7 ? params : { ...params, base: 50, hi: 50 } };
  }
  // Replace generic rows to preserve the installer's exact catalog cardinality.
  const required = new Set([...affixIds, 0xa0a7, 0xd75f]);
  let surplus = Object.keys(data.effects).length - 3997;
  for (const id of Object.keys(data.effects)) {
    if (!surplus) break;
    if (!required.has(Number(id))) { delete data.effects[id]; surplus--; }
  }
  const zero = [0, 0, 0, 0, 0, 0];
  data.items[2] = { ...data.items[2], mode: 3, accessory: true, familiarity_caps: zero };
  data.items[3] = { ...data.items[3], core: true, accessory: false, familiarity_caps: zero };
  data.items[4] = { ...data.items[4], mode: 3, accessory: false, familiarity_caps: [0, 0, 0, 0, 500, 999] };
  return data;
}

// Point NIOH3_PC3_CATALOG_TEST_DIR at Rust check_catalog output for installed-data coverage.
const catalogDir = process.env.NIOH3_PC3_CATALOG_TEST_DIR;
test(`PC 3 display labels resolve affixes and customized Martial Arts (${catalogDir ? "installed" : "offline fixture"})`, async () => {
  const idFixture = new URL("../../../crates/nioh3-pc30001/tests/fixtures/bare-affix-ids.txt", import.meta.url);
  const ids = (await readFile(idFixture, "utf8")).trim().split(/\s+/);
  assert.equal(new Set(ids).size, 223);
  const readCatalog = async (locale: GameLanguage): Promise<GameData> => {
    if (!catalogDir) return displayFixture(locale, ids.map(id => Number.parseInt(id, 16)));
    const data = JSON.parse(await readFile(join(catalogDir, `${locale}.json`), "utf8")) as GameData;
    // The catalog example serializes the installation's labels without the level curve.
    return { ...data, levels: { first: 1, last: 1, displayed: [1] } };
  };
  const [zh, en, ja] = await Promise.all([
    readCatalog("zh-CN"), readCatalog("en-US"), readCatalog("ja-JP"),
  ]);
  installPC30001(zh, en, ja);

  const variants = [0xa0a7, 0xd75f].map(id => ({ id, name: "" }));
  const ranges = scrollEffectMetadata(variants, false, 200, 5);
  assert.match(ranges.get(0xa0a7) ?? "", /^399–420/);
  assert.match(ranges.get(0xd75f) ?? "", /^260/);
  const r4 = scrollEffectMetadata(variants, false, 210, 4);
  assert.match(r4.get(0xd75f) ?? "", /^250\b/);
  const r5 = scrollEffectMetadata(variants, false, 201, 5);
  assert.match(r5.get(0xd75f) ?? "", /^260\b/);
  assert.match(r5.get(0xa0a7) ?? "", /^399–420\b/);
  assert.ok(Object.values(zh.items).some(item => item.accessory && item.familiarity_caps?.every(cap => cap === 0)));
  assert.ok(Object.values(zh.items).some(item => item.core && item.familiarity_caps?.every(cap => cap === 0)));
  assert.ok(Object.values(zh.items).some(item => item.mode === 3 && !item.accessory &&
    item.familiarity_caps?.[3] === 0 && item.familiarity_caps[5] > 0));

  const effects = new Map(catalog.editorEffects.map(({ id, name }) => [Number(id), name]));
  function translated(name: string) {
    return [
      name,
      (labels.game["en-US"] as Record<string, string>)[name],
      (labels.game["ja-JP"] as Record<string, string>)[name],
    ];
  }
  for (const id of ids) {
    const name = effects.get(Number.parseInt(id, 16));
    assert.ok(name, id);
    for (const label of translated(name)) {
      assert.ok(label, id);
      assert.doesNotMatch(label, /\{\}|0x[\da-f]{4}/i, id);
    }
  }
  for (const [id, expected] of [
    [0x35E8, ["埋火", "Groundfire", "埋火"]],
    [0x7436, ["火药弹", "Gunpowder Bomb", "火薬玉"]],
    [0xFCFB, ["御神水", "Sacred Water", "御神水"]],
    [0x9DA5, ["御神水", "Sacred Water", "御神水"]],
  ] as const) {
    const name = effects.get(id);
    assert.ok(name);
    translated(name).forEach((label, i) => assert.ok(label.includes(expected[i]), label));
  }
  for (const [id, expected] of [
    [0xCCF6, ["斩钉截铁（重）", "Swift Step (Heavy)", "斬釘截鉄（重）"]],
    [0x5E25, ["震霆（雷）", "Thunder Roar (Lightning)", "震霆（雷）"]],
  ] as const) {
    const name = installedSkillNames.get(id);
    assert.ok(name);
    assert.deepEqual(translated(name), expected);
  }
});

test("Grace eligibility distinguishes two independent axes and the exact profile",()=>{
  const profiles=[{record_type:0xdd82,mode_mask:1,rarity:5},{record_type:0xd523,mode_mask:4,rarity:4}];
  assert.equal(graceRestriction(profiles,profiles[0]),undefined);
  assert.equal(graceRestriction(profiles,{...profiles[0],rarity:4}),"该恩宠无法在当前绘卷类型、周目和稀有度的组合下自然生成");
  assert.equal(graceRestriction(profiles,{...profiles[0],rarity:3}),"该恩宠无法在当前稀有度下自然生成");
  assert.equal(graceRestriction(profiles,{...profiles[1],mode_mask:2}),"该恩宠无法在当前周目下自然生成");
  assert.equal(graceRestriction(profiles,{...profiles[1],mode_mask:2,rarity:3}),"该恩宠无法在当前周目下自然生成，且无法在当前稀有度下自然生成");
});

test("original-only roster enemy keys resolve across all three locales without raw hex", async () => {
  const missingKeys = [0x3EC8A, 0x6F167, 0x594DC, 0x91A67] as const;
  const withEnemyNames = (locale: GameLanguage, label: string): GameData => ({
    ...fixture(locale),
    enemy_names: {
      81: `${locale} enemy`,
      ...Object.fromEntries(missingKeys.map((k) => [String(k), label])),
    },
  });
  installPC30001(
    withEnemyNames("zh-CN", "见越入道"),
    withEnemyNames("en-US", "Mikoshi Nyudo"),
    withEnemyNames("ja-JP", "見越し入道"),
  );
  const { installedEnemies } = await import("../../tauri/pc30001-data");
  for (const key of missingKeys) {
    const resolved = installedEnemies.get(key);
    assert.equal(resolved, "见越入道", `0x${key.toString(16).toUpperCase()}`);
    assert.notEqual(resolved, key.toString(16).toUpperCase());
    assert.equal((labels.game["en-US"] as Record<string, string>)[resolved!], "Mikoshi Nyudo");
    assert.equal((labels.game["ja-JP"] as Record<string, string>)[resolved!], "見越し入道");
  }
  const profile = { playthrough: 5 as const, revision: 1 as const, calamity_extra: true, record_type: 0xd523 };
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: {
      nioh: {
        searchCatalog: async () => ({
          ...profile,
          context_digest: "a".repeat(64),
          mode_mask: 4,
          ordinary_effects: [{ effect_id: 1, name: "one", allowed_positions: [1] }],
          grace_effects: [],
          enemy_options: [
            { lookup_key: 0x3EC8A, name: "见越入道", role: 1 },
            { lookup_key: 0x594DC, name: "594DC", role: 1 },
          ],
          special_rule_options: [],
          terrain_options: [],
        }),
      },
      review: { preview: async () => { throw new Error("unused"); } },
    },
  });
  try {
    await loadDesktopCatalog(5, profile);
    const candidate = {
      ...profile,
      seed: 0x30000099,
      rarity: 5,
      mode_mask: 4,
      installable: true,
      candidate_id: "enemy-test",
      context_digest: "a".repeat(64),
      effects: [{ slot: 1, effect_id: 1, metadata: 0 }],
      auxiliary: {
        terrain: { value: 0, display_effect_keys: [] },
        enemy_groups: missingKeys.map((k) => [{ lookup_key: k, role: 1 }]),
        special_rules: [],
      },
    };
    const sample = candidateSample(candidate as unknown as Parameters<typeof candidateSample>[0], 200);
    assert.deepEqual(sample.enemies, ["见越入道"]);
    for (const key of missingKeys) {
      assert.ok(!sample.enemies.includes(key.toString(16).toUpperCase()));
    }
    const restored = formQuery(
      searchStartParams({
        query: {
          ...workerQuery({ ...initialQuery(), ng: 5, rarity: 5, revision: 1, calamityExtra: true }),
          auxiliary: {
            required_terrain_effect_keys: [],
            required_terrain_effect_key_groups: [],
            required_special_rule_keys: [],
            required_special_rule_key_groups: [],
            required_enemy_lookup_keys: [],
            required_enemy_lookup_key_groups: missingKeys.map((k) => [k] as [number, ...number[]]) as unknown as NonNullable<ReturnType<typeof workerQuery>["auxiliary"]>["required_enemy_lookup_key_groups"],
          },
        },
        contextDigest: "",
        resultCount: 1,
        allowCpuFallback: false,
      }),
    );
    assert.deepEqual(restored.enemies.map((e) => e.name), missingKeys.map(() => "见越入道"));
  } finally {
    Reflect.deleteProperty(globalThis, "window");
  }
});
