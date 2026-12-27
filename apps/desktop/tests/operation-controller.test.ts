import { test } from 'node:test';
import assert from 'node:assert/strict';
import { OperationController } from '../src/operation-controller';
import { publicCurrentJob, requirePublicJob } from '../src/public-operation-jobs';
import type { ProtectedJob } from '../../../packages/contracts/protected-responses';
import type { OperationsApi } from '../src/operations-api';

const running: ProtectedJob = { job_id: 'a'.repeat(32), kind: 'runtime.search', state: 'running', sequence: 5,
  cancellable: true, progress: null, result: null, error: null };
const pause = () => new Promise(resolve => setTimeout(resolve, 20));
function api(overrides: Partial<OperationsApi> = {}): OperationsApi {
  return { current: async () => ({ job: null, busy: false }), snapshot: async () => running,
    cancel: async () => ({ ...running, sequence: 6, state: 'cancel_requested' }),
    execute: async () => { throw new Error('Unexpected submission'); }, ...overrides } as OperationsApi;
}

test('a queued discovery cannot take the result of an immediately completed read', async () => {
  const observer = new OperationController('save', api());
  try {
    const read = observer.run(async () => ({...running,kind:'save.backups',state:'completed',result:{backups: []}}));
    const scan = observer.run(async () => ({...running,kind:'save.discover',state:'completed',result:{saves: []}}));
    assert.deepEqual(await Promise.all([read,scan]), [{backups: []},{saves: []}]);
  } finally { observer.dispose(); }
});

test('a subscriber starting a new read cannot erase a terminal response', async () => {
  const observer = new OperationController('save', api());
  let next: ReturnType<typeof observer.run> | undefined;
  try {
    const unsubscribe = observer.subscribe(() => {
      if (observer.getSnapshot().phase !== 'completed') return;
      unsubscribe();
      next = observer.run(async () => ({...running,kind:'save.discover',state:'completed',result:{saves: []}}));
    });
    assert.deepEqual(await observer.run(async () => ({...running,kind:'save.backups',state:'completed',result:{backups: []}})), {backups: []});
    assert.deepEqual(await next, {saves: []});
  } finally { observer.dispose(); }
});

test('protected interruption retains job identity and never replays an operation', async () => {
  let submits = 0, available = false;
  const controller = new OperationController('runtime', api({ snapshot: async (_role, id) => {
    assert.equal(id, running.job_id);
    if (!available) throw new Error('Transport unavailable');
    return { ...running, state: 'completed', sequence: 7, result: { candidate: null } };
  } }), 1);
  try {
    await controller.start(async () => { submits++; return running; }); await pause();
    assert.equal(controller.getSnapshot().phase, 'interrupted');
    assert.equal(controller.getSnapshot().job!.state, 'running'); assert.equal(controller.canStart(), false);
    assert.equal(await controller.start(async () => { submits++; return running; }), false);
    available = true;
    assert.equal(await controller.readyForRead(() => false),false);
    assert.equal(controller.getSnapshot().phase, 'completed');
    assert.equal(await controller.readyForRead(() => true),true);
    assert.equal(submits, 1);
  } finally { controller.dispose(); }
});

test('a refused submission does not lock later operations, and a running job still does', async () => {
  let busy = false;
  const controller = new OperationController('runtime', api({
    current: async () => (busy ? { job: running, busy: true } : { job: null, busy: false }),
  }), 1, 20);
  try {
    await assert.rejects(controller.run(async () => { throw new Error('INVALID_REQUEST: refused'); }));
    assert.equal(controller.getSnapshot().phase, 'interrupted');
    // The next operation settles the interruption by reading, then proceeds.
    assert.equal(await controller.run(async () => null), null);
    await assert.rejects(controller.run(async () => { throw new Error('INVALID_REQUEST: refused'); }));
    busy = true;
    await assert.rejects(controller.run(async () => null), /BUSY/);
  } finally { controller.dispose(); }
});

test('an action queues behind a running read and starts once it completes', async () => {
  let finished = false;
  const controller = new OperationController('runtime', api({
    snapshot: async () => (finished ? { ...running, state: 'completed', sequence: 6, result: { candidate: null } } : running),
  }), 1, 5_000);
  try {
    await controller.start(async () => running);
    assert.equal(controller.canStart(), false);
    let ran = 0;
    const queued = controller.run(async () => { ran++; return null; });
    await pause();
    assert.equal(ran, 0, 'the queued action waits for the running job');
    finished = true;
    assert.equal(await queued, null);
    assert.equal(ran, 1, 'it then runs exactly once');
  } finally { controller.dispose(); }
});

