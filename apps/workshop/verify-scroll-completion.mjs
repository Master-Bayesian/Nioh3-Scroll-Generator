/** Production round-by-round forecast component E2E; recorded PC2 predictions and a scripted PC3 upgrade. */
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {resolve,join} from 'node:path';
import {build} from 'esbuild';
import {chromium} from 'playwright';

const root=resolve(import.meta.dirname,'../..');
const output=resolve(process.env.NIOH3_CI_TASK_OUTPUT||'D:/Nioh3_v080_deliverables/deliverables/codex-v083-missing-features-20260930/ui');
// Recorded host replies live in the repository so CI can replay them.
const fixture=JSON.parse(await readFile(join(root,'test_fixtures/scroll-completion-exchanges.json'),'utf8'));
const responses=fixture.exchanges.filter(x=>x.request.method==='runtime.scroll_completion_predict'&&x.response.ok);
const pre=responses[0].request.params.record_hex;
const fresh=responses.find(x=>x.response.result.completion_prediction.seed===47878870).request.params.record_hex;
await mkdir(output,{recursive:true});
const built=await build({stdin:{contents:`
import React,{useState} from 'react';
import {createRoot} from 'react-dom/client';
import {ScrollCompletion} from './ScrollCompletion';
import {installedEffects,markUnavailable} from '../tauri/pc30001-data';
import {data} from './model';
import {localize} from './presentation';
import {saveObserver} from './save-workspace';
if(location.search==='?pc3'){
  // Script the installed bootstrap independently of recorded PC2 prediction fixtures.
  markUnavailable('');
  window.__observer=saveObserver;
  for(const id of [window.__target,0xbfd3,0xf8ad,0x4e5f,0xbfa0,0xd5b4,0x2493]){
    const name=[0xbfd3,0xf8ad].includes(id)?'Recovery':localize(data.editorEffects.find(e=>Number(e.id)===id)?.name || 'Effect');
    const label=[0x4e5f,0xbfa0,0xd5b4].includes(id)?'Variant':name;
    installedEffects.set(id,{name:label,names:{'zh-CN':label,'en-US':label,'ja-JP':label},raw_rarity_tier:0,
      journey_start:null,scroll_special:false,payload_group:label==='Variant'?1:null});
  }
}
import './theme-tokens.css';
import './style.css';
import './arc.css';
function Harness(){const [record,setRecord]=useState(window.__pre),[dirty,setDirty]=useState(false),[pending,setPending]=useState(false);
return <><button id="switch" onClick={()=>setRecord(window.__fresh)}>Switch</button>
<button id="dirty" onClick={()=>setDirty(!dirty)}>Dirty</button>
<button id="wait" onClick={()=>setPending(!pending)}>Toggle busy</button>
<button id="finishing" onClick={()=>setRecord(window.__upgrade)}>Upgrade</button>
<ScrollCompletion recordHex={record} identity={record} draftChanged={dirty} pending={pending}/></>}
createRoot(document.getElementById('root')).render(<Harness/>);
`,resolveDir:join(root,'apps/workshop'),loader:'tsx'},bundle:true,write:false,outdir:'out',format:'iife',platform:'browser',jsx:'transform',jsxFactory:'localizedElement',tsconfigRaw:{compilerOptions:{jsx:'react',jsxFactory:'localizedElement'}},inject:[join(root,'apps/workshop/presentation-jsx.ts')],loader:{'.woff2':'dataurl'},define:{'process.env.NODE_ENV':'"production"'}});
const js=built.outputFiles.find(x=>x.path.endsWith('.js')).text;
const css=built.outputFiles.find(x=>x.path.endsWith('.css')).text;

