import schema from "../../packages/contracts/scroll-encounter.v1.schema.json";
import type { CustomEncounter } from "../desktop/src/operations-api";
import type { EncounterEnemy, GameLanguage } from "../tauri/pc30001-data";

export const intervals = schema.properties.spawn_interval.enum;
export const waveLimit = schema.properties.waves.maxItems;
export const slotLimit = schema.properties.waves.items.maxItems;
export const challengeLevels = schema.properties.recommended_level;
export const enemyLevels = schema.properties.enemy_levels.items;
export type Growth = "native" | "full";
// The installed table's final interval starts at raw 1000 / displayed 750.
// Only levels beyond this interval can wrap at a native word conversion.
const rankOffset = 1000 - 750;
export const lastUnwrapped = 0xffff - rankOffset;

export type Formation = {
  waves: number[][];
  levels?: string[][];
  row: number;
  slot: number;
};
// This is the draft's requested operation. Editing either checkbox never
// discards the other part's draft, and "empty" cannot be sent.
export const scopes = {
  empty: {changeWaves:false, changeLevel:false, toggleWaves:"waves", toggleLevel:"level"},
  waves: {changeWaves:true, changeLevel:false, toggleWaves:"empty", toggleLevel:"both"},
  level: {changeWaves:false, changeLevel:true, toggleWaves:"both", toggleLevel:"empty"},
  both: {changeWaves:true, changeLevel:true, toggleWaves:"level", toggleLevel:"waves"},
} as const;

export type ChallengeDraft = {
  kind: "standard" | "challenge";
  formation?: Formation;
  scope: keyof typeof scopes;
  allWraith: boolean;
  enemyLevel: string;
  growth: Growth;
  spawnInterval: number;
  skipWait: boolean;
  level: string;
};
type Catalog = ReadonlyMap<number, EncounterEnemy>;

export function validWaves(waves: number[][], catalog: Catalog) {
  return waves.length >= 1 && waves.length <= waveLimit &&
    waves.every(wave => wave.length >= 1 && wave.length <= slotLimit &&
      wave.every(key => catalog.has(key)));
}

export function initialChallenge(waves: number[][] | undefined, catalog: Catalog): ChallengeDraft {
  // Do not silently collapse an oversized or incomplete native group.
  const formation = waves && validWaves(waves, catalog)
    ? { waves: waves.map(wave => [...wave]), row: 0, slot: 0 }
    : undefined;
  return {
    kind: "standard", formation, scope: "waves", allWraith: false, enemyLevel: "", growth: "native", spawnInterval: intervals[0], skipWait: false,
    level: String(challengeLevels.minimum + 1),
  };
}

export type FormationAction =
  | { type: "focus"; row: number; slot: number }
  | { type: "place"; key: number }
  | { type: "slot-level"; text: string }
  | { type: "clear-levels" }
  | { type: "add-slot" | "remove-slot" | "new-wave" | "duplicate" | "remove-wave" }
  | { type: "earlier" | "later" | "fill" | "duel" }
  | { type: "replace"; waves: number[][] };

