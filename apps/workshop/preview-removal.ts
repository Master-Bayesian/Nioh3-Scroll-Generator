import type { Sample } from "./model";

type Preview = Pick<Sample, "seed" | "rarity">;
export const previewKey = ({ seed, rarity }: Preview): string => seed + ":" + rarity;

/**
 * Drop previews and keep the player's place: the viewed card stays in front if
 * it is kept. Otherwise the next kept card takes over, or the last one at the end.
 */
export function removePreviews<T extends Preview>(results: readonly T[], index: number, removed: ReadonlySet<string>) {
  const keep = (sample: T) => !removed.has(previewKey(sample));
  const kept = results.filter(keep);
  return { results: kept, index: Math.max(0, Math.min(kept.length - 1, results.slice(0, index).filter(keep).length)) };
}
