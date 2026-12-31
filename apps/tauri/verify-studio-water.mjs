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
  if (/^(?:nioh3_audit|cargo|node|python|virtual_env|conda|rust|npm|cuda|nioh3_(?:build|game|rust|no_auto)|path$)/i.test(key)) delete env[key];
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
  await page.evaluate(() => {
    const snapshot=window.operations.snapshot.bind(window.operations);
    window.operations.snapshot=async (...args)=>{
      const job=await snapshot(...args);
      if(job.result?.loadout_detail?.water) window.trialProjection=job.result.loadout_detail.water;
      return job;
    };
    const execute=window.operations.execute.bind(window.operations);
    window.operations.execute=async cmd=>{
      const response=await execute(cmd);
      const water=response.loadout_detail?.water ?? response.job?.result?.loadout_detail?.water ?? response.result?.loadout_detail?.water;
      if(cmd.method==="save.loadout_detail" && cmd.params.water && water) window.trialProjection=water;
      return response;
    };
  });
  const start=Date.now();
  await openModifiers(panel,open);
  const dialog=panel.locator(".wo-dialog:not(.co-dialog)");
  await dialog.locator("tbody tr, [role=alert]").first().waitFor({timeout:45000});
  report.elapsedMs=Date.now()-start;
  report.overview=await dialog.locator(".wo-top .wo-dim").filter({hasText:"当前存档"}).innerText();
  check("Modifier view discloses partial scoring",await dialog.locator(".wo-top .wo-dim").filter({hasText:"不计算实际伤害"}).isVisible());
  check("Integrated optimizer ready",await dialog.getAttribute("data-phase")==="ready");
  const native = await page.evaluate(async()=>
    (window.trialProjection ?? (await window.operations.current("save")).job?.result?.loadout_detail?.water)?.native);
  check("Native complete result reached the packaged UI",native?.mode==="complete" && native.report.hands.length===15);
  report.native={covered:native.report.covered,hands:native.report.hands.length,
    evaluated:native.report.evaluated,extensions:native.report.extensions,peak:native.report.peak,
    witnessHash:digest(Buffer.from(JSON.stringify(native.report.hands)))};
  for(const {weapon,goals} of native.report.hands) for(const witness of goals) {
    assert.equal(witness.picks[1],weapon);
    assert.equal(new Set(witness.picks).size,13);
    assert(!witness.picks.includes(null));
  }
  check("All 45 recommendations have 13 distinct physical items",true);
  if(process.env.NIOH3_AUDIT_REPORT){
    const reference=JSON.parse(await readFile(process.env.NIOH3_AUDIT_REPORT,"utf8"));
    assert.deepEqual(native.report.hands,reference.result.hands);
    check("All 45 packaged witnesses match the offline control",true);
  }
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
  const coverage=dialog.locator("[data-search=complete]");
  report.domain=await coverage.innerText();
  check("All-hand modifier domain",report.domain.replace(/[^0-9]/g,"")==="445918097076313346402400");
  check("Weapon trade-off visible",await dialog.locator(".wo-weapon").isVisible());
  const swords=dialog.locator('select[aria-label="主用双刀"]');
  const heldStart=Date.now();
  await dialog.getByRole("button",{name:"锁定对照双刀"}).click();
  await dialog.locator("tbody tr").nth(1).locator("td:last-child").filter({hasText:/^1$/}).waitFor();
  report.referenceLockMs=Date.now()-heldStart;
  check("The shortcut locks the reference dual",await swords.inputValue()==="735");
  check("Locked modifier domain",(await coverage.innerText()).replace(/[^0-9]/g,"")==="29727873138420889760160");
  report.locked=[];
  for(const button of await dialog.locator(".wo-tools button").all()){
    await button.click();
    const stats=await dialog.locator(".wo-stats").innerText();
    report.locked.push({goal:await button.innerText(),stats});
  }
  check("The locked economy loadout displays both verified Yang items",await dialog.locator("tbody tr").nth(11).innerText().then(s=>s.includes("夜叉"))&&await dialog.locator("tbody tr").nth(12).innerText().then(s=>s.includes("夜叉")));
  await page.screenshot({path:join(out,"locked.png")});
  const compare=dialog.getByRole("button",{name:"同分替换",exact:true});
  const reset=dialog.getByRole("button",{name:"还原推荐",exact:true});
  const finish=dialog.getByRole("button",{name:"结束替换",exact:true});
  const changeAt=(bit)=>rows.nth(bit).locator("select.wo-choice");
  const selectedAt=(bit)=>rows.nth(bit).locator("td").nth(1).locator(":scope > span").first();
  const beforeSwap=await dialog.locator(".wo-stats").innerText();
  const optionsStart=Date.now();
  await compare.click();
  await changeAt(5).waitFor();
  report.substitutionMs=Date.now()-optionsStart;
  report.singleSubstitutions=await dialog.locator("select.wo-choice option:not([disabled])").count();
  check("All same-modifier substitutions in locked economy",report.singleSubstitutions===13);
  check("The held hand cannot be replaced by a tie",await changeAt(1).count()===0);
  check("The spare Yang item is offered on both sides",await changeAt(11).locator('option[value="37"]').count()===1&&await changeAt(12).locator('option[value="37"]').count()===1);
  await changeAt(5).selectOption("858");
  await changeAt(12).selectOption("37");
  await dialog.locator(".wo-switch span").filter({hasText:"已替换 2 处"}).waitFor();
  const labels=await Promise.all([5,11,12].map(b=>selectedAt(b).innerText()));
  check("Preview shows the selected glove and two distinct Yang cores",labels[0].includes("侍大将中铠")&&labels[0].includes("181级 +19")&&labels[1].includes("186级 +39")&&labels[2].includes("180级 +15"));
  check("The active new Yang is no longer offered on the other side",await changeAt(11).locator('option[value="37"]').count()===0);
  check("Preview retains the original modifier values",await dialog.locator(".wo-stats").innerText()===beforeSwap);
  check("Replacement indicators match the two local changes",await dialog.locator('tr[data-replaced="true"]').count()===2);
  check("Same-score controls fit the dialog",await dialog.evaluate(n=>[n,...n.querySelectorAll(".wo-body,table")].every(x=>x.scrollWidth<=x.clientWidth+1)));
  await rows.nth(12).scrollIntoViewIfNeeded();
  await page.screenshot({path:join(out,"alternatives.png")});
  await reset.click();
  check("Reset returns both original items",await dialog.locator('tr[data-replaced="true"]').count()===0&&await reset.isDisabled());
  await changeAt(12).selectOption("37");
  await finish.click();
  check("Closing the preview restores the original layout",await compare.isVisible()&&await dialog.locator('tr[data-replaced="true"]').count()===0);
  await compare.click();
  await changeAt(5).selectOption("858");
  await dialog.locator(".wo-tools button").first().click();
  check("Changing the goal discards the preview",await compare.isVisible()&&await dialog.locator("select.wo-choice").count()===0);
  await dialog.locator(".wo-tools button").last().click();
  await compare.click();
  await changeAt(5).selectOption("858");
  await swords.selectOption({index:1});
  await dialog.locator("[data-search=complete]").waitFor();
  check("Changing the held hand discards the preview",await compare.isVisible()&&await dialog.locator("select.wo-choice").count()===0);
  await swords.selectOption({index:1});
  check("Repeated selection of the locked hand is a no-op",await dialog.getAttribute("data-phase")==="ready"&&await coverage.isVisible());
  const tested=[];
  for(const selector of await swords.locator("option").all()){
    const id=await selector.getAttribute("value");
    if(!id)continue;
    await swords.selectOption(id);
    await dialog.locator("[data-search=complete]").waitFor();
    const row=dialog.locator("tbody tr").nth(1);
    check("Selected dual reflected in results",await row.locator("td").nth(1).innerText().then(s=>s.includes("保留")||s.includes("级")));
    tested.push(id);
  }
  check("All fifteen hand locks",new Set(tested).size===15);
  await swords.selectOption({index:1});
  await dialog.locator("tbody tr").nth(1).locator("td:last-child").filter({hasText:/^1$/}).waitFor();
  check("Lock one weapon",true);
  await dialog.locator("summary").first().click();
  await dialog.locator("summary").last().click();
  await dialog.locator("details p").first().scrollIntoViewIfNeeded();
  await page.screenshot({path:join(out,"details.png")});
  await page.keyboard.press("Escape");
  await leaveModifiers(panel);
  await openModifiers(panel,open);
  await dialog.locator(".wo-top button").first().click();
  await leaveModifiers(panel);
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
