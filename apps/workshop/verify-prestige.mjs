/** Production component, three locales, scripted bridge only; no game/save access. */
import {build} from 'esbuild';
import {chromium} from 'playwright';
import {createServer} from 'node:http';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {resolve,join} from 'node:path';
import assert from 'node:assert/strict';
import {withDarkTheme,arcTone} from './dark-theme.mjs';
const output=resolve(process.env.NIOH3_UI_OUTPUT||'D:/Nioh3_v080_deliverables/deliverables/player-editor-20261015/resources/ui');
const serve=process.argv.includes('--serve');
const port=Number(process.argv.find(argument=>argument.startsWith('--port='))?.slice(7) ?? 0);
assert.ok(Number.isInteger(port)&&port>=0&&port<=65535,'Invalid preview port');
if(!serve){
 if(!process.env.NIOH3_CI_TASK_OUTPUT)assert.match(output,/^[Dd]:[\\/]/);
 await mkdir(output,{recursive:true});
}
const root=process.cwd();
const built=await build({entryPoints:['apps/workshop/verify-prestige-fixture.tsx'],bundle:true,
 write:false,outdir:output,platform:'browser',format:'iife',jsx:'transform',jsxFactory:'localizedElement',
 tsconfigRaw:{compilerOptions:{jsx:'react',jsxFactory:'localizedElement'}},
 inject:[join(root,'apps/workshop/presentation-jsx.ts')],external:['game-reference.png'],
 loader:{'.woff2':'dataurl'},define:{'process.env.NODE_ENV':'"production"'}});
