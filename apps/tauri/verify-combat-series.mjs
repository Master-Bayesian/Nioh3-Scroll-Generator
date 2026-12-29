// Exercise the shipped worker through actual controls. Private inputs
// and physical row IDs stay in the isolated profile.
import assert from "node:assert/strict";
const labels={best:"best",minimal:"minimal",same_gear:"page",same_cores:"cores",same_sets:"sets"};
const best=r=>r.recipes[r.goals[0].best];
export function proof(r){
  const p=r.proof;
  assert.equal(p.method,"mask_dp_v1");
  assert.equal(r.coverage,"exact");
  assert.ok(p.diagrams>0&&p.nodes>=p.diagrams&&BigInt(p.branches)>=BigInt(p.diagrams));
  assert.equal(BigInt(p.scored)+BigInt(p.pruned)+BigInt(p.equivalent)+BigInt(p.dominated),BigInt(r.volume));
  assert.ok(BigInt(r.volume)>0n);
  assert.deepEqual(r.goals.map(x=>x.goal),["opening"]);
  for(const x of r.recipes){
    assert.equal(x.phases.length,0);
    assert.equal(x.total,x.six);
    assert.equal(x.total,x.split.reduce((n,[a,b])=>n+a+b,0));
    assert.ok(x.hits>=1&&x.hits<=6);
    assert.deepEqual(x.gear.slice(24),r.recipes[r.base].gear.slice(24));
    const other=r.style===0?11:0;
    assert.deepEqual(x.gear.slice(other,other+11),r.recipes[r.base].gear.slice(other,other+11));
  }
}
function replay(x,control,label){
  const p=control.picks.find(q=>q.label===label);
  assert.ok(p,label);
  assert.deepEqual(x.gear.map(g=>g?.row??null),p.refs,label+" all 30 physical rows");
  assert.deepEqual(x.split.map(([a,b])=>[a,b]),p.split,label+" physical and elemental integers");
  for(const k of ["hand","hp","defense","agility","ki","total","hits","first","six","window","changes","weight","capacity"]){
    assert.equal(x[k],p[k],label+" "+k);
  }
  assert.equal(x.attack,p.atk);
  assert.equal(x.reduction,p.reduced);
  const tiers=x.sets.filter(s=>!s.foreign).flatMap(s=>s.tiers.map(t=>[t.count,t.group,t.without?.total]));
  assert.deepEqual(tiers.sort(),p.tiers.map(([,n,k],i)=>[n,k,p.without[i]]).sort(),label+" marginal tier replays");
}
function match(r,c){
  proof(r);
  assert.equal(r.family,c.f);
  assert.equal(r.route,c.route);
  assert.deepEqual(r.action===null?null:[r.action,r.contact],c.action);
  assert.equal(r.prior,c.prior);
  assert.equal(r.volume,c.count);
  assert.deepEqual(r.slots,c.slots);
  const p=r.proof;
  assert.equal(p.scored,c.proof.leaves);
  assert.equal(p.equivalent,c.proof.equivalent);
  assert.equal(p.dominated,c.proof.dominated);
  assert.equal(p.pruned,c.proof.bounded);
  replay(r.recipes[r.base],c,"base");
  for(const [name,key] of Object.entries(labels)){
    replay(r.recipes[r.goals[0][name]],c,"Opening-"+key);
  }
}
export function summary(r){
  const p=best(r);
  return {family:r.family,route:r.route,action:r.action,contact:r.contact,prior:r.prior,
    base:r.recipes[r.base].total,best:p.total,baseHand:r.hand,hand:p.hand,changes:p.changes,hits:p.hits,
    coverage:r.coverage,volume:r.volume,proof:r.proof,
    tiers:p.sets.filter(s=>!s.foreign).flatMap(s=>s.tiers.map(t=>[t.count,t.group,t.without?.total])),
    alternatives:Object.fromEntries(Object.keys(labels).map(k=>{
      const q=r.recipes[r.goals[0][k]];return [k,[q.total,q.changes]];
    }))};
}

