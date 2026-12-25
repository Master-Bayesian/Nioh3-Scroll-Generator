import React, { useEffect, useRef, useState } from "react";
import type { LoadoutIndex, LoadoutDetail, Selection, RecordV1 } from "../../packages/contracts/loadout";
import type { SaveSessionState, ViewSnapshot } from "../desktop/src/save-session";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";
import { localizeFormat, loadoutDate, localize, useUiLocale } from "./presentation";
import { loadoutError } from "./public-errors";
import { itemCatalog, nameLabel } from "./equipment-facets";
import { audits, bindings, coreLabel, coverageText, portableText, slotLabels, suggestedExportName } from "./loadout-model";
import { LoadoutReview } from "./LoadoutReview";
import guardians from "./loadout-guardians.json";
import "./loadout.css";

type Props = { mode:"live" | "save"; save: SaveSessionState | null; effects: Map<number,string> };
type Source = { index:LoadoutIndex; active:LoadoutDetail; current:LoadoutDetail };
type Import = {allowPrepare:boolean; allowPreparePreset:boolean; file:File; target:ViewSnapshot; active:LoadoutDetail; slot:number};
const attributes = ["体","心","刚","武","技","智","咒"];
const unavailable = "不可用（此来源未提供）";

async function readDetail(index:LoadoutIndex, selection:Selection, save_id?:string) {
  const params = { snapshot_ref:index.snapshot_ref, selection };
  const result = index.source_kind === "save"
    ? await saveObserver!.run(() => window.operations.execute({method:"save.loadout_detail",params:{...params,save_id:save_id!}}))
    : await runtimeObserver!.run(() => window.operations.execute({method:"runtime.loadout_detail",params}));
  if (!result || !("loadout_detail" in result)) throw Error("LOADOUT_UNSUPPORTED");
  const detail = result.loadout_detail;
  if (detail.selection.kind !== selection.kind || (selection.kind === "preset" &&
      detail.selection.kind === "preset" && detail.selection.index !== selection.index)) throw Error("LOADOUT_STALE");
  return detail;
}

type ExportNotice = { kind: "native"; path: string } | { kind: "browser"; filename: string };

