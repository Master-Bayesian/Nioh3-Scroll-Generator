/** PC 3.0.2.0 / 3.1.1.0 extension. Only LoadoutV1 may cross the sharing boundary. */
import type { SavePlan } from "./protected-responses";
import type { CombatReply, CombatRequest } from "./combat";

export type Identity64 = string;
type Digit = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
export type LocalId = `r0${Digit}` | `r${1 | 2}${Digit | 0}` | "r30";
export type Family = "equipment" | "scroll";
export type Selection = { kind: "active" } | { kind: "preset"; index: number };
export type Coverage = "partial_inventory" | "opaque_configuration" | "unavailable_shortcuts" | "shortcut_counts_unavailable" | "unverified_history" | "reserved_data";
export type LoadoutExclusion =
  | "reserved"
  | "ineligible"
  | "other_family"
  | "unverified_coverage"
  | "capacity_full"
  | "scroll_modified_from_drop"
  | "scroll_preview_failed"
  | "scroll_install_mismatch"
  | "equipment_builder_rejected"
  | "equipment_equivalence_mismatch"
  | "unsupported_item";
export type Binding = "same_source_identity" | "equivalent_local_recipe" | "ambiguous" | "storage_only" | "missing" | "unverified_coverage" | "unsupported";
/** Evidence for the resolved item or proposed addition, independent of eligibility. */
export type LoadoutLegality = "verified_native" | "verified_rules" | "unknown_legality" | "illegal_modded";
/** Ordered and unique, up to eight. The last two codes are informational. */
export type LoadoutLegalityReason =
  | "scroll_reroll_impossible"
  | "scroll_reroll_unexhausted"
  | "scroll_effect_pool_invalid"
  | "scroll_conflict_group"
  | "scroll_value_out_of_range"
  | "scroll_fixed_slot_mismatch"
  | "scroll_field_out_of_range"
  | "scroll_legality_unverifiable"
  | "equipment_hell_ineligible"
  | "equipment_hell_skill_invalid"
  | "equipment_enhanced_skill_invalid"
  | "equipment_set_bonus_plus_invalid"
  | "equipment_rarity_slot_invalid"
  | "equipment_field_out_of_range"
  | "equipment_effect_illegal"
  | "equipment_unverified_route"
  | "markers_repaired"
  | "local_unpurified_skipped";
type Audit = "modded" | "replayed" | "unverified" | "natural" | "unnatural" | "unknown";
type Seven<T> = [T, T, T, T, T, T, T];
type Eight<T> = [...Seven<T>, T];
type Pair = [number, number];
type Character = { level: number; attributes: Seven<number> };
type Shortcut = { item_id: number | null; count: number | null };
type Position<C extends number> = { code: C; ref: LocalId | null };
type Style<S extends string> = {
  style: S;
  guardian_id: number;
  positions: [
    Position<0>, Position<1>, Position<13>, Position<4>, Position<5>, Position<6>,
    Position<7>, Position<8>, Position<9>, Position<10>, Position<15>
  ];
  shortcuts: [...Eight<Shortcut>, ...Eight<Shortcut>];
};
type Core<S extends number> = { slot: S; polarity: S extends 0 | 1 ? "yang" : "yin"; ref: LocalId | null };
type Effect = {
  effect_id: number; value: number; group: number; roll: number;
  category: number; role: 0 | 1 | 2 | 3;
  fixed: boolean; star: boolean; skill: boolean; familiarity: boolean;
};
type Common = { level: number; rarity: number; seed: number };
type Equipment = Common & {
  appearance_id: number; quantity: number; level_before_forge: number;
  plus: number; familiarity: number; hell: boolean; hell_skill: number;
  enhanced_skill: number; set_bonus_plus: boolean;
};
type Scroll = Common & {
  revision: number; playthrough: number | null; recommended_level: number;
  completion_salt: number; transfer_count: number; attempts: number;
  finished: boolean; mirror_rarity: number;
};
export type RecordV1 = {
  ref: LocalId; item_id: number; effects: Seven<Effect | null>; coverage: Coverage[];
  audit: { status: "unverified"; evidence_kind: "snapshot"; reason_codes: ["local_audit_required"] };
} & ({ kind: "equipment" | "soul_core"; fields: Equipment } | { kind: "scroll"; fields: Scroll });

export type LoadoutBuild = "3.0.2.0" | "3.1.1.0";

