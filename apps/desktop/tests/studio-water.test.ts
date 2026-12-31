import { strict as assert } from "node:assert";
import { test } from "node:test";
import { substitutionOptions } from "../../workshop/water-substitutions";
import { contacts, createScorer, modifiers, search, positions, goals } from "../../workshop/water-search";
import type { WaterItem, WaterPool } from "../../../packages/contracts/loadout";

test("Ordinary paid Water Sword reproduces the four PC 3.1.1.0 reference contact counts", () => {
  for (const [melee, arts, expected] of [[0,0,36],[125,0,40],[0,50,38],[125,50,44]]) {
    const {factor} = modifiers(new Map([[0x30a6,melee],[0x0bf9,arts],[0x0fb2,36]]));
    assert.equal(contacts(factor),expected);
  }
  assert.equal(modifiers(new Map([[0x0bf9,990]])).factor,Math.fround(0.1));
});

function fixture() {
  const row = (mask: number, group=0, value=0): WaterItem => ({
    mask, item:42, level:190, plus:80, enhanced:false, lines:[{id:42,group,value}],
  });
  const pool: WaterPool = {
    held:8, scrolls:0, current:Array(30).fill(null),
    rows:[row(3,0xaf2c,100),row(3,0x0bf9,180),row(1,0xaf2c,900),row(6144,0xaf2c,400),
      row(6144,0xaf2c,20),row(6144),row(768,0xeb7a,60),row(768)],
  };
  pool.current[0]=0;
  pool.current[11]=2;
  pool.current[24]=3;
  return pool;
}
function hand(pool:WaterPool,weapon:number,picks:WaterPool["current"],count:string) {
  const row=createScorer(pool).score(picks);
  const witness={picks:positions.map(i=>picks[i]),bonus:row.arts+row.melee,
    factor_bits:new Uint32Array(new Float32Array([row.factor]).buffer)[0]};
  return {weapon,count,goals:[witness,witness,witness] as [typeof witness,typeof witness,typeof witness]};
}
test("Fixed page, reserved Yin, hand normalization, stowed weapon and resolved item identity", async () => {
  const pool = fixture();
  // Each held row has two stowed choices and two orders per pair.
  pool.native={mode:"complete",report:{covered:"16",evaluated:2,extensions:1,peak:1,
    hands:[0,1].map(weapon=>{
      const picks=pool.current.slice();
      picks[0]=2;picks[1]=weapon;picks[8]=6;picks[9]=7;picks[22]=4;picks[23]=5;
      return hand(pool,weapon,picks,"8");
    })}};
  const before = structuredClone(pool);
  const result = await search(pool,null,()=>false);
  assert(result);
  assert.equal(result.hand,0);
  assert.equal(result.choices.伤害词条优先.picks[1],0);
  assert.equal(result.choices.节省精力优先.picks[1],1);
  assert.equal(result.choices.伤害词条优先.arts,520);
  for (const goal of goals) {
    const recommendation = result.choices[goal];
    const damage = result.choices.伤害词条优先;
    assert(result.choices.节省精力优先.factor <= recommendation.factor);
    assert(damage.arts + damage.melee >= recommendation.arts + recommendation.melee);
    const picks: WaterPool['current'] = result.choices[goal].picks;
    const chosen: number[] = positions.map(pos => picks[pos]).filter(id=>id!==null);
    assert.equal(new Set(chosen).size,chosen.length);
    assert(!chosen.includes(3));
    assert.deepEqual(picks.slice(24),pool.current.slice(24));
    assert.deepEqual(picks.slice(11,22),pool.current.slice(11,22));
  }
  assert.deepEqual(pool,before);
  assert.equal((await search(pool,0,()=>false))?.choices.节省精力优先.picks[1],0);
  assert.equal(await search(pool,null,()=>true),null);
  await assert.rejects(search(pool,2,()=>false),/NO_DUAL/);
});

test("A native result requires correct occupancy, count and independent score reproduction", async () => {
  const p=fixture();
  p.rows=p.rows.slice(0,1);
  p.current.fill(null);
  p.current[1]=0;
  const witness={picks:positions.map(s=>p.current[s]),bonus:100,factor_bits:0x3f800000};
  const valid=()=>({
    covered:"1",evaluated:1,extensions:1,peak:1,
    hands:[{weapon:0,count:"1",goals:[witness,witness,witness] as [typeof witness,typeof witness,typeof witness]}],
  });
  const run=(report:ReturnType<typeof valid>)=>search({...p,native:{mode:"complete",report}},null,()=>false);
  const ok=await run(valid());
  assert(ok);
  assert.equal(ok.covered,"1");
  assert.deepEqual(ok.choices.均衡.picks,p.current);
  for(const mutation of [
    {bonus:101},{factor_bits:0x3f800001},{picks:positions.map(()=>0)},{picks:[]},
  ]){
    const report=valid();
    report.hands[0].goals[0]={...witness,...mutation};
    await assert.rejects(run(report), /INVALID_WATER_RESULT/);
  }
  await assert.rejects(run({...valid(),covered:"2"}), /INVALID_WATER_RESULT/);
  await assert.rejects(run({...valid(),hands:[]}), /INVALID_WATER_RESULT/);
  await assert.rejects(search({...p,native:{mode:"no_dual"}},null,()=>false),/INVALID_WATER_RESULT/);
  assert.equal(await search({...p,native:{mode:"complete",report:valid()}},null,()=>true),null);
  await assert.rejects(search({...p,native:{mode:"bounded"}},null,()=>false),/INCOMPLETE_WATER_PROOF/);
  await assert.rejects(search(p,null,()=>false),/INCOMPLETE_WATER_PROOF/);
});

