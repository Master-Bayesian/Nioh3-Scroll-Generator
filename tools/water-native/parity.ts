// Differential check against the original TypeScript set/float evaluator.
// Inputs use synthetic records. No inventory, keys or game installation needed.
import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import {readFileSync,writeFileSync} from "node:fs";
import {createScorer, goals, positions, search, type Result} from "../../apps/workshop/water-search";
import type {WaterItem,WaterPool,WaterReport} from "../../packages/contracts/loadout";
import tables from "../../apps/workshop/set-bonuses.json";
import membership from "../../apps/workshop/item-sets.json";

const groups=[0xaf2c,0xeb7a,0x30a6,0xbe59,0x0fb2,0x0bf9,0x5592,0x4298,0xe947];
const markers=Object.entries(tables.sets).filter(([,s])=>s.tiers.some(t=>groups.includes(t.reward_group_id)))
  .map(([k,s])=>({id:+k,fixed:s.kind==="set",ids:Object.entries(membership.items).filter(([,m])=>m===+k).map(([v])=>+v)}));
const initial=24112026;
let seed=initial;
const draw=(n:number)=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return Math.floor((seed/4294967296)*n);};
const from=<T,>(a:T[])=>a[draw(a.length)];
function make(i:number):WaterPool {
  const rows:WaterItem[]=[];
  const current:(number|null)[]=Array(30).fill(null);
  const favored=markers[i%markers.length];
  function add(mask:number){
    const m=draw(4) ? favored : from(markers);
    const v:WaterItem={item:42,level:from([20,180,190,200,215]),plus:draw(52),mask,enhanced:!!draw(2),lines:[]};
    if (draw(5) && m.ids.length+Number(!m.fixed)>0) {
      if(m.fixed)v.item=from(m.ids);
      if(!draw(8))v.lines.push({id:from(markers).id,group:0,value:0});
      v.lines.push({id:m.id,group:0,value:0});
    }
    if(!draw(9))v.lines.push({id:from([39430,21460,12]),group:0x38ba,value:0});
    for(let j=draw(4);j>0;j--){
      const value=i%12===0 ? 1000+draw(200) : i%7===0 ? draw(950) : from([0,0,1,6,25,30,55,99]);
      v.lines.push({id:0,group:from(groups),value});
    }
    rows.push(v);return rows.length-1;
  }
  const counts=[1+draw(2),draw(2),...Array.from({length:6},()=>1+draw(2)),draw(4),draw(3),draw(5)];
  const groupsByPosition=[3,1,4,8,16,32,64,128,768,1024,6144];
  for(const [f,n] of counts.entries())for(let j=0;j<n;j++)add(groupsByPosition[f]);
  const used=new Set<number>();
  for(const [bit,s] of positions.entries()){
    const ids=rows.flatMap((r,id)=>(r.mask&(1<<bit))&&!used.has(id)?[id]:[]);
    if(ids.length && draw(3)){const id=from(ids);current[s]=id;used.add(id);}
  }
  for(const s of [11,12,13,14,15,16,17,18,19,20,21,24,25,26,27,28,29]){
    if(!draw(3))current[s]=add(0);
  }
  return {current,rows,held:rows.length,scrolls:0};
}
function rank(x:Result,g:number){
  const b=x.arts+x.melee, balance=(1000+b)/x.factor;
  return [[balance,b,-x.factor][g],balance,x.reinforcement,-x.changes,x.levels,...positions.map(s=>-(1+(x.picks[s]??-1)))];
}
function better(a:Result,b:Result,g:number){
  const left=rank(a,g),right=rank(b,g);
  for(const [i,x] of left.entries())if(x!==right[i])return x>right[i];
  return false;
}
function brute(p:WaterPool){
  const choices=positions.map((_,b)=>p.rows.flatMap((item,id)=>item.mask & 1<<b ? [id]:[]));
  const score=createScorer(p).score;
  const hands=new Map<number,{count:number,top:Result[]}>();
  const picks=p.current.slice();
  const used=new Set(p.current.slice(24));
  let leaves=0;
  const order=[1,0,2,3,4,5,6,7,8,9,10,11,12];
  function visit(i:number) {
    if(i===order.length){
      for (const b of [8,11])if(choices[b].length===1 && picks[positions[b]]===null && picks[positions[b+1]]===null)return;
      leaves++;
      const value=score(picks.slice());
      const sword=picks[1]!;
      const h=hands.get(sword)??{count:0,top:[] as Result[]};
      h.count++;
      for(let g=0;g<3;g++) if(!h.top[g]||better(value,h.top[g],g))h.top[g]=value;
      hands.set(sword,h);
      return;
    }
    const b=order[i],s=positions[b];
    const ids=choices[b].filter(id=>!used.has(id));
    if(!ids.length||((b===8||b===11)&&choices[b].length===1)){picks[s]=null; visit(i+1);}
    for(const id of ids){picks[s]=id;used.add(id);visit(i+1);used.delete(id);}
  }
  visit(0);
  return {leaves,hands};
}
// Retain actual slot conflicts and set gates in deterministic inventory cuts.
function cuts(folder:string):WaterPool[]{
  const input:WaterPool=JSON.parse(readFileSync(folder+"/pool.json","utf8"));
  const fixture:{report:WaterReport;reference:number}=JSON.parse(readFileSync(folder+"/expected.json","utf8"));
  const result:WaterPool[]=[];
  const hands=fixture.report.hands;
  const held=hands.find(h=>h.weapon===fixture.reference)!;
  for (let index=0;index<6;index++) {
    const keep=new Set(held.goals[index%3].picks.filter(id=>id!==null));
    const count=(i:number)=>[...keep].filter(id=>input.rows[id].mask&(1<<i)).length;
    for(const i of [1,0,2,3,4,5,6,7,8,10,11]){
      const maximum=[3,2,2,3,3,3,3,3,3,0,2,3][i];
      const remaining=input.rows.flatMap((r,id)=>(r.mask&(1<<i))&&!keep.has(id)&&(i!==0||r.mask===1)?[id]:[]);
      while(count(i)<maximum){
        assert(remaining.length>0);
        const j=draw(remaining.length);
        keep.add(remaining[j]);remaining.splice(j,1);
      }
    }
    const rows=input.rows.map((r,i)=>keep.has(i)?r:{...r,mask:0});
    result.push({current:input.current,rows,held:rows.length,scrolls:0});
  }
  return result;
}
async function main(){
  const [path,output,n,folder]=process.argv.slice(2);
  const samples=Number(n??384);
  assert(Number.isSafeInteger(samples)&&samples>0&&samples<=4096);
  const cases=Array.from({length:samples},(_,i)=>make(i));
  if(folder)cases.push(...cuts(folder));
  const processResult=spawnSync(path,[],{input:JSON.stringify(cases),encoding:"utf8",maxBuffer:128*1024*1024,windowsHide:true});
  assert.equal(processResult.status,0,processResult.stderr??String(processResult.error));
  const reports:WaterReport[]=JSON.parse(processResult.stdout);
  assert.equal(reports.length,cases.length);
  const projectedCuts:number[]=[];
  let assignments=0,witnesses=0,finals=0,largest=0;
  for(const [i,p] of cases.entries()){
    const report=reports[i];
    const {leaves,hands}=brute(p);
    assignments+=leaves;
    if(i>=samples)projectedCuts.push(leaves);
    finals+=report.evaluated;
    largest=Math.max(largest,leaves);
    assert.equal(report.covered,String(leaves),"coverage "+i);
    assert.equal(hands.size,report.hands.length);
    for(const h of report.hands){
      const truth=hands.get(h.weapon)!;
      assert.equal(h.count,String(truth.count));
      for(const [g,x] of h.goals.entries()){
        const top=truth.top[g];
        const tag="case "+i+" hand "+h.weapon+" goal "+g;
        assert.equal(x.bonus,top.arts+top.melee,tag);
        assert.equal(x.factor_bits,new Uint32Array(new Float32Array([top.factor]).buffer)[0],tag);
        assert.deepEqual(x.picks,positions.map(s=>top.picks[s]),tag);
        witnesses++;
      }
    }
    const actual=await search({...p,native:{mode:"complete",report}},null,()=>false);
    assert(actual);
    for(const [g,goal] of goals.entries()){
      const winner=actual.choices[goal];
      for(const {top} of hands.values())assert(!better(top[g],winner,g)||rank(top[g],g).slice(0,5).every((v,k)=>v===rank(winner,g)[k]));
    }
  }
  const result={seed:initial,samples,projectedCuts,assignments,largest,witnesses,finals,disagreements:0};
  writeFileSync(output,JSON.stringify(result,null,2)+"\n");
  console.log(result);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
