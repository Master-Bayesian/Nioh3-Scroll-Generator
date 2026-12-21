import type { SearchCatalog } from "../../packages/contracts/responses";
import type { CatalogOptions, InstalledFields } from "../desktop/src/worker-client";
import { installedEffects, installedEnemies, installedRules, installedTerrainLabels, possessedKeys } from "../tauri/pc30001-data";
import { data, masterpieceKey } from "./model";

type EffectOption = {id:string;name:string;allowed_positions?:number[];raw_rarity_tier?:number;journey_start?:number|null;display_tier?:'unknown'};
type GraceProfile = {record_type:number;mode_mask:number;rarity:number};
type GraceOption = EffectOption & {disabledReason?:string};
type WireEffect = {effect_id:number;name:string;allowed_positions?:number[];raw_rarity_tier?:number;journey_start?:number|null;display_tier?:'unknown'};
export type InstalledCatalog = SearchCatalog & InstalledFields & {
  ordinary_effects:WireEffect[];
  masterpiece_graces?:WireEffect[];
  grace_roster?: (WireEffect & {profiles:GraceProfile[]})[];
};
export type Pool = Pick<typeof data, "enemies" | "rules" | "terrains"> & {
  effects: EffectOption[];
  graces: EffectOption[];
  graceRoster: GraceOption[];
};

export function graceRestriction(profiles: GraceProfile[], current: GraceProfile): string | undefined {
  const journey = profiles.filter(profile => profile.record_type === current.record_type && profile.mode_mask === current.mode_mask);
  if(journey.some(profile => profile.rarity === current.rarity))return;
  const rarity = profiles.some(profile => profile.rarity === current.rarity);
  if(!journey.length && !rarity)return "该恩宠无法在当前周目下自然生成，且无法在当前稀有度下自然生成";
  if(!journey.length)return "该恩宠无法在当前周目下自然生成";
  if(!rarity)return "该恩宠无法在当前稀有度下自然生成";
  return "该恩宠无法在当前绘卷类型、周目和稀有度的组合下自然生成";
}

export function terrainGroups(terrains:Pool['terrains']) {
  const groups = new Map<string,{name:string;ids:string[]}>();
  for(const terrain of terrains) {
    const key = terrain.effect_keys.join(',');
    const group = groups.get(key) ?? {name:terrain.name,ids:[]};
    group.ids.push(terrain.option_id);
    groups.set(key,group);
  }
  return [...groups.values()];
}

export function selectedTerrainGroups(groups: ReturnType<typeof terrainGroups>, selectedIds: string[]) {
  const remaining = new Set(selectedIds);
  return selectedIds.flatMap(id => {
    if (!remaining.has(id)) return [];
    const group = groups.find(group => group.ids.includes(id));
    const ids = group?.ids.filter(member => remaining.has(member)) ?? [id];
    for (const member of ids) remaining.delete(member);
    return [{ name: group?.name ?? id, ids, partial: !!group && ids.length < group.ids.length }];
  });
}
const pools = new Map<string, Pool>();
const recordTypes = [0,0x1e82,0x516d,0xe604,0xdd82,0xd523];
export const standardBattleScroll = "四周目 · 普通战绘卷";
export const calamityScroll = "五周目 · 战界绘卷";
export const normalShura = "普通修罗（≤20）";
export const deepShura = "深层修罗（>20）";

export function scrollTypeLabel(
  source: { ng: number; calamityExtra?: boolean } |
    { record_type?: number; mode_mask?: number; calamity_extra?: boolean },
): { type: string; tier?: string } | undefined {
  if ("ng" in source) {
    if (source.ng === 4) return { type: standardBattleScroll };
    if (source.ng === 5)
      return { type: calamityScroll, tier: source.calamityExtra ? deepShura : normalShura };
    return;
  }
  const { record_type, mode_mask, calamity_extra } = source;
  if (record_type === recordTypes[4] && (mode_mask === undefined || mode_mask === 1) && !calamity_extra)
    return { type: standardBattleScroll };
  if (record_type !== recordTypes[5]) return;
  if (mode_mask === undefined)
    return { type: calamityScroll, tier: calamity_extra === undefined ? undefined : calamity_extra ? deepShura : normalShura };
  if ((mode_mask !== 2 && mode_mask !== 4) ||
      (calamity_extra !== undefined && calamity_extra !== (mode_mask === 4)))
    return { type: calamityScroll };
  return { type: calamityScroll, tier: mode_mask === 4 ? deepShura : normalShura };
}

const resolvedRevision = (revision=2) => revision===0 ? 2 : revision;
export const poolKey = (rarity:number, ng=3, extra=false, revision=2) =>
  [ng, rarity, ng === 5 && extra, resolvedRevision(revision)].join(":");

export function catalogKey(rarity:number, options:CatalogOptions){
  const ng=options.playthrough ?? 3;
  if(!recordTypes[ng] || (options.record_type!==undefined && options.record_type!==recordTypes[ng])
    || (ng!==5 && options.calamity_extra))throw Error("PC30001_CONTEXT_MISMATCH");
  return poolKey(rarity,ng,options.calamity_extra,options.revision);
}

