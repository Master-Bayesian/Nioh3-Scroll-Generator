import { strict as assert } from "node:assert";
import { resolve, join } from "node:path";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { parseArgs } from "node:util";
import { Ajv } from "ajv";
import { build } from "esbuild";
import { chromium } from "playwright";
import { installLoadoutFixture } from "./loadout-fixture.mjs";

const {values} = parseArgs({options:{"out-dir":{type:"string"},locale:{type:"string"}}});
const out = resolve(values["out-dir"] || join(process.env.NIOH3_BUILD_ROOT || "D:/Nioh3_v080_deliverables","deliverables/v0828-loadout-ui"));
await mkdir(out,{recursive:true});
const compiled = await build({
  stdin:{contents:"import {markUnavailable} from './apps/tauri/pc30001-data'; require('./apps/workshop/main'); markUnavailable('');",
    resolveDir:process.cwd(),loader:"ts"},
  bundle:true,write:false,outdir:out,platform:"browser",format:"iife",minify:true,jsx:"transform",
  jsxFactory:"localizedElement",tsconfigRaw:{compilerOptions:{jsx:"react",jsxFactory:"localizedElement"}},
  inject:["apps/workshop/presentation-jsx.ts"],external:["game-reference.png"],loader:{".woff2":"dataurl"},
  define:{"process.env.NODE_ENV":'"production"'},
});
const asset = suffix => compiled.outputFiles.find(f=>f.path.endsWith(suffix)).text;
const html = '<!doctype html><html><head><meta charset="UTF-8"><style>'+asset(".css")+
  '</style></head><body><div id="root"></div><script>'+asset(".js").replaceAll("</script","<\\/script")+'</script></body></html>';
const browser = await chromium.launch();
const report = {boundary:"Scripted Chromium, production Workshop components, synthetic PC 3.0.2.0/3.1.1.0 bridge only (loadout sharing, legality, rewards and both equip scopes)",
  cases:[],errors:[],screenshots:[],passed:false};
