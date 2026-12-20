import React, {useEffect, useRef, useState, useSyncExternalStore} from "react";
import type {
  SkillCapacityResult, SkillCategory, SkillItemKind, SkillMarkerCommand, SkillMarkerOutcome,
  SkillMarkerStatus, SkillPoint,
} from "../desktop/src/skill-capacity-api";
import {skillMapPoints} from "../desktop/src/skill-capacity-api";
import {SavePicker} from "./CartActions";
import {saveSession} from "./save-workspace";
import {useUiLocale} from "./presentation";
import "./skill-capacity.css";

const eras = [
  {name:"战国", folder:"sengoku", marker:0x96},
  {name:"平安", folder:"heian", marker:0xb1},
  {name:"幕末", folder:"bakumatsu", marker:0xe0},
  {name:"江户", folder:"edo", marker:0x35},
  {name:"岛原 (DLC2)", folder:"shimabara", marker:0xea},
] as const;
type Era = (typeof eras)[number];

const categories: Record<SkillCategory, string> = {common:"共通", samurai:"武士", ninja:"忍者"};
const itemNames: Record<SkillCategory, Record<SkillItemKind, string>> = {
  common: {scroll:"武人传书", note:"武人手记"},
  samurai: {scroll:"武士传书", note:"武士手记"},
  ninja: {scroll:"忍者传书", note:"忍者手记"},
};
const markerMessages: Record<SkillMarkerOutcome, string> = {
  placed:"已在游戏地图放置记号。",
  cleared:"已清除本次连接放置的记号。",
  already_present:"此位置已有游戏记号。",
  not_owned:"此位置没有可清除的本次连接记号。",
};

function markerError(error: unknown, writing: boolean) {
  const message = String(error);
  if (message.includes("SKILL_MARKER_ERA_NOT_INITIALIZED"))
    return "请先在游戏内为该时代放置一个记号。";
  if (message.includes("SKILL_MARKER_SESSION_CHANGED"))
    return "游戏地图已变化，请重新读取实时记号。";
  if (message.includes("SKILL_MARKER_UNCERTAIN"))
    return "记号写入未能确认，请在游戏中检查地图。";
  if (message.includes("SKILL_MARKER_RUNTIME_BUSY"))
    return "游戏实时操作正在进行，请稍后读取记号。";
  if (message.includes("SKILL_MARKER_SLOT_UNAVAILABLE"))
    return "该时代的记号栏已满。";
  if (/SKILL_MARKER_UNSUPPORTED|COMPATIBILITY_FEATURE_UNSUPPORTED|no running process|not found/i.test(message))
    return "实时记号需要运行经过验证的 PC 3.0.2.0 游戏。";
  return writing ? "记号写入未能确认，请在游戏中检查地图。" : "无法读取或更新游戏记号。";
}

export function SkillCapacity() {
  useUiLocale();
  const {selected} = useSyncExternalStore(saveSession!.subscribe, saveSession!.getSnapshot);
  return (
    <main className="skill-capacity-page">
      <header className="skill-capacity-toolbar">
        <div><h2>技能容量</h2><small>贡献者 RUAAVICTOR</small></div>
        <SavePicker compact refresh={false} />
      </header>
      {selected ? <SaveReport key={selected.save_id} saveId={selected.save_id} /> : <p>请选择角色存档</p>}
    </main>
  );
}

