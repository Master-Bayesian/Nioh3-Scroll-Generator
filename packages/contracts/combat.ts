// Read-only PC 3.1.1.0 comparisons, bound to a single active loadout snapshot.
export type Attack = {kind:"series"; start:number} | {kind:"direct"; action:number; contact:number};
export type ComparisonRequest = {
  mode:"search"; family:number; attack:Attack; prior:number;
  freeze_cores:boolean; different_cores:boolean; keep_worn:boolean; cap:number|null; weapon:number|null;
};
export type CombatRequest = {mode:"menu"} | ComparisonRequest;
export type CombatItem = {
  row:number; position:number; item:number; level:number; plus:number;
  marker:number; upgraded:boolean; reducer:boolean;
};
export type Move = {
  index:number; name:string;
  kind:"skill"|"variant"|"hell"|"heavy"|"quick"|"other"; enabled:boolean; air:boolean;
  hits:{ordinal:number; frame:number; unarmed:boolean}[];
};
export type CombatRoute = {start:number; action:number; paid:boolean; enabled:boolean; templates:number};
export type WeaponClass = {family:number; routes:CombatRoute[]; style:0|1; weapons:CombatItem[]; actions:Move[]};
export type CombatMenu = {
  kind:"menu"; held:number; scrolls:number; admitted:number; excluded:number;
  ambiguous:number; tails:number; other:number; water:boolean; upgrade:boolean;
  active:(number|null)[]; families:WeaponClass[];
};
export type Metrics = {first:number; six:number; hits:number; window:number; total:number};
export type SetTier = {count:number; plus:boolean; group:number; without:Metrics|null};
export type CombatSet = {
  marker:number; count:number; plus:number; foreign:boolean; reduced:boolean;
  positions:number[]; tiers:SetTier[];
};
export type CombatRecipe = Metrics & {
  gear:(CombatItem|null)[]; sets:CombatSet[]; reduction:boolean; without_reduction:Metrics|null;
  hp:number; ki:number; attack:number; defense:number; agility:number; weight:number; capacity:number;
  hand:0|1; changes:number; versatile:boolean; core:number; ending:number;
  phases:{phase:number; before:number; cost:number; after:number; contacts?:number; ticks?:number; carry?:number}[];
  split:[number,number,number][];
};
export type Objective = "window"|"opening"|"duration";
export type Leaders = {goal:Objective; best:number; minimal:number; same_sets:number; same_gear:number; same_cores:number};
export type CombatReport = {
  kind:"result"; route:number|null; family:number; hand:0|1; style:0|1; changed_weapon:boolean;
  defense:number; prior:number; base:number; goals:Leaders[]; recipes:CombatRecipe[];
  coverage:"exact"|"restricted"; volume:string; action:number|null; contact:number|null;
  proof:{method:"mask_dp_v1";scored:string;equivalent:string;dominated:string;pruned:string;
    diagrams:number;nodes:number;branches:string}; slots:number[];
};
export type CombatReply = CombatMenu | CombatReport;
