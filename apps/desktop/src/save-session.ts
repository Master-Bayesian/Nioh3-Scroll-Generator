import type { SaveInventory, SavePlan, SaveReference, OperationReceipt, ProtectedJob } from '../../../packages/contracts/protected-responses';
import type { SaveShuraJade, ShuraJadeChange, ShuraJadeReview } from "../../../packages/contracts/player-editor";
import type { ProtectedParams } from './protected-client';
import type { EquipmentUnlockOptions, OperationsApi, PublicOperation } from './operations-api';
import { OperationController, OperationJobFailureError } from './operation-controller';

type Result = NonNullable<ProtectedJob['result']>;

/** Keep save inventory state bound to the save.inventory response shape. */
function isSaveInventoryResult(value: unknown): value is SaveInventory {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const candidate = value as Partial<SaveInventory>;
  return typeof candidate.save_id === 'string' &&
    typeof candidate.snapshot_id === 'string' &&
    typeof candidate.source_sha256 === 'string' &&
    typeof candidate.account_id === 'string' &&
    typeof candidate.empty_slots === 'number' &&
    Array.isArray(candidate.entries) &&
    candidate.entries.every(entry => {
      if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) return false;
      const value = entry as { effects?: unknown };
      return Array.isArray(value.effects) && value.effects.length === 7;
    });
}

export function isSavePreIntentRefusal(error: unknown, operationId: string): boolean {
  return error instanceof OperationJobFailureError && error.kind === 'save.commit' &&
    error.code === 'SAVE_PRE_INTENT_REFUSED' && error.operationId === operationId && !error.recovered;
}

export interface SaveGateway {
  execute(command: PublicOperation, operationId?: string): Promise<Result>;
  prepareInstall(params: Parameters<OperationsApi['prepareInstall']>[0]): Promise<Result>;
  resign?(params: Parameters<OperationsApi['resignSave']>[0]): Promise<Result | null>;
}
export function saveGateway(api: Pick<OperationsApi, 'execute' | 'prepareInstall'> & Partial<Pick<OperationsApi, 'resignSave'>>,
  observer: OperationController, workerProtocol: 'current' | 'legacy' = 'current'): SaveGateway {
  return {
    execute: async (command, operationId) => {
      if (command.method === 'save.operation' && !observer.canStart() &&
        observer.getSnapshot().operationId === command.params.plan_id) {
        await observer.inspectReceipt();
        return await observer.waitForResult() as Result;
      }
      try {
        return await observer.run(() => api.execute(command), operationId) as Result;
      } catch (error) {
        // The current worker also uses generic expiry for a consumed plan. Only
        // explicitly identified legacy workers lack the dedicated refusal code.
        if (workerProtocol !== 'legacy' || !(error instanceof OperationJobFailureError)) throw error;
        const { phase, job, recovered, operationId: observed } = observer.getSnapshot();
        if (command.method === 'save.commit' && observed === command.params.plan_id &&
            phase === 'failed' && !recovered && job?.kind === 'save.commit' && job.error &&
            error.jobId === job.job_id && error.operationId === observed && !error.recovered &&
            (job.error.code === 'OPERATION_REJECTED' || job.error.code === 'OPERATION_FAILED') &&
            (job.error.message === 'Save changed after preparation; no write attempted' ||
             job.error.message === 'Plan expired; prepare a new plan')) {
          throw new OperationJobFailureError(job, { ...job.error, code: 'SAVE_PRE_INTENT_REFUSED' }, observed, recovered);
        }
        throw error;
      }
    },
    prepareInstall: async params => await observer.run(() => api.prepareInstall(params)) as Result,
    resign: async params => await observer.run(() => api.resignSave!(params)) as Result | null,
  };
}
export type ReviewOwner = 'scroll' | 'backups' | 'character' | 'loadout' | 'cart' | 'jade';
export interface ReviewIdentity { owner: ReviewOwner; planId: string; snapshotId: string }

