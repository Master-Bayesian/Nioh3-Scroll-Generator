import assert from "node:assert/strict";
import { test } from "node:test";
import { Ajv } from "ajv";
import type { EncounterEnemy } from "../../tauri/pc30001-data";
import {
  bossPreset, challengeLevels, compose, confirmedOverride, encounterRequest, enemyLabels, initialChallenge, scopes,
  growthInput, randomLineup, validEnemyLevel, validLevel, validWaves, type ChallengeDraft, type Formation,
} from "../../workshop/encounter-model";
import schema from "../../../packages/contracts/scroll-encounter.v1.schema.json";

const valid = new Ajv().compile(schema);
const makeEnemy = (key: number, source: EncounterEnemy["source"]): EncounterEnemy => ({
  key, source, names: {"en-US":"Pair", "zh-CN":"A", "ja-JP":"B"},
});
const catalog = new Map([
  [10,makeEnemy(10,"高手")], [20,makeEnemy(20,"低手")], [30,makeEnemy(30,"绘卷外")],
  [40,makeEnemy(40,"高手")],
]);
const base = {version:1, revision:2, difficulty:4};
const challenge = (): ChallengeDraft => ({
  ...initialChallenge([[10,20],[20]], catalog), kind:"challenge",
});

test("the standard editor never sends a challenge or changes the native groups", () => {
  const waves = [[10,20],[30]];
  const draft = initialChallenge(waves,catalog);
  assert.equal(encounterRequest(draft,undefined,0,catalog),undefined);
  draft.formation!.waves[0][0] = 30;
  assert.deepEqual(waves,[[10,20],[30]]);
  for (const invalid of [[],[[]],[[0]],[[42]],[Array<number>(6).fill(10)],Array<number[]>(6).fill([10])]) {
    assert.equal(initialChallenge(invalid,catalog).formation,undefined);
    assert.equal(validWaves(invalid,catalog),false);
  }
  assert.equal(compose(undefined,{type:"place",key:99},catalog),undefined);
  assert.deepEqual(compose(undefined,{type:"place",key:30},catalog)?.waves,[[30]]);
});

test("a custom replacement preserves order, repeated keys, out-of-pool entries and history", () => {
  const draft = challenge();
  const before = draft.formation!;
  const full = compose(before,{type:"fill"},catalog)!;
  assert.deepEqual(before.waves,[[10,20],[20]]);
  assert.equal(full.waves.length,5);
  assert.equal(full.waves.flat().length,25);
  for (const type of ["duplicate","add-slot","new-wave","earlier"] as const)
    assert.equal(compose(full,{type},catalog),full);
  const placed = compose(compose(full,{type:"focus",row:3,slot:2},catalog),{type:"place",key:30},catalog)!;
  const request = encounterRequest({...draft,formation:placed,scope:"both",level:"3950",allWraith:true},2,5,catalog);
  assert.ok(request?.waves && valid(request));
  assert.deepEqual(request.waves[3],[10,10,30,10,10]);
  assert.equal(request.waves.flat().length,25);
  assert.equal(request.difficulty,4);
  assert.equal(request.all_wraith,true);
  assert.equal(request.recommended_level,3950);
  placed.waves[3][2]=10;
  assert.equal(request.waves[3][2],30);
  assert.deepEqual(full.waves,Array.from({length:5},()=>Array<number>(5).fill(10)));
});

