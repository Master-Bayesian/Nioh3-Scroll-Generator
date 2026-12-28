import React from "react";
import { installedEffects, pc30001 } from "../tauri/pc30001-data";
import { CompletionForecastPanel } from "./CompletionForecastPanel";
import { useCompletionForecast } from "./use-completion-forecast";
import { data } from "./model";
import { localize, useUiLocale } from "./presentation";
import { scrollEffectName } from "./scroll-effect-labels";
import { parseScrollRecordSlots } from "./scroll-route-ui";

const effectName = (id: number) => {
  const installed = installedEffects.get(id);
  if (installed) return scrollEffectName({ id, name: installed.name });
  return (!pc30001 && data.editorEffects.find((e) => e.id === String(id))?.name) || localize("未知词条");
};

/** Read-only round-by-round forecast of ordinary clears; never returns an install or write action. */
export function ScrollCompletion({ recordHex, identity, draftChanged = false, pending = false }: {
  recordHex?: string;
  identity: string;
  draftChanged?: boolean;
  pending?: boolean;
}) {
  useUiLocale();
  // A transient worker read locks inputs without invalidating the confirmed path.
  const scope = JSON.stringify([identity, recordHex, draftChanged]);
  const { engine, state } = useCompletionForecast(scope, recordHex);
  return (
    <details className="module blue editor-section scroll-completion" name="editor-section"
      onToggle={event => { if (!event.currentTarget.open) engine.stop(); }}>
      <summary>逐轮观星</summary>
      <div className="editor-section-body">
        <CompletionForecastPanel key={scope} engine={engine} state={state} name={effectName} disabled={draftChanged}
          recordHex={recordHex} pc3={pc30001} attempts={parseScrollRecordSlots(recordHex)?.attempts} routeBusy={pending} />
      </div>
    </details>
  );
}
