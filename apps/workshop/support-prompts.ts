import { useSyncExternalStore } from "react";

/**
 * When the optional tip line may appear. Nothing here gates a feature.
 *
 * One opt-out covers every prompt. It stays in the app's WebView storage, which
 * survives updates, and it is never sent anywhere. Settings keeps its support
 * panel either way, because the player opens that panel themselves.
 */
export const USES_BEFORE_PROMPT = 10;
export const DAYS_BEFORE_PROMPT = 3;
export const PROMPT_INTERVAL_MS = 30 * 24 * 60 * 60 * 1000;
export const storageKey = "nioh3-support-prompts";

/** `silent` cannot remember an opt-out, so it never asks. */
export type SupportHistory =
  | { kind: "asking"; uses: number; days: readonly string[]; shownAt: number | null }
  | { kind: "opted_out" }
  | { kind: "silent" };

const fresh: SupportHistory = { kind: "asking", uses: 0, days: [], shownAt: null };
const isCount = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) >= 0;

export function parseHistory(text: string | null): SupportHistory {
  if (text === null) return fresh;
  try {
    const value = JSON.parse(text) as Record<string, unknown> | null;
    if (value?.kind === "opted_out") return { kind: "opted_out" };
    if (value?.kind === "asking" && isCount(value.uses) && (value.shownAt === null || isCount(value.shownAt)) &&
        Array.isArray(value.days) && value.days.every(day => typeof day === "string"))
      return { kind: "asking", uses: value.uses, days: value.days.slice(0, DAYS_BEFORE_PROMPT) as string[], shownAt: value.shownAt };
  } catch { /* Damaged text may have held an opt-out. */ }
  return { kind: "silent" };
}

function dayOf(now: Date): string {
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].join("-");
}

/** Counting stops at each threshold: nothing beyond the rule is kept. */
export function withUse(history: SupportHistory, now: Date): SupportHistory {
  if (history.kind !== "asking") return history;
  const day = dayOf(now);
  return {
    ...history,
    uses: Math.min(USES_BEFORE_PROMPT, history.uses + 1),
    days: history.days.length >= DAYS_BEFORE_PROMPT || history.days.includes(day) ? history.days : [...history.days, day],
  };
}

export function promptDue(history: SupportHistory, now: Date): boolean {
  return history.kind === "asking" && history.uses >= USES_BEFORE_PROMPT && history.days.length >= DAYS_BEFORE_PROMPT &&
    (history.shownAt === null || now.getTime() - history.shownAt >= PROMPT_INTERVAL_MS);
}

type Prompts = {
  history: SupportHistory;
  /** The one successful result that carries the line, until the next success. */
  result: string | null;
};
const listeners = new Set<() => void>();
let prompts: Prompts | undefined;

function current(): Prompts {
  if (!prompts) {
    let history: SupportHistory;
    try { history = parseHistory(localStorage.getItem(storageKey)); } catch { history = { kind: "silent" }; }
    prompts = { history, result: null };
  }
  return prompts;
}

function publish(next: Prompts) {
  let history = next.history;
  if (history.kind !== "silent" && history !== current().history) {
    try { localStorage.setItem(storageKey, JSON.stringify(history)); }
    catch { history = { kind: "silent" }; }
  }
  prompts = { ...next, history };
  listeners.forEach(listener => listener());
}

/** Call only after the app confirmed that something was written or added. */
export function recordSupportUse(result: string, now = new Date()) {
  const history = withUse(current().history, now);
  publish({ history, result: promptDue(history, now) ? result : null });
}

/** The interval starts when the line is really on screen. */
export function markPromptShown(now = new Date()) {
  const { history, result } = current();
  if (history.kind === "asking") publish({ history: { ...history, shownAt: now.getTime() }, result });
}

export function stopSupportPrompts() {
  publish({ history: { kind: "opted_out" }, result: null });
}

export function useSupportPrompts(): Prompts {
  return useSyncExternalStore(listener => {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  }, current);
}
