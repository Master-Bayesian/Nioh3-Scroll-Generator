import catalog from '../workshop/catalog.json'
import itemNames from '../workshop/item-names.json'
import itemSets from '../workshop/item-sets.json'
import labels from '../workshop/ui-locales.json'
import {fillTemplateSlots,plainGameText,withTemplateArgument} from '../workshop/game-text'

/** Only the desktop bootstrap can supply the verified installed catalog. */
export let resourceEpoch=0
export let pc30001=false
export let pc30001Problem=''
export type GameLanguage='zh-CN'|'en-US'|'ja-JP'
interface Entry {accessory?:boolean; familiarity_caps?:number[]; id:number; name:string; mode:number; category:number; subtype:number; school:number; set_id:number; core:boolean; placeholder:boolean}
interface EffectValueParams {scale:number; base:number; lo:number; hi:number; fam_scale:number; fam_base:number; fam_hi:number; acc_scale:number; acc_base:number; acc_lo:number; acc_hi:number; upper20:boolean}
interface Effect {id:number; name:string; argument:string|null; group:number; category:number; conflict_lo?:number; conflict_hi?:number; star:boolean; hell?:boolean; grace?:boolean; raw_rarity_tier:number; journey_start:number|null; scroll_special:boolean; scroll_weights:number[]; scope?:number; payload_group?:number|null; value_params?:EffectValueParams}
type RulePresentation = {kind:'percent'|'seconds';value:number} | {kind:'grade';value:string} | {kind:'none'}
interface Rule {id:number; name:string; qualifier:string; presentation:RulePresentation; suffix:string}
interface Enemy {id:number; name:string}
export const installedEnemies = new Map<number,string>()
export type EncounterEnemy = {
  key: number;
  source: '低手' | '中手' | '高手' | '绘卷外';
  names: Record<GameLanguage, string>;
}
// This list belongs only to temporary encounters. Normal search and the
// original enemy-name map never consume out-of-pool rows.
export const encounterEnemies = new Map<number, EncounterEnemy>()
function installEncounters(zh:GameData,en:GameData,ja:GameData) {
  encounterEnemies.clear()
  if (!zh.encounter_available || !zh.encounter_roles || !zh.enemy_names || !zh.encounter_extras) return
  const next = new Map<number, EncounterEnemy>()
  for (const field of ['enemy_names','encounter_extras'] as const) {
    const rows = zh[field]
    if (!rows || [en,ja].some(data=>Object.keys(data[field] ?? {}).length !== Object.keys(rows).length)) return
    for (const [id,raw] of Object.entries(rows)) {
      const key=Number(id)
      const names={'zh-CN':clean(raw),'en-US':clean(en[field]?.[id] ?? ''),'ja-JP':clean(ja[field]?.[id] ?? '')}
      if (!Number.isInteger(key) || key<=0 || next.has(key) || Object.values(names).some(n=>!n)) return
      const role=zh.encounter_roles[id]
      if (field==='enemy_names' && (!Number.isInteger(role) || role<0 || role>5)) return
      const source=field==='encounter_extras' ? '绘卷外' : role===5 ? '高手' : role===4 ? '中手' : '低手'
      next.set(key,{key,source,names})
    }
  }
  for (const [key,enemy] of next) encounterEnemies.set(key,enemy)
}
export const installedRules = new Map<number,{name:string; category:string; label:string; suffix:Record<GameLanguage,string>; presentation:RulePresentation}>()
export const installedEffects = new Map<number,{
  name:string; names:Record<GameLanguage,string>; raw_rarity_tier:number; journey_start:number|null; scroll_special:boolean;
  star?:boolean; hell?:boolean; grace?:boolean; scope?:number; conflict_lo?:number; conflict_hi?:number; payload_group?:number|null; value_params?:EffectValueParams
}>()
export const installedItemValues = new Map<number, {accessory:boolean; caps:number[]}>()
export const installedRollWindows: [number,number][]=[]
export const installedLevelCurve:number[][]=[]
export const installedTerrainLabels = new Map<number,string>()
export const installedSkillNames = new Map<number,string>()
export const possessedKeys = new Set<number>()
export interface GameData {
  enemies:Enemy[]
  enemy_names?:Record<string,string>
  encounter_roles?:Record<string,number>
  encounter_extras?:Record<string,string>
  encounter_available?:boolean
  rules:Rule[]
  possessed_keys?:number[]
  skills?:Record<string,string>
  locale:GameLanguage
  items:Record<string,Entry>
  effects:Record<string,Effect>
  terrain_effect_names:Record<string,string>
  grade_roll_windows?:[number,number][]
  level_curve?:number[][]
  levels:{first:number;last:number;displayed:number[]}
}