test('stale polling cannot undo cancellation, and save writes cannot be cancelled', async () => {
  let cancels = 0;
  const controller = new OperationController('runtime', api({ cancel: async () => {
    cancels++; return { ...running, state: 'cancel_requested', sequence: 6 };
  } }), 1);
  try {
    await controller.start(async () => running); await controller.cancel(); await pause();
    assert.equal(controller.getSnapshot().job!.state, 'cancel_requested'); assert.equal(cancels, 1);
  } finally { controller.dispose(); }
  const save = new OperationController('save', api({ cancel: async () => { throw new Error('Must not cancel writes'); } }), 10000);
  try { await save.start(async () => ({ ...running, kind: 'save.commit', cancellable: false })); await save.cancel(); }
  finally { save.dispose(); }
});

test('lost commit acknowledgement recovers only the exact durable receipt', async () => {
  const operationId = 'b'.repeat(32), commands: string[] = [];
  const controller = new OperationController('save', api({ execute: async command => {
    commands.push(command.method); assert.equal(command.method, 'save.operation');
    assert.deepEqual(command.params, { plan_id: operationId });
    return { ...running, kind: 'save.operation', state: 'completed', cancellable: false,
      result: { operation_id: operationId, save_id: 'c'.repeat(64), commit_status: 'unknown', warning: null, details: {} } };
  } }), 1);
  try {
    await controller.start(async () => { throw new Error('Acknowledgement lost'); }, operationId); await controller.recover();
    assert.equal(controller.getSnapshot().phase, 'completed');
    assert.equal((controller.getSnapshot().result as { commit_status: string }).commit_status, 'unknown');
    assert.deepEqual(commands, ['save.operation']);
  } finally { controller.dispose(); }
});

test('reload observes the current public job and does not resurrect a disposed observer', async () => {
  let resolveCurrent!: (value: { job: ProtectedJob; busy: boolean }) => void;
  const controller = new OperationController('runtime', api({ current: () => new Promise(resolve => { resolveCurrent = resolve; }) }), 1);
  const recovery = controller.recover(); controller.dispose(); resolveCurrent({ job: running, busy: true });
  await recovery; assert.equal(controller.getSnapshot().job, null);
  const reloaded = new OperationController('runtime', api({ current: async () => ({ job: { ...running, state: 'completed' }, busy: false }) }), 1);
  try { await reloaded.recover(); assert.equal(reloaded.getSnapshot().phase, 'completed'); assert.equal(reloaded.getSnapshot().recovered, true); }
  finally { reloaded.dispose(); }
});

test('private job recovery exposes neither template data nor raw candidate/cache payloads', () => {
  for (const kind of ['save.template', 'save.cached_grace', 'runtime.export'] as const) {
    const privateJob = { ...running, kind, result: { template_hex: 'private bytes' } } as unknown as ProtectedJob;
    assert.throws(() => requirePublicJob(privateJob), /PRIVATE_OPERATION_JOB/);
    assert.deepEqual(publicCurrentJob(privateJob), { job: null, busy: true });
    assert.deepEqual(publicCurrentJob({ ...privateJob, state: 'completed' }), { job: null, busy: false });
  }
  assert.deepEqual(publicCurrentJob(running), { job: running, busy: true });
});

test('recovering while a job is polled leaves its waiter to finish', async () => {
  let finished = false;
  const controller = new OperationController('runtime', api({
    snapshot: async () => (finished ? { ...running, state: 'completed', sequence: 6, result: { candidate: null } } : running),
  }), 1, 5_000);
  try {
    const waiting = controller.run(async () => running);
    await pause();
    // Another panel recovers before starting its own action.
    await controller.recover();
    finished = true;
    assert.deepEqual(await waiting, { candidate: null });
  } finally { controller.dispose(); }
});

test('a job lost with its worker does not lock later operations', async () => {
  let replaced = false;
  const controller = new OperationController('runtime', api({ snapshot: async () => {
    throw new Error(replaced ? 'OPERATION_REJECTED: Unknown operation job' : 'Transport unavailable');
  } }), 1, 20);
  try {
    await controller.start(async () => running); await pause();
    assert.equal(controller.getSnapshot().phase, 'interrupted');
    replaced = true;
    const done = { ...running, job_id: 'b'.repeat(32), state: 'completed' as const, result: { candidate: null } };
    assert.deepEqual(await controller.run(async () => done), { candidate: null });
  } finally { controller.dispose(); }
});
