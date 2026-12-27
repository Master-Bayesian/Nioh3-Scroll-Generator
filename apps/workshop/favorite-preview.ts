import { useEffect, useState } from "react";
import { sampleKey } from "../desktop/src/sample-key";
import { previewSeed } from "./desktop-bridge";
import type { Sample } from "./model";

export type FavoriteView = {
  kind: "current" | "refreshing" | "refreshed" | "unavailable";
  sample: Sample;
};

type Batch = {
  source: Sample[];
  context: string;
  attempt: number;
  results: Map<Sample, FavoriteView>;
};

// A context digest is a display hint only. The worker must issue the actual
// reference on an explicit cart action. Never rewrite the original favorite.
export function needsFavoritePreview(saved: Sample, context: string | undefined) {
  return (saved.revision === 1 || saved.revision === 2) && (!context || saved.previewContext !== context);
}

export function checkedFavoritePreview(saved: Sample, fresh: Sample, context: string): Sample {
  if (!context || fresh.previewContext !== context || !fresh.backend?.candidateId ||
      fresh.backend.referenceId || fresh.backend.jobId || !fresh.backend.installable ||
      sampleKey(saved) !== sampleKey(fresh) || saved.record_type !== fresh.record_type ||
      saved.revision !== fresh.revision || saved.mode_mask !== fresh.mode_mask ||
      (saved.enemyVariant ?? "solo") !== fresh.enemyVariant)
    throw new Error("PC30001_CONTEXT_MISMATCH");
  // A saved search may have selected a particular projection. Keep it only
  // when it exists on the newly generated candidate.
  const stage = saved.searchStage;
  if (stage === "first_clear" ||
      (stage === "revision" && fresh.revisionPrediction) ||
      (stage === "finishing_touches" && fresh.masterpieceUpgrade?.finishingEffects))
    return { ...fresh, searchStage: stage };
  return fresh;
}

export function useFavoritePreviews(items: Sample[], active: boolean, context?: string) {
  const [batch, setBatch] = useState<Batch>();
  const [attempt, setAttempt] = useState(0);
  const current = batch?.source === items && batch.context === context && batch.attempt === attempt;
  useEffect(() => {
    if (!active || !context) return;
    let disposed = false;
    const results = new Map<Sample, FavoriteView>();
    async function replay(digest: string) {
      for (const saved of items) {
        if (!needsFavoritePreview(saved, digest)) continue;
        let view: FavoriteView;
        try {
          const fresh = await previewSeed(Number(saved.seed), saved.rarity, saved.level ?? 180,
            false, saved.enemyVariant ?? "solo", saved.playthrough ?? 3, saved);
          view = { kind: "refreshed", sample: checkedFavoritePreview(saved, fresh, digest) };
        } catch {
          view = { kind: "unavailable", sample: saved };
        }
        if (disposed) return;
        results.set(saved, view);
        setBatch({ source: items, context: digest, attempt, results: new Map(results) });
      }
    }
    void replay(context);
    return () => { disposed = true; };
  }, [active, items, context, attempt]);
  const views = items.map((sample): FavoriteView => {
    if (!active || !needsFavoritePreview(sample, context)) return { kind: "current", sample };
    if (!context) return { kind: "unavailable", sample };
    return (current && batch.results.get(sample)) || { kind: "refreshing", sample };
  });
  return { views, retry: () => setAttempt(n => n + 1) };
}
