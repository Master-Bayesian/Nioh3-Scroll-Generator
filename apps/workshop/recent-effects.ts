import { useSyncExternalStore } from "react";

/**
 * Affixes the player actually chose, newest first (#88). Only IDs are stored, in
 * the app's WebView storage, which survives updates. Scroll and equipment
 * affixes keep separate lists. The list never decides what may be used: a
 * picker offers an entry only when its current scope already contains it.
 */
export type RecentKind = "scroll" | "equipment";
export const RECENT_LIMIT = 20;
/** Keeps the full list close. The rest is still used once a slot rules out newer entries. */
export const RECENT_SHOWN = 8;

const KINDS: readonly RecentKind[] = ["scroll", "equipment"];
const EMPTY_SLOT = 0xffffffff;
const NONE: readonly number[] = [];
const listeners = new Set<() => void>();
const cache = new Map<RecentKind, readonly number[]>();
const storageKey = (kind: RecentKind) => "nioh3-recent-effects-" + kind;
const isEffect = (id: unknown): id is number => Number.isInteger(id) && (id as number) >= 0 && (id as number) < EMPTY_SLOT;

/** Newest first, each ID once, at most RECENT_LIMIT. */
export function withRecent(ids: readonly number[], id: number): readonly number[] {
  return isEffect(id) ? [id, ...ids.filter(other => other !== id)].slice(0, RECENT_LIMIT) : ids;
}

export function parseRecent(text: string | null): readonly number[] {
  try {
    const value: unknown = JSON.parse(text || "[]");
    return Array.isArray(value) ? [...new Set(value.filter(isEffect))].slice(0, RECENT_LIMIT) : NONE;
  } catch {
    return NONE;
  }
}

/** Recent entries the current scope allows, in recent order. */
export function recentIn<C extends { id: number; disabledReason?: string }>(ids: readonly number[], candidates: readonly C[]): C[] {
  if (!ids.length) return [];
  const wanted = new Set(ids);
  const usable = new Map<number, C>();
  for (const candidate of candidates) if (wanted.has(candidate.id) && !candidate.disabledReason) usable.set(candidate.id, candidate);
  return ids.flatMap(id => usable.get(id) ?? []).slice(0, RECENT_SHOWN);
}

function read(kind: RecentKind): readonly number[] {
  let ids = cache.get(kind);
  if (!ids) {
    try { ids = parseRecent(localStorage.getItem(storageKey(kind))); } catch { ids = NONE; }
    cache.set(kind, ids);
  }
  return ids;
}

function write(kind: RecentKind, ids: readonly number[]) {
  cache.set(kind, ids);
  try { localStorage.setItem(storageKey(kind), JSON.stringify(ids)); } catch { /* Still works for this session. */ }
  listeners.forEach(listener => listener());
}

export function rememberEffect(kind: RecentKind, id: number) {
  const ids = read(kind);
  if (isEffect(id) && ids[0] !== id) write(kind, withRecent(ids, id));
}

export const clearRecentEffects = (kind: RecentKind) => write(kind, NONE);

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};
const snapshots = Object.fromEntries(KINDS.map(kind => [kind, () => read(kind)])) as Record<RecentKind, () => readonly number[]>;
export const useRecentEffects = (kind: RecentKind) => useSyncExternalStore(subscribe, snapshots[kind]);
