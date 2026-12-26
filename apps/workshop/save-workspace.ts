import {installedEnemies, pc30001} from "../tauri/pc30001-data";
import {OperationController} from '../desktop/src/operation-controller';
import {SaveSession,saveGateway} from '../desktop/src/save-session';
import {desktop,previewSeed} from './desktop-bridge';
import {data,type Sample} from './model';
import type {ProtectedResult} from '../desktop/src/operations-api';
import type {SaveInventory,SaveReference} from '../../packages/contracts/protected-responses';
export const saveObserver=desktop?new OperationController('save',window.operations):null;
export const runtimeObserver=desktop?new OperationController('runtime',window.operations):null;
export const saveSession=desktop?new SaveSession(saveGateway(window.operations,saveObserver!)):null;
export async function selectSave(){const result=await saveObserver!.run(()=>window.operations.selectSave());if(result&&'save_id' in result&&'account_id' in result&&'path' in result)await saveSession!.select(result as SaveReference)}
export function entrySample(entry:SaveInventory['entries'][number]):Sample{
  const record=entry.record_hex ?? "";
  const record_type=parseInt(record.slice(2,4)+record.slice(0,2),16);
  const revision=parseInt(record.slice(30,32),16);
  return {...(pc30001 && (revision===1 || revision===2) ? {record_type, revision:revision as 1|2,
    calamity_extra:record_type===0xd523 && !!(entry.header.seed & 0x20000000)}:{}),seed:String(entry.header.seed),rarity:entry.header.rarity,level:entry.header.level,playthrough:entry.header.playthrough,saveEntry:entry,effects:entry.effects.filter(e=>e.effect_id!==0xFFFFFFFF).map((e,i)=>({id:String(e.effect_id),name:data.editorEffects.find(v=>v.id===String(e.effect_id))?.name||'未知词条',raw:e.value,roll:e.metadata&255,role:i===0?'主词条':'副词条'})),capacity:entry.derived.initial_challenge_capacity,enemyKeys:[],enemySlotKeys:[],enemies:[],terrainKeys:[],rules:[]}}
async function readAuxiliary(params:{seed:number;playthrough:number}){
  if(!desktop||!saveObserver)return window.review.auxiliary(params);
  let failed=false;
  let failure:unknown;
  const result=await saveObserver.run(async()=>{
    try{return await window.review.auxiliary(params) as unknown as ProtectedResult}
    catch(error){failed=true;failure=error;return null}
  });
  if(failed)throw failure;
  if(!result||typeof result!=='object')throw new Error('AUXILIARY_EXPECTED');
  return result as unknown as Awaited<ReturnType<typeof window.review.auxiliary>>;
}
export async function enrichEntry(sample:Sample){
  if(pc30001){
    if(sample.saveEntry && !sample.revision)throw Error("PC30001_INVALID_REVISION");
    // Keep the stored type only while the draft still targets that playthrough.
    const sameKind=sample.saveEntry?.header.playthrough===sample.playthrough;
    const ng=sample.playthrough || 3;
    const preview=await previewSeed(Number(sample.seed),sample.rarity,sample.level || 200,false,"solo",ng,
      {revision:sample.revision,record_type:sameKind?sample.record_type:undefined});
    // The fifth journey can canonicalize the seed. Never arm the user's
    // unadjusted ID against a different preview or a stale revision.
    const previewMatches=Number(preview.seed)===Number(sample.seed) &&
      preview.playthrough===ng && preview.revision===sample.revision &&
      (!sameKind || preview.record_type===sample.record_type);
    const encounterReady=previewMatches && !!preview.terrainId && !!preview.enemyWaves;
    return {...sample,previewMatches,encounterReady,capacity:preview.capacity,enemyKeys:preview.enemyKeys,enemySlotKeys:preview.enemySlotKeys,enemyWaves:preview.enemyWaves,
      enemies:preview.enemies,terrainId:preview.terrainId,terrainKeys:preview.terrainKeys,rules:preview.rules};
  }
  const aux=await readAuxiliary({seed:Number(sample.seed),playthrough:sample.playthrough||3});return {...sample,capacity:aux.initial_challenge_capacity,enemyKeys:aux.enemy_groups.flatMap(g=>g.map(e=>e.lookup_key)),enemySlotKeys:aux.enemy_groups.map(g=>g[0]?.lookup_key).filter(k=>k!==undefined),enemies:aux.enemy_groups.flatMap(g=>g.map(e=>(pc30001?installedEnemies.get(e.lookup_key):undefined)||data.enemies.find(v=>v.keys.includes(e.lookup_key))?.name||String(e.lookup_key))),terrainKeys:aux.terrain.display_effect_keys,rules:aux.special_rules.map(rule=>({key:rule.key,name:data.rules.find(r=>r.keys.includes(rule.key))?.name||String(rule.key),value:rule.display_value===null?rule.display_grade||'':String(rule.display_value)+(rule.display_unit==='percent'?'%':rule.display_unit==='seconds'?' 秒':'')}))}}

// The save the player last chose is chosen again on the next start, so a
// player with several character saves picks once instead of every session.
const LAST_SAVE='nioh3-last-save';
const rememberedSave=()=>{try{return localStorage.getItem(LAST_SAVE)}catch{return null}};
saveSession?.subscribe(()=>{const id=saveSession!.getSnapshot().selected?.save_id;if(id)try{localStorage.setItem(LAST_SAVE,id)}catch{/* per-viewer convenience only */}});
let discovery:Promise<SaveReference[]>|null=null;
export function discoverSaves(refresh=false){if(refresh)discovery=null;if(!discovery)discovery=(async()=>{const result=await saveObserver!.run(()=>window.operations.execute({method:'save.discover',params:{}}));if(!result||!('saves' in result))throw Error('未能检测存档。');if(!saveSession!.getSnapshot().selected){const choice=result.saves.length===1?result.saves[0]:result.saves.find(s=>s.save_id===rememberedSave());if(choice)await saveSession!.select(choice)}return result.saves})().catch(error=>{discovery=null;throw error});return discovery}
