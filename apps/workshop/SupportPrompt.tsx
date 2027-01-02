import React, { useEffect, useId, useState } from "react";
import { SupportWays, TeaCup } from "./SettingsSupport";
import { markPromptShown, stopSupportPrompts, useSupportPrompts } from "./support-prompts";

function SupportLine({ place }: { place: "update" | "use" }) {
  const [open, setOpen] = useState(false);
  const ways = useId();
  return (
    <aside className="support-prompt" data-support-prompt={place}>
      <div className="support-prompt-line">
        <TeaCup />
        <p>工具免费，觉得好用可以请作者喝杯茶。</p>
        <button type="button" className="support-prompt-open" aria-expanded={open} aria-controls={ways}
          onClick={() => setOpen(!open)}>
          {open ? "收起" : "请喝茶"}
        </button>
        <button type="button" className="support-prompt-stop" onClick={stopSupportPrompts}>不再询问</button>
      </div>
      {open && <div id={ways} className="support-prompt-ways"><SupportWays /></div>}
    </aside>
  );
}

/** Under the release notes, whenever a new version is offered. */
export function UpdateSupportPrompt() {
  return useSupportPrompts().history.kind === "asking" ? <SupportLine place="update" /> : null;
}

/** Under one confirmed success. `result` must be the value given to recordSupportUse. */
export function UseSupportPrompt({ result }: { result: string }) {
  const prompts = useSupportPrompts();
  const shown = prompts.history.kind === "asking" && !!result && prompts.result === result;
  useEffect(() => {
    if (shown) markPromptShown();
  }, [shown]);
  return shown ? <SupportLine place="use" /> : null;
}
