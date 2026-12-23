/** Offline Chromium acceptance. Feed the installed_compact_selection and routine_read_trace_is_bounded
 * test exports via NIOH3_SELECTION_FIXTURE_DIR. No game process, save or native operation is used. */
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";

const here = import.meta.dirname;
const source = process.env.NIOH3_SELECTION_FIXTURE_DIR ?? process.env.TEMP;
const output = process.env.NIOH3_UI_OUTPUT ?? join(process.env.NIOH3_BUILD_ROOT, "deliverables/v0822-planning");
await mkdir(output, { recursive: true });
const fixture = await readFile(join(source, "selection.json"), "utf8");
const host = await readFile(join(source, "selection-host.log"), "utf8");
const calibration = await readFile(
  join(here, "../../crates/nioh3-protected/data/skill_capacity_map_calibration.json"),
  "utf8",
);
const hash = (value) => createHash("sha256").update(value).digest("hex");
const result = await build({
  stdin: {
    resolveDir: here,
    loader: "tsx",
    contents: `
    import React from "react";
    import {createRoot} from "react-dom/client";
    import {flushSync} from "react-dom";
    import {EffectPicker,pickerScope} from "./EffectPicker";
    import {installedEffects,markUnavailable} from "../tauri/pc30001-data";
    import {createDiagnosticInvoker} from "../desktop/src/invoke-with-diagnostics";
    import {selectEquipment} from "./equipment-reads";
    import {setUiLocale} from "./presentation";
    const banners=location.pathname==="/banners";
    markUnavailable(banners?"RESOURCE_MISMATCH: RESOURCE_MISMATCH: PC30001_INVALID_DATA: archive 03 member 351 reasons=magic secret":"");
    window.setTestLocale=setUiLocale;
    const metrics = window.metrics = {calls:[],logs:[],active:0,peak:0,duplicates:0,overload:0,stale:0};
    const inflight = new Set();
    const {definitions,cases} = window.fixture;
    const ref={save_id:"sample",path:"D:/synthetic/sample",account_id:"1",save_slot:0};
    const inventory={save_id:"sample",account_id:"1",snapshot_id:"test",source_sha256:"a".repeat(64),entries:[],empty_slots:1};
    const rows=cases.map(({params:p,result},i)=>({
      slot_index:i+1,item_id:p.item_id,appearance_id:p.item_id,level:p.level,level_before_forge:p.level,rarity:p.rarity,
      quantity:1,plus:0,hell:false,familiarity:p.familiarity,inventory_key:i+1,seed:1,
      effects:p.slots.map(s=>({...s,familiarity_applied:s.original_applied,star:false,value:1,roll:1})),
      audit:{natural:true,verdict:"natural",findings:[],info:[]},
    }));
    rows.push({...rows[0],item_id:0x98d8,appearance_id:0x98d8,slot_index:3,inventory_key:3,hell:true,hell_skill:0x99af,
      effects:[0xe9b1,0x6503,0x5737,0xff4d,0x71f6].map((effect_id,index)=>({index,effect_id,value:1,star:index===1})),
      audit:{natural:true,verdict:"natural",findings:[],info:[{code:"crucible_r5_purification_five_affixes"}]}});

    const raw = async (channel,value)=>{
      if(channel==="review:log"){ metrics.logs.push(value);return; }
      const {method,params}=value;
      metrics.calls.push(method);
      if(method==="save.discover")return {saves:[ref]};
      if(method==="save.inventory")return inventory;
      if(method==="save.operations")return {operations:[]};
      if(method==="save.backups")return {backups:[]};
      if(method==="save.character")return {save_id:"sample",source_sha256:inventory.source_sha256,currencies:{amrita:0,gold:0},equipment_slots:rows.length,equipment:rows,items:[]};
      if(method==="save.skill_capacity")return {source_sha256:inventory.source_sha256,map_calibration:window.calibration,skill_capacity:{
        dlc2:true,summary:["common","samurai","ninja"].map(category=>({category,total:3,base:3,added:0,notes_held:0,scrolls_held:0,explained_note_units:0,gap_notes:0})),
        map_points:[],regions:[],missions:[],shops:[],enemies:[],markers:[]}};
      if(method==="runtime.player_status")return {player_edit:{state:"idle"}};
      if(method==="runtime.prestige_status")return {prestige_edit:{state:"idle"}};
      if(method==="runtime.compatibility")return {compatibility:{present:false,differences:[],hard_blocks:[]}};
      if(method.endsWith(".equipment_definitions"))return definitions;
      if(!method.endsWith(".equipment_selection"))return {};
      const key=JSON.stringify(value);
      if(inflight.has(key))metrics.duplicates++;
      inflight.add(key); metrics.peak=Math.max(metrics.peak,++metrics.active);
      try{
        if(metrics.active>8){metrics.overload++;throw Error("TOO_MANY_REQUESTS");}
        await new Promise(resolve=>setTimeout(resolve,params.item_id%3+5));
        if(params.item_id===0x98d8)return {definitions_revision:definitions.definitions_revision,rules:{...params,known:true,
          roles:["hell","random","random","random","grace"],familiarity_cap:99900},familiarity_active:false,
          comparison:{random:[],hell:[],skill:[],grace:[]},pools:{random:[],hell:[],skill:[]},
          slots:params.slots.map(({index,effect_id})=>({index,effect_id,state:"unavailable",familiarity_active:false}))};
        const sample=cases.find(x=>x.params.item_id===params.item_id);
        const reply=structuredClone(sample.result);
        reply.rules.mode_mask=params.mode_mask;
        reply.rules.level=params.level;
        for(const slot of reply.slots)if(slot.entries)slot.entries.level=params.level;
        return reply;
      }finally{inflight.delete(key);metrics.active--;}
    };
    const invoke=createDiagnosticInvoker(raw);
    const empty=async()=>({});
    window.operations={execute:cmd=>invoke("operations:execute",cmd),current:async()=>({job:null,busy:false}),snapshot:empty};
    window.nioh={searchCatalog:empty,handshake:empty,currentSearch:empty,checkFeasibility:empty};
    window.review={release:empty,windowAction:empty,update:async()=>({phase:"current"}),gameInstallation:async()=>banners?{compatibility:{status:"mismatch",version_mismatch:true},file_version:"test"}:null,favorites:async()=>[],log:empty};
    window.support={exportDiagnostics:empty,diagnostics:async()=>({version:"0.8.21"})};
    window.preferences={getLocale:async()=>"zh-CN",setLocale:empty};
    window.stress=async()=>{
      let generation=0;
      const tasks=[];
      for(let i=0;i<100;i++){
        generation=i;
        const p={...cases[i%2].params,level:100+(i%40)};
        const current=()=>generation===i;
        const run=()=>selectEquipment("runtime",p,current).then(()=>{ if(!current())metrics.stale++; })
          .catch(e=>{if(current() || !String(e).includes("OBSOLETE_READ"))throw e;});
        tasks.push(run(),run());
        if(i%10===0)await new Promise(r=>setTimeout(r,2));
      }
      await Promise.all(tasks);
    };
    window.verifyCapability=async()=>{
      const orig=window.operations.execute;
      const methods=[];
      let rejectLate;
      let active=true;
      window.operations.execute=cmd=>{
        methods.push(cmd.method);
        if(cmd.params.level===151)return new Promise((_,reject)=>{rejectLate=reject;});
        return orig(cmd);
      };
      try {
        const read=(level,current)=>selectEquipment("runtime",{...cases[0].params,level},current);
        const stale=read(151,()=>active).then(()=>{throw Error("stale success");},error=>String(error));
        await read(152,()=>true);
        active=false;
        rejectLate(Error("UNKNOWN_METHOD"));
        await stale;
        await read(153,()=>true);
        return methods;
      } finally {window.operations.execute=orig;}
    };
    if(location.pathname==="/pickers"){
      const root=createRoot(document.getElementById("root"));
      const names=["刺击伤害","空中攻击伤害","近距离攻击伤害（无伤）"];
      const candidates=Array.from({length:3996},(_,i)=>({id:i+1,star:true,min:i<4?104:107,max:i<4?110:113}));
      for(let i=0;i<6;i++) {
        const name=names[Math.floor(i/2)];
        installedEffects.set(i+1,{names:{"zh-CN":name,"en-US":name,"ja-JP":name},raw_rarity_tier:3+i%2,star:true,journey_start:1});
      }
      const label=c=>"✦ "+(names[Math.floor((c.id-1)/2)]||("Effect "+c.id));
      const beforeCold={...window.counts};
      const coldCandidates=new Proxy(candidates,{get(target,key){
        if(key===Symbol.iterator || key==="map" || key==="filter" || key==="find")throw Error("Closed picker traversed scope");
        return Reflect.get(target,key);
      }});
      flushSync(()=>root.render(<EffectPicker candidates={coldCandidates} value="1" label={label}
        provideCandidates={()=>{throw Error("Closed picker requested conflicts");}} accessibleName="Cold" onPick={()=>{}}/>));
      window.coldDelta=Object.fromEntries(Object.keys(beforeCold).map(k=>[k,window.counts[k]-beforeCold[k]]));
      window.draw=(n,locale="zh-CN")=>{
        setUiLocale(locale);
        const indexedScope=pickerScope(candidates,label,locale);
        flushSync(()=>root.render(<div style={{width:520,padding:20}} data-refresh={n}>
          {Array.from({length:7},(_,i)=><EffectPicker key={i} indexedScope={indexedScope} candidates={candidates} value={String(i%6+1)}
             label={label} accessibleName={"Slot "+i} onPick={()=>{}}/>)}
        </div>));
      };
      window.draw(0);
    } else require("./main");
  `,
  },
  bundle: true,
  write: false,
  outdir: "out",
  minify: true,
  platform: "browser",
  format: "iife",
  jsx: "transform",
  jsxFactory: "localizedElement",
  tsconfigRaw: { compilerOptions: { jsx: "react", jsxFactory: "localizedElement" } },
  inject: [join(here, "presentation-jsx.ts")],
  external: ["game-reference.png"],
  loader: { ".woff2": "dataurl" },
  define: { "process.env.NODE_ENV": '"production"' },
  plugins: [
    {
      name: "picker-work-counters",
      setup(builder) {
        builder.onLoad({ filter: /[\\/](EffectPicker\.tsx|effect-disambiguation\.ts)$/ }, async ({ path }) => {
          let contents = await readFile(path, "utf8");
          for (const [token, metric] of [
            ["const needle = filter.trim()", "filters"],
            ["return foldPayloadDuplicates(", "folds"],
            ["const out: (C | PickerCandidate)[]", "lists"],
            ["index = collisionIndex<", "indexes"],
            ["return computeEffectValueRange(", "sweeps"],
          ]) {
            contents = contents.replace(token, "window.counts." + metric + "++; " + token);
          }
          return { contents, loader: path.endsWith("tsx") ? "tsx" : "ts" };
        });
      },
    },
  ],
});
const js = result.outputFiles.find((f) => f.path.endsWith(".js")).text;
const css = result.outputFiles.find((f) => f.path.endsWith(".css")).text;
const html =
  '<!doctype html><meta charset="utf-8"><style>' +
  css +
  '</style><div id="root"></div><script>window.fixture=' +
  fixture +
  ";window.calibration=" +
  calibration +
  ";window.counts={lists:0,filters:0,folds:0,indexes:0,sweeps:0};</script><script>" +
  js.replaceAll("</script", "<\\/script") +
  "</script>";
