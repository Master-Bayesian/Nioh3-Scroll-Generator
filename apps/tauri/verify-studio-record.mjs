// Run only against an isolated copy. The executable gets an empty working directory and no toolchain.
import {openModifiers,leaveModifiers} from "./open-legacy-optimizer.mjs";
import {mkdir, copyFile, readFile, writeFile} from "node:fs/promises";
import {join, resolve} from "node:path";
import {spawn} from "node:child_process";
import assert from "node:assert/strict";
import {isolatedEnvironment, inspectOnefile, connect, closeSession, digest} from "./onefile-acceptance.mjs";

const [exe, source, out] = process.argv.slice(2).map(value => resolve(value));
await mkdir(out,{recursive:false});
const {env,profile,port} = await isolatedEnvironment(out);
for (const key of Object.keys(env)) {
  if (/^(?:cargo|node|python|virtual_env|conda|rust|npm|cuda|nioh3_(?:build|game|rust|no_auto)|path$)/i.test(key)) delete env[key];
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
  check("Expected profile is explicit",["tester","neutral","old-record","unknown","unknown-bag","unknown-mixed","empty-control","active-control","legacy","clean","physical","reject","no-dual","bad-mirror"].includes(expected));
  await page.evaluate(() => {
    const capture=job=>{
      if(!job) return;
      const result=job.result ?? job;
      if(result.loadout_index) window.testRevision=result.loadout_index.build;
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
    const execute=window.operations.execute.bind(window.operations);
    window.operations.execute=async cmd=>{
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
  if(expected==="legacy") {
    check("Prior save format detected",report.revision!=="3.1.1.0" && typeof report.revision==="string");
    check("Older save blocked with explanation",await button.isDisabled() &&
      (await panel.locator(".wo-feedback").innerText()).includes("LOADOUT_OPT_REVISION"));
    report.phase="legacy";
    await panel.locator(".wo-feedback").screenshot({path:join(out,"legacy.png")});
  } else {
    check("Current version",report.revision==="3.1.1.0");
    await openModifiers(panel,button);
    const settled=panel.locator(".wo-dialog:is([data-phase=ready],[data-phase=failed])");
    await settled.waitFor({timeout:65000});
    report.phase=await settled.getAttribute("data-phase");
    report.read=await page.evaluate(()=>window.testRead);
    const compare=await page.evaluate(()=>window.testCompare);
    if(compare) report.calculation=digest(Buffer.from(compare));
    report.code=await page.evaluate(()=>window.testFailure);
    report.rows=await settled.locator("tbody tr").count();
    if(report.phase==="failed") report.reason=await settled.locator('[role=alert]').innerText();
    await settled.screenshot({path:join(out,"result.png")});
    switch(expected) {
      case "tester":
      case "neutral": {
        const a=report.read;
        check("537 profile reached 13 actionable rows",report.phase==="ready" && report.rows===13 && a.mode==="complete");
        check("All 30 active positions and eight weapon alternatives retained",a.active===30 && a.eligibleHands===8);
        check("571 held items and two equippable scrolls retained",a.held===571 && a.scrolls===6 && a.rows===573);
        const notice=settled.locator(".wo-omissions");
        if(expected==="tester"){
          check("Tail markers counted independently",a.ignored?.count===29 && a.ignored.tails===29);
          check("Affected slots and equipped pages identified",a.ignored.worn.map(w=>w.positions[0]*10+w.line).sort().join()==="166,167,206,207");
          check("No error and clear read notice",!report.code && await notice.isVisible() && (await notice.innerText()).includes("29"));
          await notice.locator("summary").click();
          const detail=await notice.innerText();
          check("Chinese slots and lines visible",["手部","饰品 2","第 6","第 7","忍者"].every(k=>detail.includes(k)));
          await settled.screenshot({path:join(out,"details.png")});
          await notice.locator("summary").click();
        }
        const goals=settled.locator(".wo-tools button");
        const hands=settled.locator('select[aria-label="主用双刀"]');
        report.options=await hands.locator("option").count();
        check("One auto mode plus all weapons",report.options===9);
        for(let i=0;i<9;i++) {
          await hands.selectOption({index:i});
          await panel.locator('.wo-dialog[data-phase="ready"] tbody tr').first().waitFor();
          for(let j=0;j<3;j++){
            await goals.nth(j).click();
            check("Confirmed comparison "+i+" goal "+j,await goals.nth(j).getAttribute("aria-pressed")==="true" && (await settled.locator("tbody tr").count())===13 && !/NaN|Infinity/.test(await settled.innerText()));
          }
        }
        break;
      }
      case "old-record":
        check("Dispatched original Fix1 package rejects the wide active key",report.phase==="failed" && report.code==="LOADOUT_OPT_RECORD");
        check("Same localized diagnosis",report.reason.includes("词条格式无法读取") && report.reason.includes("优化器读取"));
        check("Rejected before scoring",report.rows===0 && !report.read);
        break;
      case "unknown":
      case "unknown-bag":
      case "unknown-mixed":
      case "empty-control":
      case "active-control": {
        check("Actual worker reached the recommendation table",report.phase==="ready" && report.rows===13 && report.read?.mode==="complete");
        check("Complete inventory and all dual swords retained",report.read?.rows===1465 && report.read.eligibleHands===15 && report.read.active===22);
        const warning=settled.locator(".wo-omissions");
        if(expected.startsWith("unknown")){
          check("Narrow omission visible",await warning.isVisible() && (await warning.innerText()).includes("未计入"));
          check("Non-empty line count",report.read.ignored?.count===(expected==="unknown-mixed"?10:1));
          check("Accurate affected worn count",report.read.ignored?.worn?.length===(expected==="unknown-bag"?0:expected==="unknown-mixed"?9:1));
          check("No overstated coverage",(await settled.locator("[data-search]").innerText()).includes("可识别词条"));
          if(expected!=="unknown-bag"){
            await warning.locator("summary").click();
            check("Local slot and reason shown",(await warning.innerText()).includes("词条编号超出当前表范围"));
            await settled.screenshot({path:join(out,"details.png")});
          }
        } else check("Control has no spurious warning",!report.read.ignored && !(await warning.count()));
        const goals=panel.locator(".wo-tools button");
        for(let i=0;i<3;i++) {
          await goals.nth(i).click();
          check("Switch objective "+i,(await goals.nth(i).getAttribute("aria-pressed"))==="true" && (await settled.locator("tbody tr").count())===13);
        }
        const hands=panel.locator('select[aria-label="主用双刀"]');
        await hands.selectOption({index:2});
        await panel.locator('.wo-dialog[data-phase="ready"] tbody tr').first().waitFor();
        check("Reference lock yields usable results",await settled.locator("tbody tr").count()===13);
        break;
      }
      case "reject":
        check("Old generic rejection reproduced",report.phase==="failed" && report.code==="LOADOUT_UNSUPPORTED");
        break;
      case "bad-mirror":
        check("Actual protected worker rejects broken active backlink",report.phase==="failed" && report.code==="LOADOUT_OPT_LINKS");
        check("Reason and stage visible",report.reason.includes("当前穿戴与背包位置不一致") && report.reason.includes("优化器读取"));
        check("No fabricated result",report.rows===0 && !report.read);
        break;
      case "no-dual":
        check("Torso retained without a weapon",report.read?.physical===1 && report.read?.torso===true);
        check("Missing weapon is distinct from read failure",report.phase==="failed" && report.read?.mode==="no_dual" && report.reason.includes("NO_DUAL"));
        break;
      case "physical":
      case "clean":
        check("Read reached the optimizer",report.phase==="ready" && report.rows>=13 && report.read?.mode==="complete");
        if(expected==="physical"){
          check("Torso retained as a physical row",report.read.physical>=1 && report.read.torso);
          check("Visible retention notice",await settled.locator(".wo-compat").isVisible());
        } else {
          check("Clean control has normal identity",report.read.physical===0 && report.read.eligibleHands===15);
        }
        break;
      default: assert.fail("Invalid profile");
    }
    await panel.locator(".wo-top button").first().click();
    await leaveModifiers(panel);
    if(expected==="physical") {
      // Separate negative control on the renderer only. Do not alter the actual save.
      await page.evaluate(()=>{
        const execute=window.operations.execute.bind(window.operations);
        window.operations.execute=async cmd=>{
          if(cmd.method==="save.loadout_detail" && cmd.params.water)
            throw new Error("LOADOUT_OPT_LINKS: PRIVATE_CANARY");
          return execute(cmd);
        };
        window.testCopy="";
        Object.defineProperty(navigator,"clipboard",{configurable:true,value:{writeText:async message=>{window.testCopy=message;}}});
      });
      await openModifiers(panel,button);
      const failure=panel.locator(".wo-dialog[data-phase=failed] .wo-feedback");
      await failure.waitFor();
      const body=await failure.innerText();
      check("Localized typed link failure",body.includes("LOADOUT_OPT_LINKS") && body.includes("背包位置") && !body.includes("PRIVATE_CANARY"));
      await failure.getByRole("button",{name:"复制诊断"}).click();
      check("Clipboard limited to fixed text",await page.evaluate(()=>window.testCopy==="0.8.33 · 优化器读取 · LOADOUT_OPT_LINKS"));
      await failure.screenshot({path:join(out,"negative-control.png")});
      await panel.locator(".wo-top button").first().click();
      await leaveModifiers(panel);
    }
  }
  check("No page errors",!report.errors.length);
  check("Second isolated slot unchanged",before===digest(await readFile(join(alt,"SAVEDATA.BIN"))));
  report.pass=true;
} catch(error) {
  if(session) {
    await session.page.screenshot({path:join(out,"failure.png")}).catch(()=>{});
    console.log((await session.page.locator("body").innerText()).slice(-760));
  }
  throw error;
} finally {
  await closeSession(session,child,20000);
  check("Source and disposable copy unchanged",before===digest(await readFile(source)) && before===digest(await readFile(copy)));
  await writeFile(join(out,"acceptance.json"),JSON.stringify(report,null,2));
  console.log(JSON.stringify(report));
}
