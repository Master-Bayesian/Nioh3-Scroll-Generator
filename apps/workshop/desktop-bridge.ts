import {resourceEpoch,installedEffects, installedEnemies, installedRules, pc30001, possessedKeys} from "../tauri/pc30001-data";
import { knownIdDeepShura } from "./known-id-preview";
import {catalogKey, hydrateCatalog, installedPool, poolKey} from "./installed-catalog";
import type { CatalogOptions, InstalledFields, StartParams } from "../desktop/src/worker-client";
import type {
  JobSnapshot,
  SearchCatalog,
} from "../../packages/contracts/responses";
import type { InventorySnapshot } from "../../packages/contracts/protected-responses";
import "../desktop/src/api";
import "../desktop/src/review-api";
import "../desktop/src/operations-api";
import { SearchController } from "../desktop/src/search-controller";
import { data, effectRequirements, masterpieceKey, masterpieceTarget, nameUnknownOnmyo, type Query, type Sample } from "./model";
export const desktop =
  typeof window !== "undefined" && !!window.nioh && !!window.review;
export const searchController = desktop
  ? new SearchController(window.nioh)
  : null;
export function affixQueryVersion(): "2.0.2.0" | "3.0.2.0" | "3.1.1.0" {
  if (!pc30001) return "2.0.2.0";
  return searchController?.getSnapshot().handshake?.context.game_file_version === "3.0.2.0"
    ? "3.0.2.0"
    : "3.1.1.0";
}
const catalogs = new Map<string, SearchCatalog & InstalledFields>();
let catalogEpoch = 0;
const loading = new Map<string,Promise<SearchCatalog & InstalledFields>>();
export async function loadDesktopCatalog(rarity: number, options: CatalogOptions = {}) {
  if(!pc30001){
    const catalog=await window.nioh.searchCatalog(rarity as 3|4|5,"zh-CN");
    catalogs.set(String(rarity),catalog);
    return catalog;
  }
  const key=catalogKey(rarity,options);
  const epoch = resourceEpoch;
  if (catalogEpoch !== epoch) {catalogEpoch = epoch; catalogs.clear(); loading.clear();}
  const cached=catalogs.get(key);
  if(cached)return cached;
  const existing = loading.get(key);
  if (existing) return existing;
  const pending = window.nioh.searchCatalog(rarity as 3|4|5,"zh-CN",options).then(catalog => {
    if (epoch !== resourceEpoch) throw Error("RESOURCE_MISMATCH");
    hydrateCatalog(rarity,options,catalog);
    catalogs.set(key,catalog);
    return catalog;
  }).finally(() => { if (loading.get(key) === pending) loading.delete(key); });
  loading.set(key,pending);
  return pending;
}

export async function loadInstalledPools(){
  for(const revision of [2,1] as const)
    for(const playthrough of [3,1,2,4,5] as const)
      for(const rarity of [4,3,5])
        for(const calamity_extra of playthrough===5?[false,true]:[false])
          await loadDesktopCatalog(rarity,{playthrough,revision,calamity_extra});
}

