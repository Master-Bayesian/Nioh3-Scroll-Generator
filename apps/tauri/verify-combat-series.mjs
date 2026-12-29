// Exercise the shipped menu against the independent physical placement controls.
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";

const bits=x=>new Uint32Array(new Float32Array([x]).buffer)[0];
const phases=p=>p.phases.map(s=>[s.phase,s.ticks,bits(s.before),bits(s.cost),bits(s.after),s.contacts,s.carry]);
const label={best:"best",minimal:"minimal",same_sets:"sets",same_cores:"cores",same_gear:"page"};

export async function distinctYang({report,dialog,calculate,check,screenshot}){
  const lock=dialog.getByRole("checkbox",{name:"保留对照装备，只补空位"});
  const rule=dialog.getByRole("checkbox",{name:"换入魂核不与其他座位同种"});
  check("Warn about a same-type Yin even if the Yang types differ",
    await dialog.locator(".co-caution").filter({hasText:"阳座与阴座有同种魂核"}).isVisible());
  await lock.check();
  await rule.check();
  const data=await calculate();
  const p=data.recipes[data.goals.find(g=>g.goal==="window").best];
  check("The distinct incoming core rule keeps the original six Yin and both new types distinct",
    data.coverage==="exact"&&data.evaluated===8532&&p.window===116002&&p.changes===2&&
    new Set(p.gear.slice(22).map(x=>x.item)).size===8&&p.gear.slice(22,24).every(x=>x.plus===15));
  assert.deepEqual(p.gear.slice(22,24).map(x=>x.item),[55206,24567]);
  report.distinct={checked:data.evaluated,coverage:data.coverage,hits:p.hits,total:p.window,six:p.six};
  await dialog.locator(".co-main").evaluate(el=>el.scrollTop=0);
  await screenshot("distinct-score");
  await dialog.locator(".co-gear").evaluate(el=>el.scrollIntoView({block:"center"}));
  check("Both replacements have their Chinese names",await dialog.locator(".co-gear").innerText().then(t=>t.includes("傲岸鬼")&&t.includes("肉瘤怪")));
  await screenshot("distinct-swaps");
  await rule.uncheck();
  await lock.uncheck();
}

export async function checkSeries({report,menu,dialog,calculate,check,screenshot,filename}){
  const references=JSON.parse(await readFile(filename,"utf8")).filter(v=>v.route);
  const query=dialog.locator('select[aria-label="武器种类"]');
  const pick=dialog.locator('select[aria-label="选择多段招式"]');
  const results=report.sequences=[];
  function compare(p,control,key){
    const e=control.picks.find(x=>x.label===key);
    assert.ok(e);
    assert.deepEqual(p.gear.map(g=>g?.row??null),e.refs);
    assert.deepEqual(p.split.map(([x,y])=>[x,y]),e.split);
    assert.ok(p.split.every(h=>h[2]===0));
    assert.deepEqual(phases(p),e.payments.map(x=>x.slice(0,7)));
    for(const k of ["total","window","hits","first","six","hp","ki","defense","agility"])assert.equal(p[k],e[k]);
    assert.equal(p.attack,e.atk);
  }
  for(const f of menu.families.filter(f=>f.routes.length)){
    await query.selectOption(String(f.family));
    await dialog.getByRole("button",{name:"多段招式",exact:true}).click();
    for(const s of f.routes){
      const control=references.find(x=>x.route===s.start&&x.f===f.family);
      assert.ok(control&&s.enabled,"route unavailable "+f.family+" "+s.start);
      if(Number(await pick.inputValue())!==s.start)await pick.selectOption(String(s.start));
      assert.equal(await dialog.locator('[aria-label="起手前不同武技数"]').count(),0);
      const start=Date.now();
      const r=await calculate();
      assert.equal(r.family,f.family);
      assert.equal(r.route,s.start);
      assert.equal(r.evaluated,control.tested);
      assert.equal(r.skipped,control.excluded);
      assert.equal(r.goals.length,s.paid?2:1);
      assert.equal(r.prior,0);
      compare(r.recipes[r.base],control,"base");
      const title=await dialog.locator(".co-results h3").first().innerText();
      assert.doesNotMatch(title,/未启用|未收录|undefined|DUMMY|[a-zA-Z]/i);
      const best=r.recipes[r.goals[0].best];
      const record={family:f.family,start:s.start,paid:s.paid,evaluated:r.evaluated,ms:Date.now()-start,
        reference:r.recipes[r.base].total,best:s.paid?best.window:best.total,
        baseHits:r.recipes[r.base].hits,choices:0};
      results.push(record);
      for(const goal of r.goals){
        const name=goal.goal.charAt(0).toUpperCase()+goal.goal.slice(1);
        for(const k of Object.keys(label)){compare(r.recipes[goal[k]],control,name+"-"+label[k]);record.choices++;}
        if(goal.goal==="duration")record.duration=r.recipes[goal.best].total;
      }
      assert.equal(await dialog.locator(".co-goals button").count(),s.paid?2:0);
      assert.match(await dialog.locator(".co-results").innerText(),/按零层计算/);
      assert.equal(await dialog.locator(".co-payments").count(),s.paid?1:0);
      if(s.paid){
        await dialog.locator(".co-goals button").last().click();
        assert.equal(await dialog.locator(".co-results").getAttribute("data-goal"),"duration");
        await dialog.locator(".co-goals button").first().click();
      }
      if([25263,25281,25238,25261,25308].includes(s.start)){
        await dialog.locator(".co-options").evaluate(el=>el.scrollTop=0);
        await dialog.locator(".co-main").evaluate(el=>el.scrollTop=0);
        await screenshot("sequence-"+s.start);
        if(s.paid){
          await dialog.locator(".co-payments summary").click();
          assert.equal(await dialog.locator(".co-payments tbody tr").count(),best.phases.length);
          await dialog.locator(".co-payments").evaluate(el=>el.scrollIntoView({block:"start"}));
          await screenshot("payments-"+s.start);
        }
      }
    }
  }
  check("All 16 additional sequences match each placement, channel, and payment",references.length===16&&results.length===16&&
    results.filter(x=>x.paid).length===11&&results.reduce((n,x)=>n+x.choices,0)===135);
}
