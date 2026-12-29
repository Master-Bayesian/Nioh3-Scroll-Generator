// Run only against an isolated copy. The executable gets an empty working directory and no toolchain.
import {mkdir, copyFile, readFile, writeFile} from "node:fs/promises";
import {join, resolve} from "node:path";
import {spawn} from "node:child_process";
import assert from "node:assert/strict";
import {checkSeries,distinctYang} from "./verify-combat-series.mjs";
import {isolatedEnvironment, inspectOnefile, connect, closeSession, digest} from "./onefile-acceptance.mjs";

const [exe, source, out] = process.argv.slice(2).map(value => resolve(value));
await mkdir(out,{recursive:false});
const {env,profile,port} = await isolatedEnvironment(out);
for (const key of Object.keys(env)) {
  if (/^(?:cargo|node|python|virtual_env|conda|rust|npm|cuda|dlc2_|nioh3_(?:build|game|rust|no_auto)|path$)/i.test(key)) delete env[key];
}
env.Path = join(env.SystemRoot,"System32") + ";" + env.SystemRoot;
env.TEMP = env.TMP = join(out,"temp");
await mkdir(env.TEMP);
await mkdir(profile);
const slot = join(env.LOCALAPPDATA,"KoeiTecmo","NIOH3","Savedata","42","SAVEDATA02");
await mkdir(slot,{recursive:true});
const copy = join(slot,"SAVEDATA.BIN");
await copyFile(source,copy);
const alt = join(slot,"..","SAVEDATA03");
await mkdir(alt);
await copyFile(source,join(alt,"SAVEDATA.BIN"));
const before = digest(await readFile(source));
const {sha256,payloadSha256} = await inspectOnefile(exe);
const isolated = join(out,"独立测试 0833.exe");
await copyFile(exe,isolated);
const report = {sha256,payloadSha256,checks:[],errors:[],pass:false};
const check = (title,value) => {assert.ok(value,title); report.checks.push(title);};
let session;
const child = spawn(isolated,["--user-data-dir",profile],{env,cwd:out,windowsHide:true,stdio:"ignore"});
try {
  session = await connect(port,child);
  const {page,diagnostics} = session;
  page.setDefaultTimeout(18000);
  // A more recent stable release can be offered to this pinned local build.
  // Use the ordinary defer action in the isolated profile, never install it.
  const update=page.locator("dialog[open]").filter({hasText:"检查更新"})
    .getByRole("button",{name:"稍后",exact:true});
  await page.addLocatorHandler(update,async button=>{
    await button.click();
    report.checks.push("Deferred the optional stable update in the isolated profile");
  });
  page.on("pageerror", error => report.errors.push(error.message.slice(0,180)));
  check("Packaged 0.8.33 verified",diagnostics.version==="0.8.33" && diagnostics.packageVerification.ok);
  const install = await page.evaluate(() => window.review.gameInstallation("inspect"));
  report.gameVersion=install.file_version;
  check("Automatic game discovery",install.file_version==="3.1.1.0");
  await page.locator('button[aria-label="装备与道具"]').first().click();
  const pick = page.locator('select[aria-label="自动检测的存档"]:visible').first();
  await pick.locator("option").nth(2).waitFor({state:"attached"});
  check("Two isolated slots containing identical bytes",await pick.locator("option").count()===3);
  const expected=process.argv[5];
  check("Expected profile is explicit",["537","639"].includes(expected));
  const tester=expected==="537";
  const witness=JSON.parse(await readFile(process.argv[6],"utf8"))[0];
  const extensive=process.argv.includes("--all");
  const sequenceIndex=process.argv.indexOf("--series");
  await page.evaluate(() => {
    const capture=job=>{
      if(!job) return;
      const result=job.result ?? job;
      if(result.loadout_index) window.testRevision=result.loadout_index.build;
      const combat=result.loadout_detail?.combat;
      if(combat?.kind==="menu") window.testMenu=combat;
      if(combat?.kind==="result") window.testResult=combat;
      if(result.loadout_detail?.water){
        const {native,read_notice,current,rows,held,scrolls}=result.loadout_detail.water;
        window.testCompare=JSON.stringify({current,rows,native});
        window.testRead={mode:native?.mode, held,scrolls, ignored:read_notice?.ignored,eligibleHands:native?.report?.hands?.length,
          physical:read_notice?.physical??0,excluded:read_notice?.excluded??0,
          torso:current[4] !== null && Boolean(rows[current[4]]?.mask & 16),
          active:current.filter(v=>v!==null).length,rows:rows.length};
      }
      if(job.state==="failed" && job.kind==="save.loadout_detail") {
        window.testFailure=String(job.error?.code).match(/^LOADOUT_[A-Z_]+$/)?.[0]??"unknown";
      }
    };
    const snapshot=window.operations.snapshot.bind(window.operations);
    window.operations.snapshot=async (...args)=>{
      const job=await snapshot(...args);
      capture(job.job??job);
      return job;
    };
    window.combatReadScopes=[];
    const execute=window.operations.execute.bind(window.operations);
    window.operations.execute=async cmd=>{
      if(cmd.params.combat?.mode==="menu")window.combatReadScopes.push([cmd.params.save_id,cmd.params.snapshot_ref]);
      const reply=await execute(cmd);
      capture(reply.job??reply);
      return reply;
    };
  });
  const panel=page.locator(".lo-panel");
  await pick.selectOption({index:1});
  await page.locator(".character-sections button").nth(2).click();
  await panel.locator('[data-loadout-source="active"]:enabled .lo-nav-meta').waitFor({timeout:45000});
  report.revision=await page.evaluate(()=>window.testRevision);
  const button=panel.locator(".wo-open");
  check("Active save and installation match",report.revision===report.gameVersion);
  const dialog=panel.locator("dialog.co-dialog[open]");
  const ready=async()=>{
    await panel.locator(".co-dialog:is([data-phase=ready],[data-phase=failed],[data-phase=rejected],[data-phase=unavailable])")
      .waitFor({timeout:90000});
    assert.equal(await dialog.getAttribute("data-phase"),"ready",await dialog.innerText().then(x=>x.slice(-190)));
    assert.doesNotMatch(await dialog.innerText(),/NaN|Infinity|undefined|\^09~|LOADOUT_OPT_|DUMMY/i);
    return page.evaluate(()=>window.testResult);
  };
  async function calculate(){
    assert.equal(await dialog.getAttribute("data-phase"),"editing");
    assert.equal(await dialog.locator(".co-results").count(),0);
    await dialog.locator(".co-run").click();
    return ready();
  }
  const start=Date.now();
  await button.click();
  const data=await ready();
  report.firstMs=Date.now()-start;
  const menu=await page.evaluate(()=>window.testMenu);
  const {held,scrolls,admitted,tails,excluded,other}=menu;
  const contacts=menu.families.reduce((s,f)=>s+f.actions.reduce((v,a)=>v+a.hits.length,0),0);
  report.read={held,scrolls,admitted,excluded,tails,other,contacts,styles:menu.families.length};
  const screenshot=async name=>dialog.screenshot({path:join(out,name+".png")});
  await screenshot("result");
  check("All weapon families and direct contact options",menu.families.length===16 && contacts===8342 && menu.water);
  check("Complete eligible inventory",held===(tester?571:1458) && scrolls===(tester?6:93) && admitted===(tester?573:1465));
  check("No English placeholders in the Chinese action catalog",menu.families.every(f=>f.actions.every(a=>!a.name||(/[\u3400-\u9fff]/u.test(a.name)&&!/dummy/i.test(a.name)))));
  const base=data.recipes[data.base];
  const find=(name,key)=>data.recipes[data.goals.find(g=>g.goal===name)[key]];
  const summary=p=>({first:p.first,six:p.six,hits:p.hits,total:p.total,window:p.window,changes:p.changes});
  report.result={evaluated:data.evaluated,seeds:data.set_seeds,coverage:data.coverage,skipped:data.skipped,
    base:summary(base),recipes:data.recipes.length,targets:{}};
  check("Baseline visible and held as specified",data.family===2 && data.hand===(tester?0:1)
    && data.changed_weapon===!tester && base.total===(tester?105126:57774) && base.hits===(tester?96:54));
  check("Bounded result never sold as a proof",data.coverage==="bounded" && data.set_seeds>0 &&
    (await dialog.locator(".co-foot").innerText()).includes("未证明全局最优"));
  check("Offline search and shipped worker examine the same plans",
    witness.tested===data.evaluated&&witness.seeds===data.set_seeds&&witness.excluded===data.skipped);
  assert.deepEqual(witness.slots,data.slots);
  function replay(p,label){
    const expected=witness.picks.find(x=>x.label===label);
    assert.deepEqual(p.gear.map(g=>g?.row??null),expected.refs,label+" all 30 placements");
    assert.deepEqual(p.split.map(([a,b])=>a+b),expected.damage,label+" all settled hits");
    for(const field of ["hp","defense","agility","ki","total","hits","six","window","first"]){
      assert.equal(p[field],expected[field],label+" "+field);
    }
    assert.equal(p.attack,expected.atk);
    assert.equal(p.reduction,expected.reduced);
    assert.deepEqual(p.sets.filter(s=>!s.foreign).flatMap(s=>s.tiers.map(t=>[t.count,t.group])).sort(),
      expected.tiers.map(([,n,k])=>[n,k]).sort(),label+" counted tiers");
  }
  replay(base,"base");
  const goals=dialog.locator(".co-goals button"),choices=dialog.locator(".co-choices button");
  for(const [i,goal] of ["window","opening","duration"].entries()){
    await goals.nth(i).click();
    const scores=report.result.targets[goal]={};
    for(const [j,[key,name]] of Object.entries({best:"best",minimal:"minimal",same_gear:"page",same_cores:"cores",same_sets:"sets"}).entries()){
      const p=find(goal,key);
      replay(p,goal[0].toUpperCase()+goal.slice(1)+"-"+name);
      scores[key]=summary(p);
      await choices.nth(j).click();
      const value=goal==="duration"?p.total:goal==="opening"?p.six:p.window;
      assert.equal(await choices.nth(j).getAttribute("aria-pressed"),"true");
      assert.ok((await dialog.locator(".co-metric strong").innerText()).includes(value.toLocaleString("zh-CN")));
    }
    check("All 5 alternatives match offline physical placements, panel, tiers and per-hit totals for "+goal,true);
  }
  await goals.first().click();
  await choices.nth(1).click();
  const left=dialog.locator(".co-sets").first();
  if(tester){
    check("All empty tails skipped without rejecting equipped effects",tails===29 && base.gear.filter(Boolean).length===30);
    const set=base.sets.find(x=>!x.foreign&&x.tiers.some(y=>y.group===0xe2cd));
    const tear=set.tiers.find(t=>t.group===0xe2cd);
    const tier=left.locator('[data-set="'+set.marker+'"]').first();
    report.reduction={count:set.count,scroll:set.positions.includes(10),threshold:tear.count,without:tear.without};
    check("Samurai accessory, active scroll and reduced seven-piece reward",
      base.gear[8].reducer&&base.reduction&&set.count===6&&set.positions.includes(10)&&tear.count===7&&tear.without.total===87790);
    check("Upgraded five-piece set unlocks the plus reward",base.sets.some(s=>!s.foreign&&s.count===5&&s.plus===5&&s.tiers.some(t=>t.count===6&&t.plus)));
    const source=await left.locator(".co-source").innerText();
    check("Replaying the reduction separately keeps the opener and loses 17336 damage",
      base.without_reduction.first===1236&&base.without_reduction.six===5216&&base.without_reduction.total===87790&&source.includes("17,336"));
    check("Player can identify the actual source",source.includes("组合效果的所需装备数 −1")&&source.includes("八尺琼勾玉"));
    await tier.locator("summary").click();
    await tier.evaluate(el=>el.scrollIntoView({block:"center"}));
    await screenshot("sets");
    check("Trigger, source and conditional impact visible",(await tier.innerText()).includes("绘卷")&&
      (await tier.innerText()).includes("多艺真髓")&&(await tier.innerText()).includes("17,336"));
    await tier.locator("summary").click();
  }
  await choices.last().click();
  const kept=find("window","same_sets");
  check("Keep-tier alternative retains all active rewards",base.sets.filter(s=>!s.foreign).every(s=>
    s.tiers.every(t=>kept.sets.some(z=>!z.foreign&&z.marker===s.marker&&z.tiers.some(q=>t.count===q.count&&q.group===t.group&&q.plus===t.plus)))));
  await dialog.locator(".co-main").evaluate(el=>el.scrollTop=0);
  await screenshot("retained");
  await choices.nth(1).click();
  const list=dialog.locator(".co-gear");
  await list.evaluate(el=>el.scrollIntoView({block:"center"}));
  await screenshot("swaps");
  check("Replacement list matches minimal option",await list.locator("tbody tr").count()===find("window","minimal").changes);
  await dialog.locator(".co-checks summary").last().click();
  check("Per-hit breakdown has all rows",(await dialog.locator(".co-checks").last().locator("tbody tr").count())===Math.max(base.hits,find("window","minimal").hits));
  if(extensive){
    const dimensions=async name=>{
      const size=await dialog.evaluate(el=>{
        const r=el.getBoundingClientRect(),inside=e=>e.scrollWidth<=e.clientWidth+2;
        const body=Array.from(el.querySelectorAll(".co-options,.co-work,.co-main,.co-results,.co-sets,.co-row,.co-tabs,.co-metric,.co-gear,.co-checks table"));
        const [slot,baseline,advice]=Array.from(el.querySelectorAll(".co-gear th"),t=>t.getBoundingClientRect().width);
        const balanced=baseline>0 && Math.abs(baseline-advice)<=2 && advice>=slot;
        return {w:innerWidth,h:innerHeight,scale:devicePixelRatio,balanced,
          visible:r.x>=-1&&r.y>=-1&&r.right<=innerWidth+1&&r.bottom<=innerHeight+1,
          overflow:body.filter(e=>!inside(e)).map(e=>e.className)};
      });
      (report.layout??={})[name]=size;
      check("Native WebView content fits at "+name,size.visible && size.overflow.length===0 && size.balanced);
      if(name!=="original"&&name!=="restore")await screenshot(name);
      return size;
    };
    await choices.first().click();
    await dialog.locator(".co-main").evaluate(el=>el.scrollTop=0);
    const begin=await dimensions("original");
    if(tester){
      const toggle=async()=>{await page.evaluate(()=>window.review.windowAction("maximize"));await page.waitForTimeout(550);};
      await toggle();
      const wide=await dimensions("maximize");
      await toggle();
      const back=await dimensions("restore");
      check("Native maximize and restore round trip",(wide.w!==begin.w||wide.h!==begin.h)&&begin.w===back.w&&begin.h===back.h);
      const cdp=await page.context().newCDPSession(page);
      for(const [width,height,dsf] of [[1024,702,1.25],[850,590,1.5],[728,574,1]]){
        await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:dsf,mobile:false});
        await page.waitForTimeout(180);
        await dimensions("emulated-"+width);
      }
      await cdp.send("Emulation.clearDeviceMetricsOverride");await cdp.detach();
      await page.waitForTimeout(280);
      const input=dialog.locator('[aria-label="换入强化上限"]');
      const fixed=dialog.locator('.co-options input[type="checkbox"]');
      const prior=dialog.locator('[aria-label="起手前不同武技数"]');
      const weapon=dialog.locator('[aria-label="主用武器"]');
      await input.fill("51");
      const limited=await calculate();
      const capped=limited.recipes[limited.goals.find(g=>g.goal==="window").same_gear];
      check("Reinforcement cap uses physical gear",capped.window===129014&&capped.gear.slice(22,24).every(v=>v.plus<=51));
      await choices.nth(2).click();
      await dialog.locator(".co-main").evaluate(el=>el.scrollTop=0);
      await screenshot("limited-score");
      report.capped=summary(capped);
      check("The capped score is visible", (await dialog.locator(".co-metric strong").innerText()).includes("129,014"));
      await dialog.locator(".co-gear").evaluate(el=>el.scrollIntoView({block:"center"}));
      await screenshot("limited");
      if(sequenceIndex!==-1)await distinctYang({report,dialog,calculate,check,screenshot});
      await input.fill("");
      await prior.selectOption("9");
      const stacked=await calculate();
      const pre=stacked.recipes[stacked.base];
      check("Nine previous arts affect qualified builds",stacked.prior===9&&pre.total===138495&&pre.split[0][2]===9);
      await prior.selectOption("0");
      await fixed.last().check();
      const exact=await calculate();
      check("Every valid Yang pair compared under fixed equipment",exact.coverage==="exact" && exact.evaluated===10920 &&
        exact.recipes[exact.goals.find(g=>g.goal==="window").best].window===139949);
      await fixed.first().check();
      const frozen=await calculate();
      check("A fully locked profile has one solution",frozen.coverage==="exact"&&frozen.evaluated===1&&frozen.recipes.length===1);
      await weapon.selectOption({index:2});
      const locked=await calculate();
      check("Explicitly equipped baseline respects the selected weapon",
        locked.recipes[locked.base].gear[locked.hand].row===Number(await weapon.inputValue()));
      await fixed.first().uncheck();
      await fixed.last().uncheck();
    }
    report.direct=[];
    const family=dialog.locator('[aria-label="武器种类"]');
    for(const f of menu.families){
      if(!f.weapons.length)continue;
      await family.selectOption(String(f.family));
      if(f.family===2)await dialog.getByRole("button",{name:"单次命中",exact:true}).click();
      const action=Number(await dialog.locator('select[aria-label="动作"]').inputValue());
      const hit=Number(await dialog.locator('select[aria-label="命中点"]').inputValue());
      const move=f.actions.find(a=>a.index===action);
      assert.ok(move.hits.some(h=>h.ordinal===hit));
      const begin=Date.now();
      const direct=await calculate();
      const start=direct.recipes[direct.base],best=direct.recipes[direct.goals[0].best];
      check("Direct contact for family "+f.family,direct.family===f.family&&direct.style===f.style&&direct.goals.length===1
        &&best.hits===1&&best.first===best.total&&best.total>=start.total&&direct.evaluated>0);
      report.direct.push({family:f.family,action:[action,hit],evaluated:direct.evaluated,skipped:direct.skipped,
        ms:Date.now()-begin,base:start.total,best:best.total});
      if([0,3,10].includes(f.family))await screenshot("weapon-"+f.family);
      if(f.family===3){
        const named=f.actions.find(a=>a.enabled&&a.name&&a.hits.length>1);
        assert.ok(named,"named multi-contact move");
        if(named){
          const search=dialog.locator('input[type=search]');
          await search.fill(named.name.slice(0,2));
          await dialog.locator('select[aria-label="动作"]').selectOption(String(named.index));
          await dialog.locator('select[aria-label="命中点"]').selectOption(String(named.hits.at(-1).ordinal));
          const another=await calculate();
          check("Named move filter and non-default hit",another.family===3 && another.recipes[another.base].hits===1);
          assert.ok((await dialog.locator(".co-results h3").first().innerText()).includes(named.name.slice(0,2)));
          await screenshot("named");
        }
      }
    }
    check("Direct searches ran across all families",report.direct.length===16);
    if(sequenceIndex!==-1)await checkSeries({report,menu,dialog,calculate,check,screenshot,filename:process.argv[sequenceIndex+1]});
  }
  const close=dialog.locator(".co-header").getByRole("button",{name:"关闭"});
  await page.keyboard.press("Escape");
  await dialog.waitFor({state:"detached"});
  await pick.selectOption({index:2});
  await panel.locator('[data-loadout-source="active"]:enabled .lo-nav-meta').waitFor({timeout:45000});
  await button.click();
  const again=await ready();
  check("Snapshot owner changed on selection",await page.evaluate(()=>{
    const data=window.combatReadScopes;
    return data.length>=2&&data[0][0]!==data.at(-1)[0]&&data[0][1]!==data.at(-1)[1];
  }));
  check("Independent second slot compares consistently",JSON.stringify(again)===JSON.stringify(data));
  await dialog.getByRole("button",{name:"旧版词条对照"}).click();
  const old=panel.locator(".wo-dialog:not(.co-dialog)[data-phase=ready]");
  await old.waitFor({timeout:65000});
  check("Legacy modifier objective remains accessible",await old.locator("tbody tr").count()===13);
  await old.locator(".wo-top button").first().click();
  await close.click();
  await dialog.waitFor({state:"detached"});
  check("No late render after close",!await panel.locator("dialog[open]").count());
  check("No page errors",!report.errors.length);
  check("Second isolated slot unchanged",before===digest(await readFile(join(alt,"SAVEDATA.BIN"))));
  report.pass=true;
} catch(error) {
  if(session) {
    await session.page.screenshot({path:join(out,"failure.png")}).catch(()=>{});
    console.log(JSON.stringify(await session.page.evaluate(()=>({
      phase:document.querySelector(".co-dialog")?.dataset.phase,error:window.testFailure,menu:window.testMenu?.admitted,
      result:window.testResult?.evaluated,counts:window.testResult?.recipes?.map(r=>r.hits)
    })).catch(()=>null)));
    console.log((await session.page.locator("body").innerText()).slice(-760));
  }
  throw error;
} finally {
  await closeSession(session,child,20000);
  check("Source and disposable copy unchanged",before===digest(await readFile(source)) && before===digest(await readFile(copy)));
  await writeFile(join(out,"acceptance.json"),JSON.stringify(report,null,2));
  console.log(JSON.stringify(report));
}
