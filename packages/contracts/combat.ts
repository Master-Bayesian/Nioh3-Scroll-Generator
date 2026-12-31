// Read-only PC 3.1.1.0 comparisons, bound to a single active loadout snapshot.
export type Attack = {kind:"series"; start:number} | {kind:"direct"; action:number; contact:number};
export type LoadCapMode = "no_overload" | "agility_b" | "agility_a" | "unlimited";
export type ToughnessCapMode = "unlimited" | "grade_b" | "grade_a" | "grade_aa";
export type LockedSetSpec = {marker:number; pieces:number; plus:boolean};
export type CombatStance = "high" | "mid" | "low";
export type CombatPlayerHp = "full" | "normal" | "critical";
export type CombatLocale = "zh-CN" | "en-US" | "ja-JP";
export type CombatAilments = {
  scorched: boolean;
  saturated: boolean;
  electrified: boolean;
  blustered: boolean;
};
export type CombatScenario = {
  defense: number;
  stance: CombatStance;
  player_hp: CombatPlayerHp;
  target_full_hp: boolean;
  low_ki: boolean;
  ailments: CombatAilments;
  death_dancer: number;
  rock_solid: number;
  arts_proficiency: boolean;
  arts_history: number;
  rear_hit: boolean;
  extra_positive: number;
  empowered_onmyo: boolean;
  empowered_summoning: boolean;
  summon_slot: number | null;
  faint_infernal_glow: boolean;
};
export type ComparisonRequest = {
  mode:"search"; family:number; attack:Attack; prior:number;
  freeze_cores:boolean; different_cores:boolean; keep_worn:boolean;
  cap:number|null; weapon:number|null;
  include_storage:boolean; load_cap:LoadCapMode; toughness_cap:ToughnessCapMode;
  locked_sets:LockedSetSpec[]; scenario:CombatScenario;
};
export type MenuRequest = {mode:"menu"; locale?:CombatLocale; include_storage?:boolean};
export type CombatRequest = MenuRequest | ComparisonRequest;
export type CombatItem = {
  row:number; position:number; item:number; level:number; plus:number;
  marker:number; upgraded:boolean; reducer:boolean; storage:boolean;
};
export type Move = {
  index:number; name:string;
  kind:"skill"|"variant"|"hell"|"heavy"|"quick"|"other"; enabled:boolean; air:boolean;
  hits:{ordinal:number; frame:number; unarmed:boolean}[];
};
export type CombatRoute = {start:number; action:number; paid:boolean; enabled:boolean; templates:number};
export type WeaponClass = {family:number; routes:CombatRoute[]; style:0|1; weapons:CombatItem[]; actions:Move[]};
export type CombatSetTierOption = {pieces:number; plus:boolean};
export type CombatSetOption = {
  marker:number; max_pieces:number; max_plus:number; tiers:CombatSetTierOption[];
};
export type CombatMenu = {
  kind:"menu"; held:number; scrolls:number; stored:number; include_storage:boolean;
  admitted:number; excluded:number; ambiguous:number; stale_worn:number; summon_sources:(number | null)[]; tails:number; other:number;
  water:boolean; upgrade:boolean; versatile_skill:boolean;
  shura_attack:number; shura_defense:number;
  clan_bonuses:[number,number];
  unarmed_level:number; unarmed_upgrade:number; unarmed_base:number;
  arts_secret:boolean; mystic_arts:number;
  active:(number|null)[]; families:WeaponClass[];
  sets:[CombatSetOption[], CombatSetOption[]];
};
export type Metrics = {first:number; six:number; hits:number; window:number; total:number};
export type SetTier = {count:number; plus:boolean; group:number; without:Metrics|null};
export type CombatSet = {
  marker:number; count:number; plus:number; foreign:boolean; reduced:boolean;
  positions:number[]; tiers:SetTier[];
};
export type CombatRecipe = Metrics & {
  gear:(CombatItem|null)[]; sets:CombatSet[]; reduction:boolean; without_reduction:Metrics|null;
  hp:number; ki:number; attack:number; defense:number; agility:number;
  toughness:number; toughness_grade:number; weight:number; capacity:number;
  hand:0|1; changes:number; versatile:boolean; core:number; ending:number;
  phases:{phase:number; before:number; cost:number; after:number; contacts?:number; ticks?:number; carry?:number}[];
  split:[number,number,number][];
};
export type Objective = "window"|"opening"|"duration";
export type Leaders = {
  goal:Objective; best:number; minimal:number;
  same_sets:number|null; same_gear:number|null; same_cores:number|null;
};
export type CombatReport = {
  kind:"result"; route:number|null; family:number; hand:0|1; style:0|1; changed_weapon:boolean;
  defense:number; prior:number; load_cap:LoadCapMode; toughness_cap:ToughnessCapMode;
  locked_sets:LockedSetSpec[]; base_feasible:boolean;
  include_storage:boolean; scenario:CombatScenario;
  base:number; goals:Leaders[]; recipes:CombatRecipe[];
  coverage:"exact"|"restricted"; volume:string; action:number|null; contact:number|null;
  proof:{method:"mask_dp_v1";scored:string;equivalent:string;dominated:string;pruned:string;
    infeasible:string;diagrams:number;nodes:number;branches:string}; slots:number[];
};
export type CombatReply = CombatMenu | CombatReport;