let page;
const shot = async name => {
  const path = join(out,name+".png");
  await page.screenshot({path,animations:"disabled"});
  report.screenshots.push(path);
};
const rows = () => page.locator(".topbar").evaluate(bar => {
  const buttons = [...bar.querySelectorAll("nav.nav > button, .toplinks button, .toplinks a")].filter(b=>b.clientWidth);
  const centers = buttons.map(b=>{const r=b.getBoundingClientRect();return r.y+r.height/2;}).sort((a,b)=>a-b);
  return {count:bar.querySelectorAll("nav.nav > button").length,height:bar.clientHeight,
    rows:centers.filter((y,i)=>!i || y-centers[i-1]>5).length};
});
async function measure(record,view) {
  const metrics = await page.evaluate(() => {
    const issues = [];
    const nodes = document.querySelectorAll(".character-sections,.character-sections *, .character-toolbar button, .save-picker button, .lo-panel, .lo-panel *, .lo-dialog[open], .lo-dialog[open] *");
    for (const node of nodes) {
      if (!node.clientWidth || node.matches("option,optgroup,input[type=checkbox],input[type=number]")) continue;
      const rect = node.getBoundingClientRect();
      const css = getComputedStyle(node);
      if (node.scrollWidth > node.clientWidth+1 || rect.right > innerWidth+1 || rect.left < -1 ||
          (node.scrollHeight > node.clientHeight+1 && ["hidden","clip"].includes(css.overflowY))) {
        issues.push([node.tagName,node.className,node.clientWidth,node.scrollWidth,rect.left,rect.right,node.textContent.slice(0,36)]);
      }
    }
    if (document.documentElement.scrollWidth>innerWidth) issues.push("document overflow");
    const modal = document.querySelector(".lo-dialog[open]");
    if (modal && modal.querySelector("footer").getBoundingClientRect().bottom>innerHeight) issues.push("footer");
    for (const button of document.querySelectorAll(".character-toolbar button,.lo-panel button,.lo-dialog[open] button")) {
      if (button.clientWidth && button.scrollHeight > button.clientHeight+1) issues.push(["button height",button.textContent]);
    }
    const workspace = document.querySelector(".lo-workspace");
    const columns = workspace ? getComputedStyle(workspace).gridTemplateColumns.split(" ").filter(Boolean).length : 0;
    return {issues,columns,
      viewport:[innerWidth,innerHeight,devicePixelRatio],scale:document.documentElement.dataset.fontScale};
  });
  record.views[view] = metrics;
  assert.deepEqual(metrics.issues,[],record.id+" "+view+" "+JSON.stringify(metrics.issues.slice(0,4)));
  assert.deepEqual(metrics.viewport,[record.width,record.height,1]);
  assert.equal(Number(metrics.scale),record.scale);
  assert.deepEqual(await rows(),record.baseline);
}
const calls = () => page.evaluate(()=>window.fixtureCalls.map(c=>c.method));
const writes = methods => methods.filter(m=>/commit|execute|_edit$|_apply|_write|_add$/.test(m));
const schema = JSON.parse(await readFile(new URL("../../packages/contracts/loadout-package-v1.schema.json",import.meta.url),"utf8"));
const validatePackage = new Ajv({strictTypes:false}).compile(schema);
const locales = JSON.parse(await readFile(new URL("./ui-locales.json",import.meta.url),"utf8")).ui;
function uiCopy(locale, key, values = {}) {
  const template = locale==="zh-CN" ? key : locales[key]?.[locale==="en-US"?0:1];
  assert.ok(template,"Missing translation for "+key);
  return template.replace(/\{(\w+)\}/g,(_,name)=>String(values[name]));
}
const importFile = async (waitSelector = ".lo-diff select", fixture = "importFixture") => {
  const pkg = await page.evaluate(name=>window[name],fixture);
  assert.ok(validatePackage(pkg),JSON.stringify(validatePackage.errors));
  await page.locator("[data-loadout-review-file]").setInputFiles({name:"loadout.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(pkg))});
  await page.locator(waitSelector).first().waitFor();
  return pkg;
};
async function checkTabStops(dialog,mode) {
  const active = dialog.locator("#lo-tab-"+mode);
  assert.deepEqual(await dialog.locator('[role="tab"]').evaluateAll(tabs=>tabs.filter(t=>t.tabIndex===0).map(t=>t.id)),["lo-tab-"+mode]);
  await dialog.locator(".lo-scroll").focus();
  await page.keyboard.press("Tab");
  assert.ok(await active.evaluate(tab=>tab===document.activeElement));
  await page.keyboard.press("Tab");
  assert.ok(await dialog.evaluate(d=>d.contains(document.activeElement) && !document.activeElement.closest('[role="tablist"]')));
  await page.keyboard.press("Shift+Tab");
  assert.ok(await active.evaluate(tab=>tab===document.activeElement));
  await page.keyboard.press("Shift+Tab");
  assert.ok(await dialog.locator(".lo-scroll").evaluate(node=>node===document.activeElement));
}
const changesKey = "共变更 {changed} 个栏位（装备 {equip}、绘卷 {scrolls}），其中清空 {cleared} 个。地狱武技绑定更新 {hell} 处。";
const samplePresetName = {
  "zh-CN": "稻荷神配装 3",
  "en-US": "Inari Shrine 3",
  "ja-JP": "稲荷ビルド 3",
};
const dirtyMarkerCopy = {
  missing: {
    "zh-CN": "原件的隐藏标记异常，会去掉异常后重建",
    "en-US": "Source markers were dirty; will rebuild cleanly",
    "ja-JP": "元の内部マーカー異常（正常化して再構築）",
  },
  matched: {
    "zh-CN": "原件的隐藏标记异常，已匹配到你持有的正常物品",
    "en-US": "Source markers were dirty; matched clean local item",
    "ja-JP": "元の内部マーカー異常（正常な手持ち品に一致）",
  },
};
const exportNoticeCopy = {
  prefix: {
    "zh-CN": "已导出配装文件：",
    "en-US": "Loadout exported:",
    "ja-JP": "装備構成を出力しました：",
  },
  reveal: {
    "zh-CN": "打开所在文件夹",
    "en-US": "Open containing folder",
    "ja-JP": "保存先フォルダを開く",
  },
  revealMissing: {
    "zh-CN": "未找到最近导出的配装文件（可能已被移动或删除）。",
    "en-US": "The last exported loadout file could not be found (it may have been moved or deleted).",
    "ja-JP": "直前に出力した装備構成ファイルが見つかりません（移動または削除された可能性があります）。",
  },
};
const yinTalisman5397 = {
  "zh-CN": "夺灵符",
  "en-US": "Extraction Talisman",
  "ja-JP": "奪霊符",
};
const setTwoPieceCopy = {
  "zh-CN": "2件",
  "en-US": "2 pc",
  "ja-JP": "2 揃え",
};

try {
  const languages = ["zh-CN","en-US","ja-JP"];
  if (values.locale) assert.ok(languages.includes(values.locale));
  const selected = values.locale ? [values.locale] : languages;
  for (const locale of selected) {
    for (const [width,height] of [[1280,720],[820,850],[1366,768],[1920,1080]]) {
      for (const scale of (width===820 ? [100,150] : [100,80,125,150])) {
        const id = [locale,width,height,scale].join("-");
        const record = {id,width,height,scale,locale,views:{}};
        report.cases.push(record);
        page = await browser.newPage({viewport:{width,height},deviceScaleFactor:1});
        page.setDefaultTimeout(5000);
        page.on("pageerror",e=>report.errors.push(id+" "+e.message));
        page.on("console",m=>{if(m.type()==="error") report.errors.push(id+" "+m.text());});
        await page.route("**/*",route=>route.fulfill({contentType:"text/html",body:html}));
        await page.addInitScript(installLoadoutFixture,{locale,scale});
        await page.goto("http://workshop.test/");
        await page.evaluate(() => {
          window.setClipboard = mode => Object.defineProperty(navigator, "clipboard", {configurable:true,
            value:mode==="missing" ? undefined : {writeText:async text=>{
              if (mode==="rejected") throw new Error("Denied");
              window.copiedCode=text;
            }}});
          window.setClipboard("ready");
          for (const pkg of [window.importFixture,window.equipFixture,window.clearFixture]) pkg.build = "3.1.1.0";
          window.emptyCoresFixture = structuredClone(window.equipFixture);
          window.emptyCoresFixture.cores.forEach(c=>{c.ref=null;});
          window.emptyCoresFixture.records = window.emptyCoresFixture.records.filter(r=>r.kind!=="soul_core");
          const execute = window.operations.execute;
          window.operations.execute = async command => {
            const reply = await execute(command);
            const result = reply.result;
            if (result?.loadout_index) result.loadout_index.build = "3.1.1.0";
            if (result?.loadout_detail) result.loadout_detail.package.build = "3.1.1.0";
            if (window.lastActiveDetail) window.lastActiveDetail.build = "3.1.1.0";
            if (command.method==="save.loadout_index") result.loadout_index.capabilities.push("prepare_equip_with_cores");
            if (result?.loadout_detail) {
              // The original fixture only assigns catalog IDs. Supply actual marker effects.
              const records = structuredClone(result.loadout_detail.package.records);
              for (const [i,id] of [[0,52840],[1,38383]]) {
                const record = i ? records.find(r=>r.item_id===364) : records[0];
                if (record?.kind==="equipment") record.effects[2] = {...record.effects[0],effect_id:id,value:0};
              }
              const first = records[0];
              if (first?.kind === "equipment") {
                first.effects[3] = {...first.effects[0],effect_id:31480,value:12};
                const yang = records.find(r=>r.kind==="soul_core");
                if (yang) yang.effects[3] = {...yang.effects[0],effect_id:65407,value:4};
              }
              result.loadout_detail.package = {...result.loadout_detail.package,records};
            }
            if (result?.loadout_review) {
              const {rows,write_readiness} = result.loadout_review;
              rows.forEach((row,i)=>{
                row.legality = ["verified_native","verified_rules","unknown_legality","illegal_modded"][i%4];
                row.legality_reasons = i===2 ? ["equipment_unverified_route"] : i===3 ? ["equipment_effect_illegal"] : [];
              });
              const ready = window.__loadoutScenario==="all_ready";
              write_readiness.equip_all_ready = ready;
              write_readiness.equip_all_blockers = ready ? [] : ["insufficient_magic"];
            }
            if (command.method==="save.prepare_loadout_equip") {
              window.lastScope = command.params.equip_scope;
              if (window.lastScope==="equipment_scrolls_and_cores") {
                const preview = result.preview.loadout_equip;
                Object.assign(preview,{soul_cores_untouched:false,soul_cores_changed:4,prepared_onmyo_written:0,
                  serials_consumed:0,seen_items_updated:0,positions_written:preview.positions_written+1+4});
              }
            }
            return reply;
          };
        });
        await page.locator("nav.nav > button").nth(4).click();
        const tabs = page.locator(".character-sections>button");
        await tabs.nth(2).waitFor();
        await page.waitForFunction(()=>window.fixtureCalls.some(c=>c.method==="save.character"));
        await page.evaluate(()=>document.fonts.ready);
        record.baseline = await rows();
        assert.equal(record.baseline.count,8);
        const capture = (width===1280 || width===820) && (scale===100 || scale===150);
        const runModuleAFlow = (width===1280 && scale===100) || (width===820 && scale===150);
        if (width===820) await page.evaluate(()=>document.documentElement.dataset.style="compact");
        record.cards=[];
        const card = async index=>{
          await tabs.evaluateAll(async nodes=>{
            await Promise.all(nodes.flatMap(n=>n.getAnimations().map(a=>a.finished)));
          });
          const cards=await tabs.evaluateAll(nodes=>nodes.map(b=>{
            const css=getComputedStyle(b);
            return {pressed:b.getAttribute("aria-pressed"),border:css.borderTopColor,bg:css.backgroundColor,
              color:css.color,subtitle:getComputedStyle(b.querySelector("small")).color,
              fits:b.scrollWidth<=b.clientWidth+1 && b.scrollHeight<=b.clientHeight+1};
          }));
          assert.equal(cards.length,3);
          assert.equal(cards[index].pressed,"true");
          for(const [j,c] of cards.entries()) {
            assert.ok(c.fits,JSON.stringify(c));
            if (j===index) continue;
            assert.equal(c.pressed,"false");
            assert.notEqual(c.border,cards[index].border);
            assert.notEqual(c.bg,cards[index].bg);
          }
          record.cards.push(cards);
          if(capture) await shot(id+"-"+["edit","add","loadout"][index]);
        };
        await card(0);
        await tabs.first().focus();
        await page.keyboard.press("Tab");
        assert.ok(await tabs.nth(1).evaluate(b=>document.activeElement===b && b.matches(":focus-visible") &&
          getComputedStyle(b).outlineStyle!=="none" && parseFloat(getComputedStyle(b).outlineWidth)>=2));
        await tabs.nth(1).click();
        await card(1);
        await tabs.first().click();
        if (width===1280 && scale===100) {
          const input = page.locator(".character-currencies input").first();
          const value = await input.inputValue();
          await input.fill("987");
          await tabs.nth(2).click();
          assert.equal(await input.inputValue(),"987");
          assert.equal(await page.locator(".lo-panel").count(),0);
          await input.fill(value);
        }
        if (runModuleAFlow) await page.evaluate(()=>{
          const entry = {id:"recoverable",name:"Draft",updatedAt:1,pkg:{character:null},rawJson:" "+JSON.stringify(window.importFixture)+"\n"};
          const malformed = {...window.importFixture,character:undefined};
          localStorage.setItem("nioh3-workshop-cached-loadouts-v1",JSON.stringify([
            null,{...entry,id:"broken",rawJson:JSON.stringify(malformed)},{...entry,id:"wrapped",rawJson:JSON.stringify({package:window.importFixture})},entry,
          ]));
        });
        await tabs.nth(2).click();
        await page.locator(".lo-level-banner").waitFor();
        // Verify PR #78 3-column workspace DOM structure
        assert.equal(await page.locator(".lo-sidebar").count(),1);
        assert.equal(await page.locator(".lo-main").count(),1);
        assert.equal(await page.locator(".lo-right").count(),1);
        assert.equal(await page.locator("[data-loadout-presets] .lo-nav-item").count(),2);
        assert.equal(await page.locator(".character-currencies,.character-list,.character-side").count(),0);
        assert.equal(await page.locator(".lo-equip-grid .lo-item-card").count(),11);
        // Verify Yang 2 + Yin 6 Onmyo talismans and 25807 clean "—" fallback
        assert.equal(await page.locator(".lo-yang-grid .lo-item-card").count(),2);
        assert.equal(await page.locator(".lo-yin-grid .lo-onmyo-card").count(),6);
        assert.equal(await page.locator(".lo-yin-grid .lo-onmyo-card .lo-onmyo-name").nth(0).innerText(), yinTalisman5397[locale]);
        assert.equal(await page.locator(".lo-yin-grid .lo-onmyo-card .lo-onmyo-name").nth(1).innerText(), "—");
        assert.equal((await page.locator(".lo-yin-grid").innerText()).includes("待映射阴阳符"), false);
        // Verify -1 Set Bonus Requirements raises 1-piece sets to displayCount 2
        const setCounts = await page.locator(".lo-set-list .lo-set-count").allInnerTexts();
        assert.equal(setCounts.length, 2);
        assert.ok(setCounts.every(c => c === setTwoPieceCopy[locale]), JSON.stringify(setCounts));
        // Verify localized Yang/Yin labels
        const yangText = await page.locator(".lo-yang-grid").innerText();
        const yinText = await page.locator(".lo-yin-grid").innerText();
        assert.match(yangText, locale==="en-US" ? /Yang 1[\s\S]*Yang 2/ : locale==="ja-JP" ? /陽 1[\s\S]*陽 2/ : /阳 1[\s\S]*阳 2/);
        assert.match(yinText, locale==="en-US" ? /Yin 1[\s\S]*Yin 6/ : locale==="ja-JP" ? /陰 1[\s\S]*陰 6/ : /阴 1[\s\S]*阴 6/);
        assert.equal(await page.locator(".lo-settings").count(), 0);
        await card(2);
        await measure(record,"active");
        if (width>=1280 && scale<=100) assert.equal(record.views.active.columns, 3);
        assert.doesNotMatch(await page.locator(".character-page").innerText(),/fixture-account|0x[0-9a-f]+/i);
        // Expand an equipment card to verify effects list
        await page.locator(".lo-equip-grid details.lo-item-card summary").first().click();
        await measure(record,"expanded");
        await page.locator(".lo-equip-grid details.lo-item-card summary").first().click();
        // Verify style toggle (Samurai <-> Ninja)
        const styleButtons = page.locator(".lo-segmented button");
        assert.equal(await styleButtons.count(), 2);
        await styleButtons.nth(1).click();
        assert.equal(await styleButtons.nth(1).getAttribute("aria-pressed"), "true");
        await styleButtons.nth(0).click();
        assert.equal(await styleButtons.nth(0).getAttribute("aria-pressed"), "true");
        // Verify pinned key affixes modal (open, pin, verify right-sidebar row, close, unpin)
        await page.locator(".lo-kw-manage-btn").click();
        const effectsDlg = page.locator(".lo-effects-dialog[open]");
        await effectsDlg.waitFor();
        await measure(record,"effects_modal");
        if (width===1280 && scale===100) await shot(locale+"-effects-modal");
        const life = effectsDlg.locator('[data-effect-key="-45494"]');
        assert.equal(await life.locator(".lo-dlg-row-val").innerText(),"356");
        assert.ok((await life.locator(".lo-dlg-row-src").innerText()).includes(setTwoPieceCopy[locale]));
        await life.locator("input").check();
        await effectsDlg.locator("footer button.primary").click();
        await effectsDlg.waitFor({state:"detached"});
        assert.equal(await page.locator(".lo-kw-list .lo-kw-row").count(), 1);
        await page.locator(".lo-kw-list .lo-kw-remove").first().click();
        assert.equal(await page.locator(".lo-kw-list").count(), 0);

        await page.locator(".lo-panel").evaluate(node=>node.scrollTop=0);
        if (width===1280 && scale===100) await shot(locale+"-active");
        if (width===1280 && scale===150) await shot(locale+"-narrow");

        // Switch to Shrine preset 6 (index 5)
        await page.locator('[data-loadout-source="preset:5"]').click();
        await page.locator(".lo-level-banner strong").filter({hasText:"180"}).waitFor();
        await measure(record,"preset");
        if (width===1280 && scale===100) {
          await shot(locale+"-preset");
        }
        if (runModuleAFlow) {
          assert.equal(await page.locator('[data-loadout-source^="draft:"]').count(),1);
          assert.match(await page.locator('[data-loadout-source="draft:recoverable"]').innerText(),/Lv\.200/);
          // 0a) Native Save-As cancelled -> zero false notice, zero alert
          await page.evaluate(()=>{ window.__exportLoadoutMode = "cancel"; });
          await page.locator("[data-loadout-export]").click();
          await page.waitForFunction(()=>window.exportCalls.length === 1);
          assert.equal(await page.locator(".lo-export-notice").count(),0);
          assert.equal(await page.locator(".lo-panel > [role=alert]").count(),0);

          // 0b) Native Save-As confirmed -> long Windows path banner + one-click Explorer reveal
          await page.evaluate(()=>{ window.__exportLoadoutMode = "native"; });
          await page.locator("[data-loadout-export]").click();
          const notice = page.locator(".lo-export-notice[role=status]");
          await notice.waitFor();
          const exportCall = await page.evaluate(()=>window.exportCalls.at(-1));
          assert.equal(exportCall.filename,"nioh3-loadout-preset-6.json");
          assert.equal(JSON.parse(exportCall.content).schema,"nioh3-loadout/v1");
          assert.doesNotMatch(exportCall.content,/fixture|Dawn|snapshot_ref|source_sha256|account_id|write_readiness/);
          const noticeText = await notice.innerText();
          assert.ok(noticeText.includes(exportNoticeCopy.prefix[locale]),noticeText);
          assert.ok(noticeText.includes("VeryLongLoadoutExportFolderNameForWrappingCheck"),noticeText);
          assert.ok(noticeText.includes(exportNoticeCopy.reveal[locale]),noticeText);
          await notice.scrollIntoViewIfNeeded();
          await measure(record,"export_notice");
          await shot(id+"-export-notice");

          // One-click Explorer reveal succeeds
          const revealBtn = notice.locator(".lo-export-actions button").first();
          await revealBtn.click();
          await page.waitForFunction(()=>window.revealCalls === 1);
          // Reveal missing-file error surfaces cleanly in alert
          await page.evaluate(()=>{ window.__exportLoadoutMode = "reveal_error"; });
          await revealBtn.click();
          await page.locator(".lo-panel > [role=alert]").filter({hasText:exportNoticeCopy.revealMissing[locale]}).waitFor();
          await page.evaluate(()=>{ window.__exportLoadoutMode = "native"; });
          // Dismiss banner
          await notice.locator(".lo-export-actions button").last().click();
          await notice.waitFor({state:"detached"});

          // 0c) Browser/demo fallback when window.review.exportLoadout is absent
          if (width===1280 && scale===100) {
            await page.evaluate(()=>{
              window.__savedExportHandlers = {
                exportLoadout: window.review.exportLoadout,
                revealExportedLoadout: window.review.revealExportedLoadout,
              };
              delete window.review.exportLoadout;
              delete window.review.revealExportedLoadout;
            });
            const download = page.waitForEvent("download");
            await page.locator("[data-loadout-export]").click();
            const file = await download;
            assert.equal(file.suggestedFilename(),"nioh3-loadout-preset-6.json");
            const chunks = [];
            for await (const chunk of await file.createReadStream()) chunks.push(chunk);
            const text = Buffer.concat(chunks).toString();
            assert.equal(JSON.parse(text).schema,"nioh3-loadout/v1");
            assert.doesNotMatch(text,/fixture|Dawn|snapshot_ref|source_sha256|account_id|write_readiness/);
            await notice.waitFor();
            assert.equal(await notice.locator(".lo-export-actions button").count(),1);
            await notice.locator(".lo-export-actions button").click();
            await notice.waitFor({state:"detached"});
            await page.evaluate(()=>{
              window.review.exportLoadout = window.__savedExportHandlers.exportLoadout;
              window.review.revealExportedLoadout = window.__savedExportHandlers.revealExportedLoadout;
            });
          }
        }
        await importFile();
        const dialog = page.locator(".lo-dialog[open]");
        const action = dialog.locator("footer button.primary");
        // Verify Module A + Module B Scope 1 mode strip exposes 3 tabs (items + preset + equip)
        for (const legality of ["verified_native","verified_rules","unknown_legality","illegal_modded"]) {
          assert.ok(await dialog.locator('[data-legality="'+legality+'"]').first().innerText());
        }
        const modeTabs = dialog.locator(".lo-mode-tabs [role=tab]");
        assert.equal(await modeTabs.count(),3);
        assert.equal(await dialog.locator("#lo-tab-items").getAttribute("aria-selected"),"true");
        assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"false");
        assert.equal(await dialog.locator("#lo-tab-equip").getAttribute("aria-selected"),"false");
        assert.ok(await action.isDisabled());
        assert.ok(!(await calls()).includes("save.prepare_loadout_items"));
        if (width===1280 && scale===100) await shot(locale+"-import-review");
        await measure(record,"review");
        const checked=dialog.locator(".lo-diff input:checked");
        const total=dialog.locator(".lo-selected");
        const all=dialog.locator("[data-select-all]");
        const picker=dialog.locator(".lo-diff select");
        // Gear and the scroll share one list. Only the manual build starts unselected.
        assert.equal(await checked.count(),2);
        assert.equal(await total.innerText(),"2");
        assert.equal(await dialog.locator(".lo-actions select,.lo-switch-hint").count(),0);
        assert.deepEqual(await all.evaluate(n=>[n.checked,n.indeterminate]),[false,true]);
        assert.equal(await dialog.locator("[data-talisman-core]").count(),1);
        assert.equal(await picker.evaluate(s=>s.parentElement.children.length===1 &&
          s.parentElement.textContent===s.textContent && Math.abs(s.clientWidth-s.parentElement.clientWidth)<5),true);
        const labels=await dialog.locator(".lo-action input,.lo-action select").evaluateAll(nodes=>nodes.map(n=>
          n.getAttribute("aria-labelledby").split(" ").map(id=>document.getElementById(id).textContent)));
        assert.ok(labels.every(parts=>parts.length===3 && parts.every(Boolean)));
        assert.equal(new Set(labels.map(parts=>parts.join(" "))).size,labels.length);
        const columns=await dialog.locator(".lo-diff").first().evaluate(n=>getComputedStyle(n).gridTemplateColumns.split(" ").length);
        assert.equal(columns,width<=850?2:4);
        await dialog.locator(".lo-recipe summary").first().click();
        assert.match(await dialog.locator(".lo-recipe").first().innerText(),/24/);
        if(width===1280 && scale===100) await shot(locale+"-recipe");
        await dialog.locator(".lo-recipe summary").first().click();
        const manual=dialog.locator(".lo-diff").filter({hasText:{"zh-CN":"手动构造","en-US":"Manual construction","ja-JP":"手動作成"}[locale]}).last();
        assert.ok(!(await manual.locator("input").isChecked()));
        assert.equal(await manual.locator("label").innerText(),{"zh-CN":"未选中","en-US":"Not selected","ja-JP":"未選択"}[locale]);
        const dirtyMissingWarn = manual.locator(".lo-marker-warn[data-markers-repaired='true']");
        assert.equal(await dirtyMissingWarn.count(),1);
        assert.equal(await dirtyMissingWarn.innerText(),dirtyMarkerCopy.missing[locale]);
        if (runModuleAFlow) {
          await manual.scrollIntoViewIfNeeded();
          await measure(record,"dirty_missing");
          await shot(id+"-dirty-missing");
          if (width===1280 && scale===100) {
            await shot(locale+"-manual");
            await dialog.locator("[data-talisman-core]").scrollIntoViewIfNeeded();
            await shot(locale+"-talisman-core");
          }
          await dialog.locator(".lo-scroll").evaluate(n=>n.scrollTop=0);
        }
        await checked.first().uncheck();
        assert.equal(await total.innerText(),"1");
        if(capture) await shot(id+"-deselected");
        const status = await dialog.locator(".lo-diff>span:nth-child(3)").allInnerTexts();
        const statusWords = {
          "zh-CN":["缺少物品","有歧义","仓库中","不支持","等效物品"],
          "en-US":["Missing","Ambiguous","In storage","Unsupported","Equivalent"],
          "ja-JP":["不足","候補複数","蔵に保管中","非対応","同等品"],
        };
        assert.ok(statusWords[locale].every(word=>status.some(s=>s.includes(word))),JSON.stringify(status));
        record.localizedBindings = true;
        await dialog.locator("footer button").last().focus();
        await page.keyboard.press("Tab");
        assert.ok(await dialog.evaluate(d=>d.querySelector(".lo-scroll")===document.activeElement));
        await page.keyboard.press("Shift+Tab");
        assert.ok(await dialog.evaluate(d=>d.querySelector("footer button:last-child")===document.activeElement));
        await dialog.locator(".lo-diff select").selectOption({index:1});
        await page.waitForFunction(()=>document.querySelector(".lo-dialog[open] footer .primary:enabled"));
        assert.equal(await total.innerText(),"1");
        assert.equal(await checked.count(),1);
        await all.check();
        assert.equal(await total.innerText(),"3");
        assert.equal(await checked.count(),3);
        await all.uncheck();
        assert.equal(await checked.count(),0);
        assert.ok(await action.isDisabled());
        await all.check();
        await measure(record,"all_selected");
        if(capture) await shot(id+"-all-selected");
        const scopes=await page.evaluate(()=>window.fixtureCalls.filter(c=>c.method==="save.loadout_review").map(c=>c.params.scope));
        assert.deepEqual(scopes,["all","all"]);
        await action.click();
        await dialog.locator("footer input").waitFor();
        assert.ok(await action.isDisabled());
        await measure(record,"prepared");
        assert.deepEqual(writes(await calls()),[]);
        await page.keyboard.press("Escape");
        await dialog.waitFor({state:"detached"});
        await page.waitForFunction(()=>document.activeElement===document.querySelector("[data-loadout-review-trigger]"));
        assert.equal((await calls()).filter(m=>m==="save.discard").length,1);

        if (runModuleAFlow) {
          // 1) Blocked preset & equip tabs while missing items exist (+ WAI-ARIA ArrowRight/ArrowLeft/Home/End across 3 tabs)
          await page.evaluate(()=>{ window.__loadoutScenario = "items_to_preset"; });
          await importFile();
          await checkTabStops(dialog,"items");
          // Shift focus without selecting a tab. Arrow navigation follows the focused tab.
          await dialog.locator("#lo-tab-preset").focus();
          await page.keyboard.press("ArrowRight");
          await dialog.locator("#lo-panel-equip").waitFor();
          await page.keyboard.press("Home");
          await dialog.locator("#lo-panel-items").waitFor();
          await dialog.locator("#lo-tab-items").focus();
          await page.keyboard.press("ArrowRight");
          await dialog.locator(".lo-preset-blockers").waitFor();
          assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"true");
          assert.ok(await dialog.locator("#lo-tab-preset").evaluate(el=>document.activeElement===el));
          await page.keyboard.press("ArrowRight");
          await dialog.locator("#lo-panel-equip").waitFor();
          assert.equal(await dialog.locator("#lo-tab-equip").getAttribute("aria-selected"),"true");
          assert.ok(await dialog.locator("#lo-tab-equip").evaluate(el=>document.activeElement===el));
          await page.keyboard.press("Home");
          assert.equal(await dialog.locator("#lo-tab-items").getAttribute("aria-selected"),"true");
          assert.ok(await dialog.locator("#lo-tab-items").evaluate(el=>document.activeElement===el));
          await page.keyboard.press("End");
          assert.equal(await dialog.locator("#lo-tab-equip").getAttribute("aria-selected"),"true");
          await page.keyboard.press("ArrowLeft");
          assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"true");
          await dialog.locator(".lo-preset-blockers").waitFor();
          assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"true");
          assert.ok(await dialog.locator(".lo-preset-blockers [data-blocker='missing_items']").isVisible());
          assert.ok(await dialog.locator("footer button.primary").isDisabled());
          assert.doesNotMatch(await dialog.innerText(),/氏族/);
          if (locale === "ja-JP") {
            const statsText = await dialog.locator(".lo-write-stats").innerText();
            assert.ok(statsText.includes("蔵") && !statsText.includes("倉庫"), statsText);
          }
          const formCols = await dialog.locator(".lo-preset-form").evaluate(n=>getComputedStyle(n).gridTemplateColumns.split(" ").length);
          assert.equal(formCols, width<=850 ? 1 : 2);
          await measure(record,"preset_blocked_missing");
          await shot(id+"-preset-blocked-missing");
          // Jump back to items via blocker shortcut, commit items, recover, then chain to preset write
          await dialog.locator(".lo-preset-blockers button").click();
          await dialog.locator(".lo-diff select").selectOption({index:1});
          const callsBeforeItemsFlow = (await calls()).length;
          await action.click();
          await dialog.locator("footer input").check();
          assert.deepEqual(writes(await calls()),[]);
          await action.click();
          await dialog.locator("[role=alert]").waitFor();
          assert.equal(await action.count(),0);
          await dialog.locator("footer button").first().click();
          await dialog.locator("footer button.primary").waitFor();
          assert.equal((await calls()).filter(m=>m==="save.operation").length,1);
          // H1 regression: LoadoutPanel must NOT fire background loadout_index/loadout_detail while modal is open.
          const duringItemsModal = (await calls()).slice(callsBeforeItemsFlow);
          assert.equal(
            duringItemsModal.filter(m=>m==="save.loadout_index" || m==="save.loadout_detail").length,
            0,
            "LoadoutPanel fired background reload while modal was open: " + JSON.stringify(duringItemsModal),
          );

          assert.equal(await action.innerText(),uiCopy(locale,"刷新并重新检查配装"));
          // 2) Both capabilities, with an available preset slot.
          const callsBeforeChain = (await calls()).length;
          await dialog.locator("footer button.primary").click();
          await dialog.locator("#lo-preset-slot").waitFor();
          const chainCalls = (await calls()).slice(callsBeforeChain);
          assert.equal(chainCalls.filter(m=>m==="save.loadout_index").length,1,JSON.stringify(chainCalls));
          assert.equal(chainCalls.filter(m=>m==="save.loadout_detail").length,1,JSON.stringify(chainCalls));
          assert.equal(chainCalls.filter(m=>m==="save.loadout_review").length,1,JSON.stringify(chainCalls));
          assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"true");
          assert.equal(await dialog.locator("#lo-preset-slot option").count(),18);
          assert.equal(await dialog.locator(".lo-preset-blockers").count(),0);
          assert.ok(await dialog.locator("footer button.primary").isEnabled());
          await measure(record,"preset_ready");
          await shot(id+"-preset-ready");
          const dirtyMatchedWarn = dialog.locator(".lo-marker-warn[data-markers-repaired='true']");
          assert.equal(await dirtyMatchedWarn.count(),1);
          assert.equal(await dirtyMatchedWarn.innerText(),dirtyMarkerCopy.matched[locale]);
          await dirtyMatchedWarn.scrollIntoViewIfNeeded();
          await measure(record,"dirty_matched");
          await shot(id+"-dirty-matched");
          await dialog.locator(".lo-scroll").evaluate(n=>n.scrollTop=0);

          // 3) Invalid preset name validation (non-BMP emoji rejected inline)
          await dialog.locator("#lo-preset-name").fill("Bad🔥");
          await dialog.locator("#lo-preset-name-error").waitFor();
          assert.equal(await dialog.locator("#lo-preset-name").getAttribute("aria-invalid"),"true");
          assert.ok(await dialog.locator("footer button.primary").isDisabled());
          await measure(record,"preset_invalid_name");
          await shot(id+"-preset-invalid-name");

          // 4) Prepare -> edit slot invalidates & discards plan -> re-prepare -> preview + title-screen confirmation
          await dialog.locator("#lo-preset-name").fill(samplePresetName[locale]);
          await dialog.locator("footer button.primary").click();
          await dialog.locator(".lo-preview-card").waitFor();
          assert.ok(await dialog.locator("footer button.primary").isDisabled());
          const discardsBeforeEdit = (await calls()).filter(m=>m==="save.discard").length;
          await dialog.locator("#lo-preset-slot").selectOption("2");
          await dialog.locator(".lo-preview-card").waitFor({state:"detached"});
          await page.waitForFunction(n=>window.fixtureCalls.filter(c=>c.method==="save.discard").length>n,discardsBeforeEdit);
          // Re-prepare on slot 2 (display slot 3)
          await dialog.locator("footer button.primary").click();
          await dialog.locator(".lo-preview-card").waitFor();
          await dialog.locator("footer input[type=checkbox]").check();
          assert.ok(await dialog.locator("footer button.primary").isEnabled());
          const presetPrepCall = await page.evaluate(()=>window.fixtureCalls.filter(c=>c.method==="save.prepare_loadout_preset").at(-1));
          assert.equal(presetPrepCall.params.lock_referenced_items,true);
          assert.equal(presetPrepCall.params.preset_index,2);
          assert.equal(presetPrepCall.params.preset_name,samplePresetName[locale]);
          await measure(record,"preset_prepared");
          await shot(id+"-preset-prepared");

          // 5) Commit preset -> completion summary -> close -> verify sidebar presets auto-refreshed with new preset
          await dialog.locator("footer button.primary").click();
          await dialog.locator("[role=status]").filter({hasText:/3/}).waitFor();
          await measure(record,"preset_committed");
          await shot(id+"-preset-committed");
          await dialog.locator("footer button").last().click();
          await dialog.waitFor({state:"detached"});
          await page.waitForFunction(()=>document.querySelectorAll("[data-loadout-presets] .lo-nav-item").length===3);
          await page.waitForFunction(()=>document.activeElement===document.querySelector("[data-loadout-review-trigger]"));
          const presetTexts = await page.locator("[data-loadout-presets] .lo-nav-item").allInnerTexts();
          assert.ok(presetTexts.some(t=>t.includes(samplePresetName[locale])),JSON.stringify(presetTexts));
          await page.locator('[data-loadout-source="preset:2"]').click();
          await page.locator(".lo-level-banner strong").filter({hasText:"200"}).waitFor();
          await measure(record,"preset_dropdown_refreshed");
          await shot(id+"-preset-dropdown");

          // 6) Blocked — Full 20/20 Shrine preset slots + Module B items_in_storage blocker
          await page.evaluate(()=>{ window.__loadoutScenario = "preset_full"; });
          await importFile(".lo-preset-blockers");
          assert.equal(await dialog.locator("#lo-tab-preset").getAttribute("aria-selected"),"true");
          assert.ok(await dialog.locator("#lo-preset-slot").isDisabled());
          assert.ok(await dialog.locator(".lo-preset-blockers [data-blocker='no_empty_preset_slot']").isVisible());
          assert.ok(await dialog.locator("footer button.primary").isDisabled());
          await measure(record,"preset_blocked_full");
          await shot(id+"-preset-blocked-full");
          // Switch to Direct Equip tab -> items_in_storage blocker visible
          await dialog.locator("#lo-tab-equip").click();
          await dialog.locator("#lo-panel-equip .lo-preset-blockers [data-blocker='items_in_storage']").waitFor();
          assert.ok(await dialog.locator("footer button.primary").isDisabled());
          if (locale === "en-US") {
            assert.doesNotMatch(await dialog.innerText(), /[\u4e00-\u9fff]/);
          }
          await measure(record,"equip_blocked_storage");
          await shot(id+"-equip-blocked-storage");
          await page.keyboard.press("Escape");
          await dialog.waitFor({state:"detached"});
          await page.waitForFunction(()=>document.activeElement===document.querySelector("[data-loadout-review-trigger]"));

          const closeReview = async () => {
            await dialog.locator("footer button").last().click();
            await dialog.waitFor({state:"detached"});
            await page.waitForFunction(()=>document.activeElement===document.querySelector("[data-loadout-review-trigger]"));
          };
          const setScenario = async (scenario,fault=null) => page.evaluate(({scenario,fault})=>{
            window.__loadoutScenario = scenario;
            window.__loadoutFault = fault;
          },{scenario,fault});
          const prepareAndConfirm = async () => {
            await action.click();
            await dialog.locator("footer input[type=checkbox]").check();
            await action.click();
          };
          await setScenario("all_ready");
          await importFile("#lo-tab-equip","emptyCoresFixture");
          await dialog.locator("#lo-tab-equip").click();
          await action.click();
          const include = dialog.locator("[data-include-cores]");
          await dialog.locator("footer input[type=checkbox]").waitFor();
          assert.equal(await include.isChecked(),false);
          assert.equal(await page.evaluate(()=>window.lastScope),"equipment_and_scrolls");
          const beforeToggle = (await calls()).length;
          await include.check();
          await dialog.locator("[data-include-cores]:checked").waitFor();
          assert.deepEqual((await calls()).slice(beforeToggle).filter(m=>["save.discard","save.loadout_review"].includes(m)),
            ["save.discard","save.loadout_review"]);
          assert.equal(await dialog.locator("footer input[type=checkbox]").count(),0);
          await action.click();
          assert.equal(await dialog.locator("[data-core-preview]").innerText(),uiCopy(locale,
            "魂核变更 {cores}，阴阳术写入 {magic}，消耗序号 {serials}，发现记录更新 {seen}。",
            {cores:4,magic:0,serials:0,seen:0}));
          assert.equal(await page.evaluate(()=>window.lastScope),"equipment_scrolls_and_cores");
          await measure(record,"full_scope");
          await shot(id+"-core-preview");
          await include.uncheck();
          await dialog.locator("[data-include-cores]:not(:checked)").waitFor();
          await action.click();
          await dialog.locator("footer input[type=checkbox]").waitFor();
          assert.equal(await page.evaluate(()=>window.lastScope),"equipment_and_scrolls");
          await closeReview();
          // 6b) One selection across gear and scrolls is written in turn, without picking again.
          await setScenario("items_batches");
          await importFile("#lo-panel-items");
          await all.check();
          const batchStart = (await calls()).length;
          for (const family of ["equipment","scroll"]) {
            await prepareAndConfirm();
            await dialog.locator(".lo-scroll > p[role=alert]").waitFor();
            await dialog.locator("footer button").first().click();
            await action.waitFor();
            const last = await page.evaluate(()=>window.fixtureCalls.filter(c=>c.method==="save.prepare_loadout_items").at(-1).params);
            assert.equal(last.family,family);
            assert.equal(last.selected_refs.length,family==="equipment"?3:1);
            assert.equal(await action.innerText(),family==="equipment" ? uiCopy(locale,"继续添加剩下的 {n} 件",{n:1})
              : uiCopy(locale,"刷新并重新检查配装"));
            await action.click();
            if (family==="equipment") {
              await dialog.locator("#lo-panel-items").waitFor();
              assert.equal(await checked.count(),1);
              assert.equal(await total.innerText(),"1");
            }
          }
          assert.equal((await calls()).slice(batchStart).filter(m=>m==="save.commit").length,2);
          await dialog.locator(".lo-mode-tabs").waitFor();
          assert.equal(await dialog.locator(".lo-diff input[type=checkbox]").count(),0);
          await closeReview();

          // 6c) A scroll that is still sealed keeps the worn one and does not block the other gear.
          await setScenario("scroll_sealed");
          await importFile("#lo-tab-equip","equipFixture");
          await dialog.locator("#lo-tab-equip").click();
          await dialog.locator("[data-scroll-kept]").waitFor();
          assert.equal(await dialog.locator("#lo-panel-equip [data-blocker]").count(),0);
          assert.ok(await action.isEnabled());
          await measure(record,"scroll_sealed");
          await shot(id+"-scroll-sealed");
          await action.click();
          await dialog.locator("footer input[type=checkbox]").waitFor();
          await closeReview();
          // 7) A storage match can be cleared and replaced without reimporting the file.
          await setScenario("equip_choice","bad_echo");
          await importFile("#lo-tab-equip","equipFixture");
          await dialog.locator("#lo-tab-equip").click();
          await picker.selectOption({index:2});
          await dialog.locator('[data-blocker="items_in_storage"]').waitFor();
          assert.ok(await action.isDisabled());
          await dialog.locator("[data-clear-choice]").click();
          await dialog.locator('[data-blocker="ambiguous_matches"]').waitFor();
          assert.deepEqual(await page.evaluate(()=>window.fixtureCalls.filter(c=>c.method==="save.loadout_review").at(-1).params.choices),[]);
          await picker.selectOption({index:1});
          await dialog.locator("#lo-panel-equip [data-clear-choice]").waitFor();
          assert.equal(await dialog.locator("#lo-panel-equip [data-blocker]").count(),0);
          assert.doesNotMatch(await dialog.innerText(),/[de]{64}/);
          assert.ok(await action.isEnabled());
          const badEchoStart = (await calls()).length;
          await action.click();
          await dialog.locator(".lo-scroll > p[role=alert]").waitFor();
          assert.equal(await dialog.locator("footer input").count(),0);
          assert.equal(await action.count(),0);
          assert.deepEqual((await calls()).slice(badEchoStart).filter(m=>["save.prepare_loadout_equip","save.discard","save.commit"].includes(m)),
            ["save.prepare_loadout_equip","save.discard"]);
          await closeReview();

          // 8) A refused write has no receipt. Warning and drift settlements must not offer chaining.
          for (const fault of ["pre_intent","warning","drift"]) {
            await setScenario("items_to_equip",fault);
            const start = (await calls()).length;
            await importFile("#lo-panel-items","equipFixture");
            await prepareAndConfirm();
            await dialog.locator(".lo-scroll > p[role=alert]").waitFor();
            if (fault==="pre_intent") {
              assert.equal(await dialog.locator("footer button").count(),1);
              assert.equal(await dialog.locator(".lo-scroll > p[role=alert]").innerText(),
                uiCopy(locale,"本次存档写入在开始前被拒绝，存档未修改。请重新读取存档并核对操作。"));
            } else {
              await dialog.locator("footer button").first().click();
              const message = uiCopy(locale,fault==="warning" ? "已写入但有警告。请核对存档后再继续。" : "无法核对写入回执与当前存档，请重新读取并检查配装。");
              await dialog.locator("[role=status]").filter({hasText:message}).waitFor();
              assert.equal(await action.count(),0);
            }
            await closeReview();
            const trace = (await calls()).slice(start);
            assert.equal(trace.filter(m=>m==="save.commit").length,1);
            assert.equal(trace.filter(m=>m==="save.operation").length,fault==="pre_intent"?0:1);
            assert.ok(trace.includes("save.inventory"));
          }

          // 9) With both capabilities and a full preset list, the same continuation lands on equip.
          await setScenario("items_to_equip");
          const beforeEquip = await page.evaluate(()=>window.lastActiveDetail);
          const flowStart = (await calls()).length;
          const requested = await importFile("#lo-panel-items","equipFixture");
          await prepareAndConfirm();
          await dialog.locator(".lo-scroll > p[role=alert]").waitFor();
          await dialog.locator("footer button").first().click();
          await action.waitFor();
          assert.equal(await action.innerText(),uiCopy(locale,"刷新并重新检查配装"));
          await action.click();
          await dialog.locator("#lo-panel-equip").waitFor();
          assert.equal(await dialog.locator("#lo-tab-equip").getAttribute("aria-selected"),"true");
          assert.equal(await dialog.locator("#lo-panel-equip [data-blocker]").count(),0);
          assert.equal(await dialog.locator("[data-equip-occupied]").innerText(),"17");
          assert.equal(await dialog.locator("[data-equip-cleared]").innerText(),"1");
          assert.equal(await dialog.locator('[data-equip-clear="partial"]').innerText(),
            uiCopy(locale,"配装中的空栏位会卸下对应的装备或绘卷，共清空 {count} 个栏位。",{count:1}));
          await action.click();
          await dialog.locator(".lo-preview-card").waitFor();
          await dialog.locator("footer input[type=checkbox]").check();
          await dialog.locator("#lo-tab-equip").focus();
          await page.keyboard.press("ArrowRight");
          await dialog.locator("#lo-panel-items").waitFor();
          await checkTabStops(dialog,"items");
          await dialog.locator("#lo-tab-items").focus();
          await page.keyboard.press("ArrowLeft");
          await dialog.locator("#lo-panel-equip").waitFor();
          await checkTabStops(dialog,"equip");
          await action.click();
          await dialog.locator(".lo-preview-card").waitFor();
          assert.equal(await dialog.locator("[data-equip-changes]").innerText(),
            uiCopy(locale,changesKey,{changed:3,equip:1,scrolls:2,cleared:1,hell:0}));
          assert.ok(await action.isDisabled());
          assert.ok(!(await dialog.locator("footer input").isChecked()));
          if (locale === "en-US") assert.doesNotMatch(await dialog.innerText(), /[\u4e00-\u9fff]/);
          assert.equal(await page.evaluate(()=>window.lastScope),"equipment_and_scrolls");
          assert.ok(await dialog.locator("[data-core-blockers]").isVisible());
          await measure(record,"equip_prepared");
          await shot(id+"-equip-prepared");
          await dialog.locator("footer input[type=checkbox]").check();
          assert.ok(await action.isEnabled());
          await action.click();
          const equipCommitCopy = {
            "zh-CN": "已直接应用装备与绘卷到当前穿戴。请重新载入存档确认效果。",
            "en-US": "Directly applied gear and scrolls to active equipment. Reload the save in game to confirm.",
            "ja-JP": "装備品と絵巻を現在の装備へ直接適用しました。ゲーム内でセーブデータを再読込して確認してください。",
          };
          await dialog.locator("[role=status]").filter({hasText:equipCommitCopy[locale]}).waitFor();
          await measure(record,"equip_committed");
          await shot(id+"-equip-committed");
          await closeReview();
          const installed = await page.evaluate(()=>window.lastActiveDetail);
          assert.ok(validatePackage(installed),JSON.stringify(validatePackage.errors));
          assert.deepEqual(installed.styles,requested.styles);
          assert.deepEqual(installed.records,requested.records);
          assert.deepEqual(installed.cores,beforeEquip.cores);
          assert.equal(beforeEquip.records[0].effects[0].value,12);
          assert.equal(installed.records[0].effects[0].value,24);
          assert.match(await page.locator(".lo-equip-grid .lo-star-chip").first().innerText(),/24/);
          assert.equal(await page.locator(".lo-equip-grid .lo-item-card").last().locator(".lo-item-empty").count(),1);
          await styleButtons.nth(1).click();
          assert.equal(await page.locator(".lo-equip-grid .lo-item-card").last().locator(".lo-item-empty").count(),0);
          await styleButtons.nth(0).click();
          const flow = (await calls()).slice(flowStart);
          assert.equal(flow.filter(m=>m==="save.commit").length,2);
          assert.equal(flow.filter(m=>m==="save.operation").length,1);
          assert.equal(flow.filter(m=>m==="save.prepare_loadout_equip").length,2);
          assert.equal(flow.filter(m=>m==="save.discard").length,1);
          assert.equal(flow.filter(m=>m==="save.loadout_review").length,3);
          assert.ok(flow.lastIndexOf("save.loadout_detail")>flow.lastIndexOf("save.commit"));

          // 10) Null replaces occupied positions. Even an empty package preserves the recipient's cores.
          await setScenario("equip_ready");
          await importFile('[data-equip-clear="all"]',"clearFixture");
          assert.equal(await dialog.locator("[data-equip-cleared]").innerText(),"17");
          assert.equal(await dialog.locator("[data-equip-occupied]").count(),0);
          assert.equal(await dialog.locator('[data-equip-clear="all"]').innerText(),
            uiCopy(locale,"将卸下武士与忍者当前穿戴的全部装备和绘卷，清空 {count} 个栏位。物品仍保留在库存中。",{count:17}));
          assert.match(await dialog.locator("footer").innerText(),/17/);
          await action.click();
          await dialog.locator(".lo-preview-card").waitFor();
          assert.equal(await dialog.locator("[data-equip-changes]").innerText(),
            uiCopy(locale,changesKey,{changed:17,equip:16,scrolls:1,cleared:17,hell:0}));
          assert.equal(await action.innerText(),uiCopy(locale,"备份并清空 {count} 个栏位",{count:17}));
          assert.ok(await action.isDisabled());
          await measure(record,"equip_clear_all");
          await shot(id+"-equip-clear-all");
          await dialog.locator("footer input").check();
          await action.click();
          await dialog.locator("[role=status]").filter({hasText:equipCommitCopy[locale]}).waitFor();
          await closeReview();
          const cleared = await page.evaluate(()=>window.lastActiveDetail);
          assert.ok(validatePackage(cleared),JSON.stringify(validatePackage.errors));
          assert.ok(cleared.styles.every(s=>s.positions.every(p=>p.ref===null)));
          const coreItems = pkg => pkg.cores.map(c=>pkg.records.find(r=>r.ref===c.ref)?.item_id ?? null);
          assert.deepEqual(coreItems(cleared),coreItems(beforeEquip));
          assert.equal(await page.locator(".lo-equip-grid .empty-slot").count(),11);
          await importFile("#lo-tab-equip","clearFixture");
          await dialog.locator("#lo-tab-equip").click();
          await dialog.locator('[data-blocker="no_changes"]').waitFor();
          assert.equal(await dialog.locator('[data-blocker="missing_items"]').count(),0);
          assert.ok(await action.isDisabled());
          await closeReview();

          // 11) Recover display from raw cache text, preserve it across review, and reject invalid replacements.
          await page.locator('[data-loadout-source="draft:recoverable"]').click();
          await page.locator('[data-loadout-review-trigger="draft"]').click();
          await dialog.locator("#lo-tab-equip").waitFor();
          assert.ok(await page.evaluate(()=>window.fixtureCalls.filter(c=>c.method==="save.loadout_review").at(-1).params.package===
            " "+JSON.stringify(window.importFixture)+"\n"));
          await closeReview();
          await page.locator(".lo-new-btn").click();
          await page.locator(".lo-empty-wrap").waitFor();
          await page.locator("[data-loadout-draft-file]").setInputFiles({name:"broken.json",mimeType:"application/json",
            buffer:Buffer.from(JSON.stringify({schema:"nioh3-loadout/v1",styles:[],records:[],cores:[]}))});
          await page.locator(".lo-empty-wrap [role=alert]").waitFor();
          assert.equal(await page.locator('[data-loadout-review-trigger="draft"]').count(),0);
          await page.locator('[data-loadout-source="active"]').click();
          await page.locator('[data-loadout-review-trigger="direct"]').waitFor();

          await page.locator('[data-loadout-source="draft:recoverable"]').click();
          const copy = async (pos,legacy=false) => {
            await page.evaluate(()=>{window.copiedCode=null;});
            await page.locator('[data-copy-position="'+pos+'"]').click({modifiers:legacy ? ["Shift"] : []});
            await page.waitForFunction(()=>window.copiedCode);
            return page.evaluate(()=>window.copiedCode);
          };
          const loadoutCode = await copy(-1);
          assert.match(loadoutCode,/^N3L2:[A-Za-z0-9_-]+:END$/);
          const previousCode = await copy(-1,true);
          assert.match(previousCode,/^N3L1-START:[A-Za-z0-9_-]+:N3L1-END$/);
          assert.match(await copy(0,true),/^N3I1-START:[A-Za-z0-9_-]+:N3I1-END$/);
          const itemCode = await copy(0);
          assert.match(itemCode,/^N3I2:[A-Za-z0-9_-]+:END$/);
          for (const pos of [10,22,24]) assert.match(await copy(pos),/^N3I2:/);
          for (const mode of ["missing","rejected"]) for (const [pos,frame] of [[-1,loadoutCode],[0,itemCode]]) {
            await page.evaluate(mode=>{window.setClipboard(mode);window.copiedCode=null;},mode);
            await page.locator('[data-copy-position="'+pos+'"]').click();
            const manual = page.locator("[data-manual-copy][open]");
            const area = manual.locator("textarea");
            await area.waitFor();
            assert.ok(await area.evaluate(el=>el.readOnly));
            assert.ok(await area.inputValue()===frame,"Manual copy changed the frame");
            await manual.locator("button").first().click();
            assert.ok(await area.evaluate(el=>el.selectionStart===0 && el.selectionEnd===el.value.length));
            await page.evaluate(()=>{window.setClipboard("ready");});
            if (mode==="rejected") {
              await manual.locator("button").nth(1).click();
              await page.waitForFunction(()=>window.copiedCode);
              assert.ok(await page.evaluate(()=>window.copiedCode)===frame);
            } else await manual.locator("button").last().click();
            await manual.waitFor({state:"detached"});
          }
          const paste = async code => {
            await page.locator("[data-share-import]").first().click();
            await page.locator(".lo-paste-area").fill(code.startsWith("{") ? code : "Chat "+code+" end");
            await page.locator(".lo-import-dialog footer button.primary").click();
            await page.locator(".lo-import-dialog[open]").waitFor({state:"hidden"});
          };
          await styleButtons.nth(1).click();
          assert.match(await copy(11),/^N3I2:/);
          await styleButtons.nth(0).click();
          await paste(previousCode);
          assert.equal(await page.locator(".lo-equip-grid details").count(),10);
          await paste(loadoutCode);
          assert.equal(await page.locator(".lo-equip-grid details").count(),10);
          await setScenario("items_to_equip");
          await paste(itemCode);
          await dialog.locator("[data-single-item]").waitFor();
          assert.equal(await dialog.locator("#lo-tab-preset,#lo-tab-equip").count(),0);
          assert.equal(await dialog.locator("[data-legality]").count(),1);
          assert.equal(await dialog.locator(".lo-diff").count(),1);
          await measure(record,"single_item");
          await shot(id+"-single-item");
          await action.click();
          await dialog.locator("footer input[type=checkbox]").waitFor();
          assert.equal((await calls()).at(-1),"save.prepare_loadout_items");
          await closeReview();
          const rewards = await page.evaluate(()=>{
            const pkg=structuredClone(window.importFixture);
            const gear=pkg.records.filter(r=>r.kind==="equipment").slice(0,9);
            gear.forEach((r,i)=>{
              if(i<3) r.item_id=[9407,22256,22732][i];
              r.effects[2]={...r.effects[0],effect_id:i<3?61003:44545,value:0};
            });
            return JSON.stringify(pkg);
          });
          await paste(rewards);
          await page.locator(".lo-kw-manage-btn").click();
          await effectsDlg.waitFor();
          const names=await effectsDlg.locator(".lo-dlg-row-name").allTextContents();
          for (const label of {"zh-CN":["冬月伤害","阴阳术发动动作加快"],"en-US":["Frost Moon Damage","Faster Onmyo Magic"],
            "ja-JP":["冬月のダメージ","陰陽術発動動作短縮"]}[locale]) assert.ok(names.includes(label),JSON.stringify(names));
          await effectsDlg.locator("footer button.primary").click();
          record.shareAndCoreFlowPassed = true;
          record.moduleAFlowPassed = true;
          record.moduleBFlowPassed = true;
          record.equipChanges = {occupied:17,changed:3,cleared:1,clearAll:17,activeDetailVerified:true};
        }

        await page.locator(".character-modes button").first().click();
        await page.waitForFunction(()=>window.fixtureCalls.some(c=>c.method==="runtime.loadout_detail"));
        await page.locator(".lo-level-banner").waitFor();
        assert.ok(await page.locator("[data-loadout-review-trigger]").isDisabled());
        assert.equal(await page.locator("[data-loadout-review-file]").count(),0);
        await measure(record,"live");
        record.methods = await calls();
        assert.ok(!record.methods.includes("runtime.menu_selection"));
        assert.ok(!record.methods.some(m=>m.startsWith("runtime.prepare_")));
        record.preConfirmationWrites = writes(record.methods.slice(0,record.methods.indexOf("save.discard")+1)).length;
        assert.equal(record.preConfirmationWrites,0);
        if (width===1280 && scale===100) {
          await tabs.first().click();
          const follow = page.locator(".character-toolbar > button").last();
          await page.locator(".character-currencies").waitFor();
          assert.ok(!await follow.evaluate(b=>b.classList.contains("active")));
          await follow.click();
          await page.waitForFunction(()=>window.fixtureCalls.some(c=>c.method==="runtime.menu_selection"));
          await tabs.nth(2).click();
          await page.locator(".lo-level-banner").waitFor();
          const count = (await calls()).filter(m=>m==="runtime.menu_selection").length;
          await page.waitForTimeout(380);
          assert.equal((await calls()).filter(m=>m==="runtime.menu_selection").length,count);
          await tabs.first().click();
          assert.ok(await follow.evaluate(b=>b.classList.contains("active")));
          await page.waitForFunction(n=>window.fixtureCalls.filter(c=>c.method==="runtime.menu_selection").length>n,count);
          record.sameOwnerFollowRestored = true;
          record.dirtyDraftPreserved = true;
        }
        assert.deepEqual(report.errors,[]);
        await page.close();
        console.log(id,"passed");
      }
    }
  }
  assert.equal(report.cases.filter(c=>c.moduleBFlowPassed && c.equipChanges?.activeDetailVerified).length,selected.length*2);
  assert.equal(report.cases.filter(c=>c.shareAndCoreFlowPassed).length,selected.length*2);
  assert.equal(report.screenshots.length,selected.length*62);
  report.passed = true;
} catch (error) {
  report.errors.push(String(error));
  if (page && !page.isClosed()) {
    console.error(await page.locator("body").innerText().then(t=>t.slice(-700)),await calls(),report.errors);
    await page.screenshot({path:join(out,"diagnostic.png")});
  }
  throw error;
} finally {
  await browser.close();
  await writeFile(join(out,"verify-loadout-report.json"),JSON.stringify(report,null,2));
}
