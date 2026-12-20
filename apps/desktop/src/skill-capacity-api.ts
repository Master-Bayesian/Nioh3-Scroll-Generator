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

export interface SkillCapacityResult {
  skill_capacity: {
    dlc2: boolean;
    summary: {category: SkillCategory; base: number; added: number; total: number;
      notes_held: number; scrolls_held: number; explained_note_units: number; gap_notes: number}[];
    regions: {id: number; name: string; era: string; score: number; level: number; tier_claimed: number;
      rewards: {tier: number; reward: SkillReward; claimed: boolean}[]}[];
    shops: (Omit<SkillReward, 'count'> & {
      id: string; group: number; price: number; bought: number; remaining: number | null;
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
