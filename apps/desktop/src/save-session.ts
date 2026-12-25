import type { SaveInventory, SavePlan, SaveReference, OperationReceipt, ProtectedJob } from '../../../packages/contracts/protected-responses';
import type { SaveShuraJade, ShuraJadeChange, ShuraJadeReview } from "../../../packages/contracts/player-editor";
import type { ProtectedParams } from './protected-client';
import type { EquipmentUnlockOptions, OperationsApi, PublicOperation } from './operations-api';
import { OperationController } from './operation-controller';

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

export interface SaveGateway {
  execute(command: PublicOperation, operationId?: string): Promise<Result>;
  prepareInstall(params: Parameters<OperationsApi['prepareInstall']>[0]): Promise<Result>;
  resign?(params: Parameters<OperationsApi['resignSave']>[0]): Promise<Result | null>;
}
export function saveGateway(api: Pick<OperationsApi, 'execute' | 'prepareInstall'> & Partial<Pick<OperationsApi, 'resignSave'>>, observer: OperationController): SaveGateway {
  return {
    execute: async (command, operationId) => {
      if (command.method === 'save.operation' && !observer.canStart() &&
        observer.getSnapshot().operationId === command.params.plan_id) {
        await observer.inspectReceipt();
        return await observer.waitForResult() as Result;
      }
      return await observer.run(() => api.execute(command), operationId) as Result;
    },
    prepareInstall: async params => await observer.run(() => api.prepareInstall(params)) as Result,
    resign: async params => await observer.run(() => api.resignSave!(params)) as Result | null,
  };
}
export interface SaveSessionState {
  selectionEpoch?: number;
  failedSelectionEpoch?: number;
  summaryStale?: boolean;
  selected: SaveReference | null;
  inventory: SaveInventory | null;
  plan: SavePlan | null;
  planExpiresAt: number | null;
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
    finally { this.update({ busy: false }); }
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
  private async discardPlan() {
    if (this.state.plan) await this.gateway.execute({ method: 'save.discard', params: { plan_id: this.state.plan.plan_id } });
    this.update({ plan: null, planExpiresAt: null });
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
      this.requireReviewedOutcome(); await this.discardPlan();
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
    return this.perform(async () => { await this.discardPlan(); this.update({ inventory: null }); return this.loadInventory(); });
  }
  private async prepare(action: (snapshot: SaveInventory) => Promise<Result>, view?: ViewSnapshot) {
    return this.perform(async () => {
      this.requireReviewedOutcome();
      const snapshot = this.snapshot();
      if (view && !sameSnapshot(view, snapshot)) throw new Error('SAVE_VIEW_STALE');
      await this.discardPlan();
      const result = await action(snapshot);
      if (!('plan_id' in result) || result.save_id !== snapshot.save_id || result.source_sha256 !== snapshot.source_sha256) {
        throw new Error('SAVE_PLAN_IDENTITY_MISMATCH');
      }
      this.update({ plan: structuredClone(result), planExpiresAt: this.clock() + result.expires_in_seconds * 1000, receipt: null });
      return result;
    });
  }
  prepareEdit(edits: ProtectedParams<'save.prepare_edit'>['edits'], view?: ViewSnapshot) {
    const draft = structuredClone(edits);
    return this.prepare(snapshot => this.gateway.execute({ method: 'save.prepare_edit', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, edits: draft } }), view);
  }
  prepareDelete(slots: ProtectedParams<'save.prepare_delete'>['slots'], view?: ViewSnapshot) {
    const selected = structuredClone(slots);
    return this.prepare(snapshot => this.gateway.execute({ method: 'save.prepare_delete', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, slots: selected } }), view);
  }
  /** Pick another save and plan replacing the selected one with it, re-signed to this account. */
  /** Throws RESIGN_CANCELLED when the player closes the picker. */
  prepareResign() {
    return this.prepare(async snapshot => {
      const result = await this.gateway.resign?.({ save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id });
      if (!result) throw new Error('RESIGN_CANCELLED');
      return result;
    });
  }
  prepareRestore(backupId: string) {
    return this.prepare(snapshot => this.gateway.execute({ method: 'save.prepare_restore', params: {
      save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id, backup_id: backupId } }));
  }
  prepareInstall(candidate: Omit<Parameters<OperationsApi['prepareInstall']>[0], 'save_id' | 'snapshot_id'>) {
    const selected = structuredClone(candidate);
    return this.prepare(snapshot => this.gateway.prepareInstall({ ...selected, save_id: snapshot.save_id, snapshot_id: snapshot.snapshot_id }));
  }
  prepareCart(action:(snapshot:SaveInventory)=>Promise<Result>){return this.prepare(action)}
  /** Currency and modded equipment edits, bound to the inventory snapshot's source digest. */
  prepareCharacterEdit(edit: Omit<ProtectedParams<'save.prepare_character_edit'>, 'save_id' | 'source_sha256'>) {
    const draft = structuredClone(edit);
    return this.prepare(snapshot => this.gateway.execute({ method: 'save.prepare_character_edit', params: {
      ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 } }));
  }
  prepareLoadoutItems(view: ViewSnapshot, request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_items'], 'save_id' | 'source_sha256'>) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    return this.prepare(snapshot => this.gateway.execute({ method: 'save.prepare_loadout_items', params: {
      ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256,
    } }), view);
  }
  async prepareLoadoutPreset(
    view: ViewSnapshot,
    request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_preset'], 'save_id' | 'source_sha256'>,
  ) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    const plan = await this.prepare(snapshot => this.gateway.execute({
      method: 'save.prepare_loadout_preset',
      params: { ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 },
    }), view);
    const preview = (plan.preview as { loadout_preset?: import('../../../packages/contracts/loadout').LoadoutPresetPreview }).loadout_preset;
    const expectedName = draft.preset_name.replace(/^ +| +$/g, '');
    if (
      plan.kind !== 'edit' ||
      !preview ||
      preview.preset_index !== draft.preset_index ||
      preview.preset_name !== expectedName ||
      preview.profile_source !== 'target_save'
    ) {
      await this.discard();
      throw new Error('SAVE_PLAN_IDENTITY_MISMATCH');
    }
    return plan as import('../../../packages/contracts/loadout').LoadoutPresetPlan;
  }
  async prepareLoadoutEquip(
    view: ViewSnapshot,
    request: Omit<import('../../../packages/contracts/loadout').LoadoutParams['save.prepare_loadout_equip'], 'save_id' | 'source_sha256'>,
  ) {
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    const draft = structuredClone(request);
    const plan = await this.prepare(snapshot => this.gateway.execute({
      method: 'save.prepare_loadout_equip',
      params: { ...draft, save_id: snapshot.save_id, source_sha256: snapshot.source_sha256 },
    }), view);
    const preview = (plan.preview as { loadout_equip?: import('../../../packages/contracts/loadout').LoadoutEquipPreview }).loadout_equip;
    if (
      plan.kind !== 'edit' ||
      !preview ||
      typeof preview.positions_written !== 'number' ||
      typeof preview.equipment_changed !== 'number' ||
      typeof preview.scrolls_changed !== 'number' ||
      typeof preview.hell_bindings_updated !== 'number' ||
      typeof preview.active_melee_clamped !== 'boolean' ||
      preview.soul_cores_untouched !== true
    ) {
      await this.discard();
      throw new Error('SAVE_PLAN_IDENTITY_MISMATCH');
    }
    return plan as import('../../../packages/contracts/loadout').LoadoutEquipPlan;
  }
  prepareEquipmentBatch(saveId: string, source: string, selection: import('../../../packages/contracts/equipment-batch').Selection) {
    const snapshot = this.snapshot();
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    if (saveId !== snapshot.save_id || source !== snapshot.source_sha256) throw new Error('SAVE_VIEW_STALE');
    return this.prepare(view => this.gateway.execute({ method: 'save.prepare_equipment_batch', params: {
      save_id: view.save_id, source_sha256: view.source_sha256, ...selection,
    } }), snapshot);
  }
  prepareEquipmentUnlock(saveId: string, source: string, options: EquipmentUnlockOptions) {
    const snapshot = this.snapshot();
    if (this.state.plan) throw new Error('REVIEWED_PLAN_REQUIRED');
    if (saveId !== snapshot.save_id || source !== snapshot.source_sha256) throw new Error('SAVE_VIEW_STALE');
    return this.prepare(view => this.gateway.execute({ method: 'save.prepare_equipment_unlock_all', params: {
      save_id: view.save_id, source_sha256: view.source_sha256, options,
    } }), snapshot);
  }
  async prepareShuraJade(edit: ShuraJadeChange, reviewed: SaveShuraJade) {
    const plan = await this.prepare(snapshot => {
      if (snapshot.save_id !== reviewed.save_id || snapshot.source_sha256 !== reviewed.source_sha256) {
        throw new Error('STALE_SHURA_JADE_REVIEW');
      }
      return this.gateway.execute({ method: 'save.shura_jade_prepare', params: {
        ...edit, save_id: reviewed.save_id, source_sha256: reviewed.source_sha256,
      } });
    });
    const review = plan.preview.shura_jade as ShuraJadeReview | undefined;
    if (!review?.before || !review.after) {
      throw new Error('SHURA_JADE_REVIEW_EXPECTED');
    }
    return { ...plan, review: { shura_jade: review } };
  }
  commit(reviewedPlanId: string) {
    return this.perform(async () => {
      this.requireReviewedOutcome(); const snapshot = this.snapshot(), plan = this.state.plan;
      if (!plan || plan.plan_id !== reviewedPlanId || plan.save_id !== snapshot.save_id || plan.source_sha256 !== snapshot.source_sha256) {
        throw new Error('REVIEWED_PLAN_REQUIRED');
      }
      if (!this.state.planExpiresAt || this.clock() >= this.state.planExpiresAt) throw new Error('SAVE_PLAN_EXPIRED');
      // Once submitted, an interrupted transport must not make this plan reusable.
      this.update({ plan: null, planExpiresAt: null, inventory: null, uncertainOperationId: plan.plan_id});
      try {
        const result = await this.gateway.execute({ method: 'save.commit', params: { plan_id: plan.plan_id } }, plan.plan_id);
        return this.acceptReceipt(result, plan.plan_id);
      } catch (error) {
        // These exact host refusals occur before its durable write ledger is
        // created. They invalidate the reviewed plan, not the save's usability.
        // Lost responses and all other errors keep the existing recovery fence.
        const message = error instanceof Error ? error.message : String(error);
        if (/^(?:(?:OPERATION_REJECTED|OPERATION_FAILED):\s*)?(?:Save changed after preparation; no write attempted|Plan expired; prepare a new plan)$/.test(message))
          this.update({ uncertainOperationId: null, receipt: null});
        throw error;
      }
    });
  }
  private acceptReceipt(result: Result, operationId: string) {
    if (!('operation_id' in result) || result.operation_id !== operationId || result.save_id !== this.state.selected?.save_id) {
      throw new Error('OPERATION_RECEIPT_MISMATCH');
    }
    const uncertain = result.commit_status === 'unknown' || result.commit_status === 'executing';
    this.update({ receipt: structuredClone(result), uncertainOperationId: uncertain ? operationId : null });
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
  discard() { return this.perform(() => this.discardPlan()); }
}
