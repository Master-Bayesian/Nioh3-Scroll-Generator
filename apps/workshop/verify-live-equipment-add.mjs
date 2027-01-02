/** Production component and framed-job observer; all native replies are fixtures. */
import assert from 'node:assert/strict';
import {mkdir,mkdtemp,writeFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {resolve,join} from 'node:path';
import {build} from 'esbuild';
import {chromium} from 'playwright';
const root=resolve(import.meta.dirname,'../..');
const evidence=resolve(process.env.NIOH3_CI_TASK_OUTPUT||'D:/Nioh3_v080_deliverables/deliverables/codex-compatibility-policy-20261002');
const output=process.env.NIOH3_CI_TASK_OUTPUT?evidence:join(evidence,'equipment-browser-'+new Date().toISOString().replace(/[:.]/g,'-'));
await mkdir(output,{recursive:true});await mkdir(join(evidence,'tmp'),{recursive:true});
const profile=await mkdtemp(join(evidence,'tmp','equipment-ui-'));
const built=await build({stdin:{contents:`
import React,{useState} from 'react';import {createRoot} from 'react-dom/client';
import {LiveEquipmentAdd} from './LiveEquipmentAdd';import {saveSession} from './save-workspace';import './theme-tokens.css';import './style.css';import './arc.css';
import {markUnavailable} from '../tauri/pc30001-data';
if(new URLSearchParams(location.search).has('pc3'))markUnavailable('');
const reference=id=>({save_id:id,account_id:'123',save_slot:0,path:'D:/fixture/'+id+'/SAVEDATA.BIN'});
saveSession.subscribe(()=>{
 const save=saveSession.getSnapshot();
 window.__selectedSave=save.busy||!save.inventory?null:save.selected?.save_id??null;
});
function Harness(){const [visible,setVisible]=useState(true);return <><button id="mount" onClick={()=>setVisible(!visible)}>Mount</button><button id="select-save" onClick={()=>void saveSession.select(reference('fixture'))}>Select fixture</button><button id="switch-save" onClick={()=>void saveSession.select(reference('other'))}>Switch fixture</button>{visible&&<LiveEquipmentAdd onAdded={()=>window.__added++}/>}</>}
createRoot(document.getElementById('root')).render(<Harness/>);
`,resolveDir:join(root,'apps/workshop'),loader:'tsx'},bundle:true,write:false,loader:{'.woff2':'dataurl'},outdir:'out',format:'iife',platform:'browser',jsx:'transform',jsxFactory:'localizedElement',tsconfigRaw:{compilerOptions:{jsx:'react',jsxFactory:'localizedElement'}},inject:[join(root,'apps/workshop/presentation-jsx.ts')],define:{'process.env.NODE_ENV':'"production"'}});
const fixture=()=>{
 window.__calls=[];window.__states=JSON.parse(sessionStorage.getItem('fixture-receipts')??'{}');window.__jobs={};window.__lost=false;window.__added=0;window.__fault=null;window.__statusError=null;
 window.nioh={};window.review={};
 const empty=(id,state)=>({operation_id:id,plan_digest:null,state,process_id:42,slot_index:null,error:null,preview:null});
 window.operations={current:async()=>({job:null,busy:false}),snapshot:async(role,id)=>window.__jobs[id],execute:async command=>{
  // The shared save picker scans for saves; this fixture has none.
  if(command.method==='save.discover')return{saves:[]};
  window.__calls.push(command);const p=command.params,id=p.operation_id;
  const shrineSaved=p.save_id==='fixture'&&window.__shrineSaved;
  const source=(p.save_id==='other'?'d':shrineSaved?'e':'c').repeat(64);
  if(command.method==='save.inventory'){
   if(window.__failInventoryRead)throw Error('FIXTURE_INVENTORY_READ_FAILED');
   return{save_id:p.save_id,account_id:'123',snapshot_id:(shrineSaved?'f':'b').repeat(64),source_sha256:source,empty_slots:400,entries:[]};
  }
  if(command.method==='save.operations')return{operations:[]};
  if(command.method==='save.character'){
   const difficulty=window.__graceReport?3:shrineSaved?4:3;
   const progress=window.__graceReport?[6510,7710,0,7710]:shrineSaved?[2,3,4,5]:[1,2,3,4];
   const admitted_skills=window.__admittedSkills;
   return{save_id:p.save_id,source_sha256:source,currencies:{},equipment_slots:2500,equipment:[],generation:{difficulty,difficulties:[{difficulty,progress}],...(admitted_skills?{admitted_skills}:{})}};
  }
  if(command.method==='save.equipment_rules'&&window.__rulesUnavailable)throw Error('RULES_UNAVAILABLE');
  if(command.method==='save.equipment_rules')return{item_id:p.item_id,known:true,enhanced_skills:[
   {skill:0x0606,bonus_kind:'hell_override_no_extra'},
   {skill:0x91b3,bonus_kind:'damage_50'},
   {skill:0xb953,bonus_kind:'secondary_20'},
  ]};
  if(command.method==='runtime.equipment_rules')return{item_id:p.item_id,known:true,rarity:p.rarity,level:p.level,graces:p.item_id===0xa05e?[47805]:[],affix_context:{skill_state_required:p.item_id===0xa05e,environment_by_effect:{}},random_pool:[{effect_id:44634,star:false,min:10,max:20,group:1,masks:[0,0]},{effect_id:44635,star:true,min:20,max:30,group:2,masks:[0,0]}],skill_pool:p.item_id===0xa05e?[{effect_id:0x3da6,star:false,min:1,max:1,group:0x7490,masks:[0,0]}]:[]};
  if(command.method==='runtime.equipment_grace_seeds'){
   return{kind:'live_grace_seeds',grace_id:p.grace_id,difficulty:p.difficulty,seeds:65536,matches:3120,candidate_seeds:[2,21]};
  }
  if(command.method==='runtime.equipment_seeds'){
   if(window.__holdSearch)await new Promise(resolve=>{window.__releaseSearch=resolve;});
   const seeds=p.item_id===0xa05e?[2,21]:[123,456];
   const fx=p.item_id===0xa05e?[47805,0x3da6,44634]:[44634,44635];
   return{item_id:p.item_id,rarity:p.rarity,level:p.level,difficulty:p.difficulty,seeds:65536,empty:0,matches:2,outcomes:seeds.map(seed=>({seed,effects:fx.map(effect_id=>({effect_id,value:effect_id===47805?0:150,star:effect_id===44635,role:effect_id===47805?'grace':'random',roll:effect_id===47805?0:100}))}))};
  }
  if(command.method==='runtime.equipment_add_prepare'){
   if(!localStorage.getItem('nioh3-live-equipment-add'))throw Error('UUID_NOT_PERSISTED');
   if(window.__fault==='prior'){
    window.__fault=null;
    window.__states[id]={...empty(id,'rejected_before_dispatch'),process_id:null};
    throw Error('OPERATION_REJECTED: Recover the previous equipment addition before preparing another');
   }
   if(window.__fault){const unknown=window.__fault==='unknown';window.__states[id]=empty(id,unknown?'uncertain':'rejected_before_dispatch');window.__fault=null;throw Error(unknown?'RESPONSE_LOST: fixture status unresolved':"EQUIPMENT_BACKUP_SOURCE_REQUIRED: More than one save was found. Select the current character's SAVEDATA.BIN backup path, then prepare again; no native preview has run.");}
   window.__states[id]={operation_id:id,plan_digest:'a'.repeat(64),state:'prepared',process_id:42,slot_index:3,error:null,
   preview:{slot_index:3,item_id:p.item_id,appearance_id:p.item_id,quantity:1,level:p.level,level_before_forge:p.level,plus:p.plus,familiarity:0,inventory_key:0,seed:p.seed,rarity:p.rarity,effects:(window.__previewEffects??[44634,44635]).map(effect_id=>({effect_id,value:150,star:false})),
    ...(p.enhanced_skill===undefined?(location.search.includes('pc3')&&p.rarity===5?{enhanced_skill:0x91b3,enhanced_skill_bonus_kind:'damage_50'}:{}):{enhanced_skill:p.enhanced_skill,enhanced_skill_bonus_kind:'hell_override_no_extra'}),
    ...(location.search.includes('pc3')?{set_bonus_plus:p.rarity===5}:{})}};
  }else if(command.method==='runtime.equipment_add_execute'){
   if(p.confirmed!==true||p.plan_digest!=='a'.repeat(64))throw Error('NOT_CONFIRMED');
   if(window.__unverifiedSkill){
    window.__states[id].state='dispatched_unverified';
    window.__states[id].slot_index=7;
    window.__states[id].enhanced_skill_unverified=true;
   }else if(window.__mark){
    window.__states[id].state=window.__mark==='unconfirmed'?'dispatched_unverified':'verified';
    window.__states[id].new_item_mark=window.__mark;
   }else window.__states[id].state='verified';
   if(window.__lost){window.__lost=false;throw Error('RESPONSE_LOST');}
  }else if(command.method==='runtime.equipment_add_cancel')window.__states[id].state='cancelled';
  else if(command.method==='runtime.equipment_add_status'){
   if(window.__statusError)throw Error(window.__statusError);
   window.__states[id]??=empty(id,'rejected_before_dispatch');
  }else if(command.method==='runtime.equipment_add_recover'){
   if(window.__recoverState)window.__states[id].state=window.__recoverState;
  }else throw Error('UNEXPECTED_METHOD');
  sessionStorage.setItem('fixture-receipts',JSON.stringify(window.__states));
  const job={job_id:id,kind:command.method,state:'completed',cancellable:false,sequence:2,result:{equipment_add:structuredClone(window.__states[id])},error:null};window.__jobs[id]=job;return {...job,state:'running',sequence:1,result:null};
 }};
};
const js=built.outputFiles.find(f=>f.path.endsWith('.js')).text,css=built.outputFiles.find(f=>f.path.endsWith('.css')).text;
const html='<html><head><meta charset="utf-8"><style>'+css+' #root{display:flex;flex-direction:column;height:100vh}#root>button{align-self:flex-start;flex-shrink:0}</style></head><body><div id="root"></div><script>('+fixture.toString()+')();</script><script>'+js.replaceAll('</script','<\\/script')+'</script></body></html>';
const server=createServer((_,res)=>res.end(html));await new Promise(r=>server.listen(0,'127.0.0.1',r));
const report={pass:false,boundary:'Production component and job observer; mocked bridge only; no native window, game or save access',viewport:{width:1020,height:640,deviceScaleFactor:1},checks:[],screenshots:[],locales:[],profile};
const check=(name,condition)=>{report.checks.push({name,pass:!!condition});assert(condition,name);};
let browser;
try{
 browser=await chromium.launchPersistentContext(profile,{headless:true,viewport:report.viewport});
 for(const locale of ['zh-CN','en-US','ja-JP']){
  const page=await browser.newPage();await page.addInitScript(locale=>{if(!sessionStorage.getItem('fixture-initialized')){localStorage.clear();sessionStorage.setItem('fixture-initialized','1');}localStorage.setItem('nioh3-ui-locale',locale)},locale);
  await page.goto('http://127.0.0.1:'+server.address().port);
  const backup=page.locator('[data-field=seed]'),prepare=page.locator('[data-action=prepare-equipment]'),next=page.locator('[data-action=new-equipment]');
  const settled=state=>page.waitForFunction(state=>document.querySelector('[data-state="'+state+'"]')&&!document.querySelector('[data-action=status-equipment]')?.disabled,state);
  const resetCalls=()=>page.evaluate(()=>{window.__calls=[];});
  const calls=()=>page.evaluate(()=>window.__calls.filter(c=>c.method.startsWith('runtime.equipment_add_')).map(c=>({method:c.method,id:c.params.operation_id,path:c.params.save_path})));
  check(locale+' heading localized',(await page.locator('.live-equipment-heading>h2').innerText())===({'zh-CN':'实时添加装备','en-US':'Add equipment live','ja-JP':'装備をリアルタイムで追加'})[locale]);
  await page.locator('[data-action=pick-equipment]').first().click();
  await page.locator('[data-field=seed]').fill('65536');check(locale+' numeric validation retained',await prepare.isDisabled());
  await page.locator('[data-field=seed]').fill('123');await prepare.click();await settled('prepared');
  check(locale+' no selected save omits save_path',await page.evaluate(()=>!Object.hasOwn(window.__calls.find(c=>c.method==='runtime.equipment_add_prepare').params,'save_path')));
  check(locale+' backup input locked with prepared operation',await backup.isDisabled());
  check(locale+' preview does not add without confirmation',await page.locator('[data-action=execute-equipment]').isDisabled()&&!await page.evaluate(()=>window.__calls.some(c=>c.method.endsWith('_execute'))));
  await page.locator('[data-action=cancel-equipment]').click();await settled('cancelled');await next.click();
  await resetCalls();await page.evaluate(()=>{window.__fault='rejected';});await prepare.click();await settled('rejected_before_dispatch');
  const rejected=await calls();
  check(locale+' rejected prepare automatically reads same UUID once',rejected.length===2&&rejected[0].method.endsWith('_prepare')&&rejected[1].method.endsWith('_status')&&rejected[0].id===rejected[1].id);
  check(locale+' prewrite refusal allows next preparation',await next.isEnabled()&&await page.locator('[data-action=execute-equipment]').count()===0);
  check(locale+' source selection refusal gives localized recovery',(await page.locator('.live-equipment-status-card .notice p').first().innerText()).includes(({'zh-CN':'目标存档','en-US':'Target save','ja-JP':'対象セーブ'})[locale]));
  check(locale+' exact backend error retained in technical details',(await page.locator('.live-equipment-status-card .notice code').allTextContents()).join(' ').includes('EQUIPMENT_BACKUP_SOURCE_REQUIRED'));
  check(locale+' requested seed retained',await page.locator('[data-field=seed]').inputValue()==='123');
  await prepare.scrollIntoViewIfNeeded();const shot=join(output,'equipment-'+locale+'-backup-recovery.png');await page.screenshot({path:shot,fullPage:true});report.screenshots.push(shot);
  await next.click();check(locale+' next preparation retains editable input',await backup.isEnabled()&&await backup.inputValue()==='123');
  await resetCalls();await prepare.click();await settled('prepared');await page.locator('[data-action=confirm-equipment]').check();await page.evaluate(()=>{window.__lost=true;});await page.locator('[data-action=execute-equipment]').click();await settled('verified');
  const lost=await calls();
  check(locale+' lost execute reply reads receipt without replay',lost.map(c=>c.method).join('|')==='runtime.equipment_add_prepare|runtime.equipment_add_execute|runtime.equipment_add_status'&&lost.every(c=>c.id===lost[0].id));
  check(locale+' verified receipt refreshes once',await page.evaluate(()=>window.__added===1));
  check(locale+' verified receipt supersedes lost response error',
    await page.locator('.live-equipment-status-card [role=alert]').count()===0);
  await next.click();await resetCalls();await page.evaluate(()=>{window.__fault='unknown';});await prepare.click();await settled('uncertain');
  const unknown=await calls(),unknownId=unknown[0].id;
  check(locale+' uncertain result keeps operation fenced',await next.count()===0&&await backup.isDisabled()&&await page.evaluate(id=>JSON.parse(localStorage.getItem('nioh3-live-equipment-add')).operation_id===id,unknownId));
  check(locale+' uncertain result never retries mutation',unknown.length===2&&unknown[1].method.endsWith('_status'));
  await page.locator('#mount').click();await page.locator('#mount').click();await settled('uncertain');
  check(locale+' remount only inspects retained UUID',await page.evaluate(id=>window.__calls.filter(c=>c.method.startsWith('runtime.equipment_add_')).at(-1).method.endsWith('_status')&&window.__calls.filter(c=>c.method.startsWith('runtime.equipment_add_')).at(-1).params.operation_id===id,unknownId));
  await page.evaluate(()=>{window.__recoverState='cancelled';});await page.locator('[data-action=recover-equipment]').click();await settled('cancelled');await next.click();
  await page.locator('[data-action=pick-equipment]').first().click();
  await resetCalls();await page.evaluate(()=>{window.__fault='rejected';window.__statusError='STATUS_READ_FAILED: fixture receipt unreadable';});await prepare.click();await settled('uncertain');
  const failedStatus=await calls();
  check(locale+' failed receipt query remains fenced',failedStatus.length===2&&failedStatus[1].method.endsWith('_status')&&await next.count()===0&&await backup.isDisabled());
  check(locale+' original and status error both visible',
    (await page.locator('.live-equipment-status-card .notice code').allTextContents()).join(' ').includes('EQUIPMENT_BACKUP_SOURCE_REQUIRED')
    && await page.locator('.live-equipment-status-card .notice').count()===2
    && !(await page.locator('.live-equipment-status-card').innerText()).includes('fixture receipt unreadable')
    && !(await page.locator('.live-equipment-status-card').innerText()).includes('STATUS_READ_FAILED'));
  await page.evaluate(()=>{window.__statusError=null;});await page.locator('[data-action=status-equipment]').click();await settled('rejected_before_dispatch');
  check(locale+' manual status retry safely resolves prewrite failure',await next.isEnabled());
  await next.click();await page.locator('[data-action=pick-equipment]').first().click();
  await backup.fill('125');await page.evaluate(()=>{window.__fault='unknown';});await prepare.click();await settled('uncertain');
  const previous=await page.evaluate(()=>JSON.parse(localStorage.getItem('nioh3-live-equipment-add')).operation_id);
  await page.locator('[data-action=drop-equipment]').click();
  await page.locator('[data-action=confirm-drop-equipment]').click();
  await resetCalls();await page.evaluate(()=>{window.__fault='prior';});await prepare.click();
  await page.waitForFunction(()=>window.__calls.some(c=>c.method==='runtime.equipment_add_status')&&
    !localStorage.getItem('nioh3-live-equipment-add')&&!document.querySelector('[data-action=prepare-equipment]')?.disabled);
  const blocked=await calls();
  check(locale+' dismissed A never owns or dispatches refused B',blocked.length===2&&blocked[0].method.endsWith('_prepare')&&
     blocked[1].method.endsWith('_status')&&blocked[0].id!==previous&&blocked[0].id===blocked[1].id);
  const card=page.locator('.live-equipment-status-card');
  check(locale+' same-session refusal preserves inputs without a dead recovery button',
    await backup.inputValue()==='125'&&await backup.isEnabled()&&(await card.locator('[data-action=recover-equipment]').count())===0&&
    (await card.innerText()).includes(({'zh-CN':'重启游戏','en-US':'restart the game','ja-JP':'ゲームを再起動'})[locale]));
  await backup.fill('123');
  await page.screenshot({path:join(output,'equipment-'+locale+'-prior-claim.png')});
  const find=page.locator('[data-action=find-equipment-seeds]');
  const outcomes=page.locator('.seed-outcomes [role=option]');
  const confirm=page.locator('[data-action=confirm-equipment]');
  const execute=page.locator('[data-action=execute-equipment]');
  const cancel=page.locator('[data-action=cancel-equipment]');
  const status=page.locator('[data-action=status-equipment]');
  const picker=page.locator('.live-equipment-seed-search .effect-picker input');
  const chips=page.locator('.live-equipment-seed-search .seed-chip');
  const selectedOutcome=page.locator('.seed-outcomes [aria-selected=true]');
  const selectSave=async(id)=>{
   await page.locator(id==='fixture'?'#select-save':'#switch-save').click();
   await page.waitForFunction(id=>window.__selectedSave===id,id);
  };
  const selectWanted=async()=>{
   for(let missing=2-await chips.count();missing>0;missing--){
    await picker.click();
    await page.locator('.live-equipment-seed-search .effect-picker-list [role=option]').nth(1).click();
   }
  };
  const remount=async()=>{
   await page.locator('#mount').click();
   await page.locator('#mount').click();
   await settled('prepared');
  };

  check(locale+' seed search requires selected save',await find.isDisabled());
  await selectSave('fixture');await selectWanted();
  check(locale+' effect picker selected two groups',await chips.count()===2);
  await page.locator('[data-action="universal-mode"]').click();
  await page.locator('[data-action="specified-mode"]').click();
  await picker.waitFor();
  check(locale+' specified draft survives a universal mode round trip',await chips.count()===2);
  const savePicker=page.locator('.live-equipment-save');
  const reload=savePicker.getByRole('button',{name:{'zh-CN':'重新读取','en-US':'Reload','ja-JP':'再読み込み'}[locale],exact:true});
  const scan=savePicker.getByRole('button',{name:{'zh-CN':'重新检测','en-US':'Scan again','ja-JP':'再検出'}[locale],exact:true});
  await backup.fill('123');
  await find.click();await outcomes.nth(1).click();
  await page.evaluate(()=>{window.__shrineSaved=true;});
  await resetCalls();await find.click();
  await page.locator('.live-equipment-seed-search .notice').waitFor();
  check(locale+' shrine save blocks lookup against stale inventory',await page.evaluate(()=>
   window.__calls.map(c=>c.method).join('|')==='save.character')&&await outcomes.count()===0&&await backup.inputValue()==='123');
  const staleNotice=page.locator('.live-equipment-seed-search .notice');
  const staleShot=join(output,'equipment-'+locale+'-shrine-save-stale.png');
  await staleNotice.scrollIntoViewIfNeeded();await page.screenshot({path:staleShot,fullPage:true});report.screenshots.push(staleShot);
  await scan.click();
  check(locale+' scan keeps the target and does not reload its inventory',await page.evaluate(()=>
   window.__selectedSave==='fixture'&&!window.__calls.some(c=>c.method==='save.inventory')));
  check(locale+' reload is available on the live search page',await reload.isVisible());

  await page.evaluate(()=>{window.__failInventoryRead=true;});
  await reload.click();
  await savePicker.locator('.notice').waitFor();
  check(locale+' failed reload leaves search blocked and the target selected',
   await find.isDisabled()&&await savePicker.locator('select').inputValue()==='fixture');
  await page.evaluate(()=>{window.__failInventoryRead=false;});
  await resetCalls();await reload.click();
  await page.waitForFunction(()=>window.__selectedSave==='fixture');
  check(locale+' successful reload clears the previous errors and keeps the wanted effects',
   await savePicker.locator('.notice').count()===0&&await staleNotice.count()===0&&await chips.count()===2);
  await find.click();await outcomes.first().waitFor();
  const shrineTrace=await page.evaluate(()=>window.__calls.filter(c=>c.method.startsWith('save.')||c.method==='runtime.equipment_seeds'));
  const [inventory,history,read,search]=shrineTrace;
  check(locale+' shrine save, reload and search use the newly saved difficulty and progress',
   shrineTrace.map(c=>c.method).join('|')==='save.inventory|save.operations|save.character|runtime.equipment_seeds'&&
   [inventory,history,read].every(c=>c.params.save_id==='fixture')&&
   search.params.difficulty===4&&search.params.progress.join(',')==='2,3,4,5'&&
   JSON.stringify(search.params.want)==='[[44634],[44635]]');
  check(locale+' lookup creates no native preview or insertion',(await calls()).length===0);
  check(locale+' lookup does not silently select a matching manual seed',await backup.inputValue()==='123'&&await selectedOutcome.count()===0);
  await outcomes.nth(1).click();
  check(locale+' explicit result selection sets seed',await backup.inputValue()==='456'&&await outcomes.nth(1).getAttribute('aria-selected')==='true');
  await page.locator('[data-field=plus]').fill('21');
  check(locale+' changed parameters restore independent manual seed',await outcomes.count()===0&&await backup.inputValue()==='123');

  await backup.fill('789');await page.evaluate(()=>{window.__holdSearch=true;});await find.click();
  await page.waitForFunction(()=>typeof window.__releaseSearch==='function');
  check(locale+' in-flight search blocks preparing an operation',await prepare.isDisabled());
  const progressCard=page.locator('.live-equipment-status-card .live-equipment-progress');
  check(locale+' in-flight seed lookup shows top status card progress without terminal reset',
   await progressCard.isVisible()&&
   (await progressCard.innerText()).includes(({'zh-CN':'正在按词条查找匹配种子','en-US':'Searching for matching seeds','ja-JP':'特殊効果に一致するシードを検索中です'})[locale])&&
   await next.count()===0);
  await selectSave('other');await selectSave('fixture');
  await page.evaluate(()=>{window.__holdSearch=false;window.__releaseSearch();});
  await page.waitForFunction(()=>!document.querySelector('[data-action=find-equipment-seeds]').disabled);
  check(locale+' top status card clears after seed lookup finishes',await progressCard.count()===0);
  check(locale+' delayed result stays discarded after A to B to A',await outcomes.count()===0&&await backup.inputValue()==='789');

  await selectWanted();await resetCalls();await find.click();await outcomes.nth(1).click();
  await backup.fill('789');check(locale+' direct seed input clears the explicit result',await selectedOutcome.count()===0);
  await outcomes.nth(1).click();await prepare.click();await settled('prepared');
  check(locale+' preview uses chosen seed and exact backup source',await page.evaluate(()=>{
   const p=window.__calls.find(c=>c.method==='runtime.equipment_add_prepare').params;
   return p.seed===456&&p.save_path==='D:/fixture/fixture/SAVEDATA.BIN'
    &&JSON.stringify(JSON.parse(localStorage.getItem('nioh3-live-equipment-add')).wanted)==='[[44634],[44635]]';
  }));
  check(locale+' matching preview needs explicit confirmation',await confirm.isEnabled()&&await execute.isDisabled());
  await confirm.check();await execute.click();await settled('verified');
  check(locale+' matching confirmed preview dispatches once',(await calls()).filter(c=>c.method.endsWith('_execute')).length===1);

  await next.click();await selectWanted();await resetCalls();await find.click();await outcomes.nth(1).click();
  await page.evaluate(()=>{window.__previewEffects=[44634];});await prepare.click();await settled('prepared');
  check(locale+' mismatching preview blocks confirmation and execute',await confirm.isDisabled()&&await execute.isDisabled());
  await page.reload();await settled('prepared');
  check(locale+' valid saved wanted constraints block mismatch after reload',await confirm.isDisabled()&&await execute.isDisabled()
   &&(await calls()).every(c=>c.method.endsWith('_status')));
  const mismatchShot=join(output,'equipment-'+locale+'-wanted-mismatch.png');await page.screenshot({path:mismatchShot,fullPage:true});report.screenshots.push(mismatchShot);

  const malformedId=await page.evaluate(()=>{
   const key='nioh3-live-equipment-add',cached=JSON.parse(localStorage.getItem(key));
   window.__states[cached.operation_id].preview.effects=[44634,44635].map(effect_id=>({effect_id,value:150,star:effect_id===44635}));
   localStorage.setItem(key,JSON.stringify({...cached,wanted:'invalid'}));
   return cached.operation_id;
  });
  await resetCalls();await remount();
  check(locale+' malformed constraints retain exact UUID without enabling matching preview',await status.isEnabled()
   &&await cancel.isEnabled()&&await confirm.isDisabled()&&await execute.isDisabled()
   &&(await calls()).every(c=>c.method.endsWith('_status')&&c.id===malformedId));
  await status.click();await settled('prepared');await cancel.click();await settled('cancelled');
  check(locale+' malformed receipt can inspect and cancel without dispatch',(await calls()).map(c=>c.method).join('|')
   ==='runtime.equipment_add_status|runtime.equipment_add_status|runtime.equipment_add_cancel'&&(await calls()).every(c=>c.id===malformedId));

  await next.click();await page.locator('[data-action=pick-equipment]').first().click();await backup.fill('321');
  await prepare.click();await settled('prepared');
  await page.evaluate(()=>{
   const key='nioh3-live-equipment-add',cached=JSON.parse(localStorage.getItem(key));
   localStorage.setItem(key,JSON.stringify({operation_id:cached.operation_id}));
  });
  await resetCalls();await remount();
  check(locale+' UUID-only legacy receipt restores without replay',await confirm.isEnabled()&&await execute.isDisabled()
   &&(await calls()).map(c=>c.method).join('|')==='runtime.equipment_add_status');
  await cancel.click();await settled('cancelled');
  await next.click();
  await page.locator('.live-equipment-picker > label input').fill('41054');
  await page.locator('[data-action=pick-equipment]').first().click();
  await page.locator('[data-field=rarity]').fill('4');
  await page.locator('[data-field=plus]').fill('30');
  // 1) Save WITH admitted_skills: full seed search passes admitted_skills and offers ordinary + skill + grace effects.
  await page.evaluate(()=>{window.__graceReport=true; window.__admittedSkills=[0x1a53,0x805c,0x9b3b,0xb84c,0xfa50]; window.__previewEffects=[47805,0x3da6,44634];});
  await selectSave('fixture');
  await picker.click();
  const fullOptions=page.locator('.live-equipment-seed-search .effect-picker-list [role=option]');
  check(locale+' restricted accessory offers ordinary, skill, and grace options',await fullOptions.count()===5&&await find.isEnabled());
  await fullOptions.nth(4).click();
  await resetCalls();await find.click();await outcomes.first().click();
  const fullSkillTrace=await page.evaluate(()=>window.__calls);
  check(locale+' restricted accessory full seed search passes admitted_skills to runtime.equipment_seeds',
   fullSkillTrace.map(c=>c.method).join('|')==='save.character|runtime.equipment_seeds');
  assert.deepEqual(fullSkillTrace[1].params.admitted_skills,[0x1a53,0x805c,0x9b3b,0xb84c,0xfa50]);
  await resetCalls();await prepare.click();await settled('prepared');
  check(locale+' selected seed reaches the native preview at level 180 plus 30',await page.evaluate(()=>{
   const p=window.__calls.find(c=>c.method==='runtime.equipment_add_prepare')?.params;
   return p?.item_id===41054&&p?.level===180&&p?.plus===30&&p?.rarity===4&&p?.seed===2;
  })&&await confirm.isEnabled()&&await execute.isDisabled());
  const graceShot=join(output,'equipment-'+locale+'-grace-preview.png');
  await page.screenshot({path:graceShot,fullPage:true});report.screenshots.push(graceShot);
  await confirm.check();await execute.click();await settled('verified');
  check(locale+' Moon Grace preview adds once after explicit confirmation',(await calls()).map(c=>c.method).join('|')===
   'runtime.equipment_add_prepare|runtime.equipment_add_execute');
  // 2) Legacy save WITHOUT admitted_skills: single-grace search falls back cleanly to runtime.equipment_grace_seeds.
  await next.click();
  await page.evaluate(()=>{window.__admittedSkills=undefined; window.__previewEffects=[44634,44635];});
  await resetCalls();await find.click();await outcomes.first().click();
  const graceTrace=await page.evaluate(()=>window.__calls);
  check(locale+' legacy save without admitted_skills falls back to read-only grace operation',
   graceTrace.map(c=>c.method).join('|')==='save.character|runtime.equipment_grace_seeds');
  assert.deepEqual(graceTrace[1].params,{item_id:41054,rarity:4,difficulty:3,progress:[6510,7710,0,7710],limit:40,grace_id:47805});
  await prepare.click();await settled('prepared');
  check(locale+' mismatched native grace preview cannot be confirmed',await confirm.isDisabled()&&await execute.isDisabled());
  await cancel.click();await settled('cancelled');
  const geometry=await page.locator('.live-equipment-add').evaluate(el=>({scroll:el.scrollWidth,width:el.clientWidth,dpr:devicePixelRatio}));
  check(locale+' no horizontal overflow',geometry.scroll<=geometry.width+2);
  report.locales.push({locale,geometry,rejected,lost,unknown,failedStatus,shrineTrace,graceTrace});
  await page.close();
  const enhanced = await browser.newPage();
  await enhanced.addInitScript(locale=>{localStorage.clear();localStorage.setItem('nioh3-ui-locale',locale);}, locale);
  await enhanced.goto('http://127.0.0.1:'+server.address().port+'/?pc3');
  await enhanced.locator('[data-action=pick-equipment]').first().click();
  const rarity=enhanced.locator('[data-field=rarity]');
  const enhancedModeBtn=enhanced.locator('[data-action=weapon-mode] [data-mode=enhanced]');
  const hellModeBtn=enhanced.locator('[data-action=weapon-mode] [data-mode=hell]');
  const arts=enhanced.locator('[data-action=weapon-skill]');
  const pc3Prepare=enhanced.locator('[data-action=prepare-equipment]');
  const level=enhanced.locator('[data-field=level]');
  const plus=enhanced.locator('[data-field=plus]');
  await level.fill('201');
  check(locale+' PC3 level 201 prevents native preview',await pc3Prepare.isDisabled() && await level.getAttribute('aria-invalid')==='true');
  await level.fill('200');
  await plus.fill('121');
  check(locale+' PC3 plus 121 prevents native preview',await pc3Prepare.isDisabled() && await plus.getAttribute('aria-invalid')==='true');
  await plus.fill('120');
  check(locale+' PC3 plus 120 is accepted at R4',await pc3Prepare.isEnabled());
  await rarity.fill('2');
  check(locale+' PC3 low-rarity plus prevents native preview',await pc3Prepare.isDisabled() && await plus.getAttribute('aria-invalid')==='true');
  await plus.fill('0');
  check(locale+' PC3 plus 0 is accepted at R2',await pc3Prepare.isEnabled());
  await rarity.fill('4');
  check(locale+' PC3 R4 disables Enhanced Martial Art mode and keeps Hell disabled',
    await enhancedModeBtn.isDisabled() && await hellModeBtn.isDisabled() && await arts.isDisabled());
  await rarity.fill('5');
  await enhanced.waitForFunction(()=>!document.querySelector('[data-action=weapon-mode] [data-mode=enhanced]')?.disabled);
  check(locale+' seeded label',await arts.locator('option:checked').innerText()===({
    'zh-CN':'由种子决定','en-US':'Determined by seed','ja-JP':'シードで決定',
  })[locale]);
  for(const route of ['seeded','normal','none']){
    if(route!=='seeded'){
      await arts.selectOption(String(0x0606));
      if(route==='normal')await enhanced.locator('[data-action=weapon-mode] [data-mode=normal]').click();
      else await arts.selectOption('0');
    }
    await pc3Prepare.click();
    await enhanced.locator('[data-state=prepared]').waitFor();
    const actual=await enhanced.evaluate(()=>{
      const p=window.__calls.findLast(call=>call.method==='runtime.equipment_add_prepare').params;
      return [Object.hasOwn(p,'enhanced_skill'),p.enhanced_skill,window.__states[p.operation_id].preview.enhanced_skill];
    });
    assert.deepEqual(actual,route==='seeded'?[false,undefined,0x91b3]:[true,0,0]);
    check(locale+' '+route+' preview matches payload',
      (await enhanced.locator('.live-equipment-preview').innerText()).includes('+50%')===(route==='seeded'));
    await enhanced.locator('[data-action=cancel-equipment]').click();
    await enhanced.locator('[data-state=cancelled]').waitFor();
    await enhanced.locator('[data-action=new-equipment]').click();
    await enhancedModeBtn.click();
  }
  const labels=await arts.locator('option').allTextContents();
  check(locale+' PC3 selector displays all supported combat bonus tags',
    ['+0%','+50%','+20%'].every(tag=>labels.some(label=>label.includes(tag))));
  await arts.selectOption(String(0x0606));
  await enhanced.evaluate(()=>{window.__rulesUnavailable=true;});
  await enhanced.locator('[data-field=level]').fill('199');
  await enhanced.waitForFunction(()=>document.querySelector('[data-action=prepare-equipment]').disabled);
  check(locale+' unavailable rules retain and block override',await arts.inputValue()===String(0x0606) && await pc3Prepare.isDisabled());
  await enhanced.evaluate(()=>{window.__rulesUnavailable=false;});
  await enhanced.locator('[data-field=level]').fill('200');
  await enhanced.waitForFunction(()=>!document.querySelector('[data-action=prepare-equipment]').disabled);
  check(locale+' +0% warning is visible',(await enhanced.locator('.weapon-skill-status').innerText()).includes('+0%'));
  await rarity.fill('4');
  check(locale+' downgrade disables the selector and returns to normal mode',
    await enhancedModeBtn.isDisabled() && await arts.isDisabled());
  await rarity.fill('5');
  await enhanced.waitForFunction(()=>!document.querySelector('[data-action=weapon-mode] [data-mode=enhanced]')?.disabled);
  await enhancedModeBtn.click();
  check(locale+' selection is cleared on downgrade',await arts.inputValue()==='');
  await arts.selectOption(String(0x0606));
  await enhanced.locator('[data-action=prepare-equipment]').click();
  await enhanced.locator('[data-state=prepared]').waitFor();
  check(locale+' exact skill reaches the reviewed preview',
   await enhanced.evaluate(()=>window.__calls.findLast(call=>call.method==='runtime.equipment_add_prepare').params.enhanced_skill===0x0606
     && Object.values(window.__states).at(-1).preview.enhanced_skill===0x0606)
   && (await enhanced.locator('.live-equipment-preview').innerText()).includes('+0%'));
  check(locale+' PC3 review displays Set Bonus+',
    (await enhanced.locator('.live-equipment-preview').innerText()).includes(({
      'zh-CN':'套装+：有','en-US':'Set Bonus+: On','ja-JP':'揃え効果+：あり',
    })[locale]));
  await enhanced.locator('[data-action=confirm-equipment]').check();
  await enhanced.evaluate(()=>{window.__unverifiedSkill=true;});
  await enhanced.locator('[data-action=execute-equipment]').click();
  const partial=enhanced.locator('[data-state=dispatched_unverified]');
  await partial.waitFor();
  const partialText=await partial.innerText();
  check(locale+' unverified field identifies the inserted slot with dedicated copy',
    partialText.includes(({'zh-CN':'没能确认强化武技','en-US':'Enhanced Martial Art could not be verified','ja-JP':'強化武技は確認できませんでした'})[locale])
    && partialText.includes('8'));
  await enhanced.locator('[data-action=status-equipment]').click();
  await enhanced.waitForFunction(()=>!document.querySelector('[data-action=status-equipment]').disabled);
  check(locale+' status does not reinsert after the field failure',
    await enhanced.evaluate(()=>window.__calls.filter(call=>call.method==='runtime.equipment_add_execute').length===1));
  const retained = await enhanced.evaluate(()=>JSON.parse(localStorage.getItem('nioh3-live-equipment-add')).operation_id);
  check(locale+' unresolved addition cannot silently start another item',
    !!retained && await enhanced.locator('[data-action=new-equipment]').count()===0);
  await enhanced.locator('#mount').click();await enhanced.locator('#mount').click();
  await partial.waitFor();
  check(locale+' remount queries only the pending equipment ID',await enhanced.evaluate(id=>{
    const last=window.__calls.filter(c=>c.method.startsWith('runtime.equipment_add_')).at(-1);
    return last.method==='runtime.equipment_add_status' && last.params.operation_id===id &&
      window.__calls.filter(c=>c.method==='runtime.equipment_add_execute').length===1;
  },retained));
  await enhanced.locator('[data-action=drop-equipment]').click();
  await enhanced.locator('[data-action=keep-equipment]').click();
  check(locale+' backing out of release preserves the exact operation',await enhanced.evaluate(id=>
    JSON.parse(localStorage.getItem('nioh3-live-equipment-add')).operation_id===id,retained));
  await enhanced.locator('[data-action=drop-equipment]').click();
  await enhanced.locator('[data-action=confirm-drop-equipment]').click();
  check(locale+' explicit release removes the hint without another dispatch',await enhanced.evaluate(()=>
    !localStorage.getItem('nioh3-live-equipment-add') &&
    window.__calls.filter(c=>c.method==='runtime.equipment_add_execute').length===1));
  await enhanced.close();
  for(const mark of ['present','absent','unconfirmed']){
    const receiptPage=await browser.newPage();
    // One confirmed addition short of the optional tip line.
    await receiptPage.addInitScript(locale=>{localStorage.clear();localStorage.setItem('nioh3-ui-locale',locale);
      localStorage.setItem('nioh3-support-prompts',JSON.stringify({kind:'asking',uses:9,days:['a','b','c'],shownAt:null}));},locale);
    await receiptPage.goto('http://127.0.0.1:'+server.address().port+'/?pc3');
    const heading=await receiptPage.locator('.live-equipment-heading > p').first().innerText();
    check(locale+' closes inventory before insertion',heading.includes(({'zh-CN':'关闭「持有物品」','en-US':'close Inventory','ja-JP':'「所持品」と「装備」を閉じて'})[locale]));
    await receiptPage.evaluate(mark=>{
      window.__mark=mark;
      window.__lost=mark==='present';
      window.__previewEffects=[44634];
    },mark);
    await receiptPage.locator('[data-action=pick-equipment]').first().click();
    await receiptPage.locator('[data-field=seed]').fill('123');
    await receiptPage.locator('[data-action=prepare-equipment]').click();
    await receiptPage.locator('[data-action=confirm-equipment]').check();
    await receiptPage.locator('[data-action=execute-equipment]').click();
    const terminal=mark==='unconfirmed'?'dispatched_unverified':'verified';
    const panel=receiptPage.locator('.live-equipment-state-panel[data-state='+terminal+']');
    await panel.waitFor();
    const tip=receiptPage.locator('[data-support-prompt=use]');
    if(mark==='absent')await tip.waitFor();
    check(locale+' '+mark+' tip line follows only a confirmed addition',await tip.count()===(mark==='absent'?1:0));
    const message=await panel.innerText();
    check(locale+' '+mark+' no stale failure after inserted receipt',
      await receiptPage.locator('.live-equipment-status-card [role=alert]').count()===0);
    const assertion={
      present:{'zh-CN':'重新打开「持有物品」','en-US':'Reopen Inventory','ja-JP':'「所持品」を開き直し'},
      absent:{'zh-CN':'当前没有','en-US':'without a NEW ITEMS marker','ja-JP':'印はありません'},
      unconfirmed:{'zh-CN':'未能确认','en-US':'marker could not be verified','ja-JP':'印を確認できませんでした'},
    }[mark][locale];
    check(locale+' '+mark+' localized New Items receipt',message.includes(assertion)
      &&message.includes(({'zh-CN':'新道具','en-US':'NEW ITEMS','ja-JP':'新しいアイテム'})[locale]));
    const markShot=join(output,'equipment-'+locale+'-new-item-'+mark+'.png');
    await receiptPage.locator('.live-equipment-status-card').screenshot({path:markShot,animations:'disabled'});
    report.screenshots.push(markShot);
    const geometry=await panel.evaluate(el=>[el,el.closest('.live-equipment-add')].every(node=>node.scrollWidth<=node.clientWidth+2));
    check(locale+' '+mark+' receipt fits',geometry);
    await receiptPage.locator('[data-action=status-equipment]').click();
    await receiptPage.waitForFunction(()=>!document.querySelector('[data-action=status-equipment]').disabled);
    check(locale+' '+mark+' rereads without duplication', (await panel.innerText())===message &&
      await receiptPage.evaluate(()=>window.__added===1&&window.__calls.filter(c=>c.method==='runtime.equipment_add_execute').length===1));
    if(mark==='absent'){
      await tip.locator('.support-prompt-stop').click();
      check(locale+' one click stops the tip line',await tip.count()===0&&
        await receiptPage.evaluate(()=>localStorage.getItem('nioh3-support-prompts'))==='{"kind":"opted_out"}');
    }
    await receiptPage.close();
  }
 }
 report.pass=true;
}catch(error){report.error=error.stack||String(error);}
finally{await browser?.close();await new Promise(r=>server.close(r));await writeFile(join(output,'equipment-ui-e2e.json'),JSON.stringify(report,null,2));}
console.log(JSON.stringify({pass:report.pass,checks:report.checks.length,output,profile,error:report.error}));if(!report.pass)process.exitCode=1;