function keyGroups(items: { keys: number[]; mode?: number }[]) {
  const groups: number[][] = [];
  const seen = new Set<number>();
  for (const item of items) {
    if (!item.mode) groups.push(item.keys);
    else if (!seen.has(item.mode)) {
      seen.add(item.mode);
      groups.push([
        ...new Set(
          items.filter((v) => v.mode === item.mode).flatMap((v) => v.keys),
        ),
      ]);
    }
  }
  return groups;
}
function enemyOccurrenceGroups(items: Query["enemies"]) {
  const groups: {
    lookup_keys: number[];
    state: "any" | "possessed" | "curse";
    availability: "any" | "base" | "expedition_only";
  }[][] = [];
  const seen = new Set<number>();
  for (const item of items) {
    const value = {
      lookup_keys: [...new Set(
        item.state === "possessed" ? item.possessedKeys : item.keys,
      )],
      state: item.state,
      availability: "any" as const,
    };
    if (!item.mode) groups.push([value]);
    else if (!seen.has(item.mode)) {
      seen.add(item.mode);
      groups.push(
        items
          .filter((candidate) => candidate.mode === item.mode)
          .map((candidate) => ({
            lookup_keys: [...new Set(
              candidate.state === "possessed"
                ? candidate.possessedKeys
                : candidate.keys,
            )],
            state: candidate.state,
            availability: "any" as const,
          })),
      );
    }
  }
  return groups;
}
export function workerQuery(q: Query): StartParams["query"] {
  const primary = q.unrestricted ? [] : q.effects.slice(0, q.primaryCount),
    secondary = q.unrestricted ? q.effects : q.effects.slice(q.primaryCount);
  const current: number[] = [];
  const finished: number[] = [];
  for (const key of q.graces) {
    const target = masterpieceTarget(key);
    if (target === undefined) current.push(Number(key));
    else finished.push(target);
  }
  const query = {
    playthrough: q.ng,
    ...(pc30001 ? {revision:q.revision ?? 2,calamity_extra:q.ng===5 && !!q.calamityExtra,
      ...(q.record_type ? {record_type:q.record_type} : {}),
      ...(q.requireStarEffect ? {require_star_effect:true} : {}),
      ...(q.rarity === 5 && q.includeRevisionPrediction !== false ? {include_revision_prediction:true} : {})} : {}),
    rarity: q.rarity,
    level: q.level,
    primary_effect_ids: primary.map((e) => Number(e.id)),
    required_secondary_ids: [
      ...secondary.filter((e) => !e.mode).map((e) => Number(e.id)),
      ...primary
        .filter((e) => e.cross && primary.length > 1)
        .map((e) => Number(e.id)),
    ],
    required_secondary_id_groups: [
      ...new Set(secondary.filter((e) => e.mode).map((e) => e.mode)),
    ].map((mode) =>
      secondary.filter((e) => e.mode === mode).map((e) => Number(e.id)),
    ),
    grace_effect_id: current.length === 1 && !finished.length ? current[0] : null,
    grace_effect_ids: current,
    ...(finished.length ? { masterpiece_grace_ids: finished } : {}),
    minimum_roll_percent_by_effect_id: [...primary, ...secondary]
      .filter((e) => e.roll)
      .map((e) => [Number(e.id), e.roll]),
    auxiliary: {
      required_terrain_effect_keys: [],
      required_terrain_effect_key_groups: [],
      required_special_rule_keys: [],
      required_special_rule_key_groups: keyGroups(q.rules),
      required_enemy_lookup_keys: [],
      required_enemy_lookup_key_groups: keyGroups(q.enemies),
    },
    terrain_selection_ids: q.terrains,
    initial_challenge_counts: q.capacities,
    enemy_variant: "solo",
    enemy_occurrence_groups: enemyOccurrenceGroups(q.enemies),
  };
  if (
    [
      query.required_secondary_id_groups,
      query.auxiliary.required_special_rule_key_groups,
      query.auxiliary.required_enemy_lookup_key_groups,
    ].some((groups) => groups.length > 8)
  )
    throw new Error("每类最多支持 8 组筛选条件，请合并或减少条件。");
  // Coarse acceleration uses unique IDs with the lowest requested threshold;
  // final display-slot matching enforces every occurrence independently.
  query.primary_effect_ids = [...new Set(query.primary_effect_ids)];
  query.required_secondary_ids = [...new Set(query.required_secondary_ids)];
  query.required_secondary_id_groups = query.required_secondary_id_groups.map(
    (g) => [...new Set(g)],
  );
  const coarseIds = new Set(query.required_secondary_ids);
  query.required_secondary_id_groups =
    query.required_secondary_id_groups.filter((group) => {
      if (group.some((id) => coarseIds.has(id))) return false;
      group.forEach((id) => coarseIds.add(id));
      return true;
    });
  const thresholds = new Map<number, number>();
  for (const e of [...primary, ...secondary])
    thresholds.set(
      Number(e.id),
      Math.min(thresholds.get(Number(e.id)) ?? 100, e.roll),
    );
  query.minimum_roll_percent_by_effect_id = [...thresholds].filter(
    ([, roll]) => roll > 0,
  );
  return {
    ...query,
    effect_occurrences: effectRequirements(q),
  } as unknown as StartParams["query"];
}
export function candidateSample(
  candidate: JobSnapshot["candidates"][number] & InstalledFields & {
    search_stage?: Sample["searchStage"];
    first_clear?: {
      replacement_slot: number;
      effects: JobSnapshot["candidates"][number]["effects"];
    };
    masterpiece_upgrade?: {
      effects: JobSnapshot["candidates"][number]["effects"];
      finishing_effects?: JobSnapshot["candidates"][number]["effects"];
      finishing_attempts: number;
      painting_attempts: number;
      painting_slot: number;
    };
    revision_prediction?: {
      effects: JobSnapshot["candidates"][number]["effects"];
      painting_attempts: number;
      painting_slot: number;
    };
  },
  level: number,
  jobId?: string,
  referenceId?: string,
  enemyVariant: Query["enemyVariant"] = "solo",
): Sample {
  const ng=candidate.playthrough || 3;
  const extra=candidate.mode_mask===4;
  const catalog = catalogs.get(pc30001 ? poolKey(candidate.rarity,ng,extra,candidate.revision) : String(candidate.rarity));
  if(pc30001 && (!catalog || !candidate.revision || !candidate.playthrough ||
    candidate.mode_mask!==catalog.mode_mask || candidate.record_type!==catalog.record_type ||
    candidate.context_digest!==catalog.context_digest || !candidate.effects.length))
    throw Error("PC30001_CONTEXT_MISMATCH");
  const names = new Map(
    [
      ...(catalog?.ordinary_effects || []),
      ...(catalog?.grace_effects || []),
    ].map((e) => [e.effect_id, e.name]),
  );
  const context = pc30001 ? installedPool(ng,candidate.rarity,extra,candidate.revision) :
    data.contexts[
      `${candidate.playthrough || 3}-${candidate.rarity}` as keyof typeof data.contexts
    ];
  const graces = new Set([
    ...(catalog?.grace_effects.map((e) => e.effect_id) || []),
    ...(!pc30001 && context ? context.graces.map((e) => Number(e.id)) : []),
  ]);
  const target = candidate.masterpiece_grace_id;
  const masterpieceCatalog = catalog as (typeof catalog & { masterpiece_graces?: { effect_id: number; name: string }[] }) | undefined;
  const masterpiece = target === undefined ? undefined :
    installedEffects.get(target)?.name ||
    masterpieceCatalog?.masterpiece_graces?.find(e => e.effect_id === target)?.name ||
    context?.graces.find(e => e.id === masterpieceKey(target))?.name;
  const enemyNames = new Map(
    catalog?.enemy_options?.map((e) => [e.lookup_key, (pc30001 && installedEnemies.get(e.lookup_key)) || e.name]),
  );
  const resolveEnemyName = (key: number) =>
    (pc30001 ? installedEnemies.get(key) : undefined) || enemyNames.get(key) || "未知敌人";
  const ruleNames = new Map(
    catalog?.special_rule_options?.map((e) => [e.key, (pc30001 && installedRules.get(e.key)?.name) || nameUnknownOnmyo(e.name)]),
  );
  const auxiliary = candidate.auxiliary;
  const enemyState = candidate.enemy_states?.[enemyVariant];
  const enemyOccurrences = enemyState?.occurrences.length ? enemyState.occurrences.map((occurrence) => ({
    lookupKey: occurrence.lookup_key,
    name: resolveEnemyName(occurrence.lookup_key),
    waveIndex: occurrence.wave_index,
    position: occurrence.position,
    availability: occurrence.availability,
    possessed: occurrence.possessed,
    curse: occurrence.curse,
  })) : undefined;
  const upgrade = candidate.masterpiece_upgrade;
  const revisionPrediction = candidate.revision_prediction;
  if (upgrade) {
    const higher = installedPool(ng, 5, extra, candidate.revision);
    if (higher) {
      for (const e of [...higher.effects, ...higher.graces]) names.set(Number(e.id), e.name);
    }
    for (const e of masterpieceCatalog?.masterpiece_graces ?? []) {
      if (!names.has(e.effect_id)) names.set(e.effect_id, e.name);
    }
  }
  const displayEffects = (effects: typeof candidate.effects): Sample["effects"] => effects
    .filter((e) => e.effect_id !== 0xffffffff)
    .map((e) => {
      const id = String(e.effect_id);
      const installed = installedEffects.get(e.effect_id);
      const editorName = installed?.name ?? data.editorEffects.find((effect) => effect.id === id)?.name;
      const grace = pc30001 ? (e.metadata & 0x0002_0000) !== 0
        : graces.has(e.effect_id) && ((candidate.rarity === 4 && e.slot === 5) ||
          (candidate.rarity === 5 && e.slot === 6));
      const growth = e.effect_id === 1 && (pc30001 || (candidate.rarity === 3 && e.slot === 5));
      const star = pc30001 && !grace && !growth && (e.metadata & 0x0004_0000) !== 0;
      return {
        id,
        name: (growth && masterpiece) || (pc30001 && editorName) || names.get(e.effect_id) || editorName || "未知词条",
        ...(installed ? {raw_rarity_tier:installed.raw_rarity_tier,journey_start:installed.journey_start} : {}),
        roll: e.roll_percent ?? 0,
        raw: e.value,
        ...(star ? { star: true } : {}),
        role: grace ? "恩宠" : growth ? "成长词条" : e.slot === 1 ? "主词条" : "副词条",
      };
    });
  // A matched stage must be present. Older previews with no stage tag
  // keep their original view and only offer predictions they actually carry.
  const finishing = upgrade?.finishing_effects;
  if ((candidate.search_stage === "finishing_touches" && !finishing) ||
      (candidate.search_stage === "revision" && !revisionPrediction))
    throw Error("PC30001_CONTEXT_MISMATCH");
  const sameEffect = (a: typeof candidate.effects[number], b?: typeof a) =>
    !!b && a.effect_id === b.effect_id && a.metadata === b.metadata &&
    a.value === b.value && a.roll_percent === b.roll_percent &&
    a.prefix === b.prefix && a.tail_0 === b.tail_0 && a.tail_1 === b.tail_1;
  if (finishing && upgrade) {
    const beforePaint = upgrade.effects.filter(e => e.slot !== upgrade.painting_slot);
    if (candidate.rarity !== 4 || candidate.revision !== 2 || !target ||
        !candidate.effects.some(e => e.effect_id === 1) || finishing.length !== 6 ||
        finishing[5].effect_id !== target || !(finishing[5].metadata & 0x20000) ||
        beforePaint.length !== finishing.length ||
        finishing.some((effect, i) => effect.slot !== i + 1 || !sameEffect(effect, beforePaint[i])))
      throw Error("PC30001_CONTEXT_MISMATCH");
  }
  const original = displayEffects(candidate.effects);
  const first = candidate.first_clear;
  const revealed = first ? displayEffects(first.effects) : original;
  if (first) {
    const i = first.replacement_slot - 1;
    if ((candidate.rarity !== 3 && candidate.rarity !== 5) ||
        !Number.isInteger(i) || i < 1 || original.length !== revealed.length ||
        original[i]?.role !== "副词条" || original[i].star || !revealed[i]?.star ||
        revealed[i].id === original[i].id || candidate.effects[i].metadata & 0x4000 ||
        candidate.effects.some((effect, j) => first.effects[j]?.slot !== effect.slot ||
          (j !== i && !sameEffect(effect, first.effects[j]))))
      throw Error("PC30001_CONTEXT_MISMATCH");
  }
  return {
    seed: String(candidate.seed),
    ...(target === undefined ? {} : { masterpiece_grace_id: target }),
    ...(pc30001 ? {revision:candidate.revision, record_type:candidate.record_type,mode_mask:candidate.mode_mask,
      calamity_extra: extra,installable:candidate.installable,terrainId:auxiliary ? "terrain:"+auxiliary.terrain.value.toString(16).toUpperCase().padStart(2,"0") : undefined} : {}),
    rarity: candidate.rarity,
    level,
    playthrough: candidate.playthrough || 3,
    enemyVariant,
    enemyOccurrences,
    enemyRosterComplete: typeof enemyState?.terrain === "number",
    enemyStatesUnavailable: !!enemyState && enemyState.terrain === null,
    possessedComplete: enemyState?.possessed_complete,
    curseScope: enemyState?.curse_scope,
    backend: {
      jobId,
      candidateId: candidate.candidate_id,
      referenceId,
      installable: pc30001 ? candidate.installable : candidate.installation_available,
    },
    effects: revealed,
    ...(pc30001 ? { previewContext: candidate.context_digest } : {}),
    ...(candidate.search_stage ? {searchStage: candidate.search_stage} : {}),
    ...(first ? {firstClearReplacement: {
      slot: first.replacement_slot,
      original: original[first.replacement_slot - 1],
    }} : {}),
    ...(upgrade ? { masterpieceUpgrade: {
      effects: displayEffects(upgrade.effects),
      ...(upgrade.finishing_effects ? {finishingEffects: displayEffects(upgrade.finishing_effects)} : {}),
      finishingAttempts: upgrade.finishing_attempts,
      paintingAttempts: upgrade.painting_attempts,
      paintingSlot: upgrade.painting_slot,
    } } : {}),
    ...(revisionPrediction ? { revisionPrediction: {
      effects: displayEffects(revisionPrediction.effects),
      paintingAttempts: revisionPrediction.painting_attempts,
      paintingSlot: revisionPrediction.painting_slot,
    } } : {}),
    capacity: candidate.initial_challenge_capacity,
    enemyKeys:
      enemyOccurrences?.map((occurrence) => occurrence.lookupKey) ||
      auxiliary?.enemy_groups.flatMap((g) => g.map((e) => e.lookup_key)) || [],
    enemyWaves: auxiliary?.enemy_groups.map((group) => group.map((enemy) => enemy.lookup_key)),
    enemySlotKeys:
      auxiliary?.enemy_groups
        .map((g) => g[0]?.lookup_key)
        .filter((k) => k !== undefined) || [],
    enemies: [
      ...new Set(
        enemyOccurrences?.map((occurrence) => occurrence.name) ||
          auxiliary?.enemy_groups.flatMap((g) =>
            g.map((e) => resolveEnemyName(e.lookup_key)),
          ) || [],
      ),
    ],
    terrainKeys: auxiliary?.terrain.display_effect_keys || [],
    rules:
      auxiliary?.special_rules.map((r) => ({
        key: r.key,
        name: installedRules.get(r.key)?.name || ruleNames.get(r.key) || "未知规则",
        value: installedRules.get(r.key)?.label ?? (
          r.display_value === null
            ? r.display_grade || ""
            : String(r.display_value) +
              ((r.display_unit === "percent" || r.display_unit === "%")
                ? "%"
                : r.display_unit === "seconds"
                  ? " 秒"
                  : "")),
      })) || [],
  };
}
export async function retainSample(sample: Sample) {
  if (!sample.backend) throw new Error("请先搜索或查看真实绘卷。");
  if (sample.backend.referenceId) return sample;
  if (!sample.backend.jobId)
    return previewSeed(
      Number(sample.seed),
      sample.rarity,
      sample.level || 180,
      true,
      sample.enemyVariant || "solo",
      sample.playthrough || 3,
      sample,
    );
  const ref = await window.review.retain({
    job_id: sample.backend.jobId!,
    candidate_id: sample.backend.candidateId,
  });
  return {
    ...sample,
    backend: { ...sample.backend, referenceId: ref.reference_id },
  };
}
export async function previewSeed(
  seed: number,
  rarity: number,
  level: number,
  retain = false,
  enemyVariant: Query["enemyVariant"] = "solo",
  playthrough = 3,
  profile: InstalledFields = {},
) {
  const options:CatalogOptions = pc30001 ? {
    playthrough:playthrough as CatalogOptions["playthrough"], revision:profile.revision || 2,
    calamity_extra:knownIdDeepShura(playthrough, profile.calamity_extra || profile.mode_mask === 4, seed),
    ...(profile.record_type ? {record_type:profile.record_type}:{}),
  } : {};
  await loadDesktopCatalog(rarity,options);
  const result = await window.review.preview({
    seed,
    rarity: rarity as 3 | 4 | 5,
    level,
    retain,
    // NG1/NG2 preview offline like NG3; omitted keeps the NG3 contract.
    ...(pc30001 ? options : playthrough === 3 ? {} : { playthrough: playthrough as 1 | 2 }),
  });
  return candidateSample(
    result.candidate,
    level,
    undefined,
    result.reference_id || undefined,
    enemyVariant,
  );
}
export async function copyText(text: string) {
  if (desktop) return window.review.copyText(text);
  return navigator.clipboard.writeText(text);
}
export function formQuery(params: StartParams): Query {
  const value = params.query,
    context = pc30001 ? installedPool(value.playthrough,value.rarity,value.calamity_extra,value.revision) :
      data.contexts[
        `${value.playthrough}-${value.rarity}` as keyof typeof data.contexts
      ];
  const effects: Query["effects"] = [];
  const catalogEffects = pc30001 ? installedPool(value.playthrough,value.rarity,value.calamity_extra,value.revision)?.effects : undefined;
  const add = (id: number, mode = 0, cross = false) => {
    if (effects.some((e) => Number(e.id) === id)) return;
    effects.push({
      id: String(id),
      allowed_positions: catalogEffects?.find(effect=>effect.id===String(id))?.allowed_positions,
      name:
        context?.effects.find((e) => e.id === String(id))?.name ||
        data.editorEffects.find((e) => e.id === String(id))?.name ||
        "未知词条",
      mode,
      cross,
      roll:
        value.minimum_roll_percent_by_effect_id.find(
          (pair) => pair[0] === id,
        )?.[1] || 0,
    });
  };
  value.primary_effect_ids.forEach((id) =>
    add(id, 0, value.required_secondary_ids.includes(id)),
  );
  value.required_secondary_ids.forEach((id) => add(id));
  value.required_secondary_id_groups.forEach((group, i) =>
    group.forEach((id) => add(id, i + 1)),
  );
  if (value.effect_occurrences?.length) {
    effects.length = 0;
    let group = 0;
    const occurrences=[...value.effect_occurrences].sort((a,b)=>Number(b.scope==='primary')-Number(a.scope==='primary'));
    for (const requirement of occurrences) {
      const mode =
        requirement.scope === "primary" || requirement.alternatives.length === 1
          ? 0
          : ++group;
      for (const item of requirement.alternatives)
        effects.push({
          id: String(item.effect_id),
          allowed_positions: catalogEffects?.find(effect=>effect.id===String(item.effect_id))?.allowed_positions,
          choiceId: crypto.randomUUID(),
          name:
            context?.effects.find((e) => e.id === String(item.effect_id))
              ?.name || String(item.effect_id),
          mode,
          cross:
            requirement.scope === "primary" &&
            value.required_secondary_ids.includes(item.effect_id),
          roll: item.minimum_roll_percent,
        });
    }
  }
  const resolveRestoredEnemyName = (key: number) =>
    (pc30001 ? installedEnemies.get(key) : undefined) ||
    data.enemies.find((enemy) => enemy.keys.includes(key))?.name ||
    String(key);
  const isPossessedKey = (key: number) =>
    (pc30001 && possessedKeys.has(key)) ||
    data.enemies.some((enemy) => enemy.possessedKeys.includes(key));
  const enemyGroups = value.enemy_occurrence_groups || [];
  const enemies: Query["enemies"] = enemyGroups.length
    ? enemyGroups.flatMap((group, groupIndex) =>
        group.map((requirement, alternativeIndex) => ({
          id: `restored:${groupIndex}:${alternativeIndex}`,
          name: requirement.lookup_keys.map(resolveRestoredEnemyName).join("／"),
          keys: requirement.lookup_keys,
          possessedKeys: requirement.lookup_keys.filter(isPossessedKey),
          mode: group.length > 1 ? groupIndex + 1 : 0,
          state: requirement.state === "possessed" ? "possessed" as const : "any" as const,
          availability: "any" as const,
        })),
      )
    : value.auxiliary.required_enemy_lookup_key_groups.map((keys, i) => ({
        id: "restored:" + i,
        name: keys.map(resolveRestoredEnemyName).join("／"),
        keys,
        possessedKeys: keys.filter(isPossessedKey),
        mode: 0,
        state: "any" as const,
        availability: "any" as const,
      }));
  return {
    effects,
    enemies,
    enemyVariant: "solo",
    rules: value.auxiliary.required_special_rule_key_groups.map((keys, i) => ({
      id: "restored:" + i,
      name: keys
        .map(
          (k) => data.rules.find((r) => r.keys.includes(k))?.name || String(k),
        )
        .join("／"),
      keys,
      variant: "任意变体",
      mode: 0,
    })),
    terrains: value.terrain_selection_ids || [],
    capacities: value.initial_challenge_counts || [],
    graces: [
      ...(value.grace_effect_ids ?? (value.grace_effect_id === null ? [] : [value.grace_effect_id])).map(String),
      ...(value.masterpiece_grace_ids ?? []).map(masterpieceKey),
    ],
    unrestricted: value.effect_occurrences?.length ? !value.effect_occurrences.some(r=>r.scope==='primary') : !value.primary_effect_ids.length,
    primaryCount: Math.max(1, value.effect_occurrences?.find(r=>r.scope==='primary')?.alternatives.length??value.primary_effect_ids.length),
    ng: value.playthrough,
    ...(pc30001 ? {revision:value.revision || 2,calamityExtra:!!value.calamity_extra,record_type:value.record_type,
      ...(value.require_star_effect === true ? {requireStarEffect:true} : {}),
      ...(value.rarity === 5 ? {includeRevisionPrediction: value.include_revision_prediction === true} : {})}:{}),
    rarity: value.rarity,
    level: value.level,
    recommended: 350,
    transfers: -1,
    count: params.result_count,
  } as Query;
}

/**
 * Read-only live-memory inventory snapshot: `runtime.inventory_snapshot` through
 * `operations:execute`. This is a runtime memory read, not the save-file layout
 * and not the scroll region. The response shape comes from the shared contract.
 */
export const EQUIPMENT_PAGE_SIZE = 64;
function isInventorySnapshot(value: unknown): value is InventorySnapshot {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  return (
    candidate.status === "observed" &&
    candidate.read_only === true &&
    Array.isArray(candidate.rows) &&
    typeof candidate.next_start !== "undefined"
  );
}
export async function equipmentInventorySnapshot(
  start: number,
): Promise<InventorySnapshot> {
  if (!desktop) throw new Error("DESKTOP_REQUIRED");
  const result = await window.operations.execute({
    method: "runtime.inventory_snapshot",
    params: { start, limit: EQUIPMENT_PAGE_SIZE },
  });
  if (!isInventorySnapshot(result)) throw new Error("UNEXPECTED_INVENTORY_SNAPSHOT");
  return result;
}