export function compose(current: Formation | undefined, action: FormationAction, catalog: Catalog): Formation | undefined {
  if (action.type === "replace") {
    return validWaves(action.waves, catalog)
      ? { waves: action.waves.map(wave => [...wave]), row: 0, slot: 0 }
      : current;
  }
  if (action.type === "place" && !catalog.has(action.key)) return current;
  if (!current) {
    return action.type === "place" ? { waves: [[action.key]], row: 0, slot: 0 } : current;
  }
  const { row, slot } = current;
  if (action.type === "focus") {
    return current.waves[action.row]?.[action.slot] === undefined ? current :
      { ...current, row: action.row, slot: action.slot };
  }
  // Keep each temporary level attached to its occurrence through every move,
  // clone and removal. Blank means inherit, including after a default edit.
  const cells = current.waves.map((wave, i) => wave.map((key, j) =>
    ({ key, level: current.levels?.[i]?.[j] ?? "" })));
  const wave = cells[row];
  const active = wave[slot];
  function result(row: number, slot: number, roster = cells): Formation {
    const levels = roster.map(wave => wave.map(cell => cell.level));
    return { waves: roster.map(wave => wave.map(cell => cell.key)), row, slot,
      ...(levels.some(wave => wave.some(Boolean)) ? {levels} : {}) };
  }
  switch (action.type) {
    case "place":
      wave[slot] = {...active, key: action.key};
      return result(row, slot);
    case "slot-level":
      wave[slot] = {...active, level: action.text};
      return result(row, slot);
    case "clear-levels":
      return {waves: current.waves, row, slot};
    case "add-slot":
      if (wave.length === slotLimit) return current;
      wave.push(active);
      return result(row, wave.length - 1);
    case "remove-slot":
      if (wave.length === 1) return current;
      wave.splice(slot, 1);
      return result(row, Math.min(slot, wave.length - 1));
    case "new-wave":
    case "duplicate":
      if (cells.length === waveLimit) return current;
      cells.splice(row + 1, 0, action.type === "new-wave" ? [active] : [...wave]);
      return result(row + 1, 0);
    case "remove-wave":
      if (cells.length === 1) return current;
      cells.splice(row, 1);
      return result(Math.min(row, cells.length - 1), 0);
    case "earlier":
    case "later": {
      const next = row + (action.type === "earlier" ? -1 : 1);
      if (!cells[next]) return current;
      [cells[row], cells[next]] = [cells[next], wave];
      return result(next, slot);
    }
    case "fill":
      return result(0, 0, Array.from({length: waveLimit}, () => Array.from({length:slotLimit}, () => active)));
    case "duel":
      return result(0, 0, [[active]]);
    default: {
      const unexpected: never = action;
      return unexpected;
    }
  }
}

// These PC 3.1.1.0 keys were matched to live actors. Names alone also
// match other variants. Keep the full catalog and every explicit selection.
export const testedBosses = {
  shuten: 0xb68fa,
  yoshinobu: 0x41a50,
} as const;
export const transientShuten = 0x65c66;

export function bossPreset(
  draft: ChallengeDraft, boss: keyof typeof testedBosses, catalog: Catalog,
): ChallengeDraft {
  const key = testedBosses[boss];
  if (draft.kind !== "challenge" || !scopes[draft.scope].changeWaves ||
      catalog.get(key)?.source !== "高手") return draft;
  const single = compose(undefined, {type:"place", key}, catalog);
  if (!single) return draft;
  if (boss === "shuten") return {...draft, formation:single};
  // Reuse first-wave spawn points with the tested one-second stagger.
  return {...draft, formation:compose(single, {type:"fill"}, catalog), spawnInterval:60};
}

// Draft-only shuffle. The ordered result is visible before applying and has
// no relationship to either the seed search stream or the game's RNG.
export function randomLineup(keys: number[], escalating: boolean, random = Math.random) {
  if (!keys.length) return [];
  let bag: number[] = [];
  return Array.from({length: waveLimit}, (_, row) =>
    Array.from({length: escalating ? row + 1 : slotLimit}, () => {
      if (!bag.length) bag = keys.slice();
      const index = Math.floor(random() * bag.length);
      return bag.splice(index, 1)[0];
    }));
}

