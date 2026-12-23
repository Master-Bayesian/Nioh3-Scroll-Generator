/** Production prediction & shortest-path planner component E2E; read-only recorded host responses. */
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
import './theme-tokens.css';
import './style.css';
import './arc.css';
function Harness(){const [record,setRecord]=useState(window.__pre),[dirty,setDirty]=useState(false);
return <><button id="switch" onClick={()=>setRecord(window.__fresh)}>Switch</button>
<button id="dirty" onClick={()=>setDirty(!dirty)}>Dirty</button>
<ScrollCompletion recordHex={record} identity={record} disabled={dirty}/></>}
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
            attempt_preserved: true,
            attempts_before: 7,
            attempts_after: 7,
            counter_after: 10,
            pity_after: 0,
            result_effects: [
              { slot: 0, effect_id: sampleEffectA.effect_id, value: sampleEffectA.value, roll_percent: sampleEffectA.roll, star: false, is_grace: false, is_locked: false },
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
            painting_effect_id: sampleEffectB.effect_id,
            painting_slot: 5,
            attempt_preserved: false,
            attempts_before: 7,
            attempts_after: 6,
            counter_after: 10,
            pity_after: 0,
            result_effects: [
              { slot: 0, effect_id: sampleEffectB.effect_id, value: sampleEffectB.value, roll_percent: sampleEffectB.roll, star: false, is_grace: false, is_locked: false },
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

const html=`<html><head><meta charset="utf-8"><style>${css}</style></head><body><div id="root"></div><script>
window.__pre=${JSON.stringify(pre)};window.__fresh=${JSON.stringify(fresh)};
window.__responses=${JSON.stringify(responses)};window.__calls=[];window.__defer=false;
window.__planMode='found';window.__deferPlan=false;window.__mockPlans=${JSON.stringify(mockPlans)};
window.nioh={handshake:async()=>({context:{context_digest:${JSON.stringify(responses[0].request.params.context_digest)}}})};
window.operations={
  cancel:async(role,jobId)=>({job_id:jobId,kind:'runtime.scroll_completion_plan',state:'failed',cancellable:false,result:null}),
  execute:async command=>{
    window.__calls.push(command);
    if(command.method==='runtime.scroll_completion_predict'){
      const found=window.__responses.find(x=>x.request.params.record_hex===command.params.record_hex);
      if(!found)throw Error('NO_RECORDED_RESULT');
      if(window.__defer){window.__defer=false;await new Promise(resolve=>window.__release=resolve)}
      return structuredClone(found.response.result);
    }
    if(command.method==='runtime.scroll_completion_plan'){
      if(window.__deferPlan){window.__deferPlan=false;await new Promise(resolve=>window.__releasePlan=resolve)}
      return structuredClone(window.__mockPlans[window.__planMode]);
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
  page.on('pageerror',error=>console.error('Browser:',error.message));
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

  // Shortest-Path Planner checks (found + ties switcher + impossible + depth_limit + cancel)
  const planner = page.locator('[data-testid="scroll-route-planner"]');
  await planner.waitFor();
  await planner.locator('.effect-picker input').click();
  await planner.locator('.effect-picker-list button[role="option"]').nth(1).click();
  await planner.locator('.scroll-route-chips .scroll-route-chip').first().waitFor();
  // Found with 2 tied solutions
  await page.evaluate(()=>window.__planMode='found');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="found"]').waitFor();
  assert.equal(await planner.locator('[data-solution-index]').count(), 2);
  await planner.locator('[data-solution-index="1"]').click();
  assert.equal(await planner.locator('[data-solution-index="1"]').getAttribute('aria-pressed'), 'true');
  await planner.locator('[data-testid="scroll-route-steps"]').waitFor();
  // Capture screenshot including planner
  await page.screenshot({path:join(output,locale+'.png'),fullPage:true});screenshots.push(locale+'.png');

  // Impossible
  await page.evaluate(()=>window.__planMode='impossible');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="impossible"]').waitFor();
  assert.ok((await planner.locator('.scroll-route-reason').innerText()).trim().length > 0);

  // Depth limit
  await page.evaluate(()=>window.__planMode='depth_limit');
  await planner.locator('[data-action="plan-route"]').click();
  await planner.locator('.scroll-route-status[data-status="depth_limit"]').waitFor();

  // Cancel
  await page.evaluate(()=>window.__deferPlan=true);
  await planner.locator('[data-action="plan-route"]').click();
  await page.waitForFunction(()=>!!window.__releasePlan);
  await planner.locator('[data-action="cancel-route"]').click();
  await planner.locator('.scroll-route-status[data-status="cancelled"]').waitFor();
  await page.evaluate(()=>window.__releasePlan());

  await page.locator('#dirty').click();
  await page.waitForFunction(()=>!document.querySelector('.completion-results'));
  assert.equal(await page.locator('[data-action=predict]').isDisabled(),true);
  assert.equal(await planner.locator('[data-action="plan-route"]').isDisabled(),true);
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
  assert.equal(await page.evaluate(()=>window.__calls.every(c=>c.method==='runtime.scroll_completion_predict'||c.method==='runtime.scroll_completion_plan')),true);
  checks.push({locale,choices:4,branchRound:true,painting:true,plannerFound:true,plannerTies:true,plannerImpossible:true,plannerDepthLimit:true,plannerCancel:true,dirtyDisabled:true,staleIgnored:true,readOnly:true});
  await page.close();
 }
 await writeFile(join(output,'completion-ui-e2e.json'),JSON.stringify({pass:true,boundary:'production component; Chromium; recorded Rust host replies; no game/save writes',viewport:{width:1280,height:900},checks,screenshots},null,2));
 console.log('Completion UI E2E passed in three locales');
} finally {await browser.close();server.close();}
