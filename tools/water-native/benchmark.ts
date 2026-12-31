import {readFileSync as read,writeFileSync as write} from "node:fs";
import assert from "node:assert/strict";
import {join} from "node:path";
import {search,goals,positions,type Result} from "../../apps/workshop/water-search";
import type {WaterReport,WaterPool} from "../../packages/contracts/loadout";

async function bench(){
  const [folder,output,repetitions] = process.argv.slice(2);
  const readJson=(key:string)=>JSON.parse(read(join(folder,key+".json"),"utf8"));
  const data:WaterPool=readJson("pool");
  const fixture:{reference:number;report:WaterReport}=readJson("expected");
  const n=Number(repetitions??11);
  assert(Number.isSafeInteger(n)&&n>=3&&n<=51);
  const modes=[null,fixture.reference];
  const rank=(r:Result,g:number)=>{
    const b=r.arts+r.melee;
    return [(1000+b)/r.factor,b,-r.factor][g];
  };
  const measure=async(p:WaterPool,lock:number|null,reps:number)=>{
    const times:number[]=[];
    const trials:object[]=[];
    let winners:Result[]=[];
    let events=0;
    for(let i=0;i<=reps;i++){
      const t=performance.now();
      const r=await search(p,lock,()=>false);
      const elapsed=(performance.now()-t)*1000;
      assert(r);
      const result=goals.map(g=>r.choices[g]);
      if(i===0){winners=result;events=r.evaluations;}
      else {
        assert.deepEqual(result,winners);
        times.push(elapsed);
      }
    }
    const ordered=times.slice().sort((a,b)=>a-b);
    for(const [g,r] of winners.entries()){
      trials.push({picks:positions.map(s=>r.picks[s]),bonus:r.arts+r.melee,cost:r.factor,rank:rank(r,g)});
    }
    return {hot_us:times,events,median_us:ordered[Math.floor(reps/2)],p95_us:ordered[Math.ceil(reps*.95)-1],trials};
  };
  const reports=[];
  for(const lock of modes){
    const fallback=await measure(data,lock,n);
    const verify=await measure({...data,native:{mode:"complete",report:fixture.report}},lock,n);
    for(let j=0;j<3;j++)assert((verify.trials[j] as {rank:number}).rank >= (fallback.trials[j] as {rank:number}).rank);
    console.log(lock===null?"free":"locked", "fallback events",fallback.events,"median_us",fallback.median_us,"check_us",verify.median_us);
    reports.push({locked:lock!==null,fallback,verify});
  }
  write(output,JSON.stringify(reports,null,2));
}
bench().catch(e=>{console.error(e);process.exitCode=1;});