export interface SaveSessionState {
  planOwner?: ReviewOwner | null;
  preparing?: ReviewOwner | null;
  selectionEpoch?: number;
  failedSelectionEpoch?: number;
  summaryStale?: boolean;
  selected: SaveReference | null;
  inventory: SaveInventory | null;
  plan: SavePlan | null;
  planExpiresAt: number | null;
  pendingDiscard?: {planId: string; snapshotId: string} | null;
  receipt: OperationReceipt | null;
  uncertainOperationId: string | null;
  busy: boolean;
  error: string | null;
}
/** The exact save generation that supplied the records reviewed by this view. */
export type ViewSnapshot = Pick<SaveInventory, 'save_id' | 'source_sha256' | 'snapshot_id'>;

export function sameSnapshot(shown: ViewSnapshot, current: ViewSnapshot) {
  return shown.save_id === current.save_id &&
    shown.source_sha256 === current.source_sha256 &&
    shown.snapshot_id === current.snapshot_id;
}

/** The same facts apply to save.commit and save.operation. A settlement
 * explanation is informational. Never expose raw ledger text in the UI. */
export function saveReceiptFacts(receipt: OperationReceipt) {
  const { commit_status: status, warning } = receipt;
  const details = receipt.details && typeof receipt.details === 'object' ? receipt.details : {};
  const unresolved = status === 'executing' || status === 'unknown';
  const installed = details.installed_sha256;
  const backup = details.backup_id;
  return {
    status,
    unresolved,
    hasWarning: status === 'committed_with_warning' || Boolean(warning?.trim()),
    proven: !unresolved && details.resolution === 'proven',
    coreOutcome: typeof details.core_outcome === 'string' ? details.core_outcome : null,
    installedSha256: !unresolved && typeof installed === 'string' && /^[a-f0-9]{64}$/i.test(installed) ? installed : null,
    backupId: !unresolved && typeof backup === 'string' && backup.trim() ? backup : null,
  };
}

/** Only shortcut continuation requires proof of this exact installed generation.
 * A mismatch must not turn a terminal receipt back into an uncertain write. */
export function matchesInstalledSave(receipt: OperationReceipt, inventory: ViewSnapshot | null): boolean {
  const facts = saveReceiptFacts(receipt);
  return facts.status === 'committed' && !facts.hasWarning && facts.coreOutcome === 'committed' &&
    facts.backupId !== null && facts.installedSha256 !== null && inventory !== null &&
    receipt.save_id === inventory.save_id && facts.installedSha256.toLowerCase() === inventory.source_sha256.toLowerCase();
}

type ChangeRange = { min: number; max: number };
export type ReviewedEquipCounts = { positions: number; equipment: ChangeRange; scrolls: ChangeRange; cores?: ChangeRange };

function inRange(count: number, range: ChangeRange) {
  return Number.isSafeInteger(count) && count >= range.min && count <= range.max;
}

type Edit = ProtectedParams<'save.prepare_edit'>['edits'][number];
export function editFromEntry(entry: SaveInventory['entries'][number]): Edit {
  return structuredClone({ slot_index: entry.slot_index, header: entry.header, effects: entry.effects });
}