function download(content:string, filename:string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([content], {type:"application/json"}));
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function Contents({detail,effects}:{detail:LoadoutDetail;effects:Props["effects"]}) {
  const locale = useUiLocale();
  const [style,setStyle] = useState(0);
  const {character, default_branch_skills, prestige_cost} = detail.summary;
  const labels = [localizeFormat("武士{suffix}",{suffix:""}), localize("忍者")];
  function row(title:React.ReactNode, ref:RecordV1["ref"] | null, i:number) {
    const record = detail.package.records.find(r => r.ref === ref);
    const binding = detail.bindings.find(r => r.ref === ref);
    const audit = detail.audits.find(r => r.ref === ref);
    const name = record && itemCatalog[record.item_id]?.[0];
    return <div className="lo-row" key={i}>
      <span>{title}</span>
      {!record ? <span>{ref ? "缺少物品" : "—"}</span> : <details>
        <summary>
          {name ? nameLabel(name) : record.kind === "scroll" ? "绘卷" : "不可用（缺少名称）"}
          <small> · {record.fields.level}{"plus" in record.fields && record.fields.plus > 0 ? " +" + record.fields.plus : ""}</small>
        </summary>
        <div className="lo-effects">
          <b>{audit ? audits[audit.status] : "未核实"}</b>
          {record.effects.map((effect,k) => {
            if (!effect) return null;
            const label = effects.get(effect.effect_id);
            return <div key={k}>{label ? nameLabel(label) : "不可用（缺少名称）"} · {effect.value}</div>;
          })}
        </div>
      </details>}
      {binding && <small>{binding.drift ? "物品已变化" : bindings[binding.status]}</small>}
    </div>;
  }
  return <>
    <div className="lo-stats">{["等级",...attributes].map((label,i) =>
      <span key={label}>{label} <b>{i ? character.attributes[i-1] : character.level}</b></span>)}</div>
    <div className="lo-switch">{labels.map((label,i) =>
      <button key={i} aria-pressed={style === i} className={style === i ? "primary" : ""} onClick={() => setStyle(i)}>{label}</button>)}</div>
    <div className="lo-styles">{detail.styles.map((s,i) => {
      const names = (guardians as Record<string,string[]>)[s.guardian_id];
      const spirit = names?.[locale === "zh-CN" ? 0 : locale === "en-US" ? 1 : 2];
      return <section key={s.style} data-visible={i === style} className="lo-card">
        <h3>{labels[i]} <small> · {"守护灵"} {spirit ? React.createElement("span",null,spirit) : "不可用（缺少名称）"}</small></h3>
        {s.positions.map((p,j) => row(localize(slotLabels[j]),p.ref,j))}
      </section>;
    })}</div>
    <section className="lo-card">
      <h3>共用魂核 <small>{"阳"} ×2 · {"阴"} ×6</small></h3>
      <div className="lo-cores">{detail.cores.map((c,i) => row(<span>{coreLabel(i)} {i < 2 ? i+1 : i-1}</span>,c.ref,i))}</div>
    </section>
    <details className="lo-card lo-settings">
      <summary>其他设置</summary>
      <p>{"默认分支下的技能数"} · {default_branch_skills ?? "不可用（无法核实）"}</p>
      <p>{"恩惠点数合计"} · {prestige_cost ?? "不可用（无法核实）"}</p>
      <p>{"已记录的武家庇佑栏位（含空栏）"} · {detail.package.configuration.benefits.length
        ? detail.package.configuration.benefits.length : unavailable}</p>
      {detail.styles.map((s,i) => <div key={i}>{labels[i]} · {"快捷栏"}
        {s.shortcuts.every(k => k.item_id === null) ? <small> {unavailable}</small> :
          <ol>{s.shortcuts.map((k,j) => {
            const name = k.item_id && itemCatalog[k.item_id]?.[0];
            return <li key={j}>{!k.item_id ? "—" : name ? nameLabel(name) : "不可用（缺少名称）"}
              {!!k.item_id && k.count !== null && " ×" + k.count}</li>;
          })}</ol>}
      </div>)}
    </details>
    {detail.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
  </>;
}

export function LoadoutPanel({mode,save,effects}:Props) {
  const [source,setSource] = useState<Source | null>(null);
  const [problem,setProblem] = useState("");
  const [reading,setReading] = useState(false);
  const [exporting,setExporting] = useState(false);
  const [revealing,setRevealing] = useState(false);
  const [exportNotice,setExportNotice] = useState<ExportNotice | null>(null);
  const [review,setReview] = useState<Import | null>(null);
  const generation = useRef(0);
  const file = useRef<HTMLInputElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);
  const target = mode === "save" ? save?.inventory : null;
  const live = mode === "live";
  const blocked = !live && !!save?.uncertainOperationId;
  const modalOpen = review !== null;
  const loaded = useRef<{ live: boolean; target: ViewSnapshot | null | undefined; blocked: boolean } | null>(null);
  const synced = !!loaded.current && loaded.current.live === live && loaded.current.target === target && loaded.current.blocked === blocked;
  useEffect(() => {
    if (modalOpen) return;
    if (loaded.current && loaded.current.live === live && loaded.current.target === target && loaded.current.blocked === blocked) return;
    loaded.current = { live, target, blocked };
    const id = ++generation.current;
    let settled = false;
    setSource(null);
    setReading(false);
    setProblem("");
    setExportNotice(null);
    if ((!live && !target) || blocked) {
      settled = true;
      return;
    }
    const read = async () => {
      const result = live
        ? await runtimeObserver!.run(() => window.operations.execute({method:"runtime.loadout_index",params:{}}))
        : await saveObserver!.run(() => window.operations.execute({method:"save.loadout_index",params:{save_id:target!.save_id}}));
      if (generation.current !== id) return;
      if (!result || !("loadout_index" in result)) throw Error("LOADOUT_UNSUPPORTED");
      const index = result.loadout_index;
      if (index.source_kind !== (live ? "runtime" : "save") || (!live && index.source_sha256 !== target?.source_sha256))
        throw Error("LOADOUT_STALE");
      if (!index.capabilities.includes("inspect")) throw Error("LOADOUT_UNSUPPORTED");
      const active = await readDetail(index,{kind:"active"},target?.save_id);
      if (generation.current === id) setSource({index,active,current:active});
    };
    setReading(true);
    void read().catch(e => { if (generation.current === id) setProblem(loadoutError(e)); })
      .finally(() => {
        settled = true;
        if (generation.current === id) setReading(false);
      });
    return () => {
      generation.current++;
      if (!settled) loaded.current = null;
    };
  },[live,target,blocked,modalOpen]);

  async function select(value:string) {
    if (!source || reading) return;
    const id = ++generation.current;
    setReading(true);
    setProblem("");
    try {
      const current = value === "active" ? source.active :
        await readDetail(source.index,{kind:"preset",index:Number(value)},target?.save_id);
      if (id === generation.current) setSource({...source,current});
    } catch (error) {
      if (id === generation.current) { setProblem(loadoutError(error)); setSource(null); }
    } finally { if (id === generation.current) setReading(false); }
  }
  useEffect(() => {
    if (!review && restoreFocus.current && !reading && synced) {
      const button = trigger.current;
      if (button && !button.disabled) {
        button.focus();
        restoreFocus.current = false;
      } else if (blocked || problem) {
        document.querySelector<HTMLButtonElement>(".uncertain-operation button, .character-sections .active")?.focus();
        restoreFocus.current = false;
      }
    }
  },[review,reading,synced,blocked,problem,source,save?.plan]);
  async function exportLoadout() {
    if (!source || exporting || reading) return;
    setExporting(true);
    setProblem("");
    try {
      const content = portableText(source.current);
      const filename = suggestedExportName(source.current.selection);
      if (window.review?.exportLoadout) {
        const result = await window.review.exportLoadout({ content, filename });
        if (result?.saved && typeof result.path === "string" && result.path.length > 0) {
          setExportNotice({ kind: "native", path: result.path });
        }
      } else {
        download(content, filename);
        setExportNotice({ kind: "browser", filename });
      }
    } catch (error) {
      setProblem(loadoutError(error));
    } finally {
      setExporting(false);
    }
  }

  async function revealExported() {
    if (revealing || !window.review?.revealExportedLoadout) return;
    setRevealing(true);
    setProblem("");
    try {
      await window.review.revealExportedLoadout();
    } catch (error) {
      setProblem(loadoutError(error));
    } finally {
      setRevealing(false);
    }
  }

  const selection = source?.current.selection;
  const canImport = !live && target && !save?.plan && !blocked && source?.index.capabilities.includes("review");
  return <section className="lo-panel" aria-label="配装">
    <div className="lo-actions">
      <select aria-label="配装来源" disabled={!source || reading}
        value={selection?.kind === "preset" ? selection.index : "active"} onChange={e => void select(e.target.value)}>
        <option value="active">{localizeFormat("当前穿戴{suffix}",{suffix:""})}</option>
        <optgroup label={localize("神社战斗准备")}>
          {source?.index.presets.filter(p => p.occupied).map(p => <option key={p.index} value={p.index}>
            {localize("神社战斗准备")} {p.index+1} · {p.name || localize("未命名")} · {localize("等级")} {p.level} · {loadoutDate(p.utc_seconds)}
          </option>)}
        </optgroup>
      </select>
      <button disabled={reading || exporting || !source?.index.capabilities.includes("export")} onClick={() => void exportLoadout()}>导出 JSON</button>
      <button ref={trigger} className="primary" disabled={reading || !canImport} onClick={() => file.current?.click()}>导入并检查</button>
      {!live && <input ref={file} type="file" accept=".json,application/json" hidden onChange={e => {
        const chosen = e.target.files?.[0];
        e.target.value = "";
        if (canImport && chosen && target && source && save?.selected && saveSession?.getSnapshot().inventory === target)
          setReview({file:chosen,target,active:source.active,slot:save.selected.save_slot+1,
            allowPrepare:source.index.capabilities.includes("prepare_items"),
            allowPreparePreset:source.index.capabilities.includes("prepare_preset")});
      }}/>}
    </div>
    {exportNotice && (
      <div className="lo-export-notice" role="status">
        <span className="lo-export-summary">
          {exportNotice.kind === "native" ? (
            <>
              <span>已导出配装文件：</span>
              {React.createElement("code", { className: "lo-export-path" }, exportNotice.path)}
            </>
          ) : (
            React.createElement(
              "span",
              null,
              localizeFormat("已导出配装文件：{filename}（浏览器下载文件夹）", { filename: exportNotice.filename }),
            )
          )}
        </span>
        <span className="lo-export-actions">
          {exportNotice.kind === "native" && window.review?.revealExportedLoadout && (
            <button type="button" disabled={revealing} onClick={() => void revealExported()}>打开所在文件夹</button>
          )}
          <button type="button" onClick={() => setExportNotice(null)}>关闭</button>
        </span>
      </div>
    )}
    {live && <small>实时模式仅供查看和导出。请切换到存档模式并选择存档后再添加物品或写入预设。</small>}
    {reading && <p role="status">正在读取配装…</p>}
    {problem && <p role="alert">{problem}</p>}
    {source && !reading && <Contents detail={source.current} effects={effects}/>}
    {review && <LoadoutReview effects={effects} {...review} close={() => {
      restoreFocus.current = true;
      setReview(null);
    }}/>}
  </section>;
}