export type LoadoutV1 = {
  schema: "nioh3-loadout/v1"; game: "Nioh3"; build: LoadoutBuild;
  origin: "active" | "shrine"; coverage: Coverage[]; character: Character;
  styles: [Style<"samurai">, Style<"ninja">];
  cores: [Core<0>, Core<1>, Core<2>, Core<3>, Core<4>, Core<5>, Core<6>, Core<7>];
  records: RecordV1[];
  configuration: {
    bindings: number[]; controls: Pair[]; skills: [number, number, number][];
    prestige: Pair[]; allocations: number[]; benefits: Pair[];
  };
};

export type LoadoutCapability =
  | "inspect"
  | "export"
  | "review"
  | "prepare_items"
  | "prepare_preset"
  | "prepare_equip"
  | "prepare_equip_with_cores";
export type LoadoutEquipScope = "equipment_and_scrolls" | "equipment_scrolls_and_cores";
export type LoadoutPresetBlocker =
  | "coverage_incomplete"
  | "ambiguous_matches"
  | "missing_items"
  | "ineligible_items"
  | "storehouse_capacity"
  | "no_empty_preset_slot"
  | "empty_loadout"
  | "unsupported_feature";
export type LoadoutEquipBlocker =
  | "coverage_incomplete"
  | "ambiguous_matches"
  | "missing_items"
  | "ineligible_items"
  | "items_in_storage"
  | "equip_incompatible"
  | "no_changes"
  | "unsupported_feature";
export type LoadoutCoreEquipBlocker =
  | LoadoutEquipBlocker
  | "unsupported_revision"
  | "unsupported_tables"
  | "malformed_layout"
  | "duplicate_identity"
  | "unpurified_core"
  | "invalid_core"
  | "insufficient_magic"
  | "zero_output"
  | "unknown_passive_state"
  | "contested_cap"
  | "seen_capacity_full"
  | "serial_conflict"
  | "serial_overflow"
  | "stale_review";
export type LoadoutWriteReadiness = {
  empty_preset_slots: number[];
  occupied_positions_count: number;
  resolved_held_count: number;
  resolved_storage_count: number;
  resolved_scroll_count: number;
  already_locked_count: number;
  to_lock_count: number;
  preset_ready: boolean;
  preset_blockers: LoadoutPresetBlocker[];
  equip_ready: boolean;
  equip_blockers: LoadoutEquipBlocker[];
  equip_all_ready: boolean;
  equip_all_blockers: LoadoutCoreEquipBlocker[];
};
export type LoadoutPresetPreview = {
  preset_index: number;
  preset_name: string;
  positions_written: number;
  distinct_items: number;
  held_items: number;
  storage_items: number;
  scroll_items: number;
  items_newly_locked: number;
  items_already_locked: number;
  profile_source: "target_save";
};
export type LoadoutPresetPlan = Omit<SavePlan, "kind" | "preview"> & {
  kind: "edit";
  preview: { loadout_preset: LoadoutPresetPreview };
};
type LoadoutEquipCounts = {
  positions_written: number;
  equipment_changed: number;
  scrolls_changed: number;
  hell_bindings_updated: number;
  active_melee_clamped: boolean;
};
export type LoadoutEquipPreview = LoadoutEquipCounts & (
  | { soul_cores_untouched: true }
  | {
      soul_cores_untouched: false;
      soul_cores_changed: number;
      prepared_onmyo_written: number;
      serials_consumed: number;
      seen_items_updated: number;
    }
);
export type LoadoutEquipPlan = Omit<SavePlan, "kind" | "preview"> & {
  kind: "edit";
  preview: { loadout_equip: LoadoutEquipPreview };
};

type Header = { index: number; occupied: boolean; level: number; name: string | null; utc_seconds: string };
export type LoadoutIndex = {
  snapshot_ref: string; build: LoadoutBuild; active: Character; coverage: Coverage[];
  presets: [...Eight<Header>, ...Eight<Header>, Header, Header, Header, Header];
} & (
  | { source_kind: "save"; source_sha256: string; capabilities: LoadoutCapability[] }
  | {
      source_kind: "runtime";
      source_sha256: null;
      // Callers may query the full vocabulary without advertising a save-only operation.
      capabilities: Exclude<LoadoutCapability, "prepare_equip" | "prepare_equip_with_cores">[] & Pick<LoadoutCapability[], "includes">;
    }
);
export type WaterItem = {
  item: number; mask: number; level: number; plus: number; enhanced: boolean;
  lines: { id: number; group: number; value: number }[];
};
export type WaterWitness = {
  picks: (number | null)[]; bonus: number; factor_bits: number;
};
export type WaterReport = {
  covered: string; evaluated: number; extensions: number; peak: number;
  hands: { weapon: number; count: string; goals: [WaterWitness, WaterWitness, WaterWitness] }[];
};
export type WaterSearch =
  | { mode: "complete"; report: WaterReport }
  | { mode: "bounded" }
  | { mode: "no_dual" };
