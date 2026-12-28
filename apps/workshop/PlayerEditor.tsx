import { legacyTitleStatus, reconcileTitleHint, retainedId, titleStatus, titleStorageKey, type Receipt } from "./title-progress-model";
import React, {useLayoutEffect, useRef, useState} from "react";
import { PrestigeEditor } from "./PrestigeEditor";
import { ShuraJadeEditor } from "./ShuraJadeEditor";
import {PlayerResourcesEditor,type ResourceSection} from "./PlayerResourcesEditor";
import { localize, useUiLocale } from "./presentation";
import "./player-editor.css";
import { requestDeparture } from "./review-departure";

/** Player resources have a separate entry point from equipment and item records. */
export function PlayerEditor({ onBusy, initialSection = "prestige", jadeMode = "save" }: {
  jadeMode?: "live" | "save";
  onBusy?: (value: boolean) => void;
  initialSection?: "prestige" | "shura_jade" | ResourceSection;
}) {
  useUiLocale();
  const [section,setSection]=useState<"prestige"|"shura_jade"|ResourceSection>(initialSection),[busy,setBusy]=useState(false);
  const [departureError, setDepartureError] = useState("");
  function choose(next: typeof section) {
    if (next === section || busy) return;
    const leave = () => { setDepartureError(""); setSection(next); };
    if (section === "shura_jade") requestDeparture(["jade"], leave, setDepartureError);
    else leave();
  }
  const [retry, setRetry] = useState(0);
  const generation = useRef(0);
  const [validation, setValidation] = useState<{
    section: typeof section; generation: number; state: "checking" | "blocked" | "clear";
  }>({ section, generation: 0, state: "checking" });
  const titleFence = validation.section === section ? validation.state : "checking";
  const recheckTitle = () => {
    ++generation.current; // Invalidate deferred callbacks even before React commits the next render.
    setRetry(count => count + 1);
  };
  useLayoutEffect(() => {
    const check = ++generation.current;
    setValidation({ section, generation: check, state: "checking" });
    if (section === "prestige") return;
    const finish = (clear: boolean, global?: Receipt) => {
      if (generation.current !== check) return;
      let allowed = false;
      try {
        const hint = global ? reconcileTitleHint(localStorage, global) : retainedId(localStorage);
        allowed = clear && !hint;
      } catch { /* Unreadable or conflicting ownership remains blocked. */ }
      setValidation({ section, generation: check, state: allowed ? "clear" : "blocked" });
    };
    void titleStatus().then(receipt => finish(receipt.state === "none" && !receipt.operation_id, receipt),
      error => finish(legacyTitleStatus(error)));
    const changed = (event: StorageEvent) => {
      if (event.key === null || event.key === titleStorageKey) recheckTitle();
    };
    window.addEventListener("storage", changed);
    return () => {
      generation.current++;
      window.removeEventListener("storage", changed);
    };
  }, [section, retry]);
  const activity=(active:boolean)=>{setBusy(active);onBusy?.(active);};
  return <main className="player-editor" aria-label="人物编辑">
    {departureError && <p role="alert">{departureError}</p>}
    <div className="page-bar">
    <header className="player-editor-heading">
      <h2>人物编辑</h2>
    </header>
    <div className="player-editor-sections" role="tablist" aria-label="人物编辑功能">
      <button id="player-prestige-tab" role="tab" aria-selected={section==="prestige"} disabled={busy}
        onClick={()=>choose("prestige")} aria-controls="player-prestige-panel" className={section==="prestige"?"active":""}>
        称号与恩惠点数<small>九类称号进度与恩惠点数</small>
      </button>
      <button id="player-ingot-tab" role="tab" aria-selected={section==="ingot"} disabled={busy}
        onClick={()=>choose("ingot")} aria-controls="player-ingot-panel" className={section==="ingot"?"active":""}>
        灵银地金<small>储存的精华</small>
      </button>
      <button id="player-glory-tab" role="tab" aria-selected={section==="glory"} disabled={busy}
        onClick={()=>choose("glory")} aria-controls="player-glory-panel" className={section==="glory"?"active":""}>
        武功与武家<small>武功余额与武家阶级</small>
      </button>
      <button id="player-fragments-tab" role="tab" aria-selected={section==="fragments"} disabled={busy}
        onClick={()=>choose("fragments")} aria-controls="player-fragments-panel" className={section==="fragments"?"active":""}>
        常世的残思<small>魂核与守护灵觉醒资源</small>
      </button>
      <button id="player-shura-jade-tab" role="tab" aria-selected={section==="shura_jade"} disabled={busy}
        onClick={()=>choose("shura_jade")} aria-controls="player-shura-jade-panel" className={section==="shura_jade"?"active":""}>
        修罗血玉<small>持有数量与累计恩惠</small>
      </button>
    </div>
    </div>
    {section !== "prestige" && titleFence === "blocked" &&
      <p role="status">{localize("请到“称号与恩惠点数”核对上次修改。")}</p>}
    {section==="prestige"?<div id="player-prestige-panel" role="tabpanel" aria-labelledby="player-prestige-tab">
      <PrestigeEditor onBusy={activity} /></div>
      :section==="shura_jade"?<div id="player-shura-jade-panel" role="tabpanel" aria-labelledby="player-shura-jade-tab">
        <ShuraJadeEditor initialMode={jadeMode} titleBlocked={titleFence !== "clear"} onBusy={activity} /></div>
      :<div id={"player-"+section+"-panel"} role="tabpanel" aria-labelledby={"player-"+section+"-tab"}>
        <PlayerResourcesEditor titleBlocked={titleFence !== "clear"} titleGeneration={validation.generation}
          isTitleCheckCurrent={check => check === generation.current}
          recheckTitle={recheckTitle} section={section} onBusy={activity}/></div>}
  </main>;
}