function SaveReport({saveId}:{saveId:string}) {
  const [report, setReport] = useState<SkillCapacityResult>();
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  useEffect(() => {
    let active = true;
    setBusy(true);
    setError("");
    void window.operations.execute({method:"save.skill_capacity",params:{save_id:saveId}}).then(result => {
      if (!("skill_capacity" in result)) throw new Error("SKILL_CAPACITY_RESPONSE");
      if (active) setReport(result);
    }).catch(() => {
      if (active) {
        setReport(undefined);
        setError("无法读取此存档的技能容量。");
      }
    }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [saveId, revision]);
  return (
    <>
      <div className="skill-capacity-toolbar">
        <button disabled={busy} onClick={()=>setRevision(value=>value + 1)}>刷新技能容量</button>
        {busy && <p role="status">正在读取技能容量…</p>}
        {error && <p role="alert">{error}</p>}
      </div>
      {report && <CapacityReport report={report} />}
    </>
  );
}

function CapacityReport({report}:{report:SkillCapacityResult}) {
  const progress = report.skill_capacity;
  const [eraName, setEraName] = useState<Era["name"]>("战国");
  const availableEras = eras.filter(era=>era.folder !== "shimabara" || progress.dlc2);
  const era = availableEras.find(value=>value.name === eraName) ?? eras[0];
  return (
    <>
      <div className="skill-capacity-summary">
        {progress.summary.map(row => <section key={row.category}>
          <h3>{categories[row.category]} <strong>{row.total}</strong></h3>
          <div><span>未结算手记</span> {row.notes_held}/4</div>
          <div><span>持有传书</span> {row.scrolls_held}</div>
        </section>)}
      </div>
      {progress.summary.some(row=>row.gap_notes !== 0) && <p className="skill-capacity-gap" role="status">
        <strong>容量记录差额（按手记计）</strong>
        {progress.summary.filter(row=>row.gap_notes !== 0).map(row=><span key={row.category}>
          {categories[row.category]} {row.gap_notes > 0 ? "+" : ""}{row.gap_notes}
        </span>)}
      </p>}
      <section className="skill-capacity-card">
        <div className="skill-capacity-toolbar">
          <h3>时代地图</h3>
          <div className="skill-capacity-actions" aria-label="选择时代">
            {availableEras.map(candidate => <button key={candidate.folder}
              aria-pressed={candidate.name === era.name} onClick={()=>setEraName(candidate.name)}>
              {candidate.name}
            </button>)}
          </div>
        </div>
        <EraMap key={era.name} era={era} report={report} />
      </section>
      <div className="skill-capacity-tables">
        <section className="skill-capacity-card">
          <h3>任务首通</h3>
          <table><thead><tr><th>任务</th><th>周目</th><th>容量奖励</th><th>进度</th></tr></thead>
            <tbody>{progress.missions.filter(mission=>mission.era === era.name).flatMap(mission =>
              mission.slots.map(slot=><tr key={mission.id + ":" + slot.playthrough}>
                <th scope="row">{mission.name}</th><td>{slot.playthrough}</td>
                <td>{slot.items.map((item,index)=><div key={index}>{itemNames[item.category][item.item_type]} ×{item.count}</div>)}</td>
                <td>{slot.cleared ? "已领取" : "未领取"}</td>
              </tr>)
            )}</tbody>
          </table>
        </section>
        <section className="skill-capacity-card">
          <h3>魑魅交换</h3>
          <table><thead><tr><th>容量奖励</th><th>价格</th><th>已兑换</th><th>剩余</th></tr></thead>
            <tbody>{progress.shops.map(shop=><tr key={shop.id}>
              <th scope="row">{itemNames[shop.category][shop.item_type]}</th>
              <td>{shop.price}</td><td>{shop.bought}</td><td>{shop.remaining ?? "—"}</td>
            </tr>)}</tbody>
          </table>
        </section>
      </div>
    </>
  );
}

function EraMap({era, report}:{era:Era;report:SkillCapacityResult}) {
  const [selected, setSelected] = useState<SkillPoint>();
  const [regionId, setRegionId] = useState<number>();
  const [image, setImage] = useState<string>();
  const [imageRevision, setImageRevision] = useState(0);
  const [showSchematic, setShowSchematic] = useState(false);
  const [mapError, setMapError] = useState("");
  const [importing, setImporting] = useState(false);
  const [live, setLive] = useState<SkillMarkerStatus>();
  const [liveMessage, setLiveMessage] = useState("");
  const [liveBusy, setLiveBusy] = useState(false);
  const active = useRef(true);
  useEffect(()=>{
    active.current = true;
    return () => { active.current = false; };
  },[]);
  useEffect(()=>{
    let current = true;
    void window.review.skillCapacityMap({action:"image",era:era.folder}).then(result=>{
      if (current && result && "image" in result) setImage(result.image ?? undefined);
    }).catch(()=>{
      if (current) {
        setImage(undefined);
        setMapError("无法校验本地地图包，已显示示意图。");
      }
    });
    return () => { current = false; };
  },[era.folder,imageRevision]);
  async function importMap() {
    setImporting(true);
    setMapError("");
    try {
      const result = await window.review.skillCapacityMap({action:"import"});
      if (result && active.current) {
        setShowSchematic(false);
        setImageRevision(value=>value + 1);
      }
    } catch {
      if (active.current) setMapError("无法导入地图包，请检查文件和 SHA-256 清单。");
    } finally {
      if (active.current) setImporting(false);
    }
  }
  async function changeMarkers(params:SkillMarkerCommand) {
    setLiveBusy(true);
    setLiveMessage("");
    try {
      const result = await window.operations.execute({method:"runtime.skill_capacity_markers",params});
      if (!active.current) return;
      if ("skill_markers" in result) {
        setLive(result.skill_markers);
        return;
      }
      if (!("skill_marker_outcome" in result)) throw new Error("SKILL_MARKER_RESPONSE");
      setLiveMessage(markerMessages[result.skill_marker_outcome]);
      const updated = await window.operations.execute({method:"runtime.skill_capacity_markers",params:{action:"inspect"}})
        .catch(() => null);
      if (active.current) setLive(updated && "skill_markers" in updated ? updated.skill_markers : undefined);
    } catch (error) {
      if (active.current) {
        setLive(undefined);
        setLiveMessage(markerError(error, params.action !== "inspect"));
      }
    } finally {
      if (active.current) setLiveBusy(false);
    }
  }
  const surface = report.map_calibration.eras[era.name];
  const project = (x:number,z:number) => [(x - surface.fit.x0) * surface.fit.s, (z - surface.fit.z0) * surface.fit.s] as const;
  const regions = report.map_calibration.regions.filter(region=>region.era === era.name);
  const {missing, owned} = skillMapPoints(report.skill_capacity.map_points, era.name, era.marker, live);
  const selectedPoint = missing.find(point=>point.object_id === selected?.object_id);
  const selectedRegion = report.skill_capacity.regions.find(region=>region.id === regionId);
  const markers = live ? live.markers.filter(marker=>marker.era === era.marker) :
    report.skill_capacity.markers.filter(marker=>marker.group_value === era.marker);

  return (
    <>
      <div className="skill-capacity-actions">
        <button disabled={importing} onClick={()=>void importMap()}>导入本地地图包</button>
        <button disabled={liveBusy} onClick={()=>void changeMarkers({action:"inspect"})}>读取实时记号</button>
        {image && <button onClick={()=>setShowSchematic(value=>!value)}>
          {showSchematic ? "显示地图包" : "显示示意图"}
        </button>}
      </div>
      {mapError && <p role="alert">{mapError}</p>}
      {liveMessage && <p role="status">{liveMessage}</p>}
      {live?.uncertain && <p role="alert">记号写入未能确认，请在游戏中检查地图。</p>}
      <div className="skill-capacity-map-layout">
        <svg role="img" aria-label="时代地图" className="skill-capacity-map"
          viewBox={["0", "0", surface.width, surface.height].join(" ")}>
          {image && !showSchematic && <image href={image} width={surface.width} height={surface.height} preserveAspectRatio="none"
            onError={()=>{setImage(undefined);setMapError("无法校验本地地图包，已显示示意图。");}} />}
          {regions.map(region=>{
            const [x,y] = project(region.min_x,region.min_z);
            const [right,bottom] = project(region.max_x,region.max_z);
            const [cx,cy] = project(region.cx,region.cz);
            return <g key={region.id} onClick={()=>setRegionId(region.id)}>
              <rect className={regionId===region.id ? "selected" : ""} x={x} y={y} width={right-x} height={bottom-y}/>
              <text x={cx} y={cy} textAnchor="middle">{region.name}</text>
            </g>;
          })}
          {markers.map((marker,index)=>{
            const [cx,cy] = project(marker.x,marker.z);
            return <circle key={index} cx={cx} cy={cy} r={45} className="game-marker" />;
          })}
          {missing.map((point,index)=>{
            const [cx,cy] = project(point.x,point.z);
            return <circle key={point.object_id + ":" + index} cx={cx} cy={cy}
              r={selectedPoint?.object_id === point.object_id ? 95 : 65} className={"missing-" + point.category}
              onClick={()=>setSelected(point)}><title>{itemNames[point.category][point.item_type]}</title></circle>;
          })}
        </svg>
        <section className="skill-capacity-points">
          <label>区域
            <select value={regionId ?? ""} onChange={event=>setRegionId(Number(event.target.value) || undefined)}>
              <option value="">全部区域</option>
              {regions.map(region=><option key={region.id} value={region.id}>{region.name}</option>)}
            </select>
          </label>
          {selectedRegion && <div>
            <p>{selectedRegion.name} · {selectedRegion.score} <span>探索进度</span></p>
            {selectedRegion.rewards.map(({reward,claimed,tier},index)=><div key={index}>
              {itemNames[reward.category][reward.item_type]} ×{reward.count} · {tier}/4 · <span>{claimed ? "已领取" : "未领取"}</span>
            </div>)}
          </div>}
          <h4>未拾取收集品 <small>{missing.length}</small></h4>
          <ul>
            {missing.map((point,index)=><li key={point.object_id + ":" + index}>
              <button aria-pressed={selectedPoint?.object_id === point.object_id} onClick={()=>setSelected(point)}>
                <strong>{itemNames[point.category][point.item_type]}</strong>
                <span>{point.kind} · {Math.round(point.x)}, {Math.round(point.z)}</span>
              </button>
            </li>)}
          </ul>
          {live && !live.eras.includes(era.marker) && <p>请先在游戏内为该时代放置一个记号。</p>}
          {live && selectedPoint && <div className="skill-capacity-actions">
            <button disabled={liveBusy || live.uncertain || !live.eras.includes(era.marker) || owned.has(selectedPoint.object_id)}
              onClick={()=>void changeMarkers({action:"place",object_id:selectedPoint.object_id})}>放置游戏记号</button>
          </div>}
          {live && owned.size > 0 && <>
            <h4>本会话放置的记号</h4>
            <ul>
              {[...owned.values()].map(point=><li key={point.object_id}>
                <button disabled={liveBusy || live.uncertain}
                  onClick={()=>void changeMarkers({action:"clear",object_id:point.object_id})}>
                  <strong>清除游戏记号</strong>
                  <span>{itemNames[point.category][point.item_type]} · {Math.round(point.x)}, {Math.round(point.z)}</span>
                </button>
              </li>)}
            </ul>
          </>}
        </section>
      </div>
    </>
  );
}
