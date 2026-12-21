import type { SearchCatalog } from "../../packages/contracts/responses";
import type { CatalogOptions, InstalledFields } from "../desktop/src/worker-client";
import { installedEnemies, installedRules, possessedKeys } from "../tauri/pc30001-data";
import { data, masterpieceKey } from "./model";
import labels from "./ui-locales.json";

export type Pool = Pick<typeof data, "enemies" | "rules" | "terrains"> & {
  effects: {id:string;name:string}[];
  graces: {id:string;name:string}[];
};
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

type InstalledCatalog = SearchCatalog & InstalledFields & {
  masterpiece_graces?: SearchCatalog["grace_effects"];
};

export function hydrateCatalog(rarity:number, options:CatalogOptions, catalog:InstalledCatalog){
  const ng=options.playthrough ?? 3;
  const key=catalogKey(rarity,options);
  const expectedMask=ng===5 ? (options.calamity_extra ? 4 : 2) : 1;
  if(catalog.mode_mask!==expectedMask || catalog.revision!==resolvedRevision(options.revision)
    || catalog.record_type!==recordTypes[ng] || !catalog.ordinary_effects.length)throw Error("PC30001_CONTEXT_MISMATCH");
  if(catalog.terrain_options?.some(row=>!/^terrain:[0-9a-f]{2}$/i.test(row.option_id)))
    throw Error("PC30001_TERRAIN_MISMATCH");
  const names = new Map(data.editorEffects.map(e=>[e.id,e.name]));
  const convert=({effect_id,name}: {effect_id:number;name:string})=>({id:String(effect_id),name:names.get(String(effect_id)) || name});
  const effects=catalog.ordinary_effects.map(convert), graces=catalog.grace_effects.map(convert);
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
    const name="地形 "+code;
    (labels.game["en-US"] as Record<string,string>)[name]=row.name;
    (labels.game["ja-JP"] as Record<string,string>)[name]="地形 "+code;
    return {...row,name};
  });
  // Only the search picker gets these virtual choices. Editor IDs remain numeric.
  const finished = rarity === 3 || (rarity === 4 && catalog.revision === 2)
    ? (catalog.masterpiece_graces ?? []).map(row => ({
        id: masterpieceKey(row.effect_id),
        name: `未完成的杰作（${convert(row).name}）`,
      }))
    : [];
  pools.set(key,{effects,graces:[...graces, ...finished],enemies,rules,terrains});
  const contexts:Record<string,{effects:typeof effects;graces:typeof graces}>=data.contexts;
  contexts[key]={effects,graces};
  if(!options.calamity_extra && catalog.revision===2)contexts[ng+"-"+rarity]={effects,graces};
  // The editor's broad scope includes both revisions. Search uses the exact pool.
  const merge=<T,>(all:T[],entries:T[],id:(v:T)=>string)=>{
    const known=new Set(all.map(id));
    for(const entry of entries)if(!known.has(id(entry)))all.push(entry);
  };
  merge(data.enemies,enemies,e=>e.id);
  merge(data.rules,rules,e=>e.id);
  merge(data.terrains,terrains,e=>e.option_id);
}
