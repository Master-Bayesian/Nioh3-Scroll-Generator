import type { PublicOperationJob } from './operations-api';

/** Job recovery must not expose private templates, cache JSON, or raw records. */
const publicKinds = new Set<string>([
  'runtime.count_prepare','runtime.scroll_edit_prepare','runtime.count_execute','runtime.count_status','runtime.count_recover',
  'save.recycle_backups', 'save.discover', 'save.register', 'save.inventory', 'save.prepare_edit', 'save.prepare_delete',
  'runtime.title_progress_edit', 'runtime.title_progress_recover',
  'runtime.player_edit', 'runtime.player_recover', 'runtime.prestige_edit', 'runtime.prestige_recover',
  'runtime.shura_jade_edit', 'runtime.shura_jade_recover', 'save.shura_jade_snapshot', 'save.shura_jade_prepare',
  'save.equipment_affix_search', 'save.character', 'save.grace_search', 'save.soul_core_search', 'save.scroll_completion_plan', 'runtime.scroll_completion_plan', 'save.prepare_character_edit', 'runtime.character_edit',
  'save.loadout_index', 'runtime.loadout_index', 'save.loadout_detail', 'runtime.loadout_detail',
  'save.loadout_review', 'save.prepare_loadout_items', 'save.prepare_loadout_preset', 'save.prepare_loadout_equip',
  'save.equipment_collection',
  'runtime.equipment_collection',
  'save.equipment_batch_review',
  'runtime.equipment_batch_review',
  'save.prepare_equipment_batch',
  'runtime.apply_equipment_batch',
  'runtime.equipment_batch_status',
  'save.equipment_unlock_preview', 'save.prepare_equipment_unlock_all',
  'runtime.equipment_unlock_preview', 'runtime.equipment_unlock_all',
  'save.prepare_install_many','runtime.live_batch_prepare','runtime.live_batch_execute','runtime.live_batch_status','runtime.live_batch_cancel',
  'save.prepare_install', 'save.backups', 'save.prepare_restore', 'save.prepare_resign', 'save.discard', 'save.commit',
  'save.operation', 'save.operations', 'runtime.generate', 'runtime.search', 'runtime.capture_grace',
  'runtime.start_override', 'runtime.stop_override',
  'runtime.live_add_prepare', 'runtime.live_add_execute', 'runtime.live_add_status',
  'runtime.live_add_recover', 'runtime.live_add_cancel',
]);
export const operationTerminal = (job: PublicOperationJob) => job.state === 'completed' || job.state === 'failed';
export function requirePublicJob(job: PublicOperationJob): PublicOperationJob {
  if (!publicKinds.has(job.kind)) throw new Error('PRIVATE_OPERATION_JOB');
  return job;
}
export function publicCurrentJob(job: PublicOperationJob | null) {
  return { job: job && publicKinds.has(job.kind) ? job : null, busy: !!job && !operationTerminal(job) };
}
