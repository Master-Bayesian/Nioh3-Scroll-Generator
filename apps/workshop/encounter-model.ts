import schema from "../../packages/contracts/scroll-encounter.v1.schema.json";
import type { CustomEncounter } from "../desktop/src/operations-api";
import type { EncounterEnemy, GameLanguage } from "../tauri/pc30001-data";

export const intervals = schema.properties.spawn_interval.enum;
export const waveLimit = schema.properties.waves.maxItems;
export const slotLimit = schema.properties.waves.items.maxItems;
export const challengeLevels = schema.properties.recommended_level;

export type Formation = {
  waves: number[][];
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
    kind: "standard", formation, scope: "waves", allWraith: false, spawnInterval: intervals[0], skipWait: false,
    level: String(challengeLevels.minimum + 1),
  };
}

export type FormationAction =
  | { type: "focus"; row: number; slot: number }
  | { type: "place"; key: number }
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
  const waves = current.waves.map(wave => [...wave]);
  const wave = waves[row];
  const active = wave[slot];
  switch (action.type) {
    case "focus":
      return waves[action.row]?.[action.slot] === undefined ? current :
        { waves: current.waves, row: action.row, slot: action.slot };
    case "place":
      wave[slot] = action.key;
      return { waves, row, slot };
    case "add-slot":
      if (wave.length === slotLimit) return current;
      wave.push(active);
      return { waves, row, slot: wave.length - 1 };
    case "remove-slot":
      if (wave.length === 1) return current;
      wave.splice(slot, 1);
      return { waves, row, slot: Math.min(slot, wave.length - 1) };
    case "new-wave":
    case "duplicate":
      if (waves.length === waveLimit) return current;
      waves.splice(row + 1, 0, action.type === "new-wave" ? [active] : [...wave]);
      return { waves, row: row + 1, slot: 0 };
    case "remove-wave":
      if (waves.length === 1) return current;
      waves.splice(row, 1);
      return { waves, row: Math.min(row, waves.length - 1), slot: 0 };
    case "earlier":
    case "later": {
      const next = row + (action.type === "earlier" ? -1 : 1);
      if (!waves[next]) return current;
      [waves[row], waves[next]] = [waves[next], wave];
      return { waves, row: next, slot };
    }
    case "fill":
      return { waves: Array.from({length: waveLimit}, () => Array<number>(slotLimit).fill(active)), row: 0, slot: 0 };
    case "duel":
      return { waves: [[active]], row: 0, slot: 0 };
    default: {
      const unexpected: never = action;
      return unexpected;
    }
  }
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
  return {version: 1, revision, difficulty, waves: waves.map(wave => [...wave]),
    ...(draft.spawnInterval ? {spawn_interval: draft.spawnInterval} : {}),
    ...(draft.skipWait ? {skip_wait: true} : {}),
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
