export type SkillCategory = 'common' | 'samurai' | 'ninja';
export type SkillItemKind = 'scroll' | 'note';
export type SkillReward = {category: SkillCategory; item_type: SkillItemKind; count: number};
export type SkillPoint = SkillReward & {
  object_id: number; era: string; kind: string; x: number; z: number;
  opened: boolean; strict_confirmed: boolean; flag_present: boolean | null; ng_states: number[] | null;
};
type MarkerCoordinates = {icon_id: number; x: number; z: number};
export type SkillMarkerStatus = {
  eras: number[]; uncertain: boolean;
  markers: (MarkerCoordinates & {era: number; owned: boolean})[];
};
export type SkillMarkerOutcome = 'placed' | 'already_present' | 'cleared' | 'not_owned';
export type SkillMarkerCommand = {action: 'inspect'} | {action: 'place' | 'clear'; object_id: number};

export type SaveCollections = {
  older_save: boolean;
  wraiths: {key: number; defeated: boolean; counts: number[]}[];
  books: {key: number; state: 'learned' | 'unread' | 'missing'}[];
  texts: {key: number; unlocked: boolean}[];
};

export interface SkillCapacityResult {
  source_sha256: string;
  /** Null when the save does not hold every collection table in a known form. */
  collections: SaveCollections | null;
  skill_capacity: {
    dlc2: boolean;
    summary: {category: SkillCategory; base: number; added: number; total: number;
      notes_held: number; scrolls_held: number; explained_note_units: number; gap_notes: number}[];
    regions: {id: number; name: string; era: string; score: number; level: number; tier_claimed: number;
      rewards: {tier: number; reward: SkillReward; claimed: boolean}[]}[];
    shops: (Omit<SkillReward, 'count'> & {
      id: string; shop_key?: number; group: number; price: number; bought: number; remaining: number | null;
      era?: string | null; region?: string | null; unpurchasable_bug?: boolean;
    })[];
    map_points: SkillPoint[];
    missions: {id: number; name: string; era: string;
      slots: {playthrough: number; cleared: boolean; items: SkillReward[]}[]}[];
    enemies: {id: number; defeated: boolean | null; in_auxiliary_table: boolean; items: SkillReward[]}[];
    markers: (MarkerCoordinates & {group_value: number; slot_index: number})[];
  };
  map_calibration: {
    eras: Record<string, {width: number; height: number; fit: {x0: number; z0: number; s: number}}>;
    regions: {id: number; name: string; era: string; cx: number; cz: number;
      min_x: number; max_x: number; min_z: number; max_z: number}[];
  };
}

const markerIcons: Record<SkillCategory, Record<SkillItemKind, number>> = {
  common: {scroll: 21655, note: 40480},
  samurai: {scroll: 20367, note: 25196},
  ninja: {scroll: 22988, note: 31364},
};

export function skillMapPoints(points: SkillPoint[], name: string, era: number, live?: SkillMarkerStatus) {
  const eraPoints = points.filter(point => point.era === name);
  const owned = new Map<number, SkillPoint>();
  for (const marker of live?.markers ?? []) {
    if (!marker.owned || marker.era !== era) continue;
    const point = eraPoints.find(point => marker.icon_id === markerIcons[point.category][point.item_type] &&
      marker.x === Math.round(point.x) && marker.z === Math.round(point.z));
    if (point) owned.set(point.object_id, point);
  }
  return {missing: eraPoints.filter(point => !point.opened), owned};
}
