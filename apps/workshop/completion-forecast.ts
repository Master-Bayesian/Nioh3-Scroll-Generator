import type { ScrollCompletionPrediction } from "../../packages/contracts/protected-responses";
import { parseScrollRecordSlots } from "./scroll-route-ui";

export type Prediction = ScrollCompletionPrediction["completion_prediction"];
export type Offer = Prediction["candidates"][number];
export type Choice = number | null;
export type Row = { prediction: Prediction; choice: Choice; extra: boolean };
export type Alternative = { choice: Choice; next: Prediction };
export type ForecastConnection = { context: string; predict: (record: string) => Promise<Prediction> };
export const FIRST_ROUNDS = 5;
export const MAX_ROUNDS = 10;
export const CACHE_LIMIT = 48;
const HISTORY_LIMIT = 6;
const MAX_BRANCHES = 8;

type Path = { rows: Row[]; focus: number; limit: number; replenish: boolean };
type Activity = "idle" | "forecasting" | "comparing" | "stopping";
type Outcome = "initial" | "complete" | "depleted" | "stopped" | "error";
export type Forecast = Path & {
  activity: Activity;
  outcome: Outcome;
  alternatives: Alternative[];
  error: unknown;
  canUndo: boolean;
};
const initial = (): Forecast => ({
  rows: [], focus: 0, limit: FIRST_ROUNDS, replenish: false,
  activity: "idle", outcome: "initial", alternatives: [], error: null, canUndo: false,
});

export function branchOf(row: Row) {
  const branch = row.prediction.branches.find(branch => branch.choice === row.choice);
  if (!branch) throw Error("COMPLETION_RESULT_EXPECTED");
  return branch;
}

// A virtual attempt is opt-in and lives only in a read-only prediction
// request. Preserve all other bytes, including the hidden empty-slot tail.
function nextInput(hex: string, replenish: boolean) {
  const parsed = parseScrollRecordSlots(hex);
  if (!parsed) throw Error("COMPLETION_RESULT_EXPECTED");
  if (parsed.attempts > 0) return { record: hex, extra: false };
  if (!replenish) return null;
  const offset = 0x33 * 2;
  return { record: hex.slice(0, offset) + "01" + hex.slice(offset + 2), extra: true };
}

function validateStep(input: string, step: Prediction) {
  const source = parseScrollRecordSlots(input);
  const choices = new Set<Choice>([null, ...step.candidates.map(effect => effect.slot)]);
  if (!source || !step.ordinary_completion_only || source.attempts !== step.attempts ||
      source.counter !== step.counter || step.branches.length > MAX_BRANCHES ||
      choices.size !== step.candidates.length + 1 || step.branches.length !== choices.size) {
    throw Error("COMPLETION_RESULT_EXPECTED");
  }
  for (const branch of step.branches) {
    const after = parseScrollRecordSlots(branch.record_hex);
    if (!choices.delete(branch.choice) || !after ||
        after.counter !== source.counter + 1 || after.attempts !== source.attempts - 1) {
      throw Error("COMPLETION_RESULT_EXPECTED");
    }
  }
}

// Retain one line of play and only the immediate alternatives of its active
// round. A new choice consumes its own post-painting record, never a set of
// displayed effect IDs. This object belongs to one saved record and snapshot.
export class CompletionForecast {
  private view = initial();
  private readonly listeners = new Set<() => void>();
  private readonly cache = new Map<string, Prediction>();
  private readonly history: (Path & Pick<Forecast, "outcome" | "error">)[] = [];
  private context?: string;
  private active?: AbortController;

  constructor(private readonly root: string, private readonly connect: (signal: AbortSignal) => Promise<ForecastConnection>) {}

  subscribe = (fn: () => void) => {
    this.listeners.add(fn);
    return () => { this.listeners.delete(fn); };
  };
  snapshot = () => this.view;
  get cacheSize() { return this.cache.size; }

  private update(change: Partial<Forecast>) {
    this.view = { ...this.view, ...change, canUndo: this.history.length > 0 };
    for (const notify of this.listeners) notify();
  }

