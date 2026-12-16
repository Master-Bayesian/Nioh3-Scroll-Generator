// Real WebView2 and isolated copies, never the live save root. Fails on stale
// or empty state instead of accepting a successful window launch as evidence.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {mkdir, readFile, writeFile, copyFile} from 'node:fs/promises'
import {parseArgs} from 'node:util'
import {join, resolve} from 'node:path'
import {chromium} from 'playwright'
import {isolatedEnvironment,closeSession,digest,inspectOnefile,pause} from './onefile-acceptance.mjs'

const {values:o}=parseArgs({options:{exe:{type:'string'},game:{type:'string'},source:{type:'string'},legacy:{type:'string'},
  out:{type:'string'},packaged:{type:'boolean'},automatic:{type:'boolean'},running:{type:'boolean'},resign:{type:'string'}}})
const out=resolve(o.out)
await mkdir(out,{recursive:false})
const settings=await isolatedEnvironment(out)
const {env,profile,port}=settings
const exe=resolve(o.exe),source=resolve(o.source),game=resolve(o.game),legacy=resolve(o.legacy)
const native=await readFile(source), prior=await readFile(legacy)
assert.equal(native.length,0x9001b0)
assert.equal(prior.length,0x9001b0)
const fixture=o.resign?JSON.parse(await readFile(join(resolve(o.resign),'fixture.json'),'utf8')):null
if(fixture){
 assert.equal(fixture.schema,'nioh3-test-resign/v1')
 assert.match(fixture.target,/^[0-9]{17}$/)
 assert.equal(digest(native),fixture.targetHash)
 // Only an isolated target is registered.
}
const saveRoot=join(env.LOCALAPPDATA,'KoeiTecmo','NIOH3','Savedata',fixture?.target??'42')
await mkdir(profile,{recursive:true})
await mkdir(join(saveRoot,'SAVEDATA01'),{recursive:true})
await mkdir(join(saveRoot,'SAVEDATA00'),{recursive:true})
const main=join(saveRoot,'SAVEDATA01','SAVEDATA.BIN')
await copyFile(source,main)
await copyFile(legacy,join(saveRoot,'SAVEDATA01','BACKUP.BIN'))
await copyFile(legacy,join(saveRoot,'SAVEDATA00','SAVEDATA.BIN'))
if(!o.automatic)await writeFile(join(profile,'game-install.json'),JSON.stringify({schema:'nioh3-game-install/v1',executable:game}))
const report={scope:o.packaged?'one-file':'development',selected:!o.automatic,pass:false,exe:digest(await readFile(exe)),
  running:!!o.running,source:digest(native),checks:[],views:[],errors:[],screens:[]}
