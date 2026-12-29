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
  await page.evaluate(() => {
    const orig = window.operations.execute.bind(window.operations);
    const events=[];
    window.saveObservations=()=>({
      reads:events.length, current:events.every(e=>e.selection.kind==="active" && e.water===true),
      changed:events.length===2 && events[0].save_id!==events[1].save_id && events[0].snapshot_ref!==events[1].snapshot_ref,
    });
    window.operations.execute=async cmd=>{
      if(cmd.method==="save.loadout_detail" && cmd.params.water) events.push(cmd.params);
      return orig(cmd);
    };
  });
  const panel=page.locator(".lo-panel");
  for(const index of [1,2]) {
    await pick.selectOption({index});
    if (index===1) await page.locator(".character-sections button").nth(2).click();
    await panel.locator('[data-loadout-source="active"]:enabled .lo-nav-meta').waitFor({timeout:45000});
    await openModifiers(panel,panel.locator(".wo-open"));
    await panel.locator(".wo-dialog[data-phase=ready]").waitFor({timeout:45000});
    check("Successful search in slot "+index,await panel.locator("tbody tr").count()>=13);
    const compare=panel.getByRole("button",{name:"同分替换",exact:true});
    check("No pending same-score choice in slot "+index,await compare.isVisible()&&await panel.locator("select.wo-choice").count()===0);
    if(index===1){
      await panel.locator(".wo-tools button").last().click();
      await panel.getByRole("button",{name:"锁定对照双刀"}).click();
      await panel.locator(".wo-dialog[data-phase=ready] [data-search=complete]").waitFor();
      await compare.click();
      await panel.locator(".wo-dialog tbody tr").nth(5).locator("select.wo-choice").selectOption("858");
      check("First slot has a live preview before dismissing",await panel.locator('tr[data-replaced="true"]').count()===1);
    }
    await panel.locator(".wo-top button").first().click();
    await leaveModifiers(panel);
  }
  const observations=await page.evaluate(()=>window.saveObservations());
  check("Both the observed save handle and snapshot changed",observations.changed && observations.current && observations.reads===2);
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
