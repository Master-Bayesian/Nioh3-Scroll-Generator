import { legacyTitleStatus, retainedId, titleStatus } from "./title-progress-model";
import React, {useEffect, useState} from "react";
import { PrestigeEditor } from "./PrestigeEditor";
import { ShuraJadeEditor } from "./ShuraJadeEditor";
import {PlayerResourcesEditor,type ResourceSection} from "./PlayerResourcesEditor";
import { localize, useUiLocale } from "./presentation";
import "./player-editor.css";

/** Player resources have a separate entry point from equipment and item records. */
export function PlayerEditor({ onBusy, initialSection = "prestige", jadeMode = "save" }: {
  jadeMode?: "live" | "save";
  onBusy?: (value: boolean) => void;
  initialSection?: "prestige" | "shura_jade" | ResourceSection;
}) {
  useUiLocale();
  const [section,setSection]=useState<"prestige"|"shura_jade"|ResourceSection>(initialSection),[busy,setBusy]=useState(false);
  const [titleFence, setTitleFence] = useState<"checking" | "blocked" | "clear">("checking");
  useEffect(() => {
    if (section === "prestige") {
      setTitleFence("checking");
      return;
    }
    let active = true;
    void titleStatus().then(receipt => {
      if (active) setTitleFence(receipt.state === "none" && !retainedId(localStorage) ? "clear" : "blocked");
    }).catch(error => {
      if (!active) return;
      try {
        setTitleFence(legacyTitleStatus(error) &&
          !retainedId(localStorage) ? "clear" : "blocked");
      } catch { setTitleFence("blocked"); }
    });
    return () => { active = false; };
  }, [section]);
  const activity=(active:boolean)=>{setBusy(active);onBusy?.(active);};
  return <main className="player-editor" aria-label="人物编辑">
    <header className="player-editor-heading">
      <h2>人物编辑</h2>
    </header>
    <div className="player-editor-sections" role="tablist" aria-label="人物编辑功能">
      <button id="player-prestige-tab" role="tab" aria-selected={section==="prestige"} disabled={busy}
        onClick={()=>setSection("prestige")} aria-controls="player-prestige-panel" className={section==="prestige"?"active":""}>
        称号与恩惠点数<small>九类称号进度与恩惠点数</small>
      </button>
      <button id="player-ingot-tab" role="tab" aria-selected={section==="ingot"} disabled={busy}
        onClick={()=>setSection("ingot")} aria-controls="player-ingot-panel" className={section==="ingot"?"active":""}>
        灵银地金<small>储存的精华</small>
      </button>
      <button id="player-glory-tab" role="tab" aria-selected={section==="glory"} disabled={busy}
        onClick={()=>setSection("glory")} aria-controls="player-glory-panel" className={section==="glory"?"active":""}>
        武功与武家<small>武功余额与武家阶级</small>
      </button>
      <button id="player-fragments-tab" role="tab" aria-selected={section==="fragments"} disabled={busy}
        onClick={()=>setSection("fragments")} aria-controls="player-fragments-panel" className={section==="fragments"?"active":""}>
        常世的残思<small>魂核与守护灵觉醒资源</small>
      </button>
      <button id="player-shura-jade-tab" role="tab" aria-selected={section==="shura_jade"} disabled={busy}
        onClick={()=>setSection("shura_jade")} aria-controls="player-shura-jade-panel" className={section==="shura_jade"?"active":""}>
        修罗血玉<small>持有数量与累计恩惠</small>
      </button>
    </div>
    {section !== "prestige" && titleFence === "blocked" &&
      <p role="status">{localize("请到“称号与恩惠点数”核对上次修改。")}</p>}
    {section==="prestige"?<div id="player-prestige-panel" role="tabpanel" aria-labelledby="player-prestige-tab">
      <PrestigeEditor onBusy={activity} /></div>
      :section==="shura_jade"?<div id="player-shura-jade-panel" role="tabpanel" aria-labelledby="player-shura-jade-tab">
        <ShuraJadeEditor initialMode={jadeMode} titleBlocked={titleFence !== "clear"} onBusy={activity} /></div>
      :<div id={"player-"+section+"-panel"} role="tabpanel" aria-labelledby={"player-"+section+"-tab"}>
        <PlayerResourcesEditor titleBlocked={titleFence !== "clear"} section={section} onBusy={activity}/></div>}
  </main>;
}
