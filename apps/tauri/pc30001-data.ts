import catalog from '../workshop/catalog.json'
import itemNames from '../workshop/item-names.json'
import itemSets from '../workshop/item-sets.json'
import labels from '../workshop/ui-locales.json'
import {fillTemplateSlots,plainGameText,withTemplateArgument} from '../workshop/game-text'

/** Only the desktop bootstrap can supply the verified installed catalog. */
export let pc30001=false
export let pc30001Problem=''
export type GameLanguage='zh-CN'|'en-US'|'ja-JP'
interface Entry {id:number; name:string; mode:number; category:number; subtype:number; school:number; set_id:number; core:boolean; placeholder:boolean}
interface Effect {id:number; name:string; argument:string|null; group:number; category:number;star:boolean; raw_rarity_tier:number; journey_start:number|null; scroll_special:boolean; scroll_weights:number[]}
type RulePresentation = {kind:'percent'|'seconds';value:number} | {kind:'grade';value:string} | {kind:'none'}
interface Rule {id:number; name:string; qualifier:string; presentation:RulePresentation; suffix:string}
interface Enemy {id:number; name:string}
export const installedEnemies = new Map<number,string>()
export const installedRules = new Map<number,{name:string; category:string; label:string; suffix:Record<GameLanguage,string>; presentation:RulePresentation}>()
export const installedEffects = new Map<number,{
  name:string; raw_rarity_tier:number; journey_start:number|null; scroll_special:boolean; display_tier:'unknown'|null
}>()
export const installedTerrainLabels = new Map<number,string>()
export const installedSkillNames = new Map<number,string>()
export const possessedKeys = new Set<number>()
export interface GameData {
  enemies:Enemy[]
  rules:Rule[]
  possessed_keys?:number[]
  skills?:Record<string,string>
  locale:GameLanguage
  items:Record<string,Entry>
  effects:Record<string,Effect>
  terrain_effect_names:Record<string,string>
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
  pc30001=true
  pc30001Problem=problem
}

export function installPC30001(zh:GameData,en:GameData,ja:GameData){
  const {first,last,displayed}=zh.levels
  if(zh.locale!=='zh-CN'||en.locale!=='en-US'||ja.locale!=='ja-JP'||displayed.length!==last-first+1||
     [zh,en,ja].some(data=>Object.keys(data.items).length!==3785||Object.keys(data.effects).length!==3997)||
     Object.keys(zh.items).some(key=>!en.items[key]||!ja.items[key])||
     Object.keys(zh.effects).some(key=>!en.effects[key]||!ja.effects[key]))throw Error('PC30001_DATA_INCOMPLETE')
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
  for(const [index,row] of zh.enemies.entries()){
    const a=en.enemies[index], b=ja.enemies[index]
    if(a?.id!==row.id || b?.id!==row.id)throw Error('PC30001_ENEMY_MISMATCH')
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
  for(const [id,item] of Object.entries(zh.items)){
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
  const effectLabels=Object.entries(zh.effects).map(([id,e])=>({
    id, e, names:[effectName(e,'zh-CN'),effectName(en.effects[id],'en-US'),effectName(ja.effects[id],'ja-JP')],
  }))
  const counts=[new Map<string,number>(),new Map<string,number>(),new Map<string,number>()]
  for(const {names} of effectLabels)
    names.forEach((name,index)=>counts[index].set(name,(counts[index].get(name) ?? 0)+1))
  const journeyWords: Record<number,string>={1:'一周目起',3:'三周目起',4:'四周目起'}
  const translations=labels.ui as Record<string,string[]>
  catalog.editorEffects=effectLabels.map(({id,e,names})=>{
    identity[id]={prefix:e.group,category:e.category,star:e.star}
    const eligibility=journeyWords[e.journey_start ?? 0] ?? '周目未确认'
    const code=subject(e.id).slice(2)
    const [chinese,english,japanese]=names.map((label,index)=>{
      if(!label || (counts[index].get(label) ?? 0)<2)return label
      const scope=index===0 ? eligibility : translations[eligibility][index-1]
      return index===1 ? label+' ('+scope+' · '+code+')' : label+'（'+scope+' · '+code+'）'
    })
    const baseName=named(names[0],names[1],names[2],e.id)||subject(e.id)
    const name=named(chinese,english,japanese,e.id)||baseName
    installedEffects.set(e.id,{name,raw_rarity_tier:e.raw_rarity_tier,journey_start:e.journey_start,
      scroll_special:e.scroll_special,display_tier:e.scroll_weights.some(weight=>weight>0)?'unknown':null})
    return {id,name:baseName}
  })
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
