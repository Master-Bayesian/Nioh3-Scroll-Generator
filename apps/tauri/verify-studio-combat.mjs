// Run only against an isolated copy. The executable gets an empty working directory and no toolchain.
import {mkdir, copyFile, readFile, writeFile} from "node:fs/promises";
import {join, resolve} from "node:path";
import {spawn} from "node:child_process";
import assert from "node:assert/strict";
import {proof,summary,checkExact} from "./verify-combat-series.mjs";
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
const isolated = join(out,"独立测试 optimizer.exe");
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
  const version=JSON.parse(await readFile("package.json","utf8")).version;
  check("Packaged "+version+" verified",diagnostics.version===version && diagnostics.packageVerification.ok);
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
  const extensive=process.argv.includes("--all");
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
  const ready=async(timeout=90000)=>{
    await panel.locator(".co-dialog:is([data-phase=ready],[data-phase=failed],[data-phase=rejected],[data-phase=unavailable])")
      .waitFor({timeout});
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
  const {held,scrolls,stored,admitted,tails,excluded,other,shura_attack,shura_defense,clan_bonuses,unarmed_level,unarmed_upgrade,unarmed_base,arts_secret,mystic_arts}=menu;
  const contacts=menu.families.reduce((s,f)=>s+f.actions.reduce((v,a)=>v+a.hits.length,0),0);
  report.read={held,scrolls,stored,admitted,excluded,tails,other,contacts,styles:menu.families.length,shura_attack,shura_defense,clan_bonuses,unarmed_level,unarmed_upgrade,unarmed_base,arts_secret,mystic_arts};
  const screenshot=async name=>dialog.screenshot({path:join(out,name+".png")});
  await screenshot("result");
  check("All weapon families (16 armed + 2 bare-handed) and direct contact options",menu.families.length===18 && contacts===8486 && menu.water);
  check("Complete eligible inventory",held===(tester?571:1458) && scrolls===(tester?6:93) && admitted===(tester?573:1465));
  check("The optimizer is marked Beta",await button.locator(".co-beta").innerText()==="Beta"&&await dialog.locator("h2 .co-beta").innerText()==="Beta");
  check("No incoming Yang core repeats a Yin core",data.recipes.every(p=>[22,23].every(i=>!p.gear[i]||p.gear[i].row===data.recipes[data.base].gear[i]?.row||!p.gear.slice(24).some(y=>y?.item===p.gear[i].item))));
  check("Default legality enforces no_overload",data.load_cap==="no_overload" && data.include_storage===false);
  check("No English placeholders in the Chinese action catalog",menu.families.every(f=>f.actions.every(a=>!a.name||(/[\u3400-\u9fff]/u.test(a.name)&&!/dummy/i.test(a.name)))));
  proof(data);
  report.result=summary(data);
  assert.ok(menu.families.every(f=>f.routes.every(route=>!route.paid)));
  check("Sustained objectives are unavailable in the exact trial",menu.families.flatMap(f=>f.routes).length===5&&
    data.route===null&&data.action!==null&&(await dialog.locator(".co-count").innerText()).includes("所有搭配都比过了"));
  check("No heuristic result or exhaustive label",!(await dialog.innerText()).match(/有限搜索|已穷举|水形剑全程/));
  if(tester)check("Empty tail modifiers do not discard equipped rows",tails===29);
  const choices=dialog.locator(".co-choices button");
  check("Full comparison choices remain available",await choices.count()===5);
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
    }
    await checkExact({report,menu,dialog,calculate,ready,check,screenshot,tester});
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
  await dialog.locator(".co-options details:last-of-type>summary").last().click();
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
      result:window.testResult?.proof?.scored,counts:window.testResult?.recipes?.map(r=>r.hits)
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
