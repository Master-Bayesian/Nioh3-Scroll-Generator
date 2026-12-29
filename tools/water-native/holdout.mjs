// Pre-register the unscored one-item neighbors of one previously verified result.
import {readFile,writeFile,mkdir,copyFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
const [source,privatePath,history,out] = process.argv.slice(2);
const pos=[0,1,2,3,4,5,6,7,8,9,10,22,23];
const data=async p=>JSON.parse(await readFile(p,"utf8"));
const lines=async p=>(await readFile(p,"utf8")).trim().split(/\r?\n/);
const meta=await data(join(source,"inventory.json"));
const selected=await data(join(privatePath,"selected.json"));
const labels=(await lines(join(privatePath,"selected.jsonl"))).map(JSON.parse);
const known=new Set(Object.values(selected).map(x=>x.join("/")));
const historic=(await lines(join(history,"owned.csv"))).map(r=>r.split(",").map(Number));
const upto=labels.filter(x=>x.flags.slice(2).every(v=>v===0)).sort((a,b)=>b.total-a.total)[0];
const seed=upto.refs;
assert.equal(upto.total,181547);
const codes=new Map([[null,0]]);
const ordinal=v=>{if(!codes.has(v))codes.set(v,codes.size);return codes.get(v);};
let n=0;
for (const [phase,label] of ["singles","gpu","local","cross"].entries()) {
  let records=(await lines(join(source,label+".jsonl"))).map(JSON.parse).filter(r=>!r.error);
  const positions=x=>pos.map(i=>x.refs[i]);
  const base=x=>x.refs.join("/")===meta.base.join("/");
  records.sort((x,y)=>Number(base(y))-Number(base(x))||positions(x).join("/").localeCompare(positions(y).join("/"),"en"));
  for (const x of records) {
    known.add(x.refs.join("/"));
    assert.deepEqual(historic[n++],[phase,...positions(x).map(ordinal),x.total]);
  }
}
assert.equal(n,3092);
const jobs={}, tests=[], bySlot=[];
for(const slot of pos){
    let accepted=0;
    for(const id of meta.pools[slot]){
        const picks=seed.slice();picks[slot]=id;
        const page=slot<11?picks.slice(0,11):picks.slice(22);
        if(new Set(page).size!==page.length||known.has(picks.join("/")))continue;
        assert.equal(picks.filter((v,i)=>seed[i]!==v).length,1);
        jobs[tests.length]=picks;
        tests.push([4,...pos.map(i=>ordinal(picks[i])),0]);
        known.add(picks.join("/"));
        accepted++;
    }
    bySlot.push(accepted);
}
await mkdir(out,{recursive:false});
for(const k of ["main","control"])await copyFile(join(history,k+".csv"),join(out,k+".csv"));
await writeFile(join(out,"owned.csv"),[...historic,...tests].map(r=>r.join(",")).join("\n")+"\n");
await writeFile(join(out,"protocol.json"),JSON.stringify({stage:4,scope:"All previously unseen one-item replacements of the highest verified total from the 45 modifier witnesses. Keep every other slot, reject collisions. No filtering on score.",historicalRows:n,seed:pos.map(i=>ordinal(seed[i])),seedTotal:upto.total,slotCounts:bySlot,tests:tests.length,unmeasured:0,models:["ItemDelta","Additive","Pair","Gaussian"],ridge:0.01,rho:0.75,budgets:[1,8,32],ties:"ascending lexicographic category IDs",exclusions:"Do not recommend a result with incomplete event coverage. Report separately if affected."},null,2));
await writeFile(join(privatePath,"exchange.json"),JSON.stringify(jobs),{flag:"wx"});
console.log({n,bySlot,test:tests.length});