const weapons:Record<number,string>={
  0x1909:'刀',0x6e73:'双刀',0x5095:'枪',0x1c17:'斧',0x2d3f:'锁镰',0x72b1:'大太刀',
  0x5e1b:'旋棍',0x027c:'手斧',0x0d2f:'薙刀镰',0x17d6:'机关棍',0x04e6:'手甲',
  0x5fff:'忍刀',0x5455:'忍双刀',0x2552:'手甲钩',0x1302:'盾矛',0x33c9:'忍盾矛',
  0xe9ee:'弓',0xc048:'火枪',0xc745:'大炮'
}
const armor:Record<number,string>={0x0df9:'头部',0x2b2f:'身体',0x07b7:'手臂',0x403b:'腿部',0x09a9:'足部'}
const groups:Record<number,string>={4:'道具',5:'材料',6:'重要物品',7:'道具',8:'道具',10:'书籍与指南',11:'书籍与指南',14:'书籍与指南',18:'绘卷'}
const subject=(id:number)=>'0x'+id.toString(16).toUpperCase().padStart(4,'0')

function facet(r:Entry,old:string[]|undefined):string[]{
  if(r.core)return ['魂核','','魂核']
  if(r.mode===1||r.mode===2)return ['武器',weapons[r.subtype]||'',old?.[3]||'武器']
  if(r.mode===3 && armor[r.subtype])return ['防具',armor[r.subtype],r.school===0x800?'武士防具':r.school===0x1000?'忍者防具':'防具']
  if(r.mode===3&&r.subtype===0x2d32)return ['饰品',old?.[2]||'通用饰品',old?.[3]||'饰品']
  if(old)return old.slice(1,4)
  const major=groups[r.mode]||'其他或系统项'
  return [major,'',r.mode===5?'素材':major]
}
function clean(raw:string){
  return plainGameText(raw).replace(/\^[\dA-Fa-f]{2}~[^~]*~/g,'').trim()
}
function itemName(row:Entry,locale:GameLanguage){
  if(!row||row.placeholder)return ''
  const name=clean(row.name)
  if(row.core)return locale==='en-US'?name+' Soul Core':name+(locale==='ja-JP'?'の魂代':'的魂核')
  return name.replaceAll('{}',subject(row.id))
}
function effectName(e:Effect,locale:GameLanguage){
  if(!e)return ''
  const words=locale==='en-US'?['Buff','Ailment']:locale==='ja-JP'?['強化効果','状態異常']:['增益效果','异常状态']
  // The installed catalog has already resolved the localized status or typed subject.
  const argument=e.argument
  const raw=argument?withTemplateArgument(e.name,argument):e.name
  return clean(fillTemplateSlots(raw,words[0],words[1])).replaceAll('{}',subject(e.id))
}
export function installedTitle(kind?:number){
  return pc30001 && kind ? (itemNames.items as Record<string,string[]>)[String(kind)]?.[0] : undefined
}
export function scrollTitle(recordHex?:string):string|undefined {
  if(!pc30001 || !recordHex || !/^[a-f0-9]{4}/i.test(recordHex))return undefined
  const kind=parseInt(recordHex.slice(2,4)+recordHex.slice(0,2),16)
  return (itemNames.items as Record<string,string[]>)[String(kind)]?.[0]
}

export function markUnavailable(problem:string){
  resourceEpoch++
  pc30001=true
  encounterEnemies.clear()
  pc30001Problem=problem
}