if(o.packaged)report.payload=(await inspectOnefile(exe)).payloadSha256
const check=(name,value)=>{assert(value,name);report.checks.push(name)}
if(!o.packaged){
  const root=resolve('apps/tauri/../..')
  env.NIOH3_RUST_PROTECTED_WORKER=join(process.env.CARGO_TARGET_DIR,'debug','nioh3-protected-worker.exe')
  env.NIOH3_RUST_PROTECTED_DATA_ROOT=join(root,'data')
  env.NIOH3_RUST_PROTECTED_CONTRACT_DIR=join(root,'packages','contracts')
  env.NIOH3_GAME_FILE_VERSION='3.0.1.0'
}
let child,browser,page
async function shot(name){
 const file=name+'.png'
 const geometry=await page.evaluate(()=>{
  const root=document.querySelector('.shell'),main=document.documentElement
  return {width:innerWidth,height:innerHeight,dpr:devicePixelRatio,
      clipped:root?.scrollWidth>root?.clientWidth+2 || main.scrollWidth>main.clientWidth+2,
      alerts:[...document.querySelectorAll('[role=alert]')].map(x=>x.innerText.slice(0,200))}
 })
 report.views.push({name,...geometry})
 await page.screenshot({path:join(out,file),animations:'disabled'})
 report.screens.push(file)
 check(name+' geometry',!geometry.clipped&&!geometry.alerts.length)
}
try {
 child=spawn(exe,['--user-data-dir',profile],{env,windowsHide:true,stdio:'ignore',cwd:out})
 for(let i=0;i<230;i++){
   if(child.exitCode!==null)throw Error('app exited '+child.exitCode)
   try{if((await fetch('http://127.0.0.1:'+port+'/json/version')).ok)break}catch{}
   await pause(200)
 }
 browser=await chromium.connectOverCDP('http://127.0.0.1:'+port)
 for(let i=0;i<100;i++){page=browser.contexts()[0]?.pages()[0];if(page)break;await pause(200)}
 assert(page,'WebView2 not found')
 page.on('pageerror',error=>report.errors.push(String(error).slice(0,300)))
 page.setDefaultTimeout(18000)
 const el=s=>page.locator(s)
 const nav=label=>el('button[aria-label="'+label+'"]').first()
 const button=label=>page.getByRole('button',{name:label,exact:true}).first()
 const pick=el('select[aria-label="自动检测的存档"]').first()
 await el('.shell').first().waitFor({timeout:60000})
 await pick.locator('option').nth(2).waitFor({state:'attached'})
 check('original Studio navigation',await nav('绘卷编辑').isVisible() && await nav('装备与道具').isVisible())
 check('search and favorites stay visible but locked',await nav('绘卷搜索').isDisabled() && await nav('收藏夹').isDisabled())
 check('both saved characters detected',await pick.locator('option').count()===3)
 await pick.selectOption({index:2})
 await el('.inventory-item').first().waitFor()
 check('scroll records displayed',await el('.inventory-item').count()>0)
 report.scrolls=await el('.inventory-item').count()
 if(fixture){
  const donor=join(resolve(o.resign),'DONOR.BIN')
  const donorHash=digest(await readFile(donor))
  assert.equal(donorHash,fixture.sourceHash)
  await nav('存档管理').click()
  const pickDonor=el('.resign-panel > button:enabled')
  await pickDonor.waitFor()
  await shot('before-import')
  console.log('Select the fixture DONOR.BIN in the native picker.')
  await writeFile(join(out,'PICKER_READY.txt'),donor+'\n')
  await pickDonor.click({timeout:360000})
  const preview=el('.resign-preview')
  await preview.waitFor({timeout:360000})
  const lines=await preview.locator('dd').allInnerTexts()
  check('picked exact source',resolve(lines[0]).toLowerCase()===donor.toLowerCase())
  check('review source and target account',lines[1]===fixture.source && lines[2]===fixture.target)
  check('only previously owned scrolls change',parseInt(lines[3])===fixture.count)
  const sign=button('确认改签')
  check('import confirmation locked initially',await sign.isDisabled())
  check('import review does not write',digest(await readFile(main))===report.source)
  await shot('import-review')
  await el('.resign-panel input[type=checkbox]').check()
  await sign.click()
  await preview.waitFor({state:'hidden'})
  const backups=el('.backup-page tbody input[type=checkbox]')
  await backups.first().waitFor()
  check('import creates an automatic backup',await backups.count()===1)
  check('import matches independent full encrypted reference',digest(await readFile(main))===fixture.expectedHash)
  check('donor unchanged',digest(await readFile(donor))===donorHash)
  await nav('绘卷编辑').click()
  await el('.inventory-item').first().waitFor()
  check('re-signed scrolls reload',await el('.inventory-item').count()>=fixture.count+1)
  await shot('imported-scrolls')
  await nav('存档管理').click()
  await backups.first().check()
  await button('恢复选中备份').click()
  await el('.backup-confirm input').check()
  await button('确认恢复存档').click()
  await backups.nth(1).waitFor()
  check('import rollback keeps the shared source and reverts the target',digest(await readFile(main))===report.source && digest(await readFile(donor))===donorHash)
  check('legacy sibling preserved',digest(await readFile(join(saveRoot,'SAVEDATA01','BACKUP.BIN')))===digest(prior))
  await shot('import-restored')
 }else{
  check('unavailable live edit',await el('.character-modes button').first().isDisabled())
  check('current scroll text',!(await el('.editor-review').innerText()).includes('~BUFF~'))
  await shot('zh-CN-scroll')
  await el('.editor-basics > summary').click()
  const header=el('.editor-basics .editor-fields input')
  check('identity fields locked',await header.nth(0).isDisabled() && await header.nth(1).isDisabled() && await header.nth(2).isDisabled())
  const level=header.nth(3)
  const oldLevel=Number(await level.inputValue())
  await level.fill(String(oldLevel>0?oldLevel-1:1))
  await button('核对修改').click()
  await el('[aria-label="确认修改"]').waitFor()
  check('write requires confirmation',await button('确认写入存档').isDisabled())
  check('review is nonmutating',digest(await readFile(main))===report.source)
  await shot('zh-CN-review')
  await button('放弃修改').click()
  await nav('装备与道具').click()
  const gear=el('tr[data-row^="equipment-"]').first()
  await gear.waitFor()
  const tabs=el('.character-tabs button')
  report.tabs=await tabs.allInnerTexts()
  check('new catalog named',!/(?:\^[\da-fA-F]{2}~|~BUFF~|~DEBUFF~)/.test(await el('.character-list').innerText()))
  check('character live mode locked',await el('.character-toolbar .character-modes button').first().isDisabled())
  check('add equipment locked',await el('button').filter({hasText:'添加新装备'}).first().isDisabled())
  await gear.locator('td').first().click()
  await el('.character-detail').waitFor()
  const fields=el('.character-detail .character-fields input[inputmode="numeric"]')
  const plus=fields.nth(2)
  const before=Number(await plus.inputValue())
  await plus.fill(String(before>0?before-1:1))
  await shot('zh-CN-gear')
  await el('.character-detail .character-actions button.primary').click()
  const plan=el('.character-save-plan')
  const discard=el('[data-action=discard-character-plan]')
  const commit=el('[data-action=commit-character-plan]')
  await plan.waitFor()
  check('gear review',await commit.isDisabled() && (await plan.innerText()).includes('→'))
  await shot('zh-CN-gear-review')
  await discard.click()
  await plan.waitFor({state:'hidden'})
  if(await button('还原').isVisible())await button('还原').click()
  await tabs.nth(1).click()
  const stacks=el('tr[data-row^="items-"]')
  await stacks.first().waitFor()
  for(let i=0;i<await stacks.count();i++){
    await stacks.nth(i).locator('td').first().click()
    if(await fields.first().isVisible())break
  }
  const qty=fields.first()
  const base=Number(await qty.inputValue())
  await qty.fill(String(base>1?base-1:base+1))
  await el('.character-detail .character-actions button.primary').click()
  await plan.waitFor()
  check('item review',await commit.isDisabled() && (await plan.innerText()).includes('→'))
  await shot('zh-CN-items')
  await discard.click()
  await plan.waitFor({state:'hidden'})
  if(await button('还原').isVisible())await button('还原').click()
  const gold=el('.character-currencies label').last()
  let money=Number(await gold.locator('input').inputValue())
  const wanted=money>0?money-1:1
  await gold.locator('input').fill(String(wanted))
  await gold.locator('button').click()
  await plan.waitFor()
  check('money review before write',await commit.isDisabled() && digest(await readFile(main))===report.source)
  {
   await el('[data-action=confirm-character-plan]').check()
   await commit.click()
   await plan.waitFor({state:'hidden'})
   await page.getByText(/已写入存档，并已自动备份原存档/).first().waitFor()
   report.installed=digest(await readFile(main))
   check('committed a different encrypted copy',report.installed!==report.source)
   await el('.character-toolbar').getByText('重新读取',{exact:true}).click()
   await page.waitForFunction(expected=>document.querySelector('.character-currencies label:last-child input')?.value===expected,String(wanted))
   check('reread committed gold',Number(await gold.locator('input').inputValue())===wanted)
   await shot('zh-CN-written')
  }
  await nav('存档管理').click()
  await el('.resign-panel > button:enabled').waitFor()
  check('original re-sign action available',await button('选择要导入的存档…').isEnabled())
  await shot('zh-CN-backups')
  {
   const backups=el('.backup-page tbody input[type=checkbox]')
   await backups.first().waitFor()
   check('one automatic backup',await backups.count()===1)
   await backups.first().check()
   await button('恢复选中备份').click()
   await el('.backup-confirm').waitFor()
   check('restore requires confirmation',await button('确认恢复存档').isDisabled())
   await el('.backup-confirm input').check()
   await shot('zh-CN-restore-review')
   await button('确认恢复存档').click()
   await el('.backup-confirm').waitFor({state:'hidden'})
   await backups.nth(1).waitFor()
   check('restore writes a safety backup',await backups.count()===2)
   check('restore exact encrypted bytes',digest(await readFile(main))===report.source)
   await nav('装备与道具').click()
   await page.waitForFunction(expected=>document.querySelector('.character-currencies label:last-child input')?.value===expected,String(money))
   check('gold restores with the original file',Number(await gold.locator('input').inputValue())===money)
   await shot('zh-CN-restored')
  }
  {
   const previous=()=>el('.backup-page tbody input[type=checkbox]')
   const checkRestore=async(name,number)=>{
     const changed=digest(await readFile(main))
     check(name+' committed',changed!==report.source)
     await nav('存档管理').click()
     await previous().nth(number-1).waitFor()
     check(name+' exact number of automatic backups',await previous().count()===number)
     await previous().first().check()
     await button('恢复选中备份').click()
     await el('.backup-confirm input').check()
     await button('确认恢复存档').click()
     await previous().nth(number).waitFor()
     check(name+' encrypted restore',digest(await readFile(main))===report.source)
   }
   await nav('绘卷编辑').click()
   await el('.inventory-item').first().waitFor()
   await el('.editor-basics > summary').click()
   const newLevel=String(oldLevel>0?oldLevel-1:1)
   await level.fill(newLevel)
   await el('.editor-effects > summary').click()
   const raw=el('.scroll-effects input[aria-label^="词条数值"]').first()
   const originalRaw=Number(await raw.inputValue())
   const changedRaw=String(originalRaw>0?originalRaw-1:1)
   await raw.fill(changedRaw)
   await button('核对修改').click()
   await el('[aria-label="确认修改"] input').check()
   await button('确认写入存档').click()
   await page.getByText('修改已写入存档。',{exact:true}).first().waitFor()
   await el('.inventory-item').first().waitFor()
   if(!await raw.isVisible())await el('.editor-effects > summary').click()
   check('scroll effect reread',await raw.inputValue()===changedRaw)
   await el('.editor-basics > summary').click()
   check('scroll level reread',await level.inputValue()===newLevel)
   await checkRestore('scroll',3)
   await nav('装备与道具').click()
   await gear.locator('td').first().click()
   const afterPlus=String(before>0?before-1:1)
   await plus.fill(afterPlus)
   await el('.character-detail .character-actions button.primary').click()
   await plan.waitFor()
   const second=el('tr[data-row^="equipment-"]').nth(1)
   await second.locator('td').first().click()
   const secondPlus=String(Number(await plus.inputValue())+1)
   await plus.fill(secondPlus)
   await el('.character-detail .character-actions button.primary').click()
   await plan.locator('h3 small').filter({hasText:'2'}).waitFor()
   check('two slots await one confirmation',await commit.isDisabled())
   await el('[data-action=confirm-character-plan]').check()
   await commit.click()
   await page.getByText(/已写入存档，并已自动备份原存档/).first().waitFor()
   await gear.locator('td').first().click()
   check('equipment reread',await plus.inputValue()===afterPlus)
   await second.locator('td').first().click()
   check('second equipment reread',await plus.inputValue()===secondPlus)
   await checkRestore('equipment',5)
   await nav('装备与道具').click()
   await tabs.nth(1).click()
   await stacks.first().waitFor()
   for(let i=0;i<await stacks.count();i++) {
     await stacks.nth(i).locator('td').first().click()
     if(await fields.first().isVisible())break
   }
   const changedQty=String(base>1?base-1:base+1)
   await qty.fill(changedQty)
   await el('.character-detail .character-actions button.primary').click()
   await el('[data-action=confirm-character-plan]').check()
   await commit.click()
   await page.getByText(/已写入存档，并已自动备份原存档/).first().waitFor()
   check('item quantity reread',await qty.inputValue()===changedQty)
   await checkRestore('item quantity',7)
  }
  await nav('绘卷编辑').click()
  await el('.inventory-item').first().waitFor()
  const changeLocale=async(locale,caption)=>{
    await el('.language-button').click()
    await page.getByRole('button',{name:caption,exact:true}).click()
    await page.waitForFunction(language=>document.documentElement.lang===language,locale)
    await pause(260)
  }
  for(const [locale,caption,lock] of [['en-US','English','In progress'],['ja-JP','日本語','対応中'],['zh-CN','简体中文','正在适配']]){
    await changeLocale(locale,caption)
    check(locale+' lock label',(await el('.shell').innerText()).includes(lock))
    check(locale+' title resolved',!!(await el('.editor-review .scroll h2').innerText()))
    await shot(locale+'-returned')
  }
  const original=await page.evaluate(()=>[innerWidth,innerHeight])
  await page.evaluate(()=>window.review.windowAction('maximize'))
  await pause(700);await shot('maximized')
  await page.evaluate(()=>window.review.windowAction('maximize'))
  await pause(700);await shot('restored')
  const final=await page.evaluate(()=>[innerWidth,innerHeight])
  check('maximize and restore',Math.abs(final[0]-original[0])<4 && Math.abs(final[1]-original[1])<4)
  for(const factor of [1,1.25,1.5]){
    const cdp=await page.context().newCDPSession(page)
    try{
      await cdp.send('Emulation.setDeviceMetricsOverride',{width:1100,height:740,deviceScaleFactor:factor,mobile:false})
      await pause(180)
      await shot('constrained-'+factor)
    }finally{await cdp.send('Emulation.clearDeviceMetricsOverride');await cdp.detach()}
  }
 }
 check('original copy and inputs unchanged',digest(await readFile(main))===report.source &&
   digest(await readFile(source))===report.source && digest(await readFile(legacy))===digest(prior))
 check('no JS errors',!report.errors.length)
 report.pass=true
}catch(e){
 report.error=String(e).slice(0,900)
 if(page){
  await page.screenshot({path:join(out,'failure.png')}).catch(()=>{})
  report.body=(await page.locator('body').innerText().catch(()=>''))?.slice(-1250)
 }
 throw e
}finally{
 try{await closeSession(page?{browser,page}:null,child,20000)}
 catch(error){report.pass=false;report.cleanupError=String(error);process.exitCode=1}
 await writeFile(join(out,'UI_ACCEPTANCE.json'),JSON.stringify(report,null,2)+'\n')
 console.log(JSON.stringify({passed:report.pass,checks:report.checks.length,views:report.views.length,error:report.error,cleanup:report.cleanupError}))
}