/** Save identity, snapshot and reviewed plan are independent of a view's draft. */
export class SaveSession {
  private state: SaveSessionState = { selected: null, inventory: null, plan: null, planExpiresAt: null,
    receipt: null, uncertainOperationId: null, busy: false, error: null };
  private readonly sources = new Map<string, string>();
  private readonly staleSummaries = new Set<string>();
  private listeners = new Set<() => void>();
  constructor(private gateway: SaveGateway, private clock = Date.now) {}
  getSnapshot = () => this.state;
  subscribe = (listener: () => void) => { this.listeners.add(listener); return () => { this.listeners.delete(listener); }; };
  private update(value: Partial<SaveSessionState>) {
    this.state = { ...this.state, ...value }; this.listeners.forEach(listener => listener());
  }
  private async perform<T>(action: () => Promise<T>) {
    if (this.state.busy) throw new Error('BUSY: save workflow is already running');
    this.update({ busy: true, error: null, failedSelectionEpoch: undefined });
    try { return await action(); }
    catch (error) {
      // A native dialog cancellation is a terminal non-write, not an I/O failure.
      if (!(error instanceof Error && error.message === 'RESIGN_CANCELLED')) {
        this.update({ error: String(error) });
      }
      throw error;
    }
    finally { this.update({ busy: false, preparing: null }); }
  }
  private snapshot() {
    if (!this.state.selected || !this.state.inventory || this.state.selected.save_id !== this.state.inventory.save_id) {
      throw new Error('SAVE_SNAPSHOT_REQUIRED');
    }
    return this.state.inventory;
  }
  private requireReviewedOutcome() {
    if (this.state.uncertainOperationId) throw new Error('UNCERTAIN_OPERATION: inspect receipt and refresh inventory before further changes');
  }
  getReview(): ReviewIdentity | null {
    const { plan, planOwner, inventory } = this.state;
    return plan && planOwner && inventory
      ? { owner: planOwner, planId: plan.plan_id, snapshotId: inventory.snapshot_id } : null;
  }
  private requireFreeReview() {
    if (this.state.plan || this.state.pendingDiscard) throw new Error('REVIEWED_PLAN_REQUIRED');
  }
  private async withdraw(planId: string) {
    const result = await this.gateway.execute({ method: 'save.discard', params: { plan_id: planId } });
    if (!('discarded' in result) || !result.discarded) throw new Error('SAVE_DISCARD_UNCONFIRMED');
  }
  private async discardPlan() {
    const review = this.getReview();
    if (!review) { this.requireFreeReview(); return; }
    const {planId,snapshotId} = review;
    this.update({pendingDiscard:{planId,snapshotId}});
    await this.withdraw(planId);
    this.update({ plan: null, planOwner: null, planExpiresAt: null, pendingDiscard: null });
  }
  private async loadInventory() {
    if (!this.state.selected) throw new Error('SAVE_SELECTION_REQUIRED');
    const result = await this.gateway.execute({ method: 'save.inventory', params: { save_id: this.state.selected.save_id } });
    if (!isSaveInventoryResult(result)) throw new Error('SAVE_INVENTORY_EXPECTED');
    if (result.save_id !== this.state.selected.save_id) throw new Error('SAVE_IDENTITY_MISMATCH');
    const history = await this.gateway.execute({ method: 'save.operations', params: { save_id: result.save_id } });
    if (!('operations' in history)) throw new Error('OPERATION_HISTORY_EXPECTED');
    const unresolved = history.operations.find(receipt => receipt.save_id === result.save_id &&
      (receipt.commit_status === 'unknown' || receipt.commit_status === 'executing'));
    const previousUncertainty = this.state.uncertainOperationId;
    const previous = this.sources.get(result.save_id);
    if (previous && previous !== result.source_sha256) this.staleSummaries.add(result.save_id);
    this.sources.set(result.save_id,result.source_sha256);
    this.update({ inventory: structuredClone(result), summaryStale:this.staleSummaries.has(result.save_id),
      uncertainOperationId: previousUncertainty || unresolved?.operation_id || null,
      receipt: unresolved || this.state.receipt});
    return result;
  }
  select(reference: SaveReference) {
    return this.perform(async () => {
      this.requireReviewedOutcome(); this.requireFreeReview();
      const changed = this.state.selected?.save_id !== reference.save_id;
      this.update({ selected: structuredClone(reference), inventory: null, receipt: null,
        selectionEpoch:(this.state.selectionEpoch ?? 0) + Number(changed) });
      try { return await this.loadInventory(); }
      catch (error) {
        if (changed) this.update({ failedSelectionEpoch: this.state.selectionEpoch });
        throw error;
      }
    });
  }
  refresh() {
    return this.perform(async () => { this.requireFreeReview(); this.update({ inventory: null }); return this.loadInventory(); });
  }
  private async prepare(owner: ReviewOwner, expectedKind: SavePlan['kind'],
    action: (snapshot: SaveInventory) => Promise<Result>, view?: ViewSnapshot,
    matchesReview?: (plan: SavePlan) => boolean, replaceId?: string,
    mismatch = 'SAVE_PLAN_IDENTITY_MISMATCH') {
    return this.perform(async () => {
      this.requireReviewedOutcome();
      const snapshot = this.snapshot();
      if (view && !sameSnapshot(view, snapshot)) throw new Error('SAVE_VIEW_STALE');
      const previous = this.state.plan;
      if (replaceId !== undefined) {
        if (owner !== 'character' || this.state.planOwner !== owner || !previous ||
          previous.plan_id !== replaceId || this.state.pendingDiscard) throw new Error('REVIEWED_PLAN_REQUIRED');
      } else this.requireFreeReview();
      this.update({ preparing: owner });
      const result = await action(snapshot);
      if (!('plan_id' in result) || !result.plan_id || result.save_id !== snapshot.save_id ||
          result.source_sha256 !== snapshot.source_sha256) {
        throw new Error('SAVE_PLAN_IDENTITY_MISMATCH');
      }
      // Check the entire returned preview before publishing a committable plan.
      if (result.kind !== expectedKind || (matchesReview && !matchesReview(result))) {
        if (result.plan_id !== previous?.plan_id) await this.withdraw(result.plan_id);
        throw new Error(result.kind === expectedKind ? mismatch : 'SAVE_PLAN_IDENTITY_MISMATCH');
      }
      // A retiring plan and a replacement must be distinguishable even in
      // the presence of late view cleanup or a queued confirmation.
      if (previous?.plan_id === result.plan_id) throw new Error('SAVE_PLAN_IDENTITY_MISMATCH');
      if (previous) {
        // The native host holds plans by ID. Keep the prior review intact if
        // preparation fails. If withdrawal fails, retain its retry handle.
        try { await this.discardPlan(); }
        catch (error) {
          await this.withdraw(result.plan_id).catch(() => { /* Unpublished new plans expire on the host. */ });
          throw error;
        }
      }
      this.update({ plan: structuredClone(result), planOwner: owner, pendingDiscard: null,
        planExpiresAt: this.clock() + result.expires_in_seconds * 1000, receipt: null });
      return result;
    });
  }
  prepareEdit(edits: ProtectedParams<'save.prepare_edit'>['edits'], view?: ViewSnapshot) {
    const draft = structuredClone(edits);
    return this.prepare('scroll', 'edit', snapshot => this.gateway.execute({ method: 'save.prepare_edit', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, edits: draft } }), view);
  }
  prepareDelete(slots: ProtectedParams<'save.prepare_delete'>['slots'], view?: ViewSnapshot) {
    const selected = structuredClone(slots);
    return this.prepare('scroll', 'delete', snapshot => this.gateway.execute({ method: 'save.prepare_delete', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, slots: selected } }), view, plan => {
      const slots = plan.preview?.slots;
      const expected = new Set(selected);
      return Array.isArray(slots) && slots.length === selected.length && expected.size === selected.length &&
        slots.every(slot => expected.delete(slot));
    });
  }
  /** Pick another save and plan replacing the selected one with it, re-signed to this account. */
  /** Throws RESIGN_CANCELLED when the player closes the picker. */
  prepareResign() {
    return this.prepare('backups', 'resign', async snapshot => {
      const result = await this.gateway.resign?.({ save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id });
      if (!result) throw new Error('RESIGN_CANCELLED');
      return result;
    });
  }
  prepareRestore(backupId: string) {
    return this.prepare('backups', 'restore', snapshot => this.gateway.execute({ method: 'save.prepare_restore', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, backup_id: backupId } }),
      undefined, plan => plan.preview?.backup_id === backupId);
  }
  prepareInstall(candidate: Omit<Parameters<OperationsApi['prepareInstall']>[0], 'save_id' | 'snapshot_id'>) {
    const selected = structuredClone(candidate);
    return this.prepare('cart', 'install', snapshot => this.gateway.prepareInstall({ ...selected, save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id }));
  }
  prepareCart(action: (snapshot: SaveInventory) => Promise<Result>) { return this.prepare('cart', 'install_many', action); }
  /** Currency and modded equipment edits, bound to the inventory snapshot's source digest. */
  prepareCharacterEdit(edit: Omit<ProtectedParams<'save.prepare_character_edit'>, 'save_id' | 'source_sha256'>, replaceId?: string) {
    const draft = structuredClone(edit);
    return this.prepare('character', 'edit', snapshot => this.gateway.execute({ method: 'save.prepare_character_edit', params: {
      ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 } }), undefined, undefined, replaceId);
  }
  prepareLoadoutItems(view: ViewSnapshot, request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_items'], 'save_id' | 'source_sha256'>) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    return this.prepare('loadout', draft.family === 'scroll' ? 'install_many' : 'edit', snapshot => this.gateway.execute({ method: 'save.prepare_loadout_items', params: {
      ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256,
    } }), view, plan => {
      const preview = plan.preview?.loadout as
        import('../../../packages/contracts/loadout').LoadoutResults['save.prepare_loadout_items']['preview']['loadout'] | undefined;
      return !!preview && preview.family === draft.family && preview.count === draft.selected_refs.length &&
        Array.isArray(preview.selected_refs) && preview.selected_refs.length === draft.selected_refs.length &&
        preview.selected_refs.every((ref, i) => ref === draft.selected_refs[i]);
    });
  }
  async prepareLoadoutPreset(
    view: ViewSnapshot,
    request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_preset'], 'save_id' | 'source_sha256'>,
  ) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    const plan = await this.prepare('loadout', 'edit', snapshot => this.gateway.execute({
      method: 'save.prepare_loadout_preset',
      params: { ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 },
    }), view, candidate => {
      const preview = candidate.preview?.loadout_preset as import('../../../packages/contracts/loadout').LoadoutPresetPreview | undefined;
      return !!preview && preview.preset_index === draft.preset_index &&
        preview.preset_name === draft.preset_name.replace(/^ +| +$/g, '') && preview.profile_source === 'target_save';
    });
    return plan as import('../../../packages/contracts/loadout').LoadoutPresetPlan;
  }
  async prepareLoadoutEquip(
    view: ViewSnapshot,
    request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_equip'], 'save_id' | 'source_sha256'>,
    reviewed: ReviewedEquipCounts,
  ) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    const expected = structuredClone(reviewed);
    const plan = await this.prepare('loadout', 'edit', snapshot => this.gateway.execute({
      method: 'save.prepare_loadout_equip',
      params: { ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 },
    }), view, candidate => {
      const preview = candidate.preview?.loadout_equip as import('../../../packages/contracts/loadout').LoadoutEquipPreview | undefined;
      if (!preview) return false;
      const full = draft.equip_scope === 'equipment_scrolls_and_cores';
      if (full && !expected.cores) return false;
      if (preview.soul_cores_untouched === true) {
        if (preview.positions_written !== expected.positions || (full && expected.cores?.min) ||
            preview.equipment_changed + preview.scrolls_changed <= 0) return false;
      } else {
        if (!full || !expected.cores || preview.soul_cores_untouched !== false ||
            preview.positions_written !== expected.equipment.max + expected.scrolls.max + expected.cores.max ||
            !inRange(preview.soul_cores_changed, expected.cores) || preview.soul_cores_changed < 1 ||
            ![preview.prepared_onmyo_written, preview.serials_consumed, preview.seen_items_updated]
              .every(count => inRange(count, { min: 0, max: 8 }))) return false;
      }
      return inRange(preview.equipment_changed, expected.equipment) &&
        inRange(preview.scrolls_changed, expected.scrolls) &&
        inRange(preview.hell_bindings_updated, { min: 0, max: 5888 }) &&
        typeof preview.active_melee_clamped === 'boolean';
    });
    return plan as import('../../../packages/contracts/loadout').LoadoutEquipPlan;
  }
  prepareEquipmentBatch(saveId: string, source: string, selection: import('../../../packages/contracts/equipment-batch').Selection) {
    const snapshot = this.snapshot();
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    if (saveId !== snapshot.save_id || source !== snapshot.source_sha256) throw new Error('SAVE_VIEW_STALE');
    return this.prepare('character', 'edit', view => this.gateway.execute({ method: 'save.prepare_equipment_batch', params: {
      save_id: view.save_id, source_sha256: view.source_sha256, ...selection,
    } }), snapshot);
  }
  prepareEquipmentUnlock(saveId: string, source: string, options: EquipmentUnlockOptions) {
    const snapshot = this.snapshot();
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    if (saveId !== snapshot.save_id || source !== snapshot.source_sha256) throw new Error('SAVE_VIEW_STALE');
    return this.prepare('character', 'edit', view => this.gateway.execute({ method: 'save.prepare_equipment_unlock_all', params: {
      save_id: view.save_id, source_sha256: view.source_sha256, options,
    } }), snapshot);
  }
  async prepareShuraJade(edit: ShuraJadeChange, reviewed: SaveShuraJade) {
    const plan = await this.prepare('jade', 'edit', snapshot => {
      if (snapshot.save_id !== reviewed.save_id || snapshot.source_sha256 !== reviewed.source_sha256) {
        throw new Error('STALE_SHURA_JADE_REVIEW');
      }
      return this.gateway.execute({ method: 'save.shura_jade_prepare', params: {
        ...edit, save_id: reviewed.save_id, source_sha256: reviewed.source_sha256,
      } });
    }, undefined, candidate => {
      const review = candidate.preview?.shura_jade as ShuraJadeReview | undefined;
      return !!review?.before && !!review.after;
    }, undefined, 'SHURA_JADE_REVIEW_EXPECTED');
    const review = plan.preview.shura_jade as ShuraJadeReview;
    return { ...plan, review: { shura_jade: review } };
  }
  commit(reviewedPlanId: string) {
    return this.perform(async () => {
      this.requireReviewedOutcome(); const snapshot = this.snapshot(), plan = this.state.plan;
      if (this.state.pendingDiscard || !plan || plan.plan_id !== reviewedPlanId || plan.save_id !== snapshot.save_id || plan.source_sha256 !== snapshot.source_sha256) {
        throw new Error('REVIEWED_PLAN_REQUIRED');
      }
      if (!this.state.planExpiresAt || this.clock() >= this.state.planExpiresAt) {
        await this.discardPlan();
        throw new Error('SAVE_PLAN_EXPIRED');
      }
      // Once submitted, an interrupted transport must not make this plan reusable.
      this.update({ plan: null, planOwner: null, planExpiresAt: null, inventory: null, uncertainOperationId: plan.plan_id});
      let result: Result;
      try {
        result = await this.gateway.execute({ method: 'save.commit', params: { plan_id: plan.plan_id } }, plan.plan_id);
      } catch (error) {
        // Only a proven refusal can release this provisional fence. The plan
        // stays consumed and another inventory read is required before prepare.
        if (isSavePreIntentRefusal(error, plan.plan_id)) this.update({ uncertainOperationId: null, receipt: null });
        throw error;
      }
      return this.acceptReceipt(result, plan.plan_id);
    });
  }
  private acceptReceipt(result: Result, operationId: string) {
    if (!('operation_id' in result) || result.operation_id !== operationId || result.save_id !== this.state.selected?.save_id) {
      throw new Error('OPERATION_RECEIPT_MISMATCH');
    }
    const { unresolved } = saveReceiptFacts(result);
    this.update({ receipt: structuredClone(result), uncertainOperationId: unresolved ? operationId : null });
    return result;
  }
  recoverReceipt() {
    return this.perform(async () => {
      const id = this.state.uncertainOperationId;
      if (!id) throw new Error('NO_UNCERTAIN_OPERATION');
      const result = await this.gateway.execute({ method: 'save.operation', params: { plan_id: id } }, id);
      return this.acceptReceipt(result, id);
    });
  }
  /**
   * The user checked the save in game and accepts it as it is. The protected
   * host first tries to prove the outcome from the bytes on disk; only an
   * unprovable operation is recorded as acknowledged, durably, so the save is
   * no longer fenced by it after a restart. The inventory is then re-read.
   */
  acknowledgeOperation() {
    return this.perform(async () => {
      const id = this.state.uncertainOperationId;
      if (!id) throw new Error('NO_UNCERTAIN_OPERATION');
      const result = await this.gateway.execute({ method: 'save.operation', params: { plan_id: id, acknowledge: true } }, id);
      const receipt = this.acceptReceipt(result, id);
      if (!this.state.uncertainOperationId) {
        this.update({ inventory: null});
        await this.loadInventory();
      }
      return receipt;
    });
  }
  /** A late view cleanup cannot release a successor's plan or a submitted operation. */
  discardIfOwned(planId: string, snapshotId: string): Promise<boolean> {
    const owns = () => this.state.plan?.plan_id === planId &&
      this.state.inventory?.snapshot_id === snapshotId && !this.state.uncertainOperationId;
    if (!owns()) return Promise.resolve(false);
    return this.perform(async () => {
      if (!owns()) return false;
      // Withdrawing consent is immediate. A failed transport can only retry
      // disposal of this exact unsubmitted plan, never restore its submit action.
      await this.discardPlan();
      return true;
    });
  }
  discardReviewed(owner: ReviewOwner, planId: string) {
    const review = this.getReview();
    if (review?.owner !== owner || review.planId !== planId) return Promise.reject(new Error('REVIEWED_PLAN_REQUIRED'));
    return this.discardIfOwned(review.planId, review.snapshotId);
  }
}
