import type { OperationsApi, ProtectedResult, PublicOperationJob } from './operations-api';
import { operationTerminal } from './public-operation-jobs';

export type OperationRole = 'save' | 'runtime';
const JOB_GONE = 'Unknown operation job';
export interface OperationState {
  phase: 'idle' | 'submitting' | 'running' | 'completed' | 'failed' | 'interrupted' | 'busy_elsewhere';
  job: PublicOperationJob | null;
  result: ProtectedResult | PublicOperationJob['result'];
  error: string | null;
  operationId: string | null;
  recovered: boolean;
}

/** Only a correlated, terminal worker job supplies structured failure evidence. */
export class OperationJobFailureError extends Error {
  readonly jobId: string;
  readonly kind: PublicOperationJob['kind'];
  readonly code: string;

  constructor(job: Pick<PublicOperationJob, 'job_id' | 'kind'>, failure: NonNullable<PublicOperationJob['error']>,
    readonly operationId: string | null, readonly recovered: boolean) {
    super(`${failure.code}: ${failure.message}`);
    this.jobId = job.job_id;
    this.kind = job.kind;
    this.code = failure.code;
  }
}

/** UI-independent protected operation observer. Recovery reads; it never replays. */
export class OperationController {
  private state: OperationState = { phase: 'idle', job: null, result: null, error: null, operationId: null, recovered: false };
  private listeners = new Set<() => void>();
  private epoch = 0;
  private disposed = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private waiters = new Set<(state: OperationState) => void>();
  constructor(readonly role: OperationRole, private api: Pick<OperationsApi, 'snapshot' | 'cancel' | 'current' | 'execute'>,
    private pollMs = 150, private startWaitMs = 10_000) {}
  getSnapshot = () => this.state;
  subscribe = (listener: () => void) => { this.listeners.add(listener); return () => { this.listeners.delete(listener); }; };
  private update(values: Partial<OperationState>) {
    this.state = { ...this.state, ...values };
    // Deliver this generation to its callers before a subscriber can start
    // another operation and change both the epoch and the published state.
    this.waiters.forEach(listener => listener(this.state));
    this.listeners.forEach(listener => listener());
  }
  connect() { this.disposed = false; return this.recover(); }
  /** Explicit retry only. Recover the same observer without replaying a submission. */
  async readyForRead(current: () => boolean) {
    if (this.state.phase === 'interrupted') await this.recover();
    return current() && this.canStart();
  }
  async run(operation: () => Promise<ProtectedResult | null>, operationId: string | null = null) {
    // A refused or unanswered submission leaves the observer interrupted. That
    // must not lock every later operation: reading the worker's current state
    // (recovery never replays) settles it, and only real ownership still refuses.
    if (this.state.phase === 'interrupted') await this.recover();
    // A background read (an inventory refresh, a backup list) may still be
    // settling when the user acts. Queue behind it instead of refusing.
    if (!this.canStart()) await this.whenStartable(this.startWaitMs);
    if (!this.canStart()) throw new Error('BUSY: recover the protected operation before continuing');
    const epoch = this.epoch + 1;
    // Register while submitting. A queued read may start in the very next
    // microtask, before awaiting start() alone would register this waiter.
    const started = this.start(operation, operationId);
    const [, result] = await Promise.all([started, this.waitForResult(epoch)]);
    return result;
  }
  waitForResult(epoch: number | null = null) {
    return new Promise<OperationState['result']>((resolve, reject) => {
      const check = (state: OperationState) => {
        if (this.disposed || (epoch !== null && epoch !== this.epoch) || state.phase === 'interrupted') {
          this.waiters.delete(check); reject(new Error(state.error || 'OPERATION_OBSERVER_DISPOSED'));
        } else if (state.phase === 'failed') {
          this.waiters.delete(check);
          const { job, operationId, recovered } = state;
          reject(job?.state === 'failed' && job.job_id && job.error
            ? new OperationJobFailureError(job, job.error, operationId, recovered)
            : new Error(state.error || 'OPERATION_FAILED'));
        } else if (['completed', 'idle'].includes(state.phase)) {
          this.waiters.delete(check); resolve(state.result);
        }
      };
      this.waiters.add(check); check(this.state);
    });
  }
  canStart() { return !this.disposed && ['idle', 'completed', 'failed'].includes(this.state.phase); }
  /** Resolve once a new operation may start, or after `timeoutMs`. It never starts one. */
  private whenStartable(timeoutMs: number) {
    return new Promise<void>(resolve => {
      const done = () => { clearTimeout(timer); this.waiters.delete(check); resolve(); };
      const check = () => { if (this.disposed || this.canStart()) done(); };
      const timer = setTimeout(done, timeoutMs);
      this.waiters.add(check); check();
    });
  }
  private interrupted(error: unknown) {
    // A missing response does not prove that a protected write failed or stopped.
    this.update({ phase: 'interrupted', error: String(error) });
  }
  private accept(job: PublicOperationJob) {
    if (!job.kind.startsWith(this.role + '.')) throw new Error('OPERATION_ROLE_MISMATCH');
    if (this.state.job && (this.state.job.job_id !== job.job_id || job.sequence < this.state.job.sequence)) return;
    if (this.state.job && this.state.job.kind !== job.kind) throw new Error('OPERATION_KIND_MISMATCH');
    if (this.state.operationId && job.state === 'completed' &&
      (job.kind === 'save.commit' || job.kind === 'save.operation') &&
      (!job.result || !('operation_id' in job.result) || job.result.operation_id !== this.state.operationId)) {
      throw new Error('OPERATION_RECEIPT_MISMATCH');
    }
    if (this.state.operationId && job.state === 'completed' && job.kind.startsWith('runtime.live_add_') &&
      (!job.result || !('live_add' in job.result) || job.result.live_add.operation_id !== this.state.operationId)) {
      throw new Error('OPERATION_RECEIPT_MISMATCH');
    }
    this.update({ job, phase: operationTerminal(job) ? job.state as 'completed' | 'failed' : 'running',
      result: job.result, error: job.error ? `${job.error.code}: ${job.error.message}` : null });
  }
  async start(operation: () => Promise<ProtectedResult | null>, operationId: string | null = null) {
    if (!this.canStart()) return false;
    const epoch = ++this.epoch;
    clearTimeout(this.timer);
    this.update({ phase: 'submitting', job: null, result: null, error: null, operationId, recovered: false });
    try {
      const result = await operation();
      if (epoch !== this.epoch) return false;
      if (result && 'job_id' in result) { this.accept(result); this.schedule(epoch); }
      else this.update({ phase: result === null ? 'idle' : 'completed', result });
      return true;
    } catch (error) { if (epoch === this.epoch) this.interrupted(error); return false; }
  }
  private schedule(epoch: number) {
    if (this.disposed || this.state.phase !== 'running') return;
    const jobId = this.state.job!.job_id;
    this.timer = setTimeout(async () => {
      try {
        const job = await this.api.snapshot(this.role, jobId);
        if (epoch !== this.epoch) return;
        if (job.job_id !== jobId) throw new Error('OPERATION_ID_MISMATCH');
        this.accept(job); this.schedule(epoch);
      } catch (error) { if (epoch === this.epoch && this.state.phase === 'running') this.interrupted(error); }
    }, this.pollMs);
  }
  async cancel() {
    const current = this.state.job;
    if (this.disposed || !current?.cancellable || operationTerminal(current) || this.state.phase !== 'running') return;
    const epoch = this.epoch;
    try {
      const job = await this.api.cancel(this.role, current.job_id);
      if (epoch === this.epoch) {
        if (job.job_id !== current.job_id) throw new Error('OPERATION_ID_MISMATCH');
        this.accept(job);
      }
    } catch (error) { if (epoch === this.epoch && this.state.phase === 'running') this.interrupted(error); }
  }
  async inspectReceipt() {
    const operationId = this.state.operationId;
    if (this.disposed || !operationId || this.state.phase === 'submitting') return;
    const epoch = ++this.epoch;
    clearTimeout(this.timer);
    try {
      const current = await this.api.current(this.role);
      if (epoch !== this.epoch) return;
      if (current.busy) {
        this.update({ phase: 'busy_elsewhere', recovered: true });
        this.timer = setTimeout(() => { if (epoch === this.epoch) void this.inspectReceipt(); }, this.pollMs);
        return;
      }
      this.update({ phase: 'submitting', job: null, error: null, recovered: true });
      const method = this.role === 'save' ? 'save.operation' : 'runtime.live_add_status';
      const result = await this.api.execute(this.role === 'save'
        ? { method: 'save.operation', params: { plan_id: operationId } }
        : { method: 'runtime.live_add_status', params: { operation_id: operationId } });
      if (epoch !== this.epoch) return;
      if (!result || !('job_id' in result) || result.kind !== method) throw new Error('RECEIPT_JOB_EXPECTED');
      this.accept(result); this.schedule(epoch);
    } catch (error) { if (epoch === this.epoch) this.interrupted(error); }
  }
  async recover() {
    // A job this observer is already polling needs no recovery, and restarting
    // the epoch would reject the caller still waiting for it.
    if (this.disposed || this.state.phase === 'submitting' || this.state.phase === 'running') return;
    const epoch = ++this.epoch;
    clearTimeout(this.timer);
    this.update({ error: null, recovered: true });
    try {
      // Preserve an existing job identity. An initial/reloaded view can adopt the
      // latest public job, but must not infer it is a particular lost submission.
      if (this.state.job) {
        const id = this.state.job.job_id;
        const job = await this.api.snapshot(this.role, id);
        if (epoch !== this.epoch) return;
        if (job.job_id !== id) throw new Error('OPERATION_ID_MISMATCH');
        this.accept(job); this.schedule(epoch);
      } else await this.settleWithoutJob(epoch);
    } catch (error) {
      if (epoch !== this.epoch) return;
      if (!this.state.job || !String(error).includes(JOB_GONE)) { this.interrupted(error); return; }
      // A replaced worker no longer knows the job. Its identity is dead; the receipt or the current state decides.
      this.update({ job: null });
      await this.settleWithoutJob(epoch).catch(next => { if (epoch === this.epoch) this.interrupted(next); });
    }
  }
  private async settleWithoutJob(epoch: number) {
    const current = await this.api.current(this.role);
    if (epoch !== this.epoch) return;
    if (this.state.operationId) {
      // A lost acknowledgement cannot be correlated to an arbitrary latest job.
      await this.inspectReceipt();
    } else if (current.job) { this.accept(current.job); this.schedule(epoch); }
    else if (current.busy) {
      this.update({ phase: 'busy_elsewhere' });
      this.timer = setTimeout(() => { if (epoch === this.epoch) void this.recover(); }, this.pollMs);
    } else this.update({ phase: 'idle' });
  }
  dispose() {
    this.disposed = true; ++this.epoch; clearTimeout(this.timer);
    this.waiters.forEach(listener => listener(this.state)); this.waiters.clear(); this.listeners.clear();
  }
}
