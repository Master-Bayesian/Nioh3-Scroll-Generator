import type { SaveSessionState } from "../desktop/src/save-session";
import type { Query } from "./model";

export type DefaultOwner =
  { kind: "waiting" | "manual" | "restored" } | { kind: "following"; selectionEpoch: number };
export type Preset = Pick<Query, "ng" | "rarity" | "level" | "calamityExtra">;
type Evidence = { highest?: unknown; generation?: unknown; summary?: unknown };
const journey = (n: unknown): n is number => typeof n === "number" && Number.isInteger(n) && n >= 1 && n <= 5;
export function played(value: unknown) {
  const g = value as { difficulty?: unknown; difficulties?: { difficulty: number; progress: number[] }[] };
  if (!journey(g?.difficulty)) return;
  let highest = g.difficulty;
  if (g.difficulties === undefined) return highest;
  if (!Array.isArray(g.difficulties)) return;
  for (const row of g.difficulties) {
    if (
      !journey(row?.difficulty) ||
      !Array.isArray(row.progress) ||
      row.progress.length !== 4 ||
      !row.progress.every((n) => Number.isInteger(n) && n >= 0 && n <= 0xffffffff) ||
      Math.max(...row.progress.slice(0, 3)) !== row.progress[3]
    )
      return;
    if (row.progress[3] > 0) highest = Math.max(highest, row.difficulty);
  }
  return highest;
}

let character: { source_sha256: string; save_id: string; generation?: unknown } | undefined;
export function rememberGeneration(value: NonNullable<typeof character>) {
  character = { save_id: value.save_id, source_sha256: value.source_sha256, generation: value.generation };
}
export function settled(state: SaveSessionState | null) {
  if (!state?.selected || state.busy || state.plan || state.uncertainOperationId) return;
  if (state.error) {
    if (!state.inventory && state.failedSelectionEpoch !== undefined && state.failedSelectionEpoch === state.selectionEpoch)
      return { epoch: state.failedSelectionEpoch, evidence: {} as Evidence, unreadable: true };
    return;
  }
  const { inventory: i, selected: s } = state;
  if (!i || !i.snapshot_id || i.save_id !== s.save_id || !/^[0-9a-f]{64}$/i.test(i.source_sha256)) return;
  return {
    epoch: state.selectionEpoch ?? 0,
    evidence: {
      highest: (i as typeof i & { highest_played?: unknown }).highest_played,
      generation:
        character?.save_id === i.save_id && character.source_sha256 === i.source_sha256
          ? character.generation
          : undefined,
      summary: state.summaryStale ? undefined : s.summary?.playthrough,
    },
  };
}
export function resolveDefaults(version: 2 | 3, evidence: Evidence, catalog: (p: Preset) => boolean) {
  const ng = [evidence.highest, played(evidence.generation), evidence.summary].find(journey);
  const fallback: Preset =
    version === 3 ? { ng: 3, rarity: 4, level: 200, calamityExtra: false } : { ng: 3, rarity: 4, level: 180 };
  if (ng && (version === 3 || ng < 3)) {
    const preset = {
      ng,
      rarity: ng <= 3 ? 3 : 4,
      level: [0, 150, 160, 170, 190, 200][ng],
      ...(version === 3 ? { calamityExtra: false } : {}),
    };
    if (catalog(preset)) return preset;
  }
  return catalog(fallback) ? fallback : undefined;
}
export function shouldFollow(owner: DefaultOwner, epoch: number, desktop = true) {
  return desktop && (owner.kind === "waiting" || (owner.kind === "following" && epoch > owner.selectionEpoch));
}
export function losesFilters(a: Query, b: Query) {
  return (
    (["effects", "graces", "enemies", "rules", "terrains"] as const).some(
      (key) => a[key].length !== b[key].length,
    ) ||
    a.unrestricted !== b.unrestricted ||
    a.enemyVariant !== b.enemyVariant ||
    JSON.stringify(a.enemies) !== JSON.stringify(b.enemies)
  );
}
