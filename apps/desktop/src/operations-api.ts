import type {AffixJob,AffixResult,AffixOperation} from "../../../packages/contracts/equipment-affix";
import type { ProtectedParams } from './protected-client';
import type { ProtectedResponse, ProtectedJob } from '../../../packages/contracts/protected-responses';
import type { SoulCoreSearch, SoulCoreJob, SoulCoreOperation } from '../../../packages/contracts/soul-core';
import type { GraceSearch, GraceSearchJob, GraceSearchOperation } from '../../../packages/contracts/grace-seeker';
import type { ScrollRouteJob, ScrollRouteOperation, ScrollRoutePlan } from '../../../packages/contracts/scroll-route';
import type { PlayerEditorOperation, PlayerEditorResult, TitleProgressEdit, TitleProgressOperation } from "../../../packages/contracts/player-editor";

import type { LoadoutMethod, LoadoutParams, LoadoutResults } from '../../../packages/contracts/loadout';

type LoadoutOperation = { [M in LoadoutMethod]: { method: M; params: LoadoutParams[M] } }[LoadoutMethod];
type LoadoutJob = { [M in LoadoutMethod]: Omit<ProtectedJob, "kind" | "result"> & {
  kind: M; result: LoadoutResults[M] | null;
} }[LoadoutMethod];

type TitleProgressJob = Omit<ProtectedJob, "kind" | "result"> & {
  kind: Extract<TitleProgressOperation["method"], "runtime.title_progress_edit" | "runtime.title_progress_recover">;
  result: TitleProgressEdit | null;
};
export type PublicOperationJob = LoadoutJob | TitleProgressJob | AffixJob | ProtectedJob | GraceSearchJob | SoulCoreJob | ScrollRouteJob;
import type { SkillCapacityResult, SkillMarkerCommand, SkillMarkerOutcome, SkillMarkerStatus } from './skill-capacity-api';

export interface EquipmentUnlockOptions {
  include_bag: boolean;
  include_storehouse: boolean;
  exclude_equipped: boolean;
  also_remove_favorite: boolean;
}

export interface EquipmentUnlockCounts {
  bag_unequipped_locked: number;
  bag_unequipped_favorite: number;
  equipped_locked: number;
  equipped_favorite: number;
  storehouse_locked: number;
  storehouse_favorite: number;
  storehouse_verified: boolean;
}

type LiveEquipmentUnlockIdentity = {
  process_id: number;
  creation_filetime: string;
  container_sha256: string;
};

export type EquipmentUnlockPreview = EquipmentUnlockCounts & {
  storehouse_status: 'verified' | 'layout_unverified';
} & ({ source_sha256: string } | LiveEquipmentUnlockIdentity);

export type EquipmentUnlockFailureCode =
  | 'owner_check_failed'
  | 'owner_changed'
  | 'capacity_check_failed'
  | 'record_read_failed'
  | 'record_changed_before_write'
  | 'write_failed'
  | 'readback_failed'
  | 'readback_mismatch';

export type EquipmentUnlockResult =
  | { state: 'verified'; verified_unlocked: number; remaining_locked: 0 }
  | { state: 'uncertain'; verified_unlocked: number; remaining_locked: number;
      first_failed_container: 'bag' | 'storehouse'; first_failed_slot: number;
      failure_code: EquipmentUnlockFailureCode; error: string };

import type { EquipmentDefinitions, EquipmentSelection, SelectionRequest } from '../../../packages/contracts/equipment-selection';
export type ProtectedResult = LoadoutJob | LoadoutResults[LoadoutMethod] | TitleProgressJob | AffixJob | AffixResult | EquipmentSelection | EquipmentDefinitions | Extract<ProtectedResponse, { ok: true }>['result']
  | import('../../../packages/contracts/equipment-batch').BatchResult
  | SoulCoreSearch
  | SoulCoreJob
  | GraceSearch
  | GraceSearchJob
  | ScrollRoutePlan
  | ScrollRouteJob
  | PlayerEditorResult
  | SkillCapacityResult
  | { skill_markers: SkillMarkerStatus }
  | { skill_marker_outcome: SkillMarkerOutcome }
  | { equipment_unlock_preview: EquipmentUnlockPreview }
  | { equipment_unlock: EquipmentUnlockResult };