const script=built.outputFiles.find(f=>f.path.endsWith('.js')).text;
const css=withDarkTheme(built.outputFiles.find(f=>f.path.endsWith('.css')).text,arcTone);
if(!serve)await writeFile(join(output,'stylesheet.css'),css);
const keys=[50152,19338,41583,29207,60307,1486,18917,50326,41813];
const testRanks=Array.from({length:23},(_,level)=>({level,fame:level?level*28+12:0,points:level*50}));
const catalog=serve?JSON.parse(await readFile(new URL('../../crates/nioh3-runtime/src/title_progress_catalog.json',import.meta.url),'utf8')):null;
const pc30002=serve&&process.argv.includes('--pc30002');
if(pc30002){
 const extension=JSON.parse(await readFile(new URL('../../crates/nioh3-runtime/src/title_progress_30002.json',import.meta.url),'utf8'));
 catalog.titles.push(...extension.titles);
 catalog.ranks.push(...extension.ranks);
 assert.equal(new Set(catalog.titles.map(row=>row.id)).size,477);
 assert.equal(catalog.ranks.at(-1).fame,1250);
}
const ranks=catalog?.ranks??testRanks;
const testTitles=[
 {id:2829,category_id:29207,name:'狩猎饿鬼者',condition:'打倒了一定以上数量的饿鬼。',group:'2:6953',count:'37',threshold:50,fame:17,editable:true,acquired:false},
 {id:30556,category_id:50152,name:'追求武士道者',condition:'累计造成武士伤害。',group:'0:207',count:'49999',threshold:50000,fame:22,editable:true,acquired:false}
];
const samples=new Map([
 [2829,37],[927,50],[11953,12],[34032,8],[62869,29],[25030,30],[30556,32640],
 [32763,21],[10559,17],[14998,6],[24085,44],[22637,2],[17846,18],[45733,18],[18914,7]
]);
const groupFor=row=>row.kind+':'+row.key;
function previewTitles(definitions){
 const counters=new Map(definitions.filter(row=>samples.has(row.id)).map(row=>[groupFor(row),samples.get(row.id)]));
 return definitions.map(({id,category_id,name,description,kind,key,threshold,fame})=>{
  const group=groupFor({kind,key});
  if(!counters.has(group)){
   const seed=(id*31+17)%100;
   counters.set(group,kind===1?Number(seed<30):Math.floor(threshold*(seed<33?1.22:seed<48?0:seed/100)));
  }
  const count=counters.get(group);
  return {id,category_id,name,condition:description,group,count:String(count),threshold,fame,editable:kind!==1,acquired:count>=threshold};
 });
}
const titleFixture=catalog?previewTitles(catalog.titles):testTitles;
const groups=keys.map((category_id,index)=>{
 if(!serve)return {category_id,rank:10,fame:305,earned:500,spent:160,available:340,editable:index!==8};
 const fame=[301,124,210,198,138,81,247,132,180][index];
 const spent=[284,106,220,224,80,68,154,118,224][index];
 const {level:rank,points:earned}=ranks.findLast(row=>row.fame<=fame);
 return {category_id,rank,fame,earned,spent,available:earned-spent,editable:!pc30002};
});
const scriptJson=value=>JSON.stringify(value).replaceAll('<','\\u003c');
const bridge=`
const canned=async()=>({});
window.nioh={handshake:canned,searchCatalog:canned,currentSearch:canned,resolveRecommendedLevel:canned,
 checkFeasibility:canned,snapshot:canned,cancelSearch:canned,restartWorker:canned};
window.preferences={getLocale:async()=>localStorage.getItem('nioh3-ui-locale')||'zh-CN',setLocale:canned};
window.support={diagnostics:async()=>({version:'0.8.9-${serve ? 'preview' : 'test'}'}),exportDiagnostics:canned};
window.review={windowAction:canned,exportFeedback:canned,update:async()=>({phase:'current'}),
 favorites:async()=>[],log:canned,copyLog:canned,openLink:canned,copyText:canned,
 release:canned,retain:canned,preview:canned,auxiliary:canned,gameInstallation:async()=>null};
window.fixture={calls:[],failure:false,delay:false,receipt:null,reads:0};
window.fixture.playerReceipt=window.savedResourceReceipt||null;
const resources={process_id:42,process_birth:'77',snapshot_id:'b'.repeat(64),experimental:true,
 ingot_owned:true,ingot:'1234567890123',ingot_max:'9999999999999',fragments:'12345',fragments_max:'999999999',
 glory:'12345',glory_max:'2000000000',glory_editable:true,current_clan_id:7,clans:[
 {clan_id:3,rank:5,stored:'15915',tenure:'0'},{clan_id:7,rank:5,stored:'15915',tenure:'0'},
 {clan_id:50,rank:0,stored:'0',tenure:'0'}]};
const emptyPlayer=(id=null)=>({player_edit:{operation_id:id,state:'rejected',field:null,clan_id:0,before:null,after:null,error:null}});
const rows=${scriptJson(groups)};
const ranks=${scriptJson(ranks)};
const empty=(id=null)=>({prestige_edit:{operation_id:id,state:'rejected',category_id:null,
 before:null,after:null,process_id:null,process_birth:null,error:null}});
const titleFixture=${scriptJson(titleFixture)};
const emptyTitle=(id=null)=>({title_progress_edit:{operation_id:id,state:'rejected',title_id:null,before:null,after:null,acquired:null,error:null}});
window.operations={
 current:async()=>({job:null,busy:false}),
 execute:async({method,params})=>{
  window.fixture.calls.push({method,params:structuredClone(params)});
  if(method==='runtime.compatibility')return {compatibility:{present:true,reference_match:true,
   warning:false,accepted:false,plan:null,backup:null,differences:[],hard_blocks:[],
   game_version:'2.0.2.0',executable:'D:/synthetic/Nioh3.exe'}};
  if(method==='runtime.character_snapshot')return {source:'runtime',game_version:'2.0.2.0',process_id:42,
   currencies:{amrita:500,gold:500},equipment_slots:2500,equipment:[],items:[],items_error:null};
  if(method==='runtime.menu_selection')return {menu_open:false,slot_index:null};
  if(method==='runtime.player_status')return window.fixture.playerReceipt||emptyPlayer(params.operation_id||null);
  if(method==='runtime.player_resources'){
   if(window.fixture.missing)throw Error('No loaded character');
   return {player_resources:{...structuredClone(resources),ingot_owned:!window.fixture.noIngot,glory_editable:!window.fixture.unsyncedGlory}};
  }
  if(method==='runtime.player_recover'){
   if(window.fixture.playerReceipt)window.fixture.playerReceipt.player_edit.state='verified';
   return window.fixture.playerReceipt||emptyPlayer(params.operation_id);
  }
  if(method==='runtime.player_edit'){
   const row=resources.clans.find(c=>c.clan_id===params.clan_id);
   const before=params.field==='clan_rank'?String(row.rank):resources[params.field];
   window.fixture.playerReceipt={player_edit:{operation_id:params.operation_id,state:'verified',
    field:params.field,clan_id:params.clan_id,before,after:params.value,error:null}};
   if(params.field==='clan_rank'){row.rank=Number(params.value);row.stored='60000';}
   else resources[params.field]=params.value;
   if(window.fixture.delay)await new Promise(r=>setTimeout(r,500));
   if(window.fixture.playerFailure){window.fixture.playerReceipt.player_edit.state='uncertain';throw Error('injected resource response loss');}
   return window.fixture.playerReceipt;
  }
  if(method==='runtime.prestige_snapshot'){
   if(window.fixture.missing)throw Error('No loaded game character');
   window.fixture.reads++;
   return {prestige:{process_id:42,process_birth:'77',snapshot_id:'a'.repeat(64),max_budget:2000,
    experimental:true,categories:structuredClone(rows)}};
  }
  if(method==='runtime.title_progress_snapshot'){
   return {title_progress:{process_id:42,process_birth:'77',snapshot_id:'c'.repeat(64),titles:structuredClone(titleFixture),ranks}};
  }
  if(method==='runtime.title_progress_status')return window.fixture.titleReceipt||emptyTitle(params.operation_id||null);
  if(method==='runtime.title_progress_recover'){
   window.fixture.titleReceipt.title_progress_edit.state='verified';
   return window.fixture.titleReceipt;
  }
  if(method==='runtime.title_progress_edit'){
   const title=titleFixture.find(row=>row.id===params.title_id),before=title.count;
   for(const shared of titleFixture.filter(row=>row.group===title.group)){
    shared.count=String(params.target);
    if(!shared.acquired&&params.target>=shared.threshold){
     shared.acquired=true;
     const account=rows.find(row=>row.category_id===shared.category_id);
     account.fame=Math.min(ranks.at(-1).fame,account.fame+shared.fame);
     const rank=ranks.findLast(row=>row.fame<=account.fame).level,reward=ranks[rank].points-ranks[account.rank].points;
     account.rank=rank;account.earned+=reward;account.available+=reward;
    }
   }
   window.fixture.titleReceipt={title_progress_edit:{operation_id:params.operation_id,state:'verified',
    title_id:title.id,before,after:title.count,acquired:title.acquired,error:null}};
   if(window.fixture.titleFailure){window.fixture.titleReceipt.title_progress_edit.state='uncertain';throw Error('injected title response loss');}
   return window.fixture.titleReceipt;
  }
  if(method==='runtime.prestige_status')return window.fixture.receipt||empty(params.operation_id||null);
  if(method==='runtime.prestige_recover'){
   if(window.fixture.receipt)window.fixture.receipt.prestige_edit.state='verified';
   return window.fixture.receipt||empty(params.operation_id);
  }
  if(method==='runtime.prestige_edit'){
   window.fixture.receipt={prestige_edit:{operation_id:params.operation_id,state:'verified',
    category_id:params.category_id,before:340,after:params.available,process_id:42,process_birth:'77',error:null}};
   const row=rows.find(r=>r.category_id===params.category_id);
   row.available=params.available;row.earned=row.spent+params.available;
   if(window.fixture.delay)await new Promise(r=>setTimeout(r,500));
   if(window.fixture.failure){window.fixture.receipt.prestige_edit.state='uncertain';throw Error('injected response loss');}
   return window.fixture.receipt;
  }
  throw Error('unexpected fixture method '+method);
 }
};`;
const startOnPlayer=serve?'<script>const openPlayer=new MutationObserver(()=>{const tab=document.querySelector(\'.nav [data-page="player"]:enabled\');if(tab){openPlayer.disconnect();tab.click();}});openPlayer.observe(document.getElementById("root"),{subtree:true,childList:true,attributes:true});</script>':'';
const html='<!doctype html><html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>'+css+'</style><div id="root"></div><script>'+
 bridge+'</script>'+startOnPlayer+'<script>'+script.replaceAll('</script','<\\/script')+'</script></html>';