export function enemyLabels(catalog: Catalog, locale: GameLanguage) {
  const counts = new Map<string, number>();
  const labels = new Map<number, string>();
  const seen = new Map<string, number>();
  const identity = (enemy: EncounterEnemy) => enemy.source + "/" + enemy.names[locale];
  for (const enemy of catalog.values()) {
    const id = identity(enemy);
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  for (const enemy of catalog.values()) {
    const id = identity(enemy);
    const variant = (seen.get(id) ?? 0) + 1;
    seen.set(id, variant);
    labels.set(enemy.key, enemy.names[locale] + ((counts.get(id) ?? 0) > 1 ? " · " + variant : ""));
  }
  return labels;
}

export function validLevel(value: string) {
  return /^[0-9]+$/.test(value) && Number(value) >= challengeLevels.minimum && Number(value) <= challengeLevels.maximum;
}

export function validEnemyLevel(value: string) {
  return value === "" || (/^[0-9]+$/.test(value) &&
    Number(value) >= enemyLevels.minimum && Number(value) <= enemyLevels.maximum);
}

export function combatLevel(draft: ChallengeDraft, row: number, slot: number) {
  return draft.formation?.levels?.[row]?.[slot] || draft.enemyLevel;
}

// Below 750 the worker resolves the installed curve. No UI approximation.
export function growthInput(value: string, growth: Growth): number | undefined {
  if (!validEnemyLevel(value) || Number(value) < 750) return undefined;
  const raw = Number(value) + rankOffset;
  return growth === "full" ? raw : raw & 0xffff;
}

export function hasHighLevel(draft: ChallengeDraft) {
  return draft.formation?.waves.some((wave, i) => wave.some((_, j) => {
    const text = combatLevel(draft, i, j);
    return validEnemyLevel(text) && Number(text) > lastUnwrapped;
  })) ?? false;
}

export function encounterRequest(
  draft: ChallengeDraft, revision: number | undefined, playthrough: number, catalog: Catalog,
): CustomEncounter | undefined {
  if (draft.kind === "standard") return undefined;
  if (revision !== 1 && revision !== 2 || !catalog.size)
    throw Error("SCROLL_ENCOUNTER_UNSUPPORTED");
  const difficulty = playthrough === 5 ? 4 : playthrough;
  if (difficulty !== 1 && difficulty !== 2 && difficulty !== 3 && difficulty !== 4)
    throw Error("SCROLL_ENCOUNTER_INVALID");
  const {changeWaves,changeLevel} = scopes[draft.scope];
  const level = Number(draft.level);
  if (changeLevel && !validLevel(draft.level)) throw Error("SCROLL_ENCOUNTER_INVALID");
  if (!changeWaves) {
    if (!changeLevel) throw Error("SCROLL_ENCOUNTER_INVALID");
    return {version: 1, revision, difficulty, recommended_level: level};
  }
  const waves = draft.formation?.waves;
  if (!waves || !validWaves(waves, catalog) || !intervals.includes(draft.spawnInterval)) throw Error("SCROLL_ENCOUNTER_INVALID");
  const levels = draft.formation?.levels;
  if (!validEnemyLevel(draft.enemyLevel) || !schema.properties.growth.enum.includes(draft.growth) ||
      (levels && (levels.length !== waves.length || levels.some((w,i) =>
        w.length !== waves[i].length || !w.every(validEnemyLevel))))) throw Error("SCROLL_ENCOUNTER_INVALID");
  const resolved = waves.flatMap((wave, i) => wave.map((_, j) => {
    const text = combatLevel(draft, i, j);
    return text === "" ? null : Number(text);
  }));
  return {version: 1, revision, difficulty, waves: waves.map(wave => [...wave]),
    ...(draft.spawnInterval ? {spawn_interval: draft.spawnInterval} : {}),
    ...(draft.skipWait ? {skip_wait: true} : {}),
    ...(resolved.some(n => n !== null) ? {enemy_levels: resolved} : {}),
    ...(draft.growth === "full" && hasHighLevel(draft) ? {growth: draft.growth} : {}),
    ...(draft.allWraith ? {all_wraith: true} : {}),
    ...(changeLevel ? {recommended_level: level} : {})};
}

// Both inline and completed job results must be conclusive. A completed job
// can still carry an unknown override if its counter was unreadable.
export function confirmedOverride(result: unknown): "stopped" | "armed_no_hit" | "applied_hit" {
  if (result && typeof result === "object" &&
      "error" in result && result.error === null &&
      "pending_remote_calls" in result && result.pending_remote_calls === 0 &&
      "override_state" in result) {
    switch (result.override_state) {
      case "stopped":
        if ("safe_to_shutdown" in result && result.safe_to_shutdown === true) return "stopped";
        break;
      case "armed_no_hit":
      case "applied_hit":
        return result.override_state;
    }
  }
  throw Error("请先停止临时修改，确认游戏状态后再试。");
}