export function installedPool(ng:number, rarity:number, extra=false, revision=2){
  return pools.get(poolKey(rarity,ng,extra,revision));
}

export function hydrateCatalog(rarity:number, options:CatalogOptions, catalog:InstalledCatalog){
  const ng=options.playthrough ?? 3;
  const key=catalogKey(rarity,options);
  const expectedMask=ng===5 ? (options.calamity_extra ? 4 : 2) : 1;
  if(catalog.mode_mask!==expectedMask || catalog.revision!==resolvedRevision(options.revision)
    || catalog.record_type!==recordTypes[ng] || !catalog.ordinary_effects.length)throw Error("PC30001_CONTEXT_MISMATCH");
  if(catalog.terrain_options?.some(row=>!/^terrain:[0-9a-f]{2}$/i.test(row.option_id)))
    throw Error("PC30001_TERRAIN_MISMATCH");
  const convert=({effect_id,name,...metadata}:WireEffect):EffectOption=>({
    ...metadata,id:String(effect_id),name:installedEffects.get(effect_id)?.name || name,
  });
  const effects=catalog.ordinary_effects.map(convert), graces=catalog.grace_effects.map(convert);
  const current={record_type:catalog.record_type,mode_mask:expectedMask,rarity};
  const graceRoster: GraceOption[] = catalog.grace_roster?.map(({profiles,...row})=>({
    ...convert(row), disabledReason:graceRestriction(profiles,current),
  })) ?? graces;
  const enemies: Pool["enemies"]=[];
  const unique=new Map<string,Pool["enemies"][number]>();
  for(const {lookup_key:id,role,name:raw} of catalog.enemy_options ?? []){
    const name=installedEnemies.get(id)||raw;
    const tier=role===5?"高手":role===4?"中手":"低手";
    const identity=name+":"+tier;
    let entry=unique.get(identity);
    if(!entry){
      entry={id:String(id),name,keys:[],tier,possessedKeys:[]};
      unique.set(identity,entry);
      enemies.push(entry);
    }
    if(!entry.keys.includes(id))entry.keys.push(id);
    if(possessedKeys.has(id)&&!entry.possessedKeys.includes(id))entry.possessedKeys.push(id);
    (data.enemyRoles as Record<string,number>)[id]=role;
  }
  const grouped=new Map<string,Pool["rules"][number]>();
  for(const {key:id,name:raw} of catalog.special_rule_options ?? []){
    const {name,category,label}=installedRules.get(id) ?? {name:raw,category:raw,label:String(id)};
    const entry=grouped.get(name) ?? {id:String(id),name,category,keys:[] as number[],variants:[] as {key:number;label:string}[]};
    entry.keys.push(id);
    entry.variants.push({key:id,label});
    grouped.set(name,entry);
  }
  const rules=[...grouped.values()];
  const terrains=(catalog.terrain_options ?? []).map(row=>{
    const code=row.option_id.slice(8);
    (data.runtimeTerrains as Record<string,number>)[row.option_id]=parseInt(code,16);
    const names=row.effect_keys.map(key=>installedTerrainLabels.get(key));
    const name=names.length ? (names.every(Boolean) ? names.join(" + ") : row.name) : "无地形效果";
    return {...row,name};
  });
  // Only the search picker gets these virtual choices. Editor IDs remain numeric.
  const finished: GraceOption[] = rarity === 3 || (rarity === 4 && catalog.revision === 2)
    ? (catalog.masterpiece_graces ?? []).map(row => ({
        id: masterpieceKey(row.effect_id),
        name: `未完成的杰作（${convert(row).name}）`,
      }))
    : [];
  pools.set(key,{effects,graces:[...graces,...finished],graceRoster:[...graceRoster,...finished],enemies,rules,terrains});
  const contexts:Record<string,{effects:typeof effects;graces:typeof graces}>=data.contexts;
  contexts[key]={effects,graces};
  if(!options.calamity_extra && catalog.revision===2)contexts[ng+"-"+rarity]={effects,graces};
  // The editor's broad scope includes both revisions. Search uses the exact pool.
  const merge=<T,>(all:T[],entries:T[],id:(v:T)=>string)=>{
    const known=new Set(all.map(id));
    for(const entry of entries)if(!known.has(id(entry)))all.push(entry);
  };
  const byEnemyGroup=new Map(data.enemies.map(e=>[e.name+":"+e.tier,e]));
  const byEnemyId=new Map(data.enemies.map(e=>[e.id,e]));
  for(const entry of enemies){
    const existing=byEnemyId.get(entry.id) ?? byEnemyGroup.get(entry.name+":"+entry.tier);
    if(existing){
      for(const k of entry.keys)if(!existing.keys.includes(k))existing.keys.push(k);
      for(const k of entry.possessedKeys)if(!existing.possessedKeys.includes(k))existing.possessedKeys.push(k);
      continue;
    }
    const copy={...entry,keys:[...entry.keys],possessedKeys:[...entry.possessedKeys]};
    data.enemies.push(copy);
    byEnemyId.set(copy.id,copy);
    byEnemyGroup.set(copy.name+":"+copy.tier,copy);
  }
  merge(data.rules,rules,e=>e.id);
  merge(data.terrains,terrains,e=>e.option_id);
}
