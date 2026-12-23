import type { EquipmentRules, EffectValues } from "./protected-responses";

export type ReadRole = "save" | "runtime";
export type SlotRequest = {
  index: number;
  effect_id: number;
  original_id: number | null;
  original_applied: boolean;
};
export interface SelectionRequest {
  item_id: number;
  rarity: number;
  level: number;
  hell: boolean;
  mode_mask: 1 | 2 | 4;
  adding: boolean;
  familiarity: number;
  slots: SlotRequest[];
}

export interface EquipmentDefinitions {
  definitions_revision: string;
  definition_ids: { supported: number[]; fixed_zero: number[]; grace: number[]; set: number[] };
  starred_effect_ids: number[];
}

export type CompactCandidate = [
  id: number,
  star: boolean,
  min: number | null,
  max: number | null,
  group: number,
  firstMask: number,
  secondMask: number,
  best: number | null,
  roll: number | null,
  skill: number | null,
];
export type Membership = Record<"random" | "skill" | "hell" | "grace", [id: number, bits: number][]>;
export type SlotOutcome = { index: number; effect_id: number; familiarity_active: boolean } & (
  { state: "ready"; entries: EffectValues } | { state: "unavailable" }
);
export interface EquipmentSelection {
  definitions_revision: string;
  familiarity_active: boolean;
  rules: EquipmentRules & { mode_mask: 1 | 2 | 4 };
  pools: Record<"random" | "skill" | "hell", CompactCandidate[]>;
  comparison: Membership;
  slots: SlotOutcome[];
}