  private async read(record: string, connection: ForecastConnection, signal: AbortSignal) {
    signal.throwIfAborted();
    const key = record.toLowerCase();
    const prior = this.cache.get(key);
    const step = prior ?? await connection.predict(record);
    signal.throwIfAborted();
    if (!prior) validateStep(record, step);
    this.cache.delete(key);
    this.cache.set(key, step);
    if (this.cache.size > CACHE_LIMIT) {
      const oldest = this.cache.keys().next();
      if (!oldest.done) this.cache.delete(oldest.value);
    }
    return step;
  }

  private async run(activity: "forecasting" | "comparing", path: Path) {
    if (this.active) return;
    const previous = this.view;
    const owner = new AbortController();
    const { signal } = owner;
    this.active = owner;
    this.update({ ...path, alternatives: [], activity, error: null, outcome: "initial" });
    try {
      const connection = await this.connect(signal);
      signal.throwIfAborted();
      if (this.context !== undefined && this.context !== connection.context) {
        this.cache.clear();
        this.history.length = 0;
        this.context = connection.context;
        this.update({ ...initial(), activity });
        throw Error("COMPLETION_CONTEXT_CHANGED");
      }
      this.context = connection.context;
      if (activity === "comparing") {
        const row = path.rows[path.focus];
        for (const branch of row.prediction.branches) {
          const input = nextInput(branch.record_hex, path.replenish);
          if (!input) continue;
          const next = await this.read(input.record, connection, signal);
          signal.throwIfAborted();
          this.update({ alternatives: [...this.view.alternatives, { choice: branch.choice, next }] });
        }
      } else {
        let rows = path.rows;
        while (rows.length < path.limit) {
          const record = rows.length ? branchOf(rows[rows.length - 1]).record_hex : this.root;
          const input = nextInput(record, path.replenish);
          if (!input) break;
          const prediction = await this.read(input.record, connection, signal);
          signal.throwIfAborted();
          rows = [...rows, { prediction, choice: null, extra: input.extra }];
          this.update({ rows });
        }
      }
      this.update(activity === "comparing" ? { outcome: previous.outcome, error: previous.error } : { outcome: this.endState() });
    } catch (error) {
      this.update(signal.aborted ? { outcome: "stopped" } : { outcome: "error", error });
    } finally {
      this.active = undefined;
      this.update({ activity: "idle" });
    }
  }

  private endState(): Outcome {
    const { rows, replenish, limit } = this.view;
    if (!replenish && rows.length < limit) return "depleted";
    return "complete";
  }

  start(replenish = false) {
    if (this.active) return;
    this.history.length = 0;
    this.cache.clear();
    return this.run("forecasting", { rows: [], focus: 0, limit: FIRST_ROUNDS, replenish });
  }

  extend(assumeExtra = false) {
    if (this.active) return;
    const { rows, focus, limit, replenish } = this.view;
    if (!rows.length || rows.length >= MAX_ROUNDS) return;
    const next = rows.length === limit ? MAX_ROUNDS : limit;
    const needsExtra = rows[rows.length - 1].prediction.attempts === 1;
    if (needsExtra && !replenish && !assumeExtra) return;
    return this.run("forecasting", { rows, focus, limit: next, replenish: replenish || (assumeExtra && needsExtra) });
  }

  visit(index: number) {
    if (!this.active && Number.isInteger(index) && this.view.rows[index]) {
      this.update({ focus: index, alternatives: [] });
    }
  }

  choose(choice: Choice) {
    if (this.active) return;
    const { rows, focus, limit, replenish } = this.view;
    const current = rows[focus];
    if (!current || current.choice === choice ||
        !current.prediction.branches.some(b => b.choice === choice)) return;
    this.history.push({ rows, focus, limit, replenish, outcome: this.view.outcome, error: this.view.error });
    if (this.history.length > HISTORY_LIMIT) this.history.shift();
    const prefix = [...rows.slice(0, focus), { ...current, choice }];
    return this.run("forecasting", { rows: prefix, focus, limit, replenish });
  }

  compare() {
    const { rows, focus, limit, replenish } = this.view;
    if (this.active || !rows[focus] || focus + 1 >= MAX_ROUNDS ||
        (!replenish && rows[focus].prediction.attempts === 1)) return;
    return this.run("comparing", { rows, focus, limit, replenish });
  }

  undo() {
    if (this.active) return;
    const previous = this.history.pop();
    if (previous) this.update({ ...previous, alternatives: [] });
  }

  stop() {
    if (!this.active || this.active.signal.aborted) return;
    this.active.abort();
    this.update({ activity: "stopping" });
  }
}
