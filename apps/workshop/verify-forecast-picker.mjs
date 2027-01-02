// Build the real forecast tabs and their styles from source, including on clean CI runners.
import { build } from "esbuild";
import { arcTone, withDarkTheme } from "./dark-theme.mjs";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
const flag = process.argv.indexOf("--out-dir");
const folder = (flag >= 0 && process.argv[flag + 1]) || process.env.NIOH3_UI_OUTPUT ||
  join(process.env.NIOH3_BUILD_ROOT || "D:/Nioh3_v080_deliverables", "tmp", "forecast-picker");
const widths = [1120, 1280, 1600];
const pageErrors = [];
import { chromium } from "playwright";
import assert from "node:assert/strict";
const mocks = {
  "save-workspace": `
const entries=[32,0,0].map((val,k)=>{const bytes=new Uint8Array(232);bytes[27]=val;bytes[48]=5;bytes[51]=k===2?0:k===0?1:3;for(let i=0;i<6;i++){bytes[52+24*i]=1;bytes[56+24*i]=20+i};return {slot_index:k,header:{seed:123+k,rarity:5},effects:[],record_hex:Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('')}});
const selected={save_id:'a',save_slot:0,summary:{play_time_seconds:3600,saved_at_unix:1798400000,playthrough:4,character_level:536}};
window.scans=0;
export const discoverSaves=async()=>{window.scans++;return [selected]},selectSave=async()=>{},runtimeObserver=null;
const state={selected,inventory:{save_id:'a',source_sha256:'b',entries},busy:false};
export const saveSession={subscribe:()=>()=>{},getSnapshot:()=>state},saveObserver={getSnapshot:()=>({}),run:async f=>f()};
window.plans=[];window.predict=0;window.simulations=[];
window.review={preview:async params=>{
  window.simulations.push(params);
  const seed=params.seed;
  if(window.delaySimulation)await new Promise(done=>window.releaseSimulation=done);
  return {candidate:{seed},forecast_record:entries[1].record_hex,reference_id:null};
}};
window.nioh={handshake:async()=>({context:{production_authority:true,game_file_version:'3.1.1.0',context_digest:'a'.repeat(64)}})};
window.operations={execute:async({method,params})=>{
const row={level:180,plus:15,rarity:5,slot_index:0,item_id:1,effects:[{index:0,effect_id:100},{index:1,effect_id:101}]};
if(method==='save.character')return {save_id:'a',source_sha256:'b',equipment_slots:4,equipment:[
  {...row,effects:[...row.effects,{index:2,effect_id:100},{index:3,effect_id:101}]},
  {...row,slot_index:1,rarity:2,effects:[...row.effects,{index:2,effect_id:102,star:true}]},
  {...row,slot_index:3,rarity:1},
  {...row,item_id:2,slot_index:2,grace_candidate:true,effects:[{index:0,effect_id:201},{index:1,effect_id:100}]}
]};
if(method==='save.soul_core_search'){
  window.soul=params;
  return {soul_core_pool:params.slot_index===3?[]:[102,103,105],editable_mask:[12,4,0,0][params.slot_index],status:params.target_effect_ids.length?'step_limit':'preview',moves:[]}
}
if(method==='save.grace_search')return {grace_slot:0,sequence:[201,202],cycle_start:0,targets:[202],editable_mask:3,status:params.target?'found':'preview',
  moves:params.target?[{slot:1,effect:101,value:0,next:202},{slot:0,effect:202,value:0,next:0}]:[]};
if(method==='save.scroll_completion_plan'){
  window.plans.push(params);
  const steps=[1,2].map(step=>({
    step,action:"keep",target_slot:null,replaced_effect_id:null,gained_effect_id:null,gained_value:null,gained_roll:null,
    painting_slot:null,painting_effect_id:null,attempt_preserved:params.preservation_threshold===10000,
    attempts_before:1,attempts_after:params.preservation_threshold===10000?1:0,counter_after:step,pity_after:step,
    result_effects:[{slot:0,effect_id:20,value:1,roll_percent:80,star:false,is_grace:false,is_locked:true}]
  }));
  return {status:"found",reason_code:null,reason_detail:null,reason_effect_ids:[],solutions:[{steps}],
    metrics:{expanded_states:2,discovered_states:3,elapsed_ms:1,deepest_complete_depth:2,all_ties_enumerated:true}}
}
window.predict++;
if(window.rounds){
  const hex=params.record_hex,at=i=>parseInt(hex.slice(i*2,i*2+2),16),put=(h,i,v)=>h.slice(0,i*2)+v.toString(16).padStart(2,'0')+h.slice(i*2+2);
  const counter=at(12);
  return {completion_prediction:{ordinary_completion_only:true,attempts:at(51),counter,candidates:[],painting:{eligible:false,success:false,draw:0,threshold:0},
    branches:[{choice:null,painting_effect:null,record_hex:put(put(hex,51,at(51)-1),12,counter+1)}]}};
}
return {completion_prediction:{painting:{eligible:true},branches:[{choice:null,record_hex:entries[0].record_hex,painting_effect:{slot:5,effect_id:12}}]}}}};
`,
  "pc30001-data": `export const installedEffects=new Map(),pc30001=true,installedRollWindows=[],installedLevelCurve=[];
["通往畜生道的指引","通往无色界的指引","心之深奥","精髓并存（共通）","对人战术","对妖战术","负面效果持续时间缩短","道具掉落率","武之深奥","体之深奥","固定词条","灵力增加量","灵力增加量"].forEach((name,i)=>installedEffects.set(i+10,{name,names:{"zh-CN":name},scope:32,scroll_special:i<2,star:i===2,raw_rarity_tier:i<2?5:i===12?1:4,journey_start:i===12?1:4,conflict_lo:[4,5,10].includes(i)?8:0}));
for(const [id,name] of [[100,'中段武技精力伤害'],[101,'残心精力恢复量'],[102,'对伤害的反映（智）'],[103,'风属性伤害'],[104,'雷属性伤害'],[105,'风属性伤害'],[106,'风属性伤害'],[201,'不动明王的恩宠'],[202,'思兼神的恩宠']]){
  installedEffects.set(id,{name,names:{'zh-CN':name},scope:id<200?16:1,star:id>=102&&id<200,grace:id>200});
}`,
  "equipment-facets": `export const facetsOf=id=>id===1?{major:'魂核'}:{major:'武器',type:'刀'},setOf=()=>null,itemCatalog={1:['冰柱女的魂核'],2:['刀']};`,
  "operation-feedback": "export const commitWarning=()=>null;",
  collections: "export const collectionKey=()=>null;",
  "prepared-live-batch": "export class PreparedLiveBatchOwner {}",
  presentation:
    "export const localizeName=x=>x,localizeFormat=(x,v)=>Object.entries(v).reduce((s,[k,w])=>s.replace('{'+k+'}',w),x),localize=x=>x,currentLocale=()=> 'zh-CN',useUiLocale=currentLocale;",
  StarIcon: "export const StarIcon=()=>null,LockMark=()=>null;",
  model: "export const toRecordTransferCount=()=>1,data={editorIdentities:{}};",
  Notice: "export const Notice=({text})=>text;",
  SupportPrompt: "export const UseSupportPrompt=()=>null;",
  "public-errors": "export const isStaleSnapshotError=()=>false,errorText=String;",
};
const ctx = await build({
  stdin: {
    contents: `
      import React from "react";
      import { createRoot } from "react-dom/client";
      import { AffixForecastHub } from "./apps/workshop/AffixForecastHub";
      import "./apps/workshop/theme-tokens.css";
      import "./apps/workshop/style.css";
      import "./apps/workshop/arc.css";
      import "./apps/workshop/review-departure.css";
      createRoot(document.getElementById("root")).render(<AffixForecastHub/>);
    `,
    loader: "tsx",
    resolveDir: process.cwd(),
  },
  bundle: true,
  loader: { ".woff2": "dataurl" },
  outdir: "tmp",
  write: false,
  plugins: [
    {
      name: "stubs",
      setup(b) {
        b.onResolve({ filter: /.*/ }, (a) => {
          const name = a.path.split("/").pop();
          if (name in mocks) return { path: name, namespace: "stub" };
        });
        b.onLoad({ filter: /.*/, namespace: "stub" }, (a) => ({
          contents: mocks[a.path],
          resolveDir: process.cwd(),
        }));
      },
    },
  ],
});
const browser = await chromium.launch(
  process.env.NIOH3_BROWSER_CHANNEL
    ? { channel: process.env.NIOH3_BROWSER_CHANNEL }
    : {},
);
const p = await browser.newPage({ viewport: { width: 1600, height: 950 } });
p.setDefaultTimeout(8000);
try {
  p.on("pageerror", (e) => pageErrors.push(e.message));
  await p.setContent(
    '<div class="shell" id="root" style="display:grid;grid-template-columns:1fr;height:900px;"></div>',
  );
  const stylesheet = ctx.outputFiles.find((file) => file.path.endsWith(".css"));
  assert.ok(stylesheet?.text, "Expected bundled forecast styles");
  await p.addStyleTag({ content: withDarkTheme(stylesheet.text, arcTone) });
  await p.addScriptTag({
    content: ctx.outputFiles.find((f) => f.path.endsWith(".js")).text,
  });
  const q = p.locator("#af-target-query"),
    opts = p.locator(".af-target-option"),
    btn = p.getByRole("button", { name: "计算最短路径" });
  const pick = async (n) => {
    await q.click();
    await opts.filter({ hasText: n }).first().click();
    assert.equal(await opts.count(), 0);
  };
  await q.waitFor();
  assert.ok(await btn.isDisabled());
  assert.match(await p.locator("#af-plan-reason").innerText(), /先添加/);
  assert.equal(await opts.count(), 0);
  await q.click();
  const tiers = await opts
    .locator("[data-affix-tier]")
    .evaluateAll((els) =>
      els.slice(0, 4).map((e) => getComputedStyle(e).color),
    );
  assert.notEqual(tiers[0], tiers[2]);
  assert.equal(
    await opts.locator(".scroll-effect-rarity").count(),
    await opts.count(),
  );
  await q.press("Escape");
  assert.equal(await opts.count(), 0);
  await pick("对妖战术");
  assert.ok(await btn.isEnabled());
  await pick("对人战术");
  assert.ok(await btn.isDisabled());
  assert.equal(await p.locator(".af-target-chip.is-conflict").count(), 2);
  await p.waitForFunction(() =>
    [...document.querySelectorAll(".af-target-chip.is-conflict")].every(
      (el) => getComputedStyle(el).borderColor === "rgb(196, 43, 28)",
    ),
  );
  await p.locator(".af-target-chip").first().click();
  assert.ok(await btn.isEnabled());
  await p.locator(".af-matrix-row input").first().check();
  assert.equal(await p.locator(".is-conflict").count(), 2);
  await p.locator(".af-matrix-row input").first().uncheck();
  // One name covers both effects by default; the expander targets exactly one.
  await p.locator(".af-target-chip").first().click();
  await pick("灵力增加量");
  assert.match(await p.locator(".af-target-chip").innerText(), /2 种都算/);
  await btn.click();
  assert.deepEqual(await p.evaluate(() => window.plans.at(-1).target_effect_groups), [[21, 22]]);
  await p.getByText("展开修改条件", { exact: false }).click();
  await p.locator(".af-target-chip").first().click();
  await q.click();
  await p.locator(".af-target-expand").click();
  const exact = p.locator(".af-target-variant");
  assert.equal(await exact.count(), 2);
  await exact.filter({ hasText: "一周目起" }).click();
  assert.match(await p.locator(".af-target-chip").innerText(), /一周目起/);
  await q.click();
  assert.equal(await opts.filter({ hasText: "灵力增加量" }).count(), 0);
  await q.press("Escape");
  await btn.click();
  assert.deepEqual(await p.evaluate(() => [window.plans.at(-1).target_effect_ids, window.plans.at(-1).target_effect_groups]), [[22], [[22]]]);
  await p.getByText("展开修改条件", { exact: false }).click();
  await p.locator(".af-target-chip").first().click();
  await pick("对人战术");
  await p.evaluate(() => { window.plans.length = 0; });
  const scrollRows = p.locator(".af-body .inventory-list button");
  const expand = p.getByText("展开修改条件", { exact: false });
  const step = p.locator(".af-step input").first();
  // The selected default row and its explicit selection must be the same owner.
  await btn.click();
  await step.check();
  await scrollRows.first().click();
  assert.ok(await step.isChecked());
  assert.equal(await p.getByText("需百夜香", {exact: true}).count(), 1);
  assert.equal(await p.locator(".af-step").nth(1).getByText("百夜香", {exact:true}).count(), 1);
  await expand.click();
  assert.equal(await p.evaluate(() => window.plans.length), 1);
  await p.locator(".af-params-bar input[type=checkbox]").uncheck();
  await p.locator(".af-params-bar input[type=number]").last().fill("10000");
  await btn.click();
  await step.waitFor();
  assert.equal(await p.getByText("需百夜香", {exact:true}).count(), 0);
  assert.equal(await p.locator(".af-step .af-pill-red").count(), 0);
  await expand.click();
  await scrollRows.nth(1).click();
  assert.equal(await p.locator(".af-target-chip").count(), 0);
  const revision = p.locator(".af-matrix-paint-preview");
  await revision.waitFor();
  assert.match(await revision.innerText(), /#6/);
  assert.match(await p.locator(".af-paint-info").innerText(), /#6/);
  assert.equal(await p.locator(".af-matrix-row input").count(), 7);
  await p.getByRole("button", {name:/锁定此添画/}).click();
  await pick("心之深奥");
  await btn.click();
  await step.waitFor();
  assert.equal(await p.evaluate(() => window.plans.at(-1).lock_default_painting), true);
  await expand.click();
  const simulate = p.getByRole("button", {name:/按绘卷 ID 模拟新绘卷/});
  const dialog = p.locator(".af-body dialog");
  const submit = dialog.getByRole("button", {name:"模拟", exact:true});
  await simulate.click();
  await dialog.locator("input[name=seed]").fill("441187179");
  await dialog.locator("input[name=level]").fill("190");
  await submit.click();
  await dialog.waitFor({state:"hidden"});
  assert.match(await p.locator(".af-summary-bar").innerText(), /441187179/);
  const params = await p.evaluate(() => window.simulations.at(-1));
  assert.deepEqual(params, {seed:441187179, level:190, rarity:4, revision:2,playthrough:5,
    calamity_extra:false, forecast:true, retain:false});
  await simulate.click();
  await dialog.locator("input[name=seed]").fill("897778359");
  await p.evaluate(() => window.delaySimulation = true);
  await submit.click();
  await p.waitForFunction(() => !!window.releaseSimulation);
  await p.keyboard.press("Escape");
  await dialog.waitFor({state:"hidden"});
  await p.evaluate(() => {window.releaseSimulation();window.delaySimulation=false;});
  await p.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  assert.equal(await p.evaluate(() => window.simulations.at(-1).calamity_extra), true);
  assert.match(await p.locator(".af-summary-bar").innerText(), /441187179/);
  // The round-by-round forecast lives here, folded until it is wanted.
  const rounds = p.locator(".af-scroll .scroll-completion");
  await scrollRows.nth(1).click();
  assert.equal(await rounds.evaluate(el => el.open), false);
  await rounds.locator("summary").first().click();
  await p.evaluate(() => window.rounds = true);
  await rounds.locator("[data-action=predict]").click();
  await rounds.locator(".completion-round").waitFor();
  assert.ok(await rounds.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
  await rounds.scrollIntoViewIfNeeded();
  await mkdir(folder, { recursive: true });
  await p.screenshot({ path: join(folder, "round-forecast.png") });
  await p.evaluate(() => window.rounds = false);
  await rounds.locator("summary").first().click();
  for (const w of [1600, 1280, 1120]) {
    await p.setViewportSize({ width: w, height: 900 });
    for (const k of [0, 1, 2]) {
      await p.locator(".inventory-list button").nth(k).click();
      await p.waitForTimeout(60);
      const measure = () =>
        p.evaluate(() =>
          [
            ".af-config-left",
            ".af-config-right",
            ".af-params-bar",
            ".af-config-actions",
          ].map((s) =>
            Math.round(
              document.querySelector(s).getBoundingClientRect().bottom,
            ),
          ),
        );
      const before = await measure();
      const n = await p.evaluate(() => window.predict);
      const incense = p.locator(".af-params-bar input[type=checkbox]");
      await incense.uncheck();
      await p.waitForTimeout(50);
      assert.equal(await p.evaluate(() => window.predict), n);
      assert.deepEqual(await measure(), before);
      if (k === 2)
        assert.match(await p.locator("#af-plan-reason").innerText(), /次数/);
      await incense.check();
      assert.ok(Math.abs(before[1] - before[3]) < 3);
    }
  }
  const tab = (index) => p.locator(".affix-hub .page-bar nav button").nth(index).click();
  const save = p.locator(".af-save .save-picker");
  await tab(2);
  const field = p.locator("#sc-target-query");
  const choices = p.locator(".sc-picker .af-target-option");
  await field.click();
  assert.equal(await choices.count(), 3);
  assert.ok(await choices.filter({ hasText: "雷属性伤害" }).isDisabled());
  await field.fill("雷");
  assert.equal(await choices.count(), 1);
  assert.match(await p.locator(".sc-picker-note").innerText(), /现在洗不出来/);
  await field.press("Escape");
  assert.equal(await choices.count(), 0);
  await field.fill("风");
  await choices.first().click();
  assert.equal(await choices.count(), 0);
  await field.click();
  await choices.filter({ hasText: "对伤害" }).click();
  await p.locator(".sc-actions input").fill("6");
  await p.locator(".sc-actions .primary").click();
  const soul = await p.evaluate(() => window.soul);
  assert.equal(soul.max_depth, 6);
  assert.deepEqual(soul.target_effect_groups, [[103, 105], [102]]);
  assert.equal(soul.replace_mask, 12);
  await p.locator(".sc-chosen .af-target-chip").first().click();
  await field.click();
  await p.locator(".sc-picker .af-target-expand").click();
  await p.locator(".sc-picker .af-target-variant").filter({ hasText: "#2" }).click();
  await p.locator(".sc-actions .primary").click();
  assert.deepEqual(await p.evaluate(() => window.soul.target_effect_groups), [[102], [105]]);
  const cores = p.locator(".sc-layout .ef-list button");
  await cores.nth(1).click();
  await field.click();
  await choices.filter({ hasText: "风属性" }).click();
  assert.match(await p.locator(".sc-work .af-target-label").innerText(), /1\/1/);
  await field.click();
  assert.ok(await choices.filter({ hasText: "对伤害" }).isDisabled());
  await field.press("Escape");
  const gates = p.locator(".sc-work .effect-line input");
  assert.ok(await gates.nth(0).isDisabled());
  assert.ok(await gates.nth(1).isDisabled());
  await gates.nth(2).check();
  assert.ok(await p.locator(".sc-actions .primary").isDisabled());
  await gates.nth(2).uncheck();
  await p.locator(".sc-actions .primary").click();
  assert.equal(await p.evaluate(() => window.soul.replace_mask), 4);
  await cores.nth(2).click();
  await p.getByText(/当前稀有度无法洗出/).waitFor();
  assert.ok(await field.isDisabled());
  await cores.first().click();
  await field.click();
  await tab(1);
  await p.locator(".ef-target-row .primary").click();
  await p.locator(".ef-step").last().waitFor();
  assert.equal(await p.locator(".ef-step").count(), 2);
  await p.locator(".ef-step-check").first().click();
  assert.ok(await p.locator(".ef-step-check input").first().isChecked());
  await p.locator(".ef-step-btn").last().click();
  assert.equal(await p.locator(".ef-step-btn").last().getAttribute("aria-pressed"), "true");
  for (const width of widths) {
    await p.setViewportSize({ width, height: 900 });
    const gap = await p.locator(".ef-step-text").first().evaluate((el) =>
      el.lastElementChild.getBoundingClientRect().left - el.firstElementChild.getBoundingClientRect().right);
    assert.ok(gap >= 0 && gap <= 14);
    const centers = await save.locator(":scope > button, .save-select-face").evaluateAll((els) =>
      els.map((el) => {const r=el.getBoundingClientRect();return r.y+r.height/2;}));
    assert.equal(centers.length, 4);
    assert.ok(Math.max(...centers) - Math.min(...centers) <= 2);
  }
  await tab(2);
  assert.equal(await choices.count(), 0);
  assert.equal(await p.locator(".save-picker").count(), 1);
  assert.equal(await p.evaluate(() => window.scans), 1);
  const depth = await p.locator(".sc-actions input").boundingBox();
  const action = await p.locator(".sc-actions .primary").boundingBox();
  assert.ok(depth.x < action.x && Math.abs(depth.y - action.y) < 3);
  for (const selector of [".ef-card-top strong", ".ef-card-lv"]) {
    const bg = await p.locator(".sc-layout " + selector).first().evaluate((el) => getComputedStyle(el).backgroundColor);
    assert.equal(bg, "rgba(0, 0, 0, 0)");
  }
  assert.deepEqual(pageErrors, []);
  await mkdir(folder, { recursive: true });
  await writeFile(join(folder, "forecast-picker.json"), JSON.stringify({
    pass: true, widths, source: "fixture", sharedPicker: true, tabs: 3, pageErrors,
    soulCoreLimits: [0,1,2], protectedInnates:true,
    seedModes: ["normal","deep"], lateReplyIgnored:true, retainedChecklist:true, revisionSlot:6, attemptPreservation:true,
  }, null, 2) + "\n");
  console.log("PASS");
} catch (e) {
  console.log((await p.locator("body").innerText()).slice(0, 390));
  throw e;
} finally {
  await browser.close();
}