const sampleEffectA = responses[0].response.result.completion_prediction.candidates[0];
// A synthetic single clear with a Grace reordered to the first position.
const before=Buffer.alloc(232);
before[48]=4;before[51]=1;before[52]=1;before[56]=sampleEffectA.effect_id&255;
before[76]=1;before[80]=1;
const after=Buffer.from(before);
after[27]=16;after[48]=5;after[12]=1;after[51]=0;
after.writeUInt32LE(0xbfd3,56);after[66]=2;after.writeUInt32LE(sampleEffectA.effect_id,80);
const html=`<html><head><meta charset="utf-8"><style>${css}</style></head><body><div id="root"></div><script>
window.__upgrade=${JSON.stringify(before.toString('hex'))};window.__pre=${JSON.stringify(pre)};window.__fresh=${JSON.stringify(fresh)};
window.__responses=${JSON.stringify(responses)};window.__calls=[];window.__defer=false;
window.review={};window.__target=window.__responses[0].response.result.completion_prediction.candidates[0].effect_id;window.__cancelled=[];window.__polled=[];
window.nioh={handshake:async()=>({context:{game_file_version:location.search==='?pc3'?'3.0.2.0':'2.0.2.0',production_authority:true,context_digest:${JSON.stringify(responses[0].request.params.context_digest)}}})};
window.operations={
  execute:async command=>{
    window.__calls.push(command);
    if(command.method==='save.scroll_completion_predict'&&command.params.record_hex===window.__upgrade){
      return {completion_prediction:{ordinary_completion_only:true, reveal_status:'unknown',seed:1,counter:0,pity:0,attempts:1,
        candidates:[],painting:{eligible:false,success:false,draw:0,threshold:0},
        branches:[{choice:null,painting_effect:null,record_hex:${JSON.stringify(after.toString('hex'))}}]}};
    }
    if(command.method==='runtime.scroll_completion_predict'){
      const found=window.__responses.find(x=>x.request.params.record_hex===command.params.record_hex);
      if(!found)throw Error('NO_RECORDED_RESULT');
      if(window.__defer){window.__defer=false;await new Promise(resolve=>window.__release=resolve)}
      return structuredClone(found.response.result);
    }
    throw Error('WRITE_FORBIDDEN');
  }
};
</script><script>${js.replaceAll('</script','<\\/script')}</script></body></html>`;
const server=createServer((_,res)=>res.end(html));
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const profile='D:/Nioh3_v080_deliverables/tmp/completion-ui-'+process.pid;
const browser=await chromium.launchPersistentContext(profile,{headless:true,viewport:{width:1280,height:900}});
const checks=[],screenshots=[];
try {
 for(const locale of ['zh-CN','en-US','ja-JP']) {
  const page=await browser.newPage();
  const errors=[];
  page.on('pageerror',error=>errors.push(error.message));
  await page.addInitScript(locale=>localStorage.setItem('nioh3-ui-locale',locale),locale);
  await page.goto(`http://127.0.0.1:${server.address().port}`);
  assert.equal(await page.locator('.scroll-completion>summary').innerText(),{'zh-CN':'逐轮观星','en-US':'Round-by-round forecast','ja-JP':'ラウンドごとの予測'}[locale]);
  await page.locator('.scroll-completion summary').click();
  await page.locator('[data-action=predict]').click();
  await page.locator('.completion-results').waitFor();
  assert.equal(await page.locator('.completion-choices button').count(),4);
  assert.ok((await page.locator('.completion-results').innerText()).includes('150'));
  await page.locator('.completion-choices button').nth(1).click();
  await page.locator('[data-action=next]').click();
  await page.locator('.completion-round[data-round="2"]').waitFor();
  assert.ok((await page.locator('.completion-painting').innerText()).includes('66'));
  await page.locator('.completion-painting summary').click();
  assert.ok((await page.locator('.completion-painting').innerText()).includes('3388'));
  // A recorded second step must survive navigation and the wide view.
  const reads=await page.evaluate(()=>window.__calls.length);
  assert.equal(await page.locator('[data-forecast-round]').count(),2);
  await page.locator('[data-action=expand-forecast]').click();
  await page.locator('.forecast-dialog[open]').waitFor();
  await page.locator('[data-action=previous]').click();
  await page.locator('.completion-round[data-round="1"]').waitFor();
  assert.equal(await page.locator('.completion-choices button').nth(1).getAttribute('aria-pressed'),'true');
  await page.locator('[data-forecast-round="2"]').click();
  await page.keyboard.press('Escape');
  await page.locator('.forecast-dialog').waitFor({state:'detached'});
  await page.locator('.completion-round[data-round="2"]').waitFor();
  assert.equal(await page.evaluate(()=>window.__calls.length),reads);

  await page.locator('#wait').click();
  assert.ok(await page.locator('[data-action=predict]').isDisabled());
  await page.locator('#wait').click();
  assert.equal(await page.locator('.completion-round').getAttribute('data-round'),'2');
  assert.equal(await page.evaluate(()=>window.__calls.length),reads);
  await page.locator('#dirty').click();
  await page.waitForFunction(()=>!document.querySelector('.completion-results'));
  assert.equal(await page.locator('[data-action=predict]').isDisabled(),true);
  await page.locator('#dirty').click();
  await page.evaluate(()=>window.__defer=true);
  await page.locator('[data-action=predict]').click();
  await page.waitForFunction(()=>!!window.__release);
  await page.locator('#switch').click();
  await page.evaluate(()=>window.__release());
  await page.waitForTimeout(50);
  assert.equal(await page.locator('.completion-results').count(),0);
  await page.locator('[data-action=predict]').click();
  await page.locator('.completion-results').waitFor();
  assert.ok((await page.locator('.completion-results').innerText()).includes('57'));
  await page.locator('.completion-painting summary').click();
  assert.ok((await page.locator('.completion-results').innerText()).includes('416'));
  assert.equal(await page.evaluate(()=>window.__calls.every(c=>c.method==='runtime.scroll_completion_predict')),true);

  await page.goto('http://127.0.0.1:'+server.address().port+'/?pc3');
  await page.locator('.scroll-completion>summary').click();
  await page.locator('#finishing').click();
  await page.locator('[data-action=predict]').click();
  const completed=page.locator('.completion-painting[data-finishing="finished"]');
  await completed.waitFor();
  assert.match(await completed.innerText(),/R5/);
  assert.match(await completed.innerText(),/Recovery/);
  await page.screenshot({path:join(output,locale+'.png'),fullPage:true});screenshots.push(locale+'.png');
  assert.deepEqual(errors,[]);
  checks.push({locale,preservedDuringBusy:true,finishingAfterExchange:true,choices:4,branchRound:true,forecastNavigation:true,painting:true,dirtyDisabled:true,staleIgnored:true,readOnly:true});
  await page.close();
 }
 await writeFile(join(output,'completion-ui-e2e.json'),JSON.stringify({pass:true,boundary:'Chromium; no game/save writes',prediction:'PC2 recorded Rust host replies',viewport:{width:1280,height:900},checks,screenshots},null,2));
 console.log('Completion UI E2E passed in three locales');
} finally {await browser.close();server.close();}