const server=createServer((_,res)=>{res.writeHead(200,{'content-type':'text/html;charset=utf-8','cache-control':'no-store'});res.end(html);});
await new Promise(r=>server.listen(port,'127.0.0.1',r));
if(serve){
 console.log('http://127.0.0.1:'+server.address().port+'/?locale=zh-CN');
 await new Promise(resolve=>server.once('close',resolve));
}else{
const browser=await chromium.launch(process.env.NIOH3_CI_TASK_OUTPUT?{headless:true}:{headless:true,channel:'msedge'});
const checks=[],screenshots=[],errors=[];
let pass=false;
const check=(name,value)=>{assert.ok(value,name);checks.push(name);};
try{
 for(const locale of ['zh-CN','en-US','ja-JP']){
  const context=await browser.newContext({viewport:{width:1366,height:980},deviceScaleFactor:1});
  const page=await context.newPage();page.on('pageerror',error=>errors.push(String(error)));
  await page.goto('http://127.0.0.1:'+server.address().port+'/?locale='+locale);
  const playerNav=page.locator('.nav [data-page="player"]');
  const expectedTitle={'zh-CN':'人物编辑','en-US':'Player Editor','ja-JP':'人物編集'}[locale];
  check(locale+' top-level player entry',await playerNav.innerText()===expectedTitle);
  await playerNav.click();
  await page.locator('[data-prestige-category]').last().waitFor();
  check(locale+' routed page title',await page.locator('h1').innerText()===expectedTitle);
  check(locale+' all four sections available',await page.locator('.player-editor-sections [role="tab"]').count()===4
    &&await page.locator('.player-editor-sections button:disabled').count()===0);
  check(locale+' nine categories',await page.locator('[data-prestige-category]').count()===9);
  const first=page.locator('[data-prestige-category="50152"]'),review=page.locator('.prestige-budget button');
  await page.locator('[data-prestige-category="41813"]').click();
  check(locale+' missing record disabled',await review.isDisabled());
  await first.click();await review.click();
  const panel=page.locator('.prestige-review'),input=panel.locator('input'),confirm=panel.locator('button[type=submit]');
  for(const value of ['-1','1.2','2000']){
   await input.fill(value);
   check(locale+' refuses '+value,await confirm.isDisabled());
  }
  await input.fill('123');
  await panel.waitFor();check(locale+' review shows before and after',(await panel.innerText()).includes('340 → 123'));
  check(locale+' review alone never writes',await page.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.prestige_edit')));
  await page.keyboard.press('Escape');check(locale+' escape cancels review',await panel.count()===0);
  await review.click();await input.fill('123');await page.evaluate(()=>window.fixture.delay=true);
  await confirm.click();
  check(locale+' busy blocks duplicate review',await review.isDisabled());
  check(locale+' busy retains top-level page ownership',await page.locator('.nav button').evaluateAll(buttons=>buttons.every(b=>b.disabled)));
  await page.waitForFunction(()=>window.fixture.calls.filter(c=>c.method==='runtime.prestige_snapshot').length===2);
  await page.locator('.prestige-budget dd').first().waitFor();
  check(locale+' one confirmed write',await page.evaluate(()=>window.fixture.calls.filter(c=>c.method==='runtime.prestige_edit').length===1));
  check(locale+' exact reviewed identity and target',await page.evaluate(()=>{
   const p=window.fixture.calls.find(c=>c.method==='runtime.prestige_edit').params;
   return p.category_id===50152&&p.available===123&&p.process_id===42&&p.process_birth==='77'&&p.confirmed&&p.snapshot_id==='a'.repeat(64);
  }));
  check(locale+' settled reference cleared',await page.evaluate(()=>localStorage.getItem('nioh3-prestige-operation-v1')===null));
  await page.locator('[data-prestige-category="29207"]').click();
  const title=page.locator('[data-title-id="2829"]');
  await title.locator('button').click();
  await input.fill('51');
  check(locale+' rejects progress above its own ceiling',await confirm.isDisabled());
  await input.fill('50');
  check(locale+' shows progress and expected title reward',(await panel.innerText()).includes('37 → 50 / 50'));
  check(locale+' title review alone never writes',await page.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.title_progress_edit')));
  await confirm.click();
  await page.waitForFunction(()=>document.querySelector('[data-title-id="2829"] progress')?.value===50);
  check(locale+' title write uses its reviewed snapshot',await page.evaluate(()=>{
   const p=window.fixture.calls.find(c=>c.method==='runtime.title_progress_edit').params;
   return p.title_id===2829&&p.target===50&&p.process_id===42&&p.process_birth==='77'&&p.confirmed&&p.snapshot_id==='c'.repeat(64);
  }));
  check(locale+' reads back the game-awarded points',await page.locator('.prestige-budget dd').first().innerText()==='390');
  check(locale+' compatibility fixture stays quiet',await page.locator('.runtime-compatibility-banner').count()===0);
  const shot=join(output,'prestige-'+locale+'.png');await page.screenshot({path:shot,fullPage:true,animations:'disabled'});screenshots.push(shot);
  await page.evaluate(()=>document.documentElement.dataset.theme='dark');
  const darkShot=join(output,'prestige-dark-'+locale+'.png');await page.screenshot({path:darkShot,fullPage:true,animations:'disabled'});screenshots.push(darkShot);
  await writeFile(join(output,'palette-'+locale+'.json'),JSON.stringify(await page.evaluate(()=>{
    const color=selector=>{const s=getComputedStyle(document.querySelector(selector));return {color:s.color,background:s.backgroundColor};};
    return {body:color('body'),nav:color('.nav [data-page="player"]'),label:color('.prestige-category dt'),
      active:color('.player-editor-sections .active'),other:color('.player-editor-sections button:not(.active)')};
  }),null,2));
  check(locale+' dark palette applied',await page.locator('.prestige-category').evaluate(card=>getComputedStyle(card).backgroundColor!=='rgb(255, 255, 255)'));
  check(locale+' dark labels and hints stay legible',await page.evaluate(()=>{
    const luminance=color=>{
      const values=color.match(/[\d.]+/g).slice(0,3).map(Number).map(v=>{v/=255;return v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4;});
      return values[0]*0.2126+values[1]*0.7152+values[2]*0.0722;
    };
    return ['.prestige-category dt','.prestige-category-summary p','.prestige-category-heading'].every(selector=>{
      const node=document.querySelector(selector);
      const background=node.closest('.prestige-category,.prestige-categories');
      const fg=luminance(getComputedStyle(node).color),bg=luminance(getComputedStyle(background).backgroundColor);
      return (Math.max(fg,bg)+0.05)/(Math.min(fg,bg)+0.05)>=4.5;
    });
  }));
  await page.setViewportSize({width:640,height:900});
  check(locale+' constrained cards stay within viewport',await page.locator('.prestige-category').evaluateAll(cards=>cards.every(c=>c.getBoundingClientRect().right<=innerWidth)));
  await page.locator('[data-prestige-category="41813"]').scrollIntoViewIfNeeded();
  check(locale+' last category remains reachable',await page.locator('[data-prestige-category="41813"]').evaluate(e=>{
    const r=e.getBoundingClientRect();return r.top>=0&&r.bottom<=innerHeight;
  }));
  await page.setViewportSize({width:1100,height:740});
  check(locale+' minimum native-width navigation stays inside window',await page.locator('.nav [data-page="player"]').evaluate(e=>{
    const r=e.getBoundingClientRect();return r.left>=0&&r.right<=innerWidth;
  }));
  await page.locator('.nav button').nth(4).click();
  await page.locator('.character-sections').waitFor();
  check(locale+' equipment keeps its two sections',await page.locator('.character-sections [role="tab"]').count()===2);
  check(locale+' equipment no longer owns prestige',await page.locator('.prestige-editor').count()===0);
  await playerNav.click();await page.locator('.prestige-editor').waitFor();
  check(locale+' navigation returns without replay',await page.evaluate(()=>window.fixture.calls.filter(c=>c.method==='runtime.prestige_edit').length===1));
  await page.setViewportSize({width:1366,height:980});
  for(const [section,value] of [['ingot','9999999999999'],['fragments','999999999'],['glory','2000000000']]){
   await page.locator('#player-'+section+'-tab').click();
   const card=page.locator('[data-resource-field="'+section+'"]');await card.waitFor();
   const input=card.locator('input'),button=card.locator('button');
   await input.fill(String(BigInt(value)+1n));await button.click();
   check(locale+' '+section+' cap refuses review',await page.locator('.player-review').count()===0);
   await input.fill(value);await button.click();
   check(locale+' '+section+' exact decimal review',(await page.locator('.player-review').innerText()).includes(value));
   await page.locator('.player-review button').first().click();
   await page.waitForFunction(()=>!document.querySelector('.nav [data-page="player"]').disabled);
   check(locale+' '+section+' readback',await card.locator('dd').first().innerText()===value);
   check(locale+' '+section+' clears operation reference',await page.evaluate(()=>localStorage.getItem('nioh3-player-resource-operation-v1')===null));
   const screen=join(output,'resources-'+section+'-'+locale+'.png');
   await page.screenshot({path:screen,animations:'disabled'});screenshots.push(screen);
   await page.evaluate(()=>document.documentElement.dataset.theme='light');
   const light=join(output,'resources-light-'+section+'-'+locale+'.png');
   await page.screenshot({path:light,animations:'disabled'});screenshots.push(light);
   await page.evaluate(()=>document.documentElement.dataset.theme='dark');
  }
  const clanCard=page.locator('[data-resource-field="clan_rank"]');
  await clanCard.locator('select').first().selectOption('3');
  await clanCard.locator('select').last().selectOption('9');await clanCard.locator('button').click();
  check(locale+' selected clan contribution reviewed',(await page.locator('.player-review').innerText()).includes('60000'));
  await page.locator('.player-review button').first().click();
  await page.waitForFunction(()=>!document.querySelector('.nav [data-page="player"]').disabled);
  check(locale+' clan identity and rank transported',await page.evaluate(()=>{
   const p=window.fixture.calls.find(c=>c.method==='runtime.player_edit'&&c.params.field==='clan_rank').params;
   return p.clan_id===3&&p.value==='9'&&p.confirmed&&p.snapshot_id==='b'.repeat(64);
  }));
  check(locale+' edited clan stays selected after readback',await clanCard.locator('select').first().inputValue()==='3');
  check(locale+' resource values always travel as strings',await page.evaluate(()=>window.fixture.calls.filter(c=>c.method==='runtime.player_edit').every(c=>typeof c.params.value==='string')));
  await context.close();
 }
 const context=await browser.newContext({viewport:{width:1100,height:900}}),page=await context.newPage();
 page.on('pageerror',error=>errors.push(String(error)));
 await page.goto('http://127.0.0.1:'+server.address().port);
 await page.locator('.nav [data-page="player"]').click();
 const first=page.locator('[data-prestige-category="50152"]');await first.waitFor();
 await first.click();await page.locator('.prestige-budget button').click();
 await page.locator('.prestige-review input').fill('99');
 await page.evaluate(()=>window.fixture.failure=true);
 await page.locator('.prestige-review button[type=submit]').click();await page.locator('.prestige-recovery').waitFor();
 check('lost reply retains operation UUID',await page.evaluate(()=>!!localStorage.getItem('nioh3-prestige-operation-v1')));
 check('lost reply disables further write controls',await page.locator('.prestige-budget button').isDisabled());
 await page.locator('.prestige-recovery button').first().click();
 check('status never replays write',await page.evaluate(()=>window.fixture.calls.filter(c=>c.method==='runtime.prestige_edit').length===1));
 await page.locator('.nav button').nth(4).click();await page.locator('.character-sections').waitFor();
 await page.locator('.nav [data-page="player"]').click();await page.locator('.prestige-recovery').waitFor();
 check('pending operation survives top-level navigation',await page.evaluate(()=>window.fixture.calls.filter(c=>c.method==='runtime.prestige_edit').length===1)
   &&await page.locator('.prestige-budget button:enabled,.prestige-edit-title:enabled').count()===0);
 await page.evaluate(()=>localStorage.removeItem('nioh3-prestige-operation-v1'));
 // Remount the production component without resetting the simulated durable backend.
 await page.evaluate(()=>location.hash='recovery');
 // Reloading a real worker keeps its receipt; preserve it in this scripted bridge.
 const receipt=await page.evaluate(()=>window.fixture.receipt);
 await page.addInitScript(value=>{window.savedPrestigeReceipt=value;},receipt);
 await page.route('**/*',async route=>route.fulfill({contentType:'text/html',body:html.replace("window.fixture={calls:[],failure:false,delay:false,receipt:null,reads:0}","window.fixture={calls:[],failure:false,delay:false,receipt:window.savedPrestigeReceipt||null,reads:0}")}));
 await page.reload();await page.locator('.nav [data-page="player"]').click();await page.locator('.prestige-recovery').waitFor();
 check('receipt rediscovered after local reference loss',await page.evaluate(()=>localStorage.getItem('nioh3-prestige-operation-v1')===window.fixture.receipt.prestige_edit.operation_id));
 await page.locator('.prestige-recovery button').last().click();
 await page.waitForFunction(()=>localStorage.getItem('nioh3-prestige-operation-v1')===null);
 check('recovery only observes',await page.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.prestige_edit')));
 await context.close();
 const titleLossContext=await browser.newContext({viewport:{width:1100,height:900}});
 const titleLoss=await titleLossContext.newPage();
 titleLoss.on('pageerror',error=>errors.push(String(error)));
 await titleLoss.goto('http://127.0.0.1:'+server.address().port);
 await titleLoss.locator('.nav [data-page="player"]').click();
 await titleLoss.locator('[data-title-id="2829"] button').click();
 await titleLoss.locator('.prestige-review input').fill('50');
 await titleLoss.evaluate(()=>window.fixture.titleFailure=true);
 await titleLoss.locator('.prestige-review button[type=submit]').click();
 await titleLoss.waitForFunction(()=>document.querySelector('.prestige-recovery button')?.disabled===false);
 check('title reply loss keeps the reference and blocks both edit buttons',await titleLoss.evaluate(()=>
   !!localStorage.getItem('nioh3-title-progress-operation-v1') &&
   document.querySelector('.prestige-budget button').disabled &&
   document.querySelector('[data-title-id="2829"] button').disabled));
 await titleLoss.locator('.prestige-recovery button').last().click();
 await titleLoss.waitForFunction(()=>!localStorage.getItem('nioh3-title-progress-operation-v1'));
 check('title recovery re-observes the write without replay',await titleLoss.evaluate(()=>
   window.fixture.calls.filter(c=>c.method==='runtime.title_progress_edit').length===1 &&
   window.fixture.calls.filter(c=>c.method==='runtime.title_progress_recover').length===1));
 await titleLossContext.close();
 const blocked=await browser.newContext({viewport:{width:1100,height:900}}),blockedPage=await blocked.newPage();
 await blockedPage.goto('http://127.0.0.1:'+server.address().port);
 await blockedPage.locator('.nav [data-page="player"]').click();
 const blockedRow=blockedPage.locator('[data-prestige-category="50152"]');await blockedRow.waitFor();
 await blockedRow.click();await blockedPage.locator('.prestige-budget button').click();
 await blockedPage.locator('.prestige-review input').fill('77');
 await blockedPage.evaluate(()=>{
   const original=Storage.prototype.setItem;
   Storage.prototype.setItem=function(key,value){if(key==='nioh3-prestige-operation-v1')throw Error('injected storage failure');return original.call(this,key,value);};
 });
 await blockedPage.locator('.prestige-review button[type=submit]').click();
 await blockedPage.waitForFunction(()=>!document.querySelector('.prestige-review button').disabled);
 check('failed recovery-reference storage refuses before dispatch',await blockedPage.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.prestige_edit')));
 await blocked.close();
 const absent=await browser.newContext({viewport:{width:1100,height:740}}),absentPage=await absent.newPage();
 absentPage.on('pageerror',error=>errors.push(String(error)));
 await absentPage.goto('http://127.0.0.1:'+server.address().port);
 await absentPage.evaluate(()=>window.fixture.missing=true);
 await absentPage.locator('.nav [data-page="player"]').click();
 await absentPage.waitForFunction(()=>!document.querySelector('.nav [data-page="player"]').disabled);
 check('missing game keeps editor available without write controls',await absentPage.locator('.player-editor').count()===1
   &&await absentPage.locator('[data-prestige-category]').count()===0);
 check('missing game has readable error',(await absentPage.locator('.prestige-editor').innerText()).includes('未能读取或修改人物数据'));
 await absent.close();
 const loss=await browser.newContext({viewport:{width:1100,height:740}}),lossPage=await loss.newPage();
 lossPage.on('pageerror',error=>errors.push(String(error)));
 await lossPage.goto('http://127.0.0.1:'+server.address().port);
 await lossPage.locator('.nav [data-page="player"]').click();
 await lossPage.locator('#player-glory-tab').click();
 const glory=lossPage.locator('[data-resource-field="glory"]');await glory.waitFor();
 await glory.locator('input').fill('100');await glory.locator('button').click();
 await lossPage.keyboard.press('Escape');
 check('resource review escape never writes',await lossPage.locator('.player-review').count()===0
   &&await lossPage.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.player_edit')));
 await glory.locator('button').click();await lossPage.evaluate(()=>window.fixture.playerFailure=true);
 await lossPage.locator('.player-review button').first().click();
 await lossPage.locator('.player-recovery button').first().click();
 check('resource response loss preserves UUID',await lossPage.evaluate(()=>!!localStorage.getItem('nioh3-player-resource-operation-v1')));
 await lossPage.locator('#player-fragments-tab').click();
 check('resource pending ownership spans resource tabs',await lossPage.locator('.player-recovery').count()===1
   &&await lossPage.locator('[data-resource-field] button:enabled').count()===0);
 await lossPage.locator('#player-prestige-tab').click();await lossPage.locator('[data-prestige-category]').first().waitFor();
 check('uncertain resource blocks prestige controls',await lossPage.locator('.prestige-budget button:enabled,.prestige-edit-title:enabled').count()===0);
 await lossPage.locator('#player-glory-tab').click();await lossPage.locator('.player-recovery').waitFor();
 await lossPage.evaluate(()=>localStorage.removeItem('nioh3-player-resource-operation-v1'));
 const resourceReceipt=await lossPage.evaluate(()=>window.fixture.playerReceipt);
 await lossPage.addInitScript(value=>{window.savedResourceReceipt=value;},resourceReceipt);
 await lossPage.reload();await lossPage.locator('.nav [data-page="player"]').click();
 await lossPage.locator('#player-glory-tab').click();await lossPage.locator('.player-recovery').waitFor();
 check('resource durable discovery survives browser reference loss',await lossPage.evaluate(()=>localStorage.getItem('nioh3-player-resource-operation-v1')===window.fixture.playerReceipt.player_edit.operation_id));
 await lossPage.locator('.player-recovery button').last().click();
 await lossPage.waitForFunction(()=>localStorage.getItem('nioh3-player-resource-operation-v1')===null);
 check('resource recovery never replays',await lossPage.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.player_edit')));
 await loss.close();
 const ownership=await browser.newContext({viewport:{width:1100,height:740}}),ownershipPage=await ownership.newPage();
 await ownershipPage.goto('http://127.0.0.1:'+server.address().port);
 await ownershipPage.evaluate(()=>window.fixture.noIngot=true);
 await ownershipPage.locator('.nav [data-page="player"]').click();await ownershipPage.locator('#player-ingot-tab').click();
 await ownershipPage.locator('[data-resource-field="ingot"]').waitFor();
 check('unowned ingot cannot be edited',await ownershipPage.locator('[data-resource-field="ingot"] input').isDisabled());
 await ownershipPage.evaluate(()=>window.fixture.unsyncedGlory=true);
 await ownershipPage.locator('#player-glory-tab').click();
 await ownershipPage.locator('.character-toolbar button').click();
 await ownershipPage.waitForFunction(()=>document.querySelector('[data-resource-field="glory"] input')?.disabled);
 check('different Glory markers disable only the balance editor',await ownershipPage.locator('[data-resource-field="glory"] input').isDisabled());
 check('different Glory markers preserve clan rank controls',await ownershipPage.locator('[data-resource-field="clan_rank"] select').first().isEnabled());
 await ownershipPage.locator('#player-fragments-tab').click();
 const fragment=ownershipPage.locator('[data-resource-field="fragments"]');
 check('different Glory markers preserve fragment editing',await fragment.locator('input').isEnabled());
 await fragment.locator('input').fill('77');await fragment.locator('button').click();
 await ownershipPage.evaluate(()=>{const old=Storage.prototype.setItem;Storage.prototype.setItem=function(k,v){if(k==='nioh3-player-resource-operation-v1')throw Error('storage failure');return old.call(this,k,v);};});
 await ownershipPage.locator('.player-review button').first().click();
 await ownershipPage.waitForFunction(()=>!document.querySelector('.player-review button').disabled);
 check('resource reference storage failure refuses dispatch',await ownershipPage.evaluate(()=>!window.fixture.calls.some(c=>c.method==='runtime.player_edit')));
 await ownership.close();check('no browser runtime errors',errors.length===0);
 pass=true;
}finally{
 await writeFile(join(output,'result.json'),JSON.stringify({pass,checks,screenshots,errors,boundary:'Production component, scripted bridge; no game, save, native window or packaged acceptance'},null,2));
 await browser.close();await new Promise(r=>server.close(r));
}
console.log(JSON.stringify({checks:checks.length,screenshots,errors}));
}
