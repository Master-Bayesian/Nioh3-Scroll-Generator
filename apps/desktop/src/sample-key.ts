import type { InstalledFields } from './worker-client';

export function favoriteProfile(sample: InstalledFields) {
  const mask = sample.mode_mask ?? 1;
  return (sample.revision === 1 ? ':r1' : '') + (mask === 1 ? '' : ':m' + mask)
    + (sample.calamity_extra || mask === 4 ? ':extra' : '');
}
export function sampleKey(sample: InstalledFields & {seed: string; rarity: number; playthrough?: number; level?: number}) {
  return [sample.playthrough ?? 3, sample.rarity, sample.level ?? 180, sample.seed].join(':') + favoriteProfile(sample);
}
