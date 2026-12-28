import React, {useEffect, useRef, useState} from "react";
import {skillMapPoints} from "../desktop/src/skill-capacity-api";
import type {SkillMarkerCommand, SkillMarkerOutcome, SkillMarkerStatus} from "../desktop/src/skill-capacity-api";
import type {EraIndex, Report, Target} from "./skill-capacity-model";
import {itemName} from "./skill-capacity-labels";
import {localize, localizeFormat} from "./presentation";
import { runtimeBindingMessage } from "./public-errors";

const uncertain = "记号写入未能确认，请在游戏中检查地图。";
const initialize = "请先在游戏内为该时代放置一个记号。";
const outcomes: Record<SkillMarkerOutcome, string> = {
  placed: "已在游戏地图放置记号。",
  cleared: "已清除本次连接放置的记号。",
  already_present: "此位置已有游戏记号。",
  not_owned: "此位置没有可清除的本次连接记号。",
};

function markerError(error: unknown, writing: boolean) {
  const message = String(error);
  if (message.includes("SKILL_MARKER_ERA_NOT_INITIALIZED")) return initialize;
  if (message.includes("SKILL_MARKER_SESSION_CHANGED")) return "游戏地图已变化，请重新读取实时记号。";
  if (message.includes("SKILL_MARKER_UNCERTAIN")) return uncertain;
  if (message.includes("SKILL_MARKER_RUNTIME_BUSY")) return "游戏实时操作正在进行，请稍后读取记号。";
  if (message.includes("SKILL_MARKER_SLOT_UNAVAILABLE")) return "该时代的记号栏已满。";
  const binding = runtimeBindingMessage(error);
  if (binding) return binding;
  if (/SKILL_MARKER_UNSUPPORTED|COMPATIBILITY_FEATURE_UNSUPPORTED|no running process|not found/i.test(message))
    return "实时记号需要运行经过验证的 PC 3.0.2.0 / 3.1.1.0 游戏。";
  return writing ? uncertain : "无法读取或更新游戏记号。";
}

export function useCapacityMarkers() {
  const [live, setLive] = useState<SkillMarkerStatus>();
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const active = useRef(true);
  const pending = useRef(false);
  useEffect(() => {
    active.current = true;
    return () => { active.current = false; };
  }, []);

  async function inspect() {
    const result = await window.operations.execute({method: "runtime.skill_capacity_markers", params: {action: "inspect"}});
    if (!("skill_markers" in result)) throw new Error("SKILL_MARKER_RESPONSE");
    if (active.current) setLive(result.skill_markers);
  }
  async function change(params: SkillMarkerCommand) {
    if (pending.current || (params.action !== "inspect" && (!live || live.uncertain))) return;
    pending.current = true;
    setBusy(true);
    setMessage("");
    try {
      if (params.action === "inspect") {
        await inspect();
      } else {
        const result = await window.operations.execute({method: "runtime.skill_capacity_markers", params});
        if (!active.current) return;
        if (!("skill_marker_outcome" in result)) throw new Error("SKILL_MARKER_RESPONSE");
        setMessage(outcomes[result.skill_marker_outcome]);
        try {
          await inspect();
        } catch (error) {
          if (active.current) {
            setLive(previous => previous && {...previous, uncertain: true});
            setMessage(previous => localize(previous) + " " + localize(markerError(error, false)));
          }
        }
      }
    } catch (error) {
      if (active.current) {
        setLive(previous => previous && {...previous, uncertain: true});
        setMessage(markerError(error, params.action !== "inspect"));
      }
    } finally {
      pending.current = false;
      if (active.current) setBusy(false);
    }
  }
  return {live, busy, message, change};
}

export function CapacityMarkers({controller, index, entry, report, visibleSelection}: {
  controller: ReturnType<typeof useCapacityMarkers>; index: EraIndex[]; entry: EraIndex;
  report: Report; visibleSelection?: Target;
}) {
  const {live, busy, message, change} = controller;
  const owned = index.filter(({eligible}) => eligible).flatMap(({era}) =>
    [...skillMapPoints(report.map_points, era.name, era.marker, live).owned.values()].map(point => ({era, point})));
  const initialized = live?.eras.includes(entry.era.marker);
  const point = visibleSelection?.kind === "point" && !visibleSelection.completed ? visibleSelection.point : undefined;
  const warning = live?.uncertain ? uncertain : "";
  return <section className="capacity-markers" aria-label="本次放置的记号">
    <div className="capacity-marker-heading">
      <h3>{localizeFormat("本次放置的记号（{count}）", {count: owned.length})}</h3>
      <div className="capacity-actions">
        <button disabled={busy} onClick={() => void change({action: "inspect"})}>读取实时记号</button>
        {live && point && <button disabled={busy || live.uncertain || !initialized ||
          owned.some(item => item.era === entry.era && item.point.object_id === point.object_id)}
          onClick={() => void change({action: "place", object_id: point.object_id})}>放置游戏记号</button>}
      </div>
    </div>
    {(message || warning || (live && !initialized)) && <p role="status">
      {message || warning || initialize}
    </p>}
    {owned.length > 0 && <ul>
      {owned.map(({era, point}) => <li key={`${era.folder}:${point.object_id}`}>
        <span>{era.name} · {itemName(point)} · {Math.round(point.x)}, {Math.round(point.z)}</span>
        <button disabled={busy || live?.uncertain || !live?.eras.includes(era.marker)}
          aria-label={localizeFormat("清除游戏记号：{era}，{reward}，{x}, {z}", {
            era: localize(era.name), reward: localize(itemName(point)), x: Math.round(point.x), z: Math.round(point.z),
          })}
          onClick={() => void change({action: "clear", object_id: point.object_id})}>清除游戏记号</button>
      </li>)}
    </ul>}
  </section>;
}
