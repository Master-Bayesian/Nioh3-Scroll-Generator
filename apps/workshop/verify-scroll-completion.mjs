/** Production prediction & shortest-path planner component E2E; recorded PC2 predictions and scripted PC3 jobs. */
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
const sampleEffectB = responses[0].response.result.completion_prediction.candidates[1] ?? sampleEffectA;
const mockPlans = {
  found: {
    status: 'found',
    reason_code: null,
    reason_detail: null,
    reason_effect_ids: [],
    solutions: [
      {
        steps: [
          {
            step: 1,
            action: 'replace',
            target_slot: 1,
            replaced_effect_id: sampleEffectB.effect_id,
            gained_effect_id: sampleEffectA.effect_id,
            gained_value: sampleEffectA.value,
            gained_roll: sampleEffectA.roll,
            painting_effect_id: null,
            painting_slot: null,
            finishing_success: true,
            finishing_new_rarity: 5,
            finishing_grace_effect_id: sampleEffectA.effect_id,
            attempt_preserved: true,
            attempts_before: 7,
            attempts_after: 7,
            counter_after: 10,
            pity_after: 0,
            result_effects: [
              { slot: 1, effect_id: sampleEffectA.effect_id, value: sampleEffectA.value, roll_percent: sampleEffectA.roll, star: false, is_grace: false, is_locked: false },
            ],
          },
        ],
      },
      {
        steps: [
          {
            step: 1,
            action: 'keep',
            target_slot: null,
            replaced_effect_id: null,
            gained_effect_id: null,
            gained_value: null,
            gained_roll: null,
            painting_effect_id: sampleEffectA.effect_id,
            painting_slot: 5,
            attempt_preserved: false,
            attempts_before: 7,
            attempts_after: 6,
            counter_after: 10,
            pity_after: 0,
            result_effects: [
              { slot: 5, effect_id: sampleEffectA.effect_id, value: sampleEffectA.value, roll_percent: sampleEffectA.roll, star: false, is_grace: false, is_locked: false },
            ],
          },
        ],
      },
    ],
    metrics: {
      expanded_states: 18,
      discovered_states: 42,
      elapsed_ms: 12,
      deepest_complete_depth: 1,
      all_ties_enumerated: true,
    },
  },
  impossible: {
    status: 'impossible',
    reason_code: 'conflict_group',
    reason_detail: 'mutually exclusive group',
    reason_effect_ids: [sampleEffectA.effect_id],
    solutions: [],
    metrics: {
      expanded_states: 0,
      discovered_states: 1,
      elapsed_ms: 1,
      deepest_complete_depth: 0,
      all_ties_enumerated: true,
    },
  },
  depth_limit: {
    status: 'depth_limit',
    reason_code: null,
    reason_detail: null,
    reason_effect_ids: [],
    solutions: [],
    metrics: {
      expanded_states: 99,
      discovered_states: 210,
      elapsed_ms: 85,
      deepest_complete_depth: 3,
      all_ties_enumerated: false,
    },
  },
};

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
window.__planMode='found';window.__deferPlan=false;window.__mockPlans=${JSON.stringify(mockPlans)};
window.review={};window.__target=window.__responses[0].response.result.completion_prediction.candidates[0].effect_id;window.__cancelled=[];window.__polled=[];
window.nioh={handshake:async()=>({context:{game_file_version:location.search==='?pc3'?'3.0.2.0':'2.0.2.0',production_authority:true,context_digest:${JSON.stringify(responses[0].request.params.context_digest)}}})};
window.operations={
  snapshot:async(role,jobId)=>{
    if(role!=='save'||jobId!==window.__job.job_id)throw Error('BAD_JOB');
    window.__polled.push(jobId);
    return window.__deferPlan?window.__job:{...window.__job,sequence:2,state:'completed',cancellable:false,result:structuredClone(window.__mockPlans[window.__planMode])};
  },
  cancel:async(role,jobId)=>{
    window.__cancelled.push([role,jobId]);
    return {...window.__job,sequence:2,state:'failed',cancellable:false,error:{code:'CANCELLED',message:'cancelled'}};
  },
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
    if(command.method==='save.scroll_completion_plan'){
      if(command.params.target_effect_ids.join(',')!==String(window.__target))throw Error('TARGET_MISMATCH');
      window.__job={job_id:String(window.__calls.length).padStart(32,'0'),kind:command.method,state:'running',sequence:1,cancellable:true,result:null,error:null,progress:null};
      return window.__job;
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
  assert.equal(await page.locator('.scroll-completion>summary').innerText(),{'zh-CN':'洗词条与添画预测','en-US':'Reroll & Revision prediction','ja-JP':'特殊効果の入れ替え・補筆予測'}[locale]);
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
  await page.locator('[data-testid=planner-unavailable]').waitFor();
  assert.equal(await page.locator('.scroll-route-planner').count(),0);
  assert.match(await page.locator('[data-testid=planner-unavailable]').innerText(),/PC 3/);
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
  // Shortest-Path Planner checks (found + ties switcher + impossible + depth_limit + cancel)
  const planner = page.locator('[data-testid="scroll-route-planner"]');
  await planner.waitFor();
  const input=planner.locator('.effect-picker input');
  await input.click();
  const option=id=>planner.locator('[data-effect-id="'+id+'"]');
  const active=()=>input.evaluate(el=>document.getElementById(el.getAttribute('aria-activedescendant'))?.dataset.effectId);
  await input.press('Escape');
  await input.press('ArrowUp');
  assert.equal(await active(),String(0x2493));
  await planner.locator('.effect-variant-toggle').click();
  assert.equal(await active(),String(0x2493));
  await input.press('ArrowUp');
  await input.press('ArrowLeft');
  assert.equal(await active(),String(0x4e5f));
  await input.press('ArrowRight');
  await input.press('ArrowDown');
  assert.equal(await active(),String(0xbfa0));
  await input.press('ArrowLeft');
  assert.match(await option(0xf8ad).getAttribute('aria-label'),/#2/);
  await option(0xf8ad).click();
  assert.match(await planner.locator('.scroll-route-chip').innerText(),/#2/);
  await input.click();
  assert.match(await option(0xbfd3).getAttribute('aria-label'),/#1/);
  await input.press('Escape');
  await planner.locator('.scroll-route-chip button').click();
  await input.click();
  await option(sampleEffectA.effect_id).click();
  await planner.locator('.scroll-route-chips .scroll-route-chip').first().waitFor();
  // Found with 2 tied solutions
  await page.evaluate(()=>window.__planMode='found');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="found"]').waitFor();
  assert.equal(await planner.locator('[data-solution-index]').count(), 2);
  assert.match(await planner.locator('[data-finishing="success"]').innerText(),/R5/);
  await planner.locator('[data-solution-index="1"]').click();
  assert.equal(await planner.locator('[data-solution-index="1"]').getAttribute('aria-pressed'), 'true');
  await planner.locator('[data-testid="scroll-route-steps"]').waitFor();
  await page.locator('#wait').click();
  assert.ok(await planner.locator('[data-action="plan-route"]').isDisabled());
  await page.locator('#wait').click();
  assert.equal(await planner.locator('[data-solution-index="1"]').getAttribute('aria-pressed'), 'true');
  // Capture screenshot including planner
  await page.screenshot({path:join(output,locale+'.png'),fullPage:true});screenshots.push(locale+'.png');

  const lock=planner.locator('[data-lock-slot]:enabled').first();
  await lock.check();
  assert.equal(await planner.locator('.scroll-route-status').count(),0);
  for(const [key,value] of [['depth','4'],['threshold','200'],['solutions','2']]){
    await planner.locator('[data-action=plan-route]').click();
    await planner.locator('[data-status=found]').waitFor();
    const field=planner.locator('[data-route-param='+key+']');
    if(key==='solutions')await field.selectOption(value);else await field.fill(value);
    assert.equal(await planner.locator('.scroll-route-status').count(),0,key);
    assert.ok(await lock.isChecked());
  }
  await lock.uncheck();
  // Impossible
  await page.evaluate(()=>window.__planMode='impossible');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="impossible"]').waitFor();
  assert.ok((await planner.locator('.scroll-route-reason').innerText()).trim().length > 0);

  // Depth limit
  await page.evaluate(()=>window.__planMode='depth_limit');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="depth_limit"]').waitFor();

  // Queue behind another read, then cancel before the observer can dispatch.
  const before=await page.evaluate(()=>{
    void window.__observer.start(()=>new Promise(resolve=>window.__finishRead=()=>resolve(null)));
    return window.__calls.length;
  });
  await planner.locator('[data-action=plan-route]').click();
  await planner.locator('[data-action=cancel-route]').click();
  await page.evaluate(()=>window.__finishRead());
  await page.waitForFunction(()=>window.__observer.getSnapshot().phase==='idle');
  assert.equal(await page.evaluate(()=>window.__calls.length),before);

  // Cancel a running job after a real observer poll.
  await page.evaluate(()=>window.__deferPlan=true);
  await planner.locator('[data-action="plan-route"]').click();
  await page.waitForFunction(()=>window.__polled.includes(window.__job.job_id));
  const jobId=await page.evaluate(()=>window.__job.job_id);
  assert.equal(await planner.locator('.effect-picker input').isDisabled(),true);
  await planner.locator('[data-action="cancel-route"]').click();
  await planner.locator('.scroll-route-status[data-status="cancelled"]').waitFor();
  assert.deepEqual(await page.evaluate(()=>window.__cancelled),[['save',jobId]]);
  await planner.locator('.scroll-route-chip button').click();
  assert.equal(await planner.locator('.scroll-route-status').count(),0);
  await page.locator('#dirty').click();
  assert.equal(await planner.locator('.effect-picker input').isDisabled(),true);
  assert.equal(await planner.locator('[data-action="plan-route"]').isDisabled(),true);
  assert.equal(await page.evaluate(()=>window.__calls.every(c=>c.method==='save.scroll_completion_plan')),true);
  await page.locator('#dirty').click();
  await page.locator('#finishing').click();
  await page.locator('[data-action=predict]').click();
  const completed=page.locator('.completion-painting[data-finishing="finished"]');
  await completed.waitFor();
  assert.match(await completed.innerText(),/R5/);
  assert.match(await completed.innerText(),/Recovery/);
  assert.deepEqual(errors,[]);
  checks.push({locale,jobId,preservedDuringBusy:true,finishingAfterExchange:true,queuedCancellation:true,pc2Unavailable:true,keyInvalidation:true,keyboardFolding:true,choices:4,branchRound:true,forecastNavigation:true,painting:true,plannerFound:true,plannerTies:true,plannerImpossible:true,plannerDepthLimit:true,plannerCancel:true,dirtyDisabled:true,staleIgnored:true,readOnly:true});
  await page.close();
 }
 await writeFile(join(output,'completion-ui-e2e.json'),JSON.stringify({pass:true,boundary:'Chromium; no game/save writes',prediction:'PC2 recorded Rust host replies',planner:'PC3 scripted installed effects and running/completed jobs via production OperationController; cancellation by returned ID',viewport:{width:1280,height:900},checks,screenshots},null,2));
 console.log('Completion UI E2E passed in three locales');
} finally {await browser.close();server.close();}