export async function checkExact({report,menu,dialog,calculate,check,screenshot,controls,tester}){
  const family=dialog.locator('select[aria-label="武器种类"]');
  const action=dialog.locator('select[aria-label="动作"]');
  const contact=dialog.locator('select[aria-label="命中点"]');
  const prior=dialog.locator('select[aria-label="起手前不同武技数"]');
  const series=dialog.getByRole("button",{name:"多段招式",exact:true});
  const route=dialog.locator('select[aria-label="选择多段招式"]');
  const select=async(el,n)=>{if(Number(await el.inputValue())!==n)await el.selectOption(String(n));};
  const top=async()=>dialog.locator(".co-main").evaluate(el=>{el.scrollTop=0;});
  report.direct=[];report.fixed=[];report.other=[];
  const test=async(c,bucket)=>{
    const start=Date.now();
    const r=await calculate();
    match(r,c);
    report[bucket].push({...summary(r),ms:Date.now()-start});
    return r;
  };
  for(const [i,c] of controls.slice(0,21).entries()){
    if(i===0&&Number(await family.inputValue())===c.f)await family.selectOption("1");
    await select(family,c.f);
    if(c.action){
      await select(action,c.action[0]);
      await select(contact,c.action[1]);
      const r=await test(c,"direct");
      assert.equal(r.recipes[r.base].hits,1);
      if(c.f===2){
        report.dual=summary(r);
        await top();await screenshot("dual");
        const choices=dialog.locator(".co-choices button");
        for(const [i,key] of Object.keys(labels).entries()){
          await choices.nth(i).click();
          const q=r.recipes[r.goals[0][key]];
          assert.equal(await choices.nth(i).getAttribute("aria-pressed"),"true");
          assert.ok((await dialog.locator(".co-metric strong").innerText()).includes(q.total.toLocaleString("zh-CN")));
          assert.equal(await dialog.locator(".co-gear tbody tr").count(),q.changes);
        }
        await choices.first().click();
        const p=tester?r.recipes[r.base]:best(r);
        const k=tester?0xe2cd:0x87d8;
        const piece=p.sets.find(x=>!x.foreign&&x.tiers.some(y=>y.group===k));
        assert.ok(piece);
        const tier=piece.tiers.find(t=>t.group===k);
        const target=dialog.locator(".co-sets").nth(tester?0:1).locator('[data-set="'+piece.marker+'"]').first();
        await target.locator("summary").click();
        await target.evaluate(el=>el.scrollIntoView({block:"center"}));
        report.activation={count:piece.count,threshold:tier.count,reduced:piece.reduced,total:p.total,without:tier.without.total};
        if(tester){
          check("Active scroll and accessory open a seven-piece tier without inventing a first-hit trigger",
            piece.positions.includes(10)&&piece.count===6&&piece.reduced&&tier.count===7&&tier.without.total===p.total);
          assert.ok((await target.innerText()).includes("多艺真髓"));
        }else{
          check("Owner bonus changes the actual integer packet",tier.without.total<p.total&&tier.count===6);
          assert.ok((await target.innerText()).includes((p.total-tier.without.total).toLocaleString("zh-CN")));
        }
        await screenshot("sets");
        const swaps=dialog.locator(".co-gear");
        await swaps.evaluate(el=>el.scrollIntoView({block:"start"}));
        await screenshot("swaps");
        const coverage=dialog.locator(".co-proof");
        await coverage.locator("summary").click();
        await coverage.evaluate(el=>el.scrollIntoView({block:"center"}));
        assert.ok((await coverage.innerText()).includes(BigInt(r.volume).toLocaleString("zh-CN")));
        await screenshot("proof");
      }
    }else{
      if(await series.getAttribute("aria-pressed")!=="true")await series.click();
      await select(route,c.route);
      const r=await test(c,"fixed");
      assert.equal(r.recipes[r.base].hits,menu.families[c.f].routes.find(s=>s.start===c.route).templates);
      assert.equal(await prior.count(),0);
      if(c.f===9){await top();await screenshot("fixed");}
    }
  }
  check("All 16 families and five fixed sequences match independent command-line replays",
    report.direct.length===16&&report.fixed.length===5);
  await select(family,2);
  await select(action,controls[2].action[0]);await select(contact,controls[2].action[1]);
  await select(prior,9);
  const stacked=await test(controls[21],"other");
  if(tester){
    const base=stacked.recipes[stacked.base];
    const tier=base.sets.filter(x=>!x.foreign).flatMap(s=>s.tiers).find(t=>t.group===0xe2cd);
    check("Explicitly stacked single-hit tier replay",base.total>tier.without.total);
    report.stacked={total:base.total,without:tier.without.total};
  }
  await select(prior,0);
  const cap=dialog.locator('[aria-label="换入强化上限"]');
  const lock=dialog.getByRole("checkbox",{name:"保留对照装备，只补空位"});
  const distinct=dialog.getByRole("checkbox",{name:"换入魂核不与其他座位同种"});
  const freeze=dialog.getByRole("checkbox",{name:"保留两枚阳座魂核"});
  await cap.fill("51");await test(controls[22],"other");
  await lock.check();await distinct.check();
  const restricted=await test(controls[23],"other");
  assert.ok(BigInt(restricted.volume)>=BigInt(controls[24].count));
  await distinct.uncheck();await cap.fill("");await freeze.check();
  const frozen=await test(controls[24],"other");
  if(tester)assert.ok([1n,2n].includes(BigInt(frozen.volume)));
  await lock.uncheck();await freeze.uncheck();
  await select(action,260);await select(contact,0);
  await test(controls[25],"other");
  await select(prior,9);await test(controls[26],"other");
  const weapon=dialog.locator('[aria-label="主用武器"]');
  await weapon.selectOption({index:2});
  const locked=await calculate();
  proof(locked);
  const held=Number(await weapon.inputValue());
  check("Explicit weapon stays locked in every result",locked.recipes.every(p=>p.gear[p.hand+locked.style*11].row===held));
  await family.selectOption("3");
  const named=menu.families[3].actions.find(a=>a.enabled&&a.name&&a.hits.length>1);
  assert.ok(named);
  await dialog.locator('input[type="search"]').fill(named.name.slice(0,2));
  await select(action,named.index);
  await select(contact,named.hits.at(-1).ordinal);
  const filtered=await calculate();
  proof(filtered);
  check("Named search and non-default hit bind the correct row",filtered.action===named.index&&filtered.contact===named.hits.at(-1).ordinal);
  await top();await screenshot("named");
}