test("the named presets select the playtested keys and leave the source draft intact", () => {
  const catalog = new Map([
    [0xb68fa, makeEnemy(0xb68fa,"高手")], [0x65c66, makeEnemy(0x65c66,"绘卷外")],
    [0x41a50, makeEnemy(0x41a50,"高手")], [66670, makeEnemy(66670,"绘卷外")],
  ]);
  const from: ChallengeDraft = {
    ...initialChallenge([[0x65c66]], catalog), kind:"challenge", scope:"both",
    allWraith:true, level:"3000", spawnInterval:180, skipWait:true,
  };
  const duel = bossPreset(from,"shuten",catalog);
  assert.deepEqual(duel.formation?.waves,[[0xb68fa]]);
  assert.equal(duel.spawnInterval,180);
  const army = bossPreset(duel,"yoshinobu",catalog);
  assert.deepEqual(encounterRequest(army,2,4,catalog),{
    ...base, waves:Array.from({length:5},()=>Array(5).fill(0x41a50)),
    spawn_interval:60, recommended_level:3000, all_wraith:true, skip_wait:true,
  });
  assert.deepEqual(from.formation?.waves,[[0x65c66]]);
  assert.deepEqual(duel.formation?.waves,[[0xb68fa]]);
  for (const scope of ["level","empty"] as const) {
    const inactive = {...from, scope};
    assert.equal(bossPreset(inactive,"shuten",catalog),inactive);
  }
  const standard: ChallengeDraft = {...from,kind:"standard"};
  assert.equal(bossPreset(standard,"shuten",catalog),standard);
  catalog.delete(0xb68fa);
  assert.equal(bossPreset(from,"shuten",catalog),from);
  catalog.set(0x41a50,makeEnemy(0x41a50,"绘卷外"));
  assert.equal(bossPreset(from,"yoshinobu",catalog),from);
});

test("moving, cloning and removing waves keeps the cursor valid and never creates holes", () => {
  const first = challenge().formation!;
  let f: Formation = first;
  for (const type of ["add-slot","duplicate","remove-slot","later","earlier","remove-wave","duel"] as const) {
    f = compose(f,{type},catalog)!;
    assert.ok(validWaves(f.waves,catalog));
    assert.ok(catalog.has(f.waves[f.row][f.slot]));
  }
  assert.deepEqual(first.waves,[[10,20],[20]]);
  assert.equal(f.waves.flat().length,1);
  for (const type of ["later","earlier","remove-wave","remove-slot"] as const)
    assert.equal(compose(f,{type},catalog),f);
  assert.equal(compose(f,{type:"focus",row:9,slot:1},catalog),f);
  assert.equal(compose(f,{type:"replace",waves:[[99]]},catalog),f);
});

test("each checkbox is reversible and only affects its own scope", () => {
  for (const [key,state] of Object.entries(scopes)) {
    assert.equal(scopes[state.toggleLevel].toggleLevel,key);
    assert.equal(scopes[state.toggleWaves].toggleWaves,key);
    assert.equal(scopes[state.toggleLevel].changeWaves,state.changeWaves);
    assert.equal(scopes[state.toggleWaves].changeLevel,state.changeLevel);
    assert.notEqual(scopes[state.toggleWaves].changeWaves,state.changeWaves);
    assert.notEqual(scopes[state.toggleLevel].changeLevel,state.changeLevel);
  }
});

