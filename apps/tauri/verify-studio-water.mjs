// Run only against an isolated copy. The executable gets an empty working directory and no toolchain.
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
  page.on("pageerror", error => report.errors.push(error.message.slice(0,180)));
  check("Packaged 0.8.33 verified",diagnostics.version==="0.8.33" && diagnostics.packageVerification.ok);
  const install = await page.evaluate(() => window.review.gameInstallation("inspect"));
  report.gameVersion=install.file_version;
  check("Automatic game discovery",install.file_version==="3.1.1.0");
  await page.locator('button[aria-label="装备与道具"]').first().click();
  const pick = page.locator('select[aria-label="自动检测的存档"]:visible').first();
  await pick.locator("option").nth(1).waitFor({state:"attached"});
  check("Only the isolated save detected",await pick.locator("option").count()===2);
  if (!await pick.inputValue()) await pick.selectOption({index:1});
  await page.locator(".character-sections button").nth(2).click();
  const panel=page.locator(".lo-panel");
  await panel.locator('[data-loadout-source="active"]:enabled .lo-nav-meta').waitFor({timeout:45000});
  report.level=await panel.locator('[data-loadout-source="active"] .lo-nav-meta').innerText();
  check("Level 639 active save",report.level.includes("639"));
  const open=panel.locator(".wo-open");
  await open.waitFor();
  await page.screenshot({path:join(out,"entry.png")});
  const start=Date.now();
  await open.click();
  const dialog=panel.locator(".wo-dialog");
  await dialog.locator("tbody tr, [role=alert]").first().waitFor({timeout:45000});
  report.elapsedMs=Date.now()-start;
  report.overview=await dialog.locator(".wo-top .wo-dim").innerText();
  check("Integrated optimizer ready",await dialog.getAttribute("data-phase")==="ready");
  const rows=dialog.locator("tbody tr");
  check("Eleven gear slots plus two Yang",await rows.count()===13);
  report.counts=(await rows.locator("td:last-child").allInnerTexts()).map(Number);
  assert.deepEqual(report.counts,[136,15,87,61,79,76,82,73,38,38,7,343,343]);
  check("Held, scroll and two Yang pools match independent fixture",true);
  report.metrics=[];
  for(const button of await dialog.locator(".wo-tools button").all()){
    await button.click();
    check("Goal selected",await button.getAttribute("aria-pressed")==="true");
    report.metrics.push({goal:await button.innerText(),stats:await dialog.locator(".wo-stats").innerText(),
      notes:await dialog.locator(".wo-notes").innerText(),changes:await dialog.locator(".wo-body .wo-title").innerText()});
    if(report.metrics.length===1) await page.screenshot({path:join(out,"optimizer.png")});
  }
  check("All three goals",report.metrics.length===3);
  const scores = report.metrics.map(entry => [...entry.stats.matchAll(/→\s*([0-9.]+)/gu)].map(m=>Number(m[1])));
  check("Goals share all evaluated candidates",scores.every(s=>s[2]>=scores[2][2] && s[0]+s[1]<=scores[1][0]+scores[1][1]+0.001));
  check("No horizontal overflow",await dialog.evaluate(node=>[node,...node.querySelectorAll(".wo-body, table")].every(x=>x.scrollWidth<=x.clientWidth+1)));
  check("No unknown item labels",!(await dialog.innerText()).includes("未收录名称"));
  const swords=dialog.locator("select");
  await swords.selectOption({index:1});
  await dialog.locator("tbody tr").nth(1).locator("td:last-child").filter({hasText:/^1$/}).waitFor();
  check("Lock one weapon",true);
  await dialog.locator("summary").first().click();
  await dialog.locator("summary").last().click();
  await dialog.locator("details p").first().scrollIntoViewIfNeeded();
  await page.screenshot({path:join(out,"details.png")});
  await page.keyboard.press("Escape");
  await dialog.waitFor({state:"detached"});
  await open.click();
  await dialog.locator(".wo-top button").first().click();
  await dialog.waitFor({state:"detached"});
  check("Close and cancel during read",true);
  check("No page errors",!report.errors.length);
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
