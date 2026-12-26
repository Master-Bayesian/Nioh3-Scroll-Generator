/** Offline editor acceptance using the owner's check_catalog projections.
 * The save, job replies and runtime are disposable fixtures.
 * No file, game or network operations are available to the renderer.
 */
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from 'playwright';
import { withDarkTheme, arcTone } from './dark-theme.mjs';

const root = process.env.NIOH3_ENCOUNTER_EVIDENCE;
assert(root, 'Set NIOH3_ENCOUNTER_EVIDENCE to a private build directory');
const output = resolve(root, 'editor');
await mkdir(output, {recursive:true});
const locales = ['zh-CN','en-US','ja-JP'];
const catalogs = await Promise.all(locales.map(async language =>
  JSON.parse(await readFile(join(root,'locales',language+'.json'),'utf8'))));
const tokugawa = 0x41a50;
const shuten = 0xb68fa;
const guest = 0x65c66;
const seed = 0xdeb10ade;
// Read through the same framed worker channel used by the desktop broker.
// No save handle or process identifier is supplied to the worker.
function installedPreview() {
  const { CARGO_TARGET_DIR: target, NIOH3_PC30001_EXECUTABLE: executable } = process.env;
  assert(target && executable, 'Set the project Cargo target and the installed game path');
  const frame=(id,method,params={})=>{
    const json=Buffer.from(JSON.stringify({protocol:1,id,method,params}));
    const prefix=Buffer.alloc(4);
    prefix.writeUInt32LE(json.length);
    return Buffer.concat([prefix,json]);
  };
  const player={seed,rarity:4,level:200,playthrough:5,revision:2,record_type:0xd523,calamity_extra:!!(seed&0x20000000)};
  const worker=spawnSync(join(target,'debug','nioh3-readonly-worker.exe'),[
    '--packaged-worker','--game-file-version','3.1.1.0','--pc30001-executable',executable,
    '--data-root',resolve('data'),'--contract-dir',resolve('packages/contracts'),
  ],{
    windowsHide:true,timeout:60000,maxBuffer:4096*1024,
    input:Buffer.concat([frame('hello','handshake'),frame('pool','search.catalog',{playthrough:5,rarity:4,locale:'zh-CN',revision:2,calamity_extra:player.calamity_extra,record_type:player.record_type}),frame('mission','candidate.preview',player),frame('bye','shutdown')]),
  });
  if (worker.error) throw worker.error;
  assert.equal(worker.status,0,worker.stderr.toString().slice(-500));
  const replies=new Map();
  for(let offset=0;offset<worker.stdout.length;) {
    const length=worker.stdout.readUInt32LE(offset);
    const reply=JSON.parse(worker.stdout.subarray(offset+4,offset+4+length));
    assert.ok(reply.ok,JSON.stringify(reply.error));
    replies.set(reply.id,reply.result);
    offset+=length+4;
  }
  assert.equal(replies.get('hello').context.game_file_version,'3.1.1.0');
  const preview=replies.get('mission');
  assert.equal(preview.candidate.seed,seed);
  assert.deepEqual(preview.candidate.auxiliary.enemy_groups.map(wave=>wave.length),[2,1,2,1]);
  const pool=replies.get('pool');
  assert.equal(pool.context_digest,preview.candidate.context_digest);
  return {preview,pool};
}
const {preview,pool}=installedPreview();
const bundle = await build({
  stdin: { resolveDir: resolve('apps/workshop'), loader:'tsx', contents:`
    import './theme-tokens.css';
    import './style.css';
    import './arc.css';
    import React from 'react';
    import { createRoot } from 'react-dom/client';
    import { installPC30001, encounterEnemies, installedEnemies } from '../tauri/pc30001-data';
    import { Editor } from './Editor';
    import { localize, setUiLocale } from './presentation';
    import { saveSession } from './save-workspace';
    const fixtures = await (await fetch('/catalog')).json();
    for (const entry of fixtures) {
      entry.encounter_available = window.available;
      entry.levels = {first:1000,last:1000,displayed:[750]};
    }
    installPC30001(...fixtures);
    window.counts=[installedEnemies.size,encounterEnemies.size];
    setUiLocale(window.language);
    window.t = localize;
    window.reloadInventory = () => saveSession.refresh();
    window.saveState = () => saveSession.getSnapshot();
    createRoot(document.getElementById('root')).render(<Editor cart={[]}/>);
  `},
  outdir:output, bundle:true, write:false, minify:true, format:'esm', platform:'browser',
  jsx:'transform', jsxFactory:'localizedElement',
  tsconfigRaw:{compilerOptions:{jsx:'react',jsxFactory:'localizedElement'}},
  inject:['apps/workshop/presentation-jsx.ts'], loader:{'.woff2':'dataurl'},
  define:{'process.env.NODE_ENV':'"production"'},
});
const js = bundle.outputFiles.find(f=>f.path.endsWith('.js')).text;
const css = withDarkTheme(bundle.outputFiles.find(f=>f.path.endsWith('.css')).text,arcTone);
const pageHtml = '<!doctype html><meta charset="utf-8"><style>'+css+'</style>'+
  '<div class="shell"><div id="root" style="height:100dvh;display:grid;min-height:0"></div></div><script type="module" src="/editor.js"></script>';

