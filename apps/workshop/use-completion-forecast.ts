import { useEffect, useMemo, useRef, useSyncExternalStore } from "react";
import { pc30001 } from "../tauri/pc30001-data";
import { CompletionForecast } from "./completion-forecast";
import { saveObserver } from "./save-workspace";

// Only one read may own the worker, even when the player switches scrolls
// before the previous read returns. Check the new context on each action.
export function useCompletionForecast(scope: string, recordHex?: string) {
  const pending = useRef<Promise<unknown> | null>(null);
  const engine = useMemo(() => {
    const method = pc30001 ? "save.scroll_completion_predict" : "runtime.scroll_completion_predict";
    return new CompletionForecast(recordHex ?? "", async signal => {
      await pending.current?.catch(() => {});
      signal.throwIfAborted();
      const { context } = await window.nioh.handshake();
      const context_digest = context.context_digest;
      return {
        context: JSON.stringify([scope, method, context_digest]),
        predict: async record => {
          const call = () => window.operations.execute({ method, params: { record_hex: record, context_digest } });
          // The forecast page's own projection reads through the same worker.
          const read = pc30001 && saveObserver ? saveObserver.run(call) : call();
          pending.current = read;
          try {
            const reply = await read;
            if (!reply || !("completion_prediction" in reply)) throw Error("COMPLETION_RESULT_EXPECTED");
            return reply.completion_prediction;
          } finally {
            if (pending.current === read) pending.current = null;
          }
        },
      };
    });
  }, [scope, recordHex]);
  useEffect(() => () => engine.stop(), [engine]);
  const state = useSyncExternalStore(engine.subscribe, engine.snapshot);
  return { engine, state };
}