test("only the custom roster carries levels and only high ranks need full growth", () => {
  const draft: ChallengeDraft = {...challenge(),enemyLevel:"300000"};
  const request = encounterRequest(draft,2,4,catalog);
  assert.deepEqual(request,{...base,waves:[[10,20],[20]],enemy_levels:[300000,300000,300000]});
  assert.ok(valid(request));
  const both = encounterRequest({...draft,scope:"both",level:"3000",growth:"full"},2,4,catalog);
  assert.deepEqual(both,{...request,recommended_level:3000,growth:"full"});
  assert.ok(valid(both));
  for (const enemy_levels of [[],[0],[1000001],[300000.1],["300000"],null,1,Array(26).fill(10)])
    assert.equal(valid({...request,enemy_levels}),false);
  for (const enemyLevel of ["0","1000001","-1","2.5","3e5"," 3000"," ","NaN"]) {
    assert.equal(validEnemyLevel(enemyLevel),false);
    assert.throws(()=>encounterRequest({...draft,enemyLevel},2,4,catalog),/INVALID/);
  }
  assert.equal(valid({...base,recommended_level:3000,enemy_levels:[300000]}),false);
  assert.equal(valid({...base,waves:[[10]],growth:"full"}),false);
  assert.equal(valid({...request,growth:"other"}),false);
  assert.equal(valid({...request,enemy_level:300000}),false);
  for (const [enemyLevel,full] of [["1",false],["65285",false],["65286",true],["1000000",true]] as const) {
    const req = encounterRequest({...draft,enemyLevel,growth:"full"},2,4,catalog);
    assert.ok(req?.waves);
    assert.equal(req.growth, full ? "full" : undefined);
    assert.ok(valid(req));
  }
  assert.equal(growthInput("1","full"),undefined);
  assert.equal(growthInput("760","native"),1010);
  assert.equal(growthInput("65285","native"),65535);
  assert.equal(growthInput("65286","native"),0);
  assert.equal(growthInput("65286","full"),65536);
  assert.equal(growthInput("300000","native"),38106);
  assert.equal(growthInput("300000","full"),300250);
});

test("per-occurrence levels follow repeated keys through edits without modifying prior history", () => {
  const draft = challenge();
  const original = draft.formation!;
  const choose = (f: Formation, row: number, slot: number) => compose(f,{type:"focus",row,slot},catalog)!;
  const edit = (f: Formation, text: string) => compose(f,{type:"slot-level",text},catalog)!;
  const levels = (formation: Formation, enemyLevel = "") => {
    const req = encounterRequest({...draft,formation,enemyLevel},2,4,catalog);
    assert.ok(req?.waves);
    return req.enemy_levels;
  };
  const selected = edit(choose(original,0,1),"300000");
  assert.deepEqual(levels(selected),[null,300000,null]);
  assert.ok(valid(encounterRequest({...draft,formation:selected},2,4,catalog)));
  assert.deepEqual(levels(selected,"3000"),[3000,300000,3000]);
  assert.deepEqual(levels(compose(selected,{type:"place",key:10},catalog)!),[null,300000,null]);
  const later = compose(selected,{type:"later"},catalog)!;
  assert.deepEqual(levels(later),[null,null,300000]);
  const cloned = compose(later,{type:"duplicate"},catalog)!;
  assert.deepEqual(levels(cloned),[null,null,300000,null,300000]);
  const changed = edit(choose(cloned,2,1),"1");
  assert.deepEqual(levels(changed),[null,null,300000,null,1]);
  assert.deepEqual(levels(compose(changed,{type:"remove-slot"},catalog)!),[null,null,300000,null]);
  assert.deepEqual(levels(compose(changed,{type:"remove-wave"},catalog)!),[null,null,300000]);
  assert.deepEqual(levels(compose(changed,{type:"add-slot"},catalog)!),[null,null,300000,null,1,1]);
  assert.deepEqual(levels(compose(changed,{type:"new-wave"},catalog)!),[null,null,300000,null,1,1]);
  assert.deepEqual(levels(compose(changed,{type:"duel"},catalog)!),[1]);
  assert.deepEqual(levels(compose(selected,{type:"fill"},catalog)!),Array(25).fill(300000));
  assert.equal(levels(compose(selected,{type:"replace",waves:[[10]]},catalog)!),undefined);
  assert.equal(levels(compose(selected,{type:"clear-levels"},catalog)!),undefined);
  assert.equal(levels(edit(selected,"")),undefined);
  assert.equal(levels(original),undefined);
  assert.deepEqual(levels(selected),[null,300000,null]);
  assert.throws(()=>levels(edit(selected,"3e5")),/INVALID/);
  assert.throws(()=>levels({...selected,levels:[["",""]]}),/INVALID/);
  assert.throws(()=>levels({...selected,levels:[[""],[""]]}),/INVALID/);
});

