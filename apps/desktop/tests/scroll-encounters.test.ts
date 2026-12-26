import assert from "node:assert/strict";
import { test } from "node:test";
import { Ajv } from "ajv";
import type { EncounterEnemy } from "../../tauri/pc30001-data";
import {
  challengeLevels, compose, confirmedOverride, encounterRequest, enemyLabels, initialChallenge, scopes,
  randomLineup, validLevel, validWaves, type ChallengeDraft, type Formation,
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

test("rank-only profiles cannot leave a hidden enemy or Wraith override behind", () => {
  const draft:ChallengeDraft = {...challenge(),scope:"level",spawnInterval:180,skipWait:true,allWraith:true};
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