const browser = await chromium.launch({ headless: true });
try {
  const page = await browser.newPage({ viewport: { width: 1366, height: 768 } });
  page.setDefaultTimeout(7000);
  const errors = [];
  page.on("pageerror", (error) => {
    errors.push(String(error));
    console.error(error.message);
  });
  await page.route("http://fixture.test/**", (route) => route.fulfill({ contentType: "text/html", body: html }));
  await page.goto("http://fixture.test/");
  await page.locator(".shell").waitFor();
  const nav = page.locator("nav.nav > button");
  const navigate = async (i) => {
    await nav.nth(i).click();
    await page.waitForFunction(
      (index) => document.querySelectorAll("nav.nav > button")[index].classList.contains("active"),
      i,
    );
  };
  await navigate(4);
  await page.locator('[data-row="equipment-1"]').waitFor();
  const counts = () =>
    page.evaluate(
      () =>
        window.metrics.calls.filter((m) => /equipment_(selection|definitions|rules)|effect_values/.test(m)).length,
    );
  const selection = [];
  for (const slot of [1, 2, 1]) {
    const before = await counts();
    await page.locator('[data-row="equipment-' + slot + '"]').click();
    await page.waitForFunction(
      () =>
        document.querySelectorAll(".character-effects input[role=combobox]").length === 7 &&
        window.metrics.active === 0,
    );
    await page.waitForTimeout(75);
    selection.push((await counts()) - before);
  }
  assert.deepEqual(selection, [2, 1, 0]);
  const cold = await page.evaluate(() => window.metrics);
  assert.equal(cold.calls.filter((x) => x.endsWith(".equipment_definitions")).length, 1);
  assert.ok(await page.getByText(/符合游戏原生的地狱武器净化异常/).count());
  await page.locator('[data-row="equipment-3"]').click();
  const notices = [];
  for (const [locale, text] of [
    ["zh-CN", "符合游戏原生的地狱武器净化异常"],
    ["en-US", "Matches a game bug"],
    ["ja-JP", "地獄武器の浄化"],
  ]) {
    await page.evaluate((lang) => window.setTestLocale(lang), locale);
    const note = page.locator(".character-detail-head small").filter({ hasText: text });
    await note.waitFor();
    assert.equal(
      await page.locator(".character-detail-head .character-verdict").innerText(),
      locale === "en-US" ? "Natural" : "自然",
    );
    assert.equal((await note.innerText()).trim(), await note.getAttribute("title"));
    const shot = "w2-natural-" + locale + ".png";
    await page.locator(".character-detail-head").screenshot({ path: join(output, shot) });
    notices.push(shot);
  }
  await page.evaluate(() => window.setTestLocale("zh-CN"));
  const tabs = [];
  for (const i of [0, 1, 2, 4, 5, 6, 5, 4, 2, 1, 0, 4]) {
    const elapsed = await page.evaluate(async (index) => {
      const button = document.querySelectorAll("nav.nav > button")[index];
      const start = performance.now();
      button.click();
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
      if (!button.classList.contains("active")) throw Error("Inactive tab " + index);
      return performance.now() - start;
    }, i);
    tabs.push({ tab: i, ms: Math.round(elapsed) });
  }
  await page.evaluate(() => window.stress());
  const metrics = await page.evaluate(() => window.metrics);
  assert.equal(metrics.duplicates + metrics.stale + metrics.overload, 0);
  assert.ok(metrics.peak <= 2);
  const reports = {};
  for (const method of ["save.character", "save.inventory", "save.backups", "save.skill_capacity"]) {
    reports[method] = metrics.calls.filter((name) => name === method).length;
    assert.equal(reports[method], 1, method);
  }
  const capability = await page.evaluate(() => window.verifyCapability());
  assert.ok(!capability.some(method=>method.endsWith(".equipment_rules")));
  assert.equal(capability.filter(method=>method.endsWith(".equipment_selection")).length,3);
  await page.goto("http://fixture.test/banners");
  for (const [locale, archive, version] of [
    ["zh-CN", "成员 351", "当前游戏程序版本不受支持"],
    ["en-US", "member 351", "This game executable version is unsupported"],
    ["ja-JP", "メンバー 351", "このゲームの実行ファイル"],
  ]) {
    await page.evaluate((lang) => window.setTestLocale(lang), locale);
    const banner = page.locator(".shell-banners");
    await banner.getByText(archive, { exact: false }).first().waitFor();
    await banner.getByText(version, { exact: false }).first().waitFor();
    assert.doesNotMatch(await banner.innerText(), /secret|RESOURCE_MISMATCH|PC30001_INVALID_DATA|reasons=/);
    assert.ok(await nav.first().isDisabled());
    const shot = "w2-archive-" + locale + ".png";
    await banner.screenshot({ path: join(output, shot) });
    notices.push(shot);
  }
  await page.goto("http://fixture.test/pickers");
  await page.waitForSelector("input[role=combobox]");
  const closed = await page.evaluate(() => {
    const before = { ...window.counts };
    const samples = [];
    for (let i = 1; i <= 35; i++) {
      const start = performance.now();
      window.draw(i);
      if (i > 5) samples.push(performance.now() - start);
    }
    const delta = Object.fromEntries(Object.keys(before).map((key) => [key, window.counts[key] - before[key]]));
    return { coldDelta:window.coldDelta, delta, p95ms: samples.sort((a, b) => a - b)[28], initial: before };
  });
  assert.ok(Object.values(closed.delta).every((n) => n === 0));
  assert.ok(Object.values(closed.coldDelta).every(n=>n===0));
  assert.equal(closed.initial.indexes, 1);
  const shots = [];
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    await page.evaluate((lang) => {
      window.draw(36, lang);
      document.documentElement.dataset.affixRarityColors = "off";
    }, locale);
    const inputs = page.locator("input[role=combobox]");
    for (let i = 0; i < 6; i++) {
      const field = inputs.nth(i),
        text = await field.inputValue();
      assert.equal((text.match(/104–110|107–113/g) ?? []).length, 1, text);
      assert.equal(await field.getAttribute("title"), text);
      assert.ok((await field.getAttribute("aria-label")).endsWith(text));
      assert.doesNotMatch(text, /(?:^|[ ·])(C|B|A|S|SS|SSS)(?:$|[ ·])/);
      assert.ok(text.includes("#" + (1 + (i % 2))));
    }
    for (const phase of ["closed", "open"]) {
      if (phase === "open") {
        await inputs.first().click();
        for (let i = 1; i <= 6; i++) {
          const row = page.locator('[role=option][data-effect-id="' + i + '"]');
          for (const label of [await row.innerText(), await row.getAttribute("aria-label")]) {
            assert.equal((label.match(/104–110|107–113/g) ?? []).length, 1, label);
            assert.doesNotMatch(label, /(?:^|[ ·])(C|B|A|S|SS|SSS)(?:$|[ ·])/);
          }
        }
      }
      const name = "w2-affixes-" + locale + "-" + phase + ".png";
      await page.screenshot({ path: join(output, name), clip: { x: 0, y: 0, width: 570, height: 540 } });
      shots.push(name);
    }
    await inputs
      .first()
      .evaluate((input) =>
        input.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "Enter", isComposing: true })),
      );
    assert.equal(await inputs.first().getAttribute("aria-expanded"), "true");
    await inputs.first().press("ArrowDown");
    assert.ok(await inputs.first().getAttribute("aria-activedescendant"));
    await inputs.first().press("Escape");
    assert.equal(await inputs.first().getAttribute("aria-expanded"), "false");
  }
  assert.deepEqual(errors, []);
  const { cases, definitions } = JSON.parse(fixture);
  const bytes = cases.map((c) => Buffer.byteLength(JSON.stringify(c.result)));
  assert.ok(Math.max(...bytes) <= 131072);
  assert.ok(cases.every((c) => !JSON.stringify(c.result).includes("definition_ids")));
  const logs = cold.logs
    .filter((line) => line.includes("equipment_selection") || line.includes("equipment_definitions"))
    .slice(0, 2)
    .join("\n");
  const logBytes = Buffer.byteLength(logs + host);
  assert.doesNotMatch(logs + host, /part=|payload=|record_hex|definition_ids/);
  assert.ok(logBytes <= 4096);
  const receipt = {
    source: execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
    bundleSha256: hash(js),
    fixtureSha256: hash(fixture),
    browser: browser.version(),
    viewport: page.viewportSize(),
    selection,
    definitionsPerEpoch: 1,
    selectionBytes: bytes,
    definitionsBytes: Buffer.byteLength(JSON.stringify(definitions)),
    routineLogBytes: logBytes,
    payloadChunks: 0,
    peak: metrics.peak,
    rapidSelections: 100,
    duplicates: metrics.duplicates,
    stale: metrics.stale,
    tooManyRequests: metrics.overload,
    closed,
    shots,
    notices,
    tabs,
    reports,
    boundary:
      "Chromium, instrumented production React bundle, scripted bridge, synthetic slots on installed table projections. Log bytes include host file and renderer messages. Tab timings measure click to two animation frames in the renderer. No native window, live operation, or CPU baseline.",
  };
  await writeFile(join(output, "w2-perf-bench.json"), JSON.stringify(receipt, null, 2) + "\n");
  console.log(JSON.stringify(receipt));
} finally {
  await browser.close();
}
