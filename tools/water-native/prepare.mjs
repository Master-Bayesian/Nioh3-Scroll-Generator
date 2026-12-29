// Offline extraction only. Never export names, raw records, serials, filenames or account IDs.
import assert from "node:assert/strict";
import {readFile, writeFile, mkdir} from "node:fs/promises";
import {join, resolve} from "node:path";

const [out, retained, projection] = process.argv.slice(2);
const phases = ["singles", "gpu", "local", "cross"];
const pos = [0,1,2,3,4,5,6,7,8,9,10,22,23];
const sum = a => a.reduce((x,y) => x+y,0);
const read = async path => JSON.parse(await readFile(path,"utf8"));
const lines = async path => (await readFile(path,"utf8")).trim().split(/\r?\n/);
const write = (name,rows) => writeFile(join(out,name+".csv"),rows.map(r=>r.join(",")).join("\n")+"\n");
await mkdir(out,{recursive:true});

async function owned() {
  const meta = await read(join(retained,"inventory.json"));
  const water = await read(projection);
  assert.deepEqual(water.current,meta.active);
  for (const [slot,ids] of Object.entries(meta.pools)) {
    const bit=pos.indexOf(+slot);
    assert(bit>=0);
    const projected = water.rows.flatMap((r,i)=> r.mask & (1<<bit) ? [i] : []);
    assert.deepEqual(projected,ids);
    for(const i of ids) assert.equal(water.rows[i].item,meta.rows[i].id);
  }
  const data=[], seen=new Set(), retries=new Set();
  let refused=0;
  for (const [phase,label] of phases.entries()) {
    const rows=[];
    for(const line of await lines(join(retained,label+".jsonl"))) {
      const x=JSON.parse(line), refs=x.refs;
      assert.equal(refs.length,30);
      for (const [i,r] of refs.entries()) {
        if (!pos.includes(i)) assert.equal(r,meta.active[i]);
        else if (r!==null) assert(meta.pools[i].includes(r));
        else assert.equal(meta.base[i],null);
      }
      for (const page of [refs.slice(0,11),refs.slice(22)]) {
        const live=page.filter(x=>x!==null);
        assert.equal(new Set(live).size,live.length);
      }
      const key=refs.join("/");
      if(x.error) {
        assert(!seen.has(key));
        retries.add(key);
        refused++;
        continue;
      }
      assert(!seen.has(key),"duplicate full selection across training and evaluation");
      seen.add(key);
      retries.delete(key);
      assert(x.damage.every(v=>Number.isSafeInteger(v)&&v>=0));
      assert.equal(x.hits,x.damage.length);
      assert.equal(x.damage.length,2*x.steps.length);
      assert.equal(x.steps.at(-1)[0],9);
      assert.equal(x.first,x.damage[0]);
      assert.equal(x.six,sum(x.damage.slice(0,6)));
      assert.equal(x.total,sum(x.damage));
      const values=pos.map(s=>refs[s]);
      rows.push({values,total:x.total,base:key===meta.base.join("/")});
    }
    rows.sort((a,b)=>Number(b.base)-Number(a.base)||a.values.join("/").localeCompare(b.values.join("/"),"en"));
    if(phase===0) assert(rows[0].base);
    for(const entry of rows) data.push([phase,entry.values,entry.total]);
  }
  assert.equal(retries.size,0,"unrecovered error cannot be assigned a score");
  // New category labels in deterministic first-use order. Shared across paired slots.
  const codes=new Map([[null,0]]);
  const anonymize=v=>{if(!codes.has(v))codes.set(v,codes.size);return codes.get(v);};
  await write("owned",data.map(([s,x,y])=>[s,...x.map(anonymize),y]));
  console.log({accepted:seen.size,refused,unresolved:retries.size});
}

async function publicControls() {
  const source=resolve("test_fixtures/pc30101_combat/optimizer-answers.csv");
  const [header,...body]=await lines(source);
  assert.equal(body.length,384);
  const names=header.split(",");
  for (const prefix of ["","control_"]) {
    const cases=new Set();
    const rows=body.map(line=>{
      const raw=line.split(",");
      const at=key=>raw[names.indexOf(key)];
      const a=+at("allocation"), mask=+at("mask"), pair=+at("pair");
      const values=[a,...Array.from({length:5},(_,i)=>mask>>i&1),pair];
      const key=values.join("/");
      assert(!cases.has(key));
      cases.add(key);
      const hits=at(prefix+"damage").split(" ").map(Number);
      assert.equal(hits.length,+at(prefix+"contacts"));
      assert.equal(sum(hits),+at(prefix+"total"));
      const fold=(mask^(mask>>2)^(mask>>4))&3;
      return [fold,...values,sum(hits)];
    });
    await write(prefix ? "control" : "main",rows);
  }
}
await publicControls();
if(retained && projection) await owned();