export type OmittedEffectLines = {
  count:number;
  tails:number;
  worn:{
    positions:number[];
    line:number;
    reason:"zero_tail" | "wide_id" | "unknown_id" | "value_range";
  }[];
};

export type WaterPool = {
  native?: WaterSearch;
  read_notice?: { physical: number; excluded: number; ignored?: OmittedEffectLines };
  held: number; scrolls: number; current: (number | null)[]; rows: WaterItem[];
};
export type LoadoutDetail = Pick<LoadoutV1, "styles" | "cores" | "coverage"> & {
  selection: Selection;
  water?: WaterPool;
  combat?: CombatReply;
  summary: { character: Character; default_branch_skills: number | null; prestige_cost: number | null };
  bindings: { ref: LocalId; status: Binding; drift: boolean }[];
  audits: { ref: LocalId; status: Audit }[];
  package: LoadoutV1;
};
export type LoadoutReview = {
  review_ref: string; expires_in_seconds: number;
  rows: { ref: LocalId; status: Binding; exclusion: LoadoutExclusion | null; eligible: Family | null; choices: string[]; audit: Audit; legality: LoadoutLegality; legality_reasons: LoadoutLegalityReason[]; markers_repaired?: boolean;
    /** An owned core that gives the same Yin talisman and is used instead of adding a copy. */
    talisman_core?: { item_id: number; level: number; plus: number } }[];
  counts: { matched: number; missing: number; storage: number; ambiguous: number; eligible: number };
  blocked: boolean; unsupported: LocalId[]; unchanged: LocalId[]; eligible_families: Family[];
  write_readiness: LoadoutWriteReadiness;
};
type Save = { save_id: string };
type Target = Save & { source_sha256: string };
type Detail = { snapshot_ref: string; selection: Selection };
export type LoadoutParams = {
  "save.loadout_index": Save;
  "runtime.loadout_index": Record<string, never>;
  "save.loadout_detail": Save & Detail & { water?: true; combat?: CombatRequest };
  "runtime.loadout_detail": Detail;
  // Keep original JSON text for duplicate-key and byte-limit checks in the worker.
  "save.loadout_review": Target & { package: string; scope: Family | "all"; choices: { ref: LocalId; choice_ref: string }[] };
  "save.prepare_loadout_items": Target & { review_ref: string; family: Family; selected_refs: LocalId[] };
  "save.prepare_loadout_preset": Target & {
    review_ref: string;
    preset_index: number;
    preset_name: string;
    lock_referenced_items: true;
  };
  "save.prepare_loadout_equip": Target & {
    review_ref: string;
    equip_scope?: LoadoutEquipScope;
  };
};
export type LoadoutMethod = keyof LoadoutParams;
export type LoadoutRequest = {
  [M in LoadoutMethod]: { protocol: 1; id: string; method: M; params: LoadoutParams[M] }
}[LoadoutMethod];
type Preparation<K extends "edit" | "install_many", F extends Family> =
  Omit<SavePlan, "kind" | "preview"> & {
    kind: K;
    preview: { loadout: { family: F; selected_refs: LocalId[]; count: number } };
  };
export type LoadoutResults = {
  "save.loadout_index": { loadout_index: LoadoutIndex };
  "runtime.loadout_index": { loadout_index: LoadoutIndex };
  "save.loadout_detail": { loadout_detail: LoadoutDetail };
  "runtime.loadout_detail": { loadout_detail: LoadoutDetail };
  "save.loadout_review": { loadout_review: LoadoutReview };
  "save.prepare_loadout_items": Preparation<"edit", "equipment"> | Preparation<"install_many", "scroll">;
  "save.prepare_loadout_preset": LoadoutPresetPlan;
  "save.prepare_loadout_equip": LoadoutEquipPlan;
};