test("rank-only profiles cannot leave a hidden enemy or Wraith override behind", () => {
  const draft:ChallengeDraft = {...challenge(),scope:"level",enemyLevel:"300000",growth:"full",spawnInterval:180,skipWait:true,allWraith:true};
  for (const [ng,difficulty] of [[1,1],[2,2],[3,3],[4,4],[5,4]]) {
    for (const level of [challengeLevels.minimum,2351,3000,challengeLevels.maximum]) {
      const request=encounterRequest({...draft,level:String(level)},1,ng,catalog);
      assert.deepEqual(request,{version:1,revision:1,difficulty,recommended_level:level});
      assert.ok(valid(request));
    }
  }
  for (const level of [""," 2351","2349","3951","2350.5","3e3","NaN","-2351"]) {
    assert.equal(validLevel(level),false);
    assert.throws(()=>encounterRequest({...draft,level},1,1,catalog),/INVALID/);
  }
  assert.throws(()=>encounterRequest({...draft,scope:"empty"},1,1,catalog),/INVALID/);
  assert.throws(()=>encounterRequest(draft,3,1,catalog),/UNSUPPORTED/);
  assert.throws(()=>encounterRequest(draft,1,6,catalog),/INVALID/);
  assert.throws(()=>encounterRequest(draft,1,1,new Map()),/UNSUPPORTED/);
  assert.throws(()=>encounterRequest(challenge(),1,1,new Map([[10,makeEnemy(10,"高手")]])),/INVALID/);
});

test("wire rejects extra controls, unsupported revisions, empty groups and overflows", () => {
  const ok = {...base,waves:[[10,10],[20]]};
  for (const value of [base,{...base,recommended_level:2350,all_wraith:false},
    {...ok,spawn_interval:1},{...ok,skip_wait:0},{...base,recommended_level:2600,spawn_interval:0},
    {...ok,version:2},{...ok,revision:3},{...ok,difficulty:5},{...ok,terrain_value:1},{...ok,role:5},
    {...ok,waves:[]},{...ok,waves:[[]]},{...ok,waves:[Array(6).fill(10)]},{...ok,waves:Array(6).fill([10])},
    {...ok,waves:[[0x1_0000_0000]]},{...ok,waves:[[0]]},{...ok,waves:[[1.5]]},
    {...ok,recommended_level:2349},{...ok,recommended_level:3951}])
    assert.equal(valid(value),false,JSON.stringify(value));
});

test("draft shuffles use the selected pool, drain a bag before reuse and keep duplicate names distinct", () => {
  const keys = [...catalog.keys()];
  const lineup = randomLineup(keys,true,()=>0);
  assert.deepEqual(lineup.map(w=>w.length),[1,2,3,4,5]);
  assert.deepEqual(lineup.flat().slice(0,5),[10,20,30,40,10]);
  assert.deepEqual(keys,[10,20,30,40]);
  assert.equal(randomLineup([30],false).flat().filter(k=>k===30).length,25);
  assert.deepEqual(randomLineup([],false),[]);
  const names=enemyLabels(catalog,"en-US");
  assert.equal(names.get(30),"Pair");
  assert.notEqual(names.get(10),names.get(40));
});

test("an inconclusive runtime reply never admits a replacement or a success notice", () => {
  const stopped={override_state:"stopped",pending_remote_calls:0,error:null,safe_to_shutdown:true};
  assert.equal(confirmedOverride(stopped),"stopped");
  for (const state of ["armed_no_hit","applied_hit"])
    assert.equal(confirmedOverride({...stopped,safe_to_shutdown:false,override_state:state}),state);
  for (const value of [undefined,null,{},false,{...stopped,error:"cached"},{...stopped,pending_remote_calls:1},
    {...stopped,safe_to_shutdown:false},{...stopped,override_state:"unknown"},{...stopped,error:undefined}])
    assert.throws(()=>confirmedOverride(value));
});
