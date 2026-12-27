import { readCachedDrafts, type CachedDraft } from "./loadout-model";

export const draftStorageKey = "nioh3-workshop-cached-loadouts-v1";
type Store = Pick<Storage, "setItem" | "getItem">;
type Issue = "unavailable" | "quota" | "changed" | "unconfirmed" | "damaged";
export type DraftState =
  | { phase: "saved"; drafts: CachedDraft[] }
  | { phase: "dirty" | "saving"; drafts: CachedDraft[] }
  | { phase: "failed"; drafts: CachedDraft[]; issue: Issue; changed: boolean };

export function needsDraftSave(state: DraftState) {
  return state.phase === "failed" ? state.changed : state.phase !== "saved";
}

function decode(raw: string | null) {
  if (raw === null) return { drafts: [], damaged: false };
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { drafts: [], damaged: true };
  }
  const drafts = readCachedDrafts(parsed);
  return { drafts, damaged: !Array.isArray(parsed) || drafts.length !== parsed.length };
}

// v1 readers already hydrate from rawJson. Preserve that exact text, including
// whitespace, without doubling quota usage by serializing the parse as well.
function encode(drafts: CachedDraft[]) {
  return JSON.stringify(
    drafts.map((draft) =>
      draft.rawJson === null
        ? draft
        : {
            id: draft.id,
            name: draft.name,
            updatedAt: draft.updatedAt,
            rawJson: draft.rawJson,
          },
    ),
  );
}

/** One window can keep an unsaved list across panel teardown. A clean remount
 * always reopens storage so changes made elsewhere can be observed. */
export class LoadoutDrafts {
  private state: DraftState = { phase: "saved", drafts: [] };
  private base: string | null | undefined;
  private attempt: string | undefined;
  private damaged = false;
  private confirmed = new Set<CachedDraft>();

  constructor(
    private readonly getStore: () => Store = () => localStorage,
    private readonly publish: (state: DraftState) => void = () => {},
  ) {
    this.read();
  }

  snapshot = () => this.state;

  // Immutable updates preserve the exact object for each unchanged row.
  saved(draft: CachedDraft) {
    return this.confirmed.has(draft);
  }

  private update(state: DraftState) {
    if (!needsDraftSave(state)) this.confirmed = new Set(state.drafts);
    this.state = state;
    this.publish(state);
  }

  private read() {
    try {
      const raw = this.getStore().getItem(draftStorageKey);
      const { drafts, damaged } = decode(raw);
      this.base = raw;
      this.damaged = damaged;
      this.update(
        damaged
          ? { phase: "failed", drafts, issue: "damaged", changed: false }
          : { phase: "saved", drafts },
      );
    } catch {
      this.update({ phase: "failed", drafts: this.state.drafts, issue: "unavailable", changed: false });
    }
  }

  edit = (change: (current: CachedDraft[]) => CachedDraft[]) => {
    const drafts = change(this.state.drafts);
    this.update({ phase: "dirty", drafts });
    this.save();
  };

  retry = () => {
    if (this.state.phase !== "failed") return;
    if (this.state.changed) this.save();
    else this.read();
  };

  private save() {
    let drafts = this.state.drafts;
    this.update({ phase: "saving", drafts });
    const fail = (issue: Issue) => this.update({ phase: "failed", drafts, issue, changed: true });
    try {
      const storage = this.getStore();
      const actual = storage.getItem(draftStorageKey);
      if (this.base === undefined) {
        // A denied initial read is not evidence of an empty list. Only new
        // drafts could have been created, so append previously invisible rows.
        const previous = decode(actual);
        const ids = new Set(drafts.map((d) => d.id));
        if (previous.drafts.some((d) => ids.has(d.id))) return fail("changed");
        this.confirmed = new Set(previous.drafts);
        drafts = [...drafts, ...previous.drafts];
        this.base = actual;
        this.damaged = previous.damaged;
      }
      if (actual !== this.base && actual !== this.attempt) return fail("changed");
      if (this.damaged && this.base !== null) {
        // Retain the entire old representation before the first real edit.
        // Loading alone never writes a partial reconstruction back.
        const archive = draftStorageKey + "-unreadable";
        const existing = storage.getItem(archive);
        if (existing === null) storage.setItem(archive, this.base);
        if (storage.getItem(archive) !== this.base) return fail("damaged");
      }
      const next = encode(drafts);
      if (actual !== next) {
        if (storage.getItem(draftStorageKey) !== actual) return fail("changed");
        storage.setItem(draftStorageKey, next);
        this.attempt = next;
      }
      if (storage.getItem(draftStorageKey) !== next) return fail("unconfirmed");
      this.base = next;
      this.attempt = undefined;
      this.damaged = false;
      this.update({ phase: "saved", drafts });
    } catch (error) {
      fail(error instanceof Error && error.name === "QuotaExceededError" ? "quota" : "unavailable");
    }
  }
}

const listeners = new Set<() => void>();
let pending: LoadoutDrafts | undefined;
export const unsavedLoadouts = () => pending?.snapshot();
export const subscribeLoadouts = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export function openLoadouts() {
  if (pending) return pending;
  let cache: LoadoutDrafts | undefined;
  cache = new LoadoutDrafts(undefined, (state) => {
    if (!cache || state.phase === "saving" || state.phase === "dirty") return;
    // An initial read has no owner until the constructor returns.
    if (state.phase === "failed" && state.changed) pending = cache;
    else if (pending === cache) pending = undefined;
    for (const listener of listeners) listener();
  });
  return cache;
}