test("Same-score swaps preserve the held hand, item occupancy and all three visible modifiers", () => {
  const row=(mask:number,group=0,value=0):WaterItem=>({
    mask,item:42,level:185,plus:24,enhanced:false,lines:[{id:0,group,value}],
  });
  const current:WaterPool["current"]=Array(30).fill(null);
  current[0]=0;current[1]=1;current[5]=3;current[22]=7;current[23]=8;current[24]=9;
  const pool:WaterPool={held:11,scrolls:0,current,rows:[
    row(1),row(3),row(3),row(32,0xaf2c,150),row(32,0xaf2c,150),
    row(32,0xeb7a,150),row(32,0x0bf9,1),row(6144),row(6144),row(6144),row(6144),
  ]};
  const before=structuredClone(pool);
  const initial=createScorer(pool).score(current.slice());
  const options=substitutionOptions(pool,initial);
  assert.deepEqual(options.forSlot(0),[2]);
  assert.deepEqual(options.forSlot(1),[]);
  assert.deepEqual(options.forSlot(5),[4]);
  assert.deepEqual(options.forSlot(22),[10]);
  assert.deepEqual(options.forSlot(23),[10]);
  assert.equal(options.count,4);
  for (const [slot,id] of [[1,2],[0,1],[0,3],[5,5],[5,6],[22,8],[23,9],[24,10],[-1,1],[11,1],[5,99]]) {
    assert.equal(options.select(slot,id).kind,"unavailable");
  }
  const first=options.select(5,4);
  assert(first.kind==="available");
  const disposable = options.select(5,4);
  assert(disposable.kind === "available");
  disposable.value.picks[5] = -1;
  assert.deepEqual(options.select(5,4), first);
  assert.equal(first.value.picks[5],4);
  const second=substitutionOptions(pool,first.value).select(23,10);
  assert(second.kind==="available");
  const again=substitutionOptions(pool,second.value);
  assert.deepEqual(again.forSlot(5),[3]);
  assert.deepEqual(again.forSlot(22),[8]);
  assert.equal(again.select(22,10).kind,"unavailable");
  const chosen=current.slice();chosen[5]=4;chosen[23]=10;
  assert.deepEqual(second.value.picks,chosen);
  assert.equal(second.value.changes,2);
  assert.deepEqual(initial.picks,current);
  assert.deepEqual(pool,before);
});

test("A single eligible accessory cannot be duplicated into the other empty slot", () => {
  const pool=fixture();
  pool.rows=pool.rows.slice(0,7);
  pool.current[1]=1;
  pool.current[22]=4;pool.current[23]=5;pool.current[8]=6;
  const initial=createScorer(pool).score(pool.current.slice());
  const options=substitutionOptions(pool,initial);
  assert.deepEqual(options.forSlot(8),[]);
  assert.deepEqual(options.forSlot(9),[]);
  assert.equal(options.select(9,6).kind,"unavailable");
});

test("Five Susano equipment markers, a scroll and one discount activate Core once", () => {
  const pool=fixture();
  pool.current.fill(null);
  pool.rows=[];
  for (const [index,mask] of [1,3,4,768,768,1024].entries()){
    const lines=[{id:0xce68,group:0xa953,value:0}];
    if(index===3)lines.unshift({id:0x53d4,group:0x38ba,value:1});
    pool.rows.push({item:100+index,level:190,plus:0,enhanced:false,mask,lines});
    pool.current[[0,1,2,8,9,10][index]]=index;
  }
  const equipped=createScorer(pool).score(pool.current).sets;
  assert.equal(equipped.length,1);
  assert.equal(equipped[0].total,6);
  assert.equal(equipped[0].displayCount,7);
  assert.deepEqual(equipped[0].rewards.filter(t=>t.reward_group_id===0xe2cd).map(t=>t.value),[200]);
  pool.current[10]=null;
  const removed=createScorer(pool).score(pool.current).sets[0];
  assert.equal(removed.total,5);
  assert.equal(removed.rewards.some(t=>t.reward_group_id===0xe2cd),false);
});

test("A scroll moves the qualifying grace ahead of a loose modifier", async () => {
  const pool=fixture();
  pool.current.fill(null);
  const marked=(mask:number):WaterItem=>({mask,item:1,level:190,plus:0,enhanced:false,
    lines:[{id:0xedde,group:0,value:0}]});
  const spare=marked(1024);
  spare.lines=[{id:9876,group:0xaf2c,value:99}];
  pool.rows=[marked(3),marked(8),marked(1024),spare];
  pool.rows[1].lines.push({id:39430,group:0x38ba,value:1});
  const picks=pool.current.slice();picks[1]=0;picks[3]=1;picks[10]=2;
  pool.native={mode:"complete",report:{covered:"2",evaluated:2,extensions:1,peak:1,hands:[hand(pool,0,picks,"2")]}};
  const answer=await search(pool,null,()=>false);
  assert(answer);
  assert.equal(answer.choices.伤害词条优先.arts,100);
  assert.equal(answer.choices.伤害词条优先.picks[10],2);
});