export function installPC30001(zh:GameData,en:GameData,ja:GameData){
  const {first,last,displayed}=zh.levels
  if(zh.locale!=='zh-CN'||en.locale!=='en-US'||ja.locale!=='ja-JP'||displayed.length!==last-first+1||
     [zh,en,ja].some(data=>Object.keys(data.items).length!==3785||Object.keys(data.effects).length!==3997)||
     Object.keys(zh.items).some(key=>!en.items[key]||!ja.items[key])||
     Object.keys(zh.effects).some(key=>!en.effects[key]||!ja.effects[key]))throw Error('PC30001_DATA_INCOMPLETE')
  resourceEpoch++
  pc30001Problem=""
  const mapped=labels.game as Record<'en-US'|'ja-JP',Record<string,string>>
  const claimed=new Map<string,string>()
  function named(name:string,english:string,japanese:string,k:number){
    if(!name)return ''
    const identity=JSON.stringify([english,japanese])
    if(claimed.has(name)&&claimed.get(name)!==identity)name+=' '+subject(k)
    claimed.set(name,identity)
    mapped['en-US'][name]=english||name
    mapped['ja-JP'][name]=japanese||name
    return name
  }
  for(const key of zh.possessed_keys ?? [])possessedKeys.add(key)
  installedSkillNames.clear()
  for(const [id,rawZh] of Object.entries(zh.skills ?? {})){
    const numericId=Number(id)
    if(!Number.isInteger(numericId)||numericId<=0)continue
    const name=named(clean(rawZh),clean(en.skills?.[id]??''),clean(ja.skills?.[id]??''),numericId)
    if(name)installedSkillNames.set(numericId,name)
  }
  installEncounters(zh,en,ja)
  installedEnemies.clear()
  if(zh.enemy_names){
    const zhKeys=Object.keys(zh.enemy_names)
    if(!en.enemy_names||!ja.enemy_names||
       Object.keys(en.enemy_names).length!==zhKeys.length||
       Object.keys(ja.enemy_names).length!==zhKeys.length)throw Error('PC30001_ENEMY_MISMATCH')
    for(const key of zhKeys){
      const id=Number(key)
      const nameZh=clean(zh.enemy_names[key] ?? '')
      const nameEn=clean(en.enemy_names[key] ?? '')
      const nameJa=clean(ja.enemy_names[key] ?? '')
      if(!Number.isInteger(id)||!nameZh||!nameEn||!nameJa)throw Error('PC30001_ENEMY_MISMATCH')
      installedEnemies.set(id,named(nameZh,nameEn,nameJa,id))
    }
  }
  for(const [index,row] of zh.enemies.entries()){
    const a=en.enemies[index], b=ja.enemies[index]
    if(a?.id!==row.id || b?.id!==row.id)throw Error('PC30001_ENEMY_MISMATCH')
    if(!installedEnemies.has(row.id))
      installedEnemies.set(row.id,named(clean(row.name),clean(a.name),clean(b.name),row.id))
  }
  function ruleName(row:Rule,category=false){
    const text=clean(row.name).replace(/\{(?:0)?\}/,category?'':clean(row.qualifier))
      .replace(/\{\d*\}/g,'').replace(/（\s*）|\(\s*\)/g,'').trim()
    return text || subject(row.id)
  }
  for(const [index,row] of zh.rules.entries()){
    const a=en.rules[index],b=ja.rules[index]
    if(a?.id!==row.id || b?.id!==row.id)throw Error('PC30001_RULE_MISMATCH')
    const name=(category:boolean)=>named(ruleName(row,category),ruleName(a,category),ruleName(b,category),row.id)
    installedRules.set(row.id,{
      name:name(false),category:name(true),label:row.suffix,presentation:row.presentation,
      suffix:{'zh-CN':row.suffix,'en-US':a.suffix,'ja-JP':b.suffix},
    })
  }
  const nativeItems=itemNames.items as Record<string,string[]>
  const sets=itemSets.items as Record<string,number>
  installedItemValues.clear()
  for(const [id,item] of Object.entries(zh.items)){
    if(typeof item.accessory==='boolean' && item.familiarity_caps?.length===6)
      installedItemValues.set(Number(id),{accessory:item.accessory,caps:item.familiarity_caps})
    const label=named(itemName(item,'zh-CN'),itemName(en.items[id],'en-US'),itemName(ja.items[id],'ja-JP'),item.id)
    const older=nativeItems[id]
    if(label)nativeItems[id]=[label,...facet(item,older)]
    else delete nativeItems[id]
    if(label&&item.set_id&&zh.effects[String(item.set_id)])sets[id]=item.set_id
    else delete sets[id]
  }
  for (const [key, name] of Object.entries(zh.terrain_effect_names)) {
    installedTerrainLabels.set(Number(key), named(name,en.terrain_effect_names[key],ja.terrain_effect_names[key],Number(key)))
  }
  const identity=catalog.editorIdentities as Record<string,{prefix:number;category:number;star:boolean}>
  catalog.editorEffects=Object.entries(zh.effects).map(([id,e])=>{
    identity[id]={prefix:e.group,category:e.category,star:e.star}
    const chinese=effectName(e,'zh-CN') || subject(e.id)
    const english=effectName(en.effects[id],'en-US') || chinese
    const japanese=effectName(ja.effects[id],'ja-JP') || chinese
    const name=named(chinese,english,japanese,e.id)
    // The scroll UI resolves collisions by ID in the active pool and locale.
    installedEffects.set(e.id,{name,names:{'zh-CN':chinese,'en-US':english,'ja-JP':japanese},
      raw_rarity_tier:e.raw_rarity_tier,journey_start:e.journey_start,scroll_special:e.scroll_special,
      star:e.star,hell:e.hell,grace:e.grace,scope:e.scope,conflict_lo:e.conflict_lo??0,conflict_hi:e.conflict_hi??0,payload_group:e.payload_group??null,value_params:e.value_params})
    return {id,name}
  })
  installedRollWindows.splice(0,installedRollWindows.length,...(zh.grade_roll_windows ?? []))
  installedLevelCurve.length=0
  if(zh.level_curve)installedLevelCurve.push(...zh.level_curve)
  const levels=catalog.levels as Record<string,number|null>
  for(const key of Object.keys(levels))delete levels[key]
  displayed.forEach((value,index)=>{levels[String(value)]??=first+index})
  for(const context of Object.values(catalog.contexts)){
    context.effects.length=0
    context.graces.length=0
  }
  catalog.enemies.length=catalog.rules.length=catalog.terrains.length=0
  for(const mapping of [catalog.enemyRoles,catalog.runtimeTerrains])
    for(const key of Object.keys(mapping))delete (mapping as Record<string,number>)[key]
  pc30001=true
}