// The renderer cannot register arbitrary paths, obtain templates, or submit raw records.
export type CustomEncounter = {
  version: 1;
  revision: 1 | 2;
  difficulty: 1 | 2 | 3 | 4;
} & ({
  waves: number[][];
  enemy_levels?: (number | null)[];
  growth?: "native" | "full";
  all_wraith?: boolean;
  spawn_interval?: number;
  skip_wait?: boolean;
  recommended_level?: number;
} | { waves?: never; recommended_level: number });
export type TemporaryProfile = ProtectedParams<'runtime.start_override'>['profile'] & {
  revision?: 1 | 2;
  encounter?: CustomEncounter;
};
export type PublicOperation =
  | LoadoutOperation
  | AffixOperation
  | { method: 'save.equipment_selection' | 'runtime.equipment_selection'; params: SelectionRequest }
  | { method: 'save.equipment_definitions' | 'runtime.equipment_definitions'; params: Record<string,never> }
  | import('../../../packages/contracts/equipment-batch').BatchOperation
  | PlayerEditorOperation
  | { method: 'catalog.import_names'; params: ProtectedParams<'catalog.import_names'> }
  | {method:'runtime.count_recover';params:ProtectedParams<'runtime.count_recover'>}
  | {method:'runtime.count_execute';params:ProtectedParams<'runtime.count_execute'>}
  | {method:'runtime.count_status';params:ProtectedParams<'runtime.count_status'>}
  | { method: 'save.discover'; params: ProtectedParams<'save.discover'> }
  | { method: 'save.inventory'; params: ProtectedParams<'save.inventory'> }
  | { method: 'save.audit_scrolls'; params: ProtectedParams<'save.audit_scrolls'> }
  | { method: 'save.skill_capacity'; params: {save_id: string} }
  | { method: 'runtime.skill_capacity_markers'; params: SkillMarkerCommand }
  | { method: 'save.character'; params: ProtectedParams<'save.character'> }
  | SoulCoreOperation
  | GraceSearchOperation
  | ScrollRouteOperation
  | { method: 'save.equipment_unlock_preview'; params: { save_id: string } }
  | { method: 'save.prepare_equipment_unlock_all'; params: { save_id: string; source_sha256: string; options: EquipmentUnlockOptions } }
  | { method: 'runtime.equipment_unlock_preview'; params: Record<string, never> }
  | { method: 'runtime.equipment_unlock_all'; params: LiveEquipmentUnlockIdentity & {
      operation_id: string; save_path?: string; options: EquipmentUnlockOptions } }
  | { method: 'save.prepare_character_edit'; params: ProtectedParams<'save.prepare_character_edit'> }
  | { method: 'save.prepare_edit'; params: ProtectedParams<'save.prepare_edit'> }
  | { method: 'save.prepare_delete'; params: ProtectedParams<'save.prepare_delete'> }
  | { method: 'save.recycle_backups'; params: ProtectedParams<'save.recycle_backups'> }
  | { method: 'save.backups'; params: ProtectedParams<'save.backups'> }
  | { method: 'save.prepare_restore'; params: ProtectedParams<'save.prepare_restore'> }
  | { method: 'save.discard'; params: ProtectedParams<'save.discard'> }
  | { method: 'save.commit'; params: ProtectedParams<'save.commit'> }
  | { method: 'save.operation'; params: ProtectedParams<'save.operation'> }
  | { method: 'save.operations'; params: ProtectedParams<'save.operations'> }
  | { method: 'runtime.live_batch_execute'; params: ProtectedParams<'runtime.live_batch_execute'> }
  | { method: 'runtime.live_batch_status'; params: ProtectedParams<'runtime.live_batch_status'> }
  | { method: 'runtime.live_batch_cancel'; params: ProtectedParams<'runtime.live_batch_cancel'> }
  | { method: 'runtime.status'; params: ProtectedParams<'runtime.status'> }
  | { method: 'runtime.inventory_snapshot'; params: ProtectedParams<'runtime.inventory_snapshot'> }
  | { method: 'runtime.compatibility'; params: ProtectedParams<'runtime.compatibility'> }
  | { method: 'runtime.character_snapshot'; params: ProtectedParams<'runtime.character_snapshot'> }
  | { method: 'runtime.menu_selection'; params: ProtectedParams<'runtime.menu_selection'> }
  | { method: 'runtime.reset_live_add_lock'; params: ProtectedParams<'runtime.reset_live_add_lock'> }
  | { method: 'runtime.character_edit'; params: ProtectedParams<'runtime.character_edit'> }
  | { method: 'runtime.equipment_rules' | 'save.equipment_rules'; params: ProtectedParams<'runtime.equipment_rules'> & {mode_mask?: 1 | 2 | 4} }
  | { method: 'runtime.effect_values' | 'save.effect_values'; params: ProtectedParams<'runtime.effect_values'> }
  | { method: 'runtime.equipment_seeds' | 'save.equipment_seeds'; params: ProtectedParams<'runtime.equipment_seeds'> & {mode_mask?: 1 | 2 | 4} }
  | { method: 'runtime.equipment_grace_seeds' | 'save.equipment_grace_seeds'; params: ProtectedParams<'runtime.equipment_grace_seeds'> & {mode_mask?: 1 | 2 | 4} }
  | { method: 'runtime.scroll_completion_predict' | 'save.scroll_completion_predict'; params: ProtectedParams<'runtime.scroll_completion_predict'> & {preservation_threshold?: number} }
  | { method: 'runtime.equipment_add_prepare'; params: ProtectedParams<'runtime.equipment_add_prepare'> }
  | { method: 'runtime.equipment_add_execute'; params: ProtectedParams<'runtime.equipment_add_execute'> }
  | { method: 'runtime.equipment_add_status'; params: ProtectedParams<'runtime.equipment_add_status'> }
  | { method: 'runtime.equipment_add_recover'; params: ProtectedParams<'runtime.equipment_add_recover'> }
  | { method: 'runtime.equipment_add_cancel'; params: ProtectedParams<'runtime.equipment_add_cancel'> }
  | { method: 'runtime.live_add_execute'; params: ProtectedParams<'runtime.live_add_execute'> }
  | { method: 'runtime.live_add_status'; params: ProtectedParams<'runtime.live_add_status'> }
  | { method: 'runtime.live_add_recover'; params: ProtectedParams<'runtime.live_add_recover'> }
  | { method: 'runtime.live_add_cancel'; params: ProtectedParams<'runtime.live_add_cancel'> }
  | { method: 'runtime.start_override'; params: {profile: TemporaryProfile} }
  | { method: 'runtime.stop_override'; params: ProtectedParams<'runtime.stop_override'> };
