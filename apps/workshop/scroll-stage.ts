import { useSyncExternalStore } from "react";
import { initialScrollStage, type Sample, type ScrollPreviewStage } from "./model";

/** Cards of one kind share a view: R4 upgrade routes, or R5 repainting. */
type StageKind = "upgrade" | "revision";

const chosen: Partial<Record<StageKind, ScrollPreviewStage>> = {};
const listeners = new Set<() => void>();

const kindOf = (sample: Sample): StageKind | undefined =>
  sample.masterpieceUpgrade ? "upgrade" : sample.revisionPrediction ? "revision" : undefined;

/** The view a card shows: the player's last choice, or the one the search matched. */
export function resolveStage(sample: Sample, choice: ScrollPreviewStage | undefined): ScrollPreviewStage {
  const initial = initialScrollStage(sample);
  if (!choice || !kindOf(sample)) return initial;
  if (choice === "finishing_touches" && !sample.masterpieceUpgrade?.finishingEffects) return initial;
  return choice;
}

/** Choosing a view on one card changes every card of that kind. */
export function useScrollStage(sample: Sample): [ScrollPreviewStage, (stage: ScrollPreviewStage) => void] {
  const kind = kindOf(sample);
  const choice = useSyncExternalStore(
    (listener) => { listeners.add(listener); return () => listeners.delete(listener); },
    () => kind && chosen[kind],
  );
  return [resolveStage(sample, choice), (stage) => {
    if (!kind) return;
    chosen[kind] = stage;
    listeners.forEach((listener) => listener());
  }];
}