function bridge({language,theme,available,seed,preview}) {
  addEventListener('DOMContentLoaded',()=>document.documentElement.dataset.theme = theme);
  localStorage.setItem('nioh3-ui-locale',language);
  localStorage.setItem('nioh3-last-save','fixture');
  window.language=language;
  window.available=available;
  const state=window.fixture={commands:[],rejected:[],status:'stopped',generation:1};
  const identity=preview.candidate;
  const effects=Array.from({length:7},(_,i)=>({slot:i+1,effect_id:0xffffffff,value:0,metadata:0}));
  const entry=i=>({
    slot_index:i,record_hex:'23d5'+'00'.repeat(13)+'02'+'00'.repeat(170)+String(i).padStart(2,'0'),
    header:{seed:seed+i,level:200,playthrough:5,rarity:4,transfer_count:0},
    locked:!!state.locked?.includes(i),
    effects,derived:{initial_challenge_capacity:5,remaining_challenge_attempts:5,recommended_displayed_level:750,recommended_raw_level:1000},
  });
  const status=()=>({override_state:state.status,hit_count:state.hits??0,pending_remote_calls:state.pending??0,
    safe_to_shutdown:state.status==='stopped',error:state.cached?'cached':null});
  window.nioh={
    searchCatalog:async()=>(await fetch('/pool')).json(),
    handshake:async()=>({context:{game_file_version:'3.1.1.0',context_digest:identity.context_digest},capabilities:{}}),
  };
  window.review={
    preview:async params=>{
      if (state.deferPreview) await new Promise(done=>{state.releasePreview=done;});
      const result=structuredClone(preview);
      result.candidate.seed=params.seed+(state.badSeed?1:0);
      return result;
    },
  };
  window.operations={
    current:async()=>({job:null,busy:false}),
    prepareScrollEdit:async()=>({count_edit:{operation_id:'live-only',plan_digest:'live-edit',state:'prepared'}}),
    execute:async command=>{
      const {method,params}=command;
      state.commands.push(structuredClone(command));
      switch(method) {
        case 'save.discover': {
          const owner={save_id:'fixture',account_id:'123456789',path:'fixture',save_slot:1,
            summary:{playthrough:5,character_level:180,saved_at_unix:1798243200,play_time_seconds:3660}};
          const saves=[owner,{...owner,save_id:'different-slot',save_slot:2},
            {...owner,save_id:'different-profile',account_id:'987654321'}];
          return {saves:state.reorder?saves.reverse():saves};
        }
        case 'save.inventory':return {save_id:'fixture',snapshot_id:'fixture-'+state.generation,
          source_sha256:'a'.repeat(64),account_id:'1',empty_slots:2,entries:state.empty ? [] : [entry(0),entry(1)],highest_played:5};
        case 'save.operations':return {operations:[]};
        case 'save.discard':
          if(state.failDiscard){state.failDiscard=false;throw Error('Discard unavailable');}
          return {discarded:true};
        case 'save.prepare_delete':
          if(state.holdDelete)await new Promise(done=>{state.releaseDelete=done;});
          return {save_id:'fixture',source_sha256:'a'.repeat(64),kind:'delete',preview:{slots:params.slots},
            expires_in_seconds:300,plan_id:'delete-'+params.slots.join('-')+'-'+state.commands.length};
        case 'save.commit':
          return {operation_id:params.plan_id,save_id:'fixture',commit_status:'not_committed',warning:null,details:{}};
        case 'runtime.menu_selection':
          await new Promise(done=>{state.located=done;});
          return {menu_open:true,container:'scroll',item_id:0xd523,slot_index:1};
        case 'runtime.status':
          if (state.defer) await new Promise(done=>{state.release=done;});
          return status();
        case 'runtime.start_override':
          state.status=state.unknownStart?'unknown':'armed_no_hit';
          return {job_id:'start',state:'completed',kind:method,sequence:1,result:status()};
        case 'runtime.stop_override':
          state.status=state.unknownStop?'unknown':'stopped';
          return {job_id:'stop',state:'completed',kind:method,sequence:1,result:status()};
        default:
          state.rejected.push({method,params});
          throw Error('Unexpected operation '+method);
      }
    },
  };
}
const proof=[];
const browser=await chromium.launch();
try {
  for (const [language,theme,width,available] of [
    ['zh-CN','light',1580,true],['en-US','dark',1280,true],['ja-JP','light',1366,true],
    ['zh-CN','light',1280,false],
  ]) {
    const page=await browser.newPage({viewport:{width,height:980}});
    page.setDefaultTimeout(6000);
    const errors=[];
    page.on('pageerror',error=>errors.push(error.message));
    await page.route('**/*',route=>{
      const url=new URL(route.request().url());
      assert.equal(url.hostname,'scroll.test');
      if(url.pathname==='/pool')return route.fulfill({json:pool});
      if(url.pathname==='/catalog')return route.fulfill({json:catalogs});
      if(url.pathname==='/editor.js')return route.fulfill({body:js,contentType:'text/javascript; charset=utf-8'});
      return route.fulfill({body:pageHtml,contentType:'text/html; charset=utf-8'});
    });
    await page.addInitScript(bridge,{language,theme,available,seed,preview});
    const screenshot = async name => page.screenshot({path:join(output,language+'-'+name+'.png')});
    try {
      await page.goto('https://scroll.test/');
      const section=page.locator('details:has(.temporary-fields)');
      await section.locator('summary').click();
      const mode=section.locator('.encounter-mode button').last();
      assert.deepEqual(await page.evaluate(()=>window.counts),[554,available?1095:0]);
      assert.equal(await section.locator('[aria-label="修改地形"],[aria-label="临时修改地形影响"]').count(),0);
      if (!available) {
        assert.equal(await mode.count(),0);
        proof.push({language,available});
        continue;
      }
      await mode.click();
      const editor=page.getByTestId('encounter');
      const cells=editor.locator('.encounter-wave button');
      const search=editor.locator('input[type=search]');
      const level=editor.locator('.encounter-level input');
      const results=editor.locator('.encounter-results button');
      const presets=editor.locator('.encounter-presets button');
      const actions=section.locator('.editor-section-body > button');
      const apply=async()=>{
        await actions.nth(0).click();
        await page.waitForFunction(()=>!document.querySelector('details:has(.temporary-fields) .editor-section-body > button').disabled);
      };
      const submissions=()=>page.evaluate(()=>window.fixture.commands.filter(c=>c.method==='runtime.start_override').map(c=>c.params.profile));
      assert.equal(await cells.count(),6);
      const featured=editor.locator('.encounter-featured button');
      assert.equal(await featured.count(),2);
      await featured.first().click();
      assert.equal(await cells.count(),1);
      await search.fill("酒吞童子");
      assert.equal(await results.first().getAttribute('aria-pressed'),'true');
      const observed=await page.evaluate(()=>[window.t('实测可交战'),window.t('可能消失')]);
      assert.deepEqual(await results.locator('.encounter-observation').allTextContents(),observed);
      await results.last().click();
      assert.equal(await editor.locator('.encounter-variant-warning').count(),1);
      assert.ok((await page.locator('.encounter-summary').innerText()).includes(observed[1]));
      await screenshot('variant');
      await featured.last().click();
      assert.equal(await editor.locator('.encounter-variant-warning').count(),0);
      assert.equal(await cells.count(),25);
      assert.equal(await editor.locator('.encounter-pace select').inputValue(),'60');
      assert.equal((await submissions()).length,0);
      await page.keyboard.press('Control+z');
      assert.equal(await editor.locator('.encounter-variant-warning').count(),1);
      assert.equal(await editor.locator('.encounter-pace select').inputValue(),'0');
      await page.keyboard.press('Control+z');
      await page.keyboard.press('Control+z');
      assert.equal(await cells.count(),6);
      await search.fill('德川庆喜');
      assert.equal(await results.count(),2);
      await results.first().click();
      await presets.nth(1).click();
      assert.equal(await cells.count(),25);
      await editor.locator('.encounter-heading input').check();
      await editor.locator('.encounter-toggles input').nth(1).check();
      await level.fill('3950');
      await search.fill('酒吞童子');
      assert.equal(await results.count(),2);
      await editor.evaluate(el=>el.scrollIntoView({block:'center'}));
      const summary = page.locator('.encounter-summary');
      assert.match(await summary.innerText(),/3950/);
      assert.match(await summary.innerText(),/× 25/);
      await screenshot('roster');
      const layout=await editor.evaluate(el=>({
        width:el.clientWidth,overflow:el.scrollWidth-el.clientWidth,
        pageOverflow:document.documentElement.scrollWidth-innerWidth,
        rows:[...el.querySelectorAll('.encounter-wave')].map(w=>w.querySelectorAll('button').length),
      }));
      assert.ok(layout.pageOverflow<=1 && layout.overflow<=1,JSON.stringify(layout));
      assert.deepEqual(layout.rows,[5,5,5,5,5]);
      await apply();
      const profile=(await submissions()).at(-1);
      assert.deepEqual(profile,{seed,revision:2,enemy_keys:[],terrain_value:null,special_rule_keys:null,challenge_capacity:null,
        encounter:{version:1,revision:2,difficulty:4,all_wraith:true,recommended_level:3950,
          waves:Array.from({length:5},()=>Array(5).fill(tokugawa))}});
      await editor.locator('.encounter-pace select').selectOption("180");
      await editor.locator('.encounter-pace input').check();
      await cells.nth(6).click();
      await results.first().click();
      await cells.nth(7).click();
      await results.last().click();
      const extreme=editor.locator('.encounter-combat input');
      const individual=editor.locator('.encounter-individual input');
      const growth=editor.locator('.encounter-growth select');
      assert.equal(await extreme.inputValue(),'');
      assert.equal(await growth.count(),0);
      await extreme.fill('1000001');
      assert.equal(await extreme.getAttribute('aria-invalid'),'true');
      const invalidStart=await page.evaluate(()=>window.fixture.commands.length);
      await apply();
      assert.equal(await page.evaluate(()=>window.fixture.commands.length),invalidStart);
      await editor.locator('.encounter-combat button').first().click();
      assert.equal(await extreme.inputValue(),'300000');
      assert.equal(await growth.inputValue(),'native');
      assert.match(await editor.locator('.encounter-combat').innerText(),/38106/);
      await editor.locator('.encounter-combat button').first().click();
      assert.equal(await extreme.inputValue(),'');
      assert.equal(await growth.count(),0);
      await extreme.fill('300000');
      await growth.selectOption('full');
      assert.match(await editor.locator('.encounter-combat').innerText(),/300250/);
      await individual.fill('3000');
      assert.match(await editor.locator('.encounter-individual').innerText(),/3250/);
      assert.match(await cells.nth(7).innerText(),/3000/);
      await editor.locator('.encounter-individual button').click();
      assert.equal(await individual.inputValue(),'');
      await page.keyboard.press('Control+z');
      assert.equal(await individual.inputValue(),'3000');
      await cells.nth(6).click();
      assert.equal(await individual.inputValue(),'');
      assert.equal(await individual.getAttribute('placeholder'),'300000');
      await cells.nth(7).click();
      assert.equal(await individual.inputValue(),'3000');
      assert.match(await summary.innerText(),/300000/);
      assert.match(await summary.innerText(),/3000\b/);
      await editor.locator('.encounter-combat button').last().click();
      assert.equal(await individual.inputValue(),'');
      await page.keyboard.press('Control+z');
      assert.equal(await individual.inputValue(),'3000');
      const wide=await editor.evaluate(el=>Math.max(el.scrollWidth-el.clientWidth,document.documentElement.scrollWidth-innerWidth));
      assert.ok(wide<=1,'level controls must remain within the editor');
      await editor.locator('.encounter-combat').evaluate(el=>el.scrollIntoView({block:'start'}));
      await screenshot('extreme');
      await apply();
      const mixed=(await submissions()).at(-1);
      assert.deepEqual(mixed.encounter.enemy_levels,Array.from({length:25},(_,i)=>i===7?3000:300000));
      assert.equal(mixed.encounter.growth,'full');
      await growth.selectOption('native');
      assert.equal(mixed.encounter.spawn_interval,180);
      assert.equal(mixed.encounter.skip_wait,true);
      assert.deepEqual(mixed.encounter.waves[1],[tokugawa,shuten,guest,tokugawa,tokugawa]);
      await presets.nth(2).click();
      assert.equal(await cells.count(),15);
      await page.keyboard.press('Control+z');
      assert.equal(await cells.count(),25);
      await presets.nth(3).click();
      assert.equal(await cells.count(),25);
      await apply();
      const shuffledProfile=(await submissions()).at(-1).encounter;
      assert.deepEqual(shuffledProfile.enemy_levels,Array(25).fill(300000));
      assert.equal(shuffledProfile.growth,undefined);
      const shuffled=shuffledProfile.waves.flat();
      assert.deepEqual([...new Set(shuffled)].sort(),[shuten,guest].sort());
      await presets.first().click();
      assert.equal(await cells.count(),1);
      await editor.locator('.encounter-actions').first().locator('button').nth(0).click();
      await editor.locator('.encounter-actions').first().locator('button').nth(3).click();
      assert.equal(await cells.count(),4);
      await editor.locator('.encounter-toggles input').first().uncheck();
      assert.equal(await extreme.count(),0);
      assert.doesNotMatch(await summary.innerText(),/300000/);
      await level.fill('3951');
      const before=await page.evaluate(()=>window.fixture.commands.length);
      await apply();
      assert.equal(await page.evaluate(()=>window.fixture.commands.length),before);
      await level.fill('2351');
      await apply();
      const rank=(await submissions()).at(-1);
      assert.deepEqual(rank.encounter,{version:1,revision:2,difficulty:4,recommended_level:2351});
      if (language==='zh-CN') {
        const profiles=await submissions();
        assert.equal(profiles.length,4);
        const {mode,terrain}=preview.candidate.auxiliary;
        await writeFile(join(output,'profiles.json'),JSON.stringify({seed,mode,terrain:terrain.value,profiles},null,2)+'\n');
      }
      await actions.nth(1).click();
      const commands=await page.evaluate(()=>window.fixture.commands.map(c=>c.method).filter(m=>m.startsWith('runtime.')));
      assert.deepEqual(commands,['runtime.status','runtime.start_override',...Array(3).fill(['runtime.status','runtime.stop_override','runtime.start_override']).flat(),'runtime.stop_override']);
      await page.evaluate(()=>{window.fixture.cached=true;});
      await apply();
      assert.equal((await submissions()).length,4);
      // A cached status or a failed stop cannot replace the active owner.
      await page.evaluate(()=>{window.fixture.cached=false;window.fixture.status='armed_no_hit';window.fixture.unknownStop=true;});
      await apply();
      assert.equal((await submissions()).length,4);
      const notice=page.locator('.editor-notice');
      const caution=await page.evaluate(()=>window.t('请先停止临时修改，确认游戏状态后再试。'));
      assert.ok((await notice.innerText()).includes(caution));
      await page.evaluate(()=>{window.fixture.unknownStop=false;window.fixture.status='stopped';window.fixture.unknownStart=true;});
      await apply();
      assert.equal((await submissions()).length,5);
      assert.ok((await notice.innerText()).includes(caution));
      await page.evaluate(()=>{window.fixture.unknownStart=false;window.fixture.status='stopped';});
      // Re-selecting the active entry retains the challenge. Switching entries
      // uses the existing discard confirmation, even with no permanent edits.
      await page.locator('.inventory-item button.selected').click();
      assert.equal(await level.inputValue(),'2351');
      await page.locator('.inventory-item').nth(1).locator('button').first().click();
      await page.locator('.editor-prompt button').last().click();
      assert.equal(await level.inputValue(),'2351');
      await page.evaluate(()=>{window.fixture.defer=true;});
      await actions.nth(0).click();
      await page.waitForFunction(()=>!!window.fixture.release);
      await page.evaluate(async()=>{
        window.fixture.generation++;
        await window.reloadInventory();
        window.fixture.release();
      });
      await page.waitForFunction(()=>!document.querySelector('details:has(.temporary-fields) .editor-section-body > button')?.disabled);
      assert.equal((await submissions()).length,5);
      // A late preview for an earlier inventory must lose to the current one.
      await page.evaluate(async()=>{
        window.fixture.deferPreview = true;
        window.fixture.generation++;
        await window.reloadInventory();
      });
      await page.waitForFunction(()=>!!window.fixture.releasePreview);
      assert.ok(await mode.isDisabled());
      await page.evaluate(async()=>{
        window.fixture.deferPreview = false;
        window.fixture.generation++;
        await window.reloadInventory();
      });
      await page.waitForFunction(()=>document.querySelector('.encounter-mode button:last-of-type')?.disabled===false);
      if (!await section.evaluate(el=>el.open)) await section.locator('summary').click();
      await mode.click();
      await presets.nth(1).click();
      assert.equal(await cells.count(),25);
      await page.evaluate(async()=>{
        window.fixture.releasePreview();
        await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));
      });
      assert.equal(await cells.count(),25);
      // A same-target preview in Standard must keep the custom draft.
      const standard=section.locator('.encounter-mode button').first();
      await standard.click();
      const previewButton=section.locator('.temporary-fields > div').first().locator('button').first();
      await previewButton.click();
      await mode.click();
      assert.equal(await cells.count(),25);
      // A late cursor reply must not pick another scroll over a new draft.
      await page.evaluate(async()=>{window.fixture.generation++;await window.reloadInventory();});
      if (!await section.evaluate(el=>el.open)) await section.locator('summary').click();
      await page.locator('.inventory-pane > button').first().click();
      await page.waitForFunction(()=>!!window.fixture.located);
      await mode.click();
      await presets.nth(1).click();
      await page.evaluate(async()=>{window.fixture.located();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
      assert.equal(await cells.count(),25);
      assert.ok(await page.locator('.inventory-item').first().locator('.selected').count());
      // A confirmed stop followed by an inconclusive start has two outcomes.
      await page.evaluate(()=>{Object.assign(window.fixture,{status:'armed_no_hit',unknownStart:true,defer:false});});
      await apply();
      const replacement=await page.evaluate(()=>window.t('上一次临时修改已停止。新修改尚未确认，请检查生效状态。'));
      assert.ok((await page.locator('.editor-replacement').innerText()).includes(replacement));
      assert.ok((await notice.innerText()).includes(caution));
      assert.equal((await submissions()).length,6);
      await page.evaluate(async()=>{
        window.fixture.badSeed = true;
        window.fixture.generation++;
        await window.reloadInventory();
      });
      await page.waitForFunction(()=>document.querySelector('.encounter-mode')?.textContent.includes(
        window.t('副本预览与绘卷不匹配，请核对绘卷 ID 和周目。')));
      assert.ok(await mode.isDisabled());
      if (!await section.evaluate(el=>el.open)) await section.locator('summary').click();
      const beforeMismatch=await page.evaluate(()=>window.fixture.commands.length);
      await apply();
      assert.equal(await page.evaluate(()=>window.fixture.commands.length),beforeMismatch);
      assert.equal((await submissions()).length,6);
      // A global override outlives the selected inventory. Inspection remains
      // descriptive even when the strict replacement guard would reject it.
      await page.evaluate(async()=>{
        Object.assign(window.fixture,{empty:true,status:'stopped',pending:2,hits:17});
        await window.reloadInventory();
      });
      const empty=page.locator('.editor-empty');
      const recovery=empty.locator('.temporary-recovery button');
      await recovery.first().click();
      assert.match(await empty.locator('.editor-notice').innerText(),/17.*2/);
      await page.evaluate(()=>{Object.assign(window.fixture,{pending:0,status:'armed_no_hit',cached:true});});
      await recovery.first().click();
      const unknown=await page.evaluate(()=>window.t('状态待核对'));
      assert.ok((await empty.locator('.editor-notice').innerText()).includes(unknown));
      await page.evaluate(()=>{Object.assign(window.fixture,{cached:false,unknownStop:true});});
      await recovery.last().click();
      assert.ok((await empty.locator('.editor-notice').innerText()).includes(caution));
      await page.evaluate(()=>{window.fixture.unknownStop=false;});
      await recovery.last().click();
      assert.equal(await page.evaluate(()=>window.fixture.status),'stopped');
      assert.equal(await page.locator('.editor-work').count(),0);
      assert.deepEqual(await page.evaluate(()=>window.fixture.commands.slice(-4).map(c=>c.method)),
        ['runtime.status','runtime.status','runtime.stop_override','runtime.stop_override']);
      await screenshot('empty-recovery');
      await page.evaluate(async()=>{
        Object.assign(window.fixture,{empty:false,badSeed:false,locked:[],holdDelete:true});
        await window.reloadInventory();
      });
      const select=page.locator('.inventory-pane .save-select select');
      const labels=()=>select.locator('option:not([value=""])').allTextContents();
      const selectedLabel=()=>page.locator('.inventory-pane .save-select-face b').innerText();
      const slots=page.locator('.inventory-item > input[type=checkbox]');
      const requestDelete=page.locator('.inventory-pane > button').last();
      const review=page.locator('.editor-review [role=region]');
      const warning=page.locator('.inventory-pane .editor-prompt');
      const commandsFor=method=>page.evaluate(m=>window.fixture.commands.filter(c=>c.method===m),method);
      await slots.nth(1).check();
      await requestDelete.click();
      await page.waitForFunction(()=>!!window.fixture.releaseDelete);
      await slots.nth(1).uncheck();
      await slots.nth(0).check();
      await page.evaluate(()=>window.fixture.releaseDelete());
      await page.waitForFunction(()=>!window.saveState().busy);
      await page.waitForFunction(()=>!document.querySelector('.inventory-pane > button:last-child')?.disabled);
      assert.equal(await review.count(),0,'a stale reply cannot open an actionable review');
      assert.equal(await page.evaluate(()=>window.saveState().plan),null);
      assert.equal((await commandsFor('save.discard')).length,1);
      assert.equal((await commandsFor('save.commit')).length,0);
      const beforeLabels=await labels();
      assert.equal(new Set(beforeLabels).size,3);
      assert.doesNotMatch(beforeLabels.join(' '),/123456789|987654321|fixture/);
      const selectedBefore=await selectedLabel();
      await page.evaluate(()=>{window.fixture.reorder=true;});
      await page.locator('.inventory-pane .save-picker > button').first().click();
      await page.waitForFunction(()=>document.querySelector('.inventory-pane select')?.options[1].value==='different-profile');
      assert.deepEqual(await labels(),beforeLabels.reverse());
      assert.equal(await selectedLabel(),selectedBefore);
      assert.equal(await select.inputValue(),'fixture');
      await page.evaluate(async()=>{
        Object.assign(window.fixture,{holdDelete:false,locked:[0,1]});
        await window.reloadInventory();
      });
      await slots.nth(1).check();
      await requestDelete.click();
      assert.match(await warning.innerText(),new RegExp(String(seed+1)));
      await slots.nth(1).uncheck();
      await slots.nth(0).check();
      assert.equal(await warning.count(),0);
      assert.equal((await commandsFor('save.prepare_delete')).length,1);
      await requestDelete.click();
      assert.match(await warning.innerText(),new RegExp(String(seed)));
      await slots.nth(1).check();
      assert.equal(await warning.count(),0);
      await requestDelete.click();
      await warning.locator('button').first().click();
      await review.locator('input').check();
      const immutable=await review.innerText();
      assert.ok(immutable.includes(String(seed)) && immutable.includes(String(seed+1)));
      if (!await section.evaluate(el=>el.open)) await section.locator('summary').click();
      await mode.click();
      await section.locator('.temporary-fields > div').first().locator('button').last().click();
      assert.equal(await review.innerText(),immutable);
      assert.ok(await review.locator('input').isChecked());
      const box=await review.boundingBox();
      assert.ok(box && box.y>=0 && box.y+box.height<=page.viewportSize().height,JSON.stringify(box));
      await screenshot('delete-review');
      await page.evaluate(()=>{window.fixture.failDiscard=true;});
      await slots.nth(1).uncheck();
      const retry=page.locator('.inventory-pane .save-picker [role=alert] button').first();
      await retry.waitFor();
      assert.equal(await review.count(),0);
      await retry.click();
      await page.waitForFunction(()=>!window.saveState().busy && !window.saveState().plan);
      await requestDelete.click();
      await warning.locator('button').first().click();
      await review.locator('button').last().click();
      await page.waitForFunction(()=>!window.saveState().busy && !window.saveState().plan);
      assert.equal(await review.count(),0);
      await page.evaluate(async()=>{window.fixture.locked=[];await window.reloadInventory();});
      // A live edit review and a subsequent save deletion have different owners.
      await page.locator('.editor-write-mode button').first().click();
      const basics=page.locator('.editor-basics');
      if (!await basics.evaluate(el=>el.open)) await basics.locator('summary').click();
      await basics.locator('.editor-marks input').last().check();
      await page.locator('.editor-bottom button').last().click();
      await review.waitFor();
      assert.equal(await review.locator('input').count(),0);
      await requestDelete.click();
      await review.locator('input').check();
      const planId=await page.evaluate(()=>window.saveState().plan.plan_id);
      await review.locator('button').first().click();
      await page.waitForFunction(()=>!window.saveState().busy && !!window.saveState().receipt);
      assert.deepEqual((await commandsFor('save.commit')).map(c=>c.params.plan_id),[planId]);
      assert.deepEqual((await commandsFor('save.prepare_delete')).map(c=>c.params.slots),[[1],[0,1],[0],[0]]);
      assert.equal((await commandsFor('runtime.count_execute')).length,0);
      assert.deepEqual(await page.evaluate(()=>window.fixture.rejected),[]);
      assert.deepEqual(errors,[]);
      proof.push({language,theme,width,available,layout,commands,featuredPresets:true,variantWarning:true,perSlotLevels:true,levelUndo:true,nativeAndFullGrowth:true,submissions:6,emptyRecovery:true,standardMismatchRejected:true,staleCursorIgnored:true,draftPreserved:true,reviewAndSelectionBound:true,duplicateSaveLabelsDistinct:true,partialReplacementReported:true,staleRejected:true,unknownStartRejected:true,unknownStopRejected:true,latePreviewRejected:true,badSeedRejected:true});
    } catch (error) {
      await screenshot('failure');
      console.error(language,errors,await page.evaluate(()=>[window.counts,window.fixture.commands.map(c=>c.method),
        document.body.innerText.slice(0,650),document.body.innerText.slice(-420)]));
      throw error;
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
await writeFile(join(output,'receipt.json'),JSON.stringify(proof,null,2)+'\n');
console.log(JSON.stringify(proof));