export interface OperationsApi {
  prepareCount(params: ProtectedParams<'save.count_edit_source'> & {new_count:number}):Promise<ProtectedResult>;
  /** A reviewed live edit of one scroll's header and effects; executed like a count edit. */
  prepareScrollEdit(params: ProtectedParams<'save.count_edit_source'> & {edit: ProtectedParams<'runtime.scroll_edit_prepare'>['edit']}):Promise<ProtectedResult>;
  prepareLiveAdd(params: { save_id: string; snapshot_id: string; source: 'search' | 'runtime'; job_id: string; candidate_id: string }): Promise<ProtectedResult>;
  selectSave(): Promise<ProtectedResult | null>;
  /** Native picker for another save, re-signed into the selected save (存档改签); null when cancelled. */
  resignSave(params: { save_id: string; snapshot_id: string }): Promise<ProtectedResult | null>;
  execute(command: PublicOperation): Promise<ProtectedResult>;
  snapshot(role: 'save' | 'runtime', jobId: string): Promise<PublicOperationJob>;
  cancel(role: 'save' | 'runtime', jobId: string): Promise<PublicOperationJob>;
  current(role: 'save' | 'runtime'): Promise<{ job: PublicOperationJob | null; busy: boolean }>;
  prepareInstall(params: { save_id: string; snapshot_id: string; source: 'search' | 'runtime'; job_id: string;
    candidate_id: string; recommended_level: number; transfer_count: number }): Promise<ProtectedResult>;
  generate(params: Omit<ProtectedParams<'runtime.generate'>, 'template'> & { save_id: string; snapshot_id: string }): Promise<ProtectedResult>;
  searchNative(params: Omit<ProtectedParams<'runtime.search'>, 'template'> & { save_id: string; snapshot_id: string }): Promise<ProtectedResult>;
  captureGrace(params: Omit<ProtectedParams<'runtime.capture_grace'>, 'template'> & { save_id: string; snapshot_id: string }): Promise<ProtectedResult>;
  bindCachedSearch(params: ProtectedParams<'save.cached_grace'>): Promise<{ cache_id: string }>;
}
declare global { interface Window { operations: OperationsApi } }
