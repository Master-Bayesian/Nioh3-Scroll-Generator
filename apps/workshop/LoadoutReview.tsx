import React, { useEffect, useReducer, useRef, useState } from "react";
import type { Family, LoadoutDetail, LoadoutParams, LoadoutResults, LoadoutV1, LocalId } from "../../packages/contracts/loadout";
import { sameSnapshot, type ViewSnapshot } from "../desktop/src/save-session";
import { itemCatalog, nameLabel } from "./equipment-facets";
import { localize, localizeFormat } from "./presentation";
import { loadoutError } from "./public-errors";
import { saveSession, saveObserver } from "./save-workspace";
import { audits, bindings, byteLimit, canPrepare, coreLabel, coverageText, eligible, exclusionReasonText,
  reduceLoadout, reviewParams, reviewTotals, selectionLimit, slotLabels, type State } from "./loadout-model";

type Props = {effects:Map<number,string>; allowPrepare:boolean; file: File; target:ViewSnapshot; active:LoadoutDetail; slot:number; close:()=>void};
type Choice = LoadoutParams["save.loadout_review"]["choices"][number];
type Preview = LoadoutResults["save.prepare_loadout_items"]["preview"]["loadout"];

function item(pkg:LoadoutV1, ref:LocalId | null) {
  const row = pkg.records.find(r => r.ref === ref);
  if (!row) return "—";
  const name = itemCatalog[row.item_id]?.[0];
  return <span>{name ? nameLabel(name) : row.kind === "scroll" ? "绘卷" : "不可用（缺少名称）"}
    <small> · {row.fields.level}{"plus" in row.fields && row.fields.plus > 0 ? " +" + row.fields.plus : ""}</small></span>;
}

export function LoadoutReview({effects,allowPrepare,file,target,active,slot,close}:Props) {
  const session = saveSession!;
  const dialog = useRef<HTMLDialogElement>(null);
  const owner = useRef<string | null>(null);
  const mounted = useRef(false);
  const raw = useRef("");
  const current = useRef(0);
  const choices = useRef<Choice[]>([]);
  const [state,dispatch] = useReducer(reduceLoadout, {phase:"checking",generation:0} as State);
  const [now,tick] = useState(Date.now);
  const [problem,setProblem] = useState("");
  const [pkg,setPackage] = useState<LoadoutV1 | null>(null);
  const busy = ["checking","preparing","committing","recovering"].includes(state.phase);
  const reviewed = "result" in state ? state : null;
  const expired = reviewed && now >= reviewed.expires;
  const editable = allowPrepare && state.phase === "reviewed" && !expired;

  async function discard() {
    if (owner.current && session.getSnapshot().plan?.plan_id === owner.current) await session.discard();
    owner.current = null;
  }
  async function cancel() {
    if (busy) return;
    try {
      await discard();
      close();
    } catch (error) { setProblem(loadoutError(error)); }
  }
  async function check(generation:number, selection:Choice[],scope:Family | "all"="all") {
    const request = ++current.current;
    try {
      if (!generation) {
        if (file.size > byteLimit) throw Error("LOADOUT_PACKAGE");
        raw.current = new TextDecoder("utf-8",{fatal:true}).decode(await file.arrayBuffer());
      }
      if (!mounted.current || request!==current.current) return;
      const snapshot = session.getSnapshot();
      if (!snapshot.inventory || !sameSnapshot(target,snapshot.inventory) || snapshot.uncertainOperationId || snapshot.plan)
        throw Error("LOADOUT_STALE");
      const params = reviewParams("save",target,raw.current,selection,scope);
      const reply = await saveObserver!.run(() => window.operations.execute({method:"save.loadout_review",params}));
      if (!mounted.current || request!==current.current) return;
      if (!reply || !("loadout_review" in reply) || session.getSnapshot().inventory !== snapshot.inventory)
        throw Error("LOADOUT_STALE");
      // Only render a package accepted by the closed worker parser. Keep its original text for every review.
      setPackage(JSON.parse(raw.current) as LoadoutV1);
      dispatch({type:"review",generation,result:reply.loadout_review,now:Date.now()});
    } catch (error) { if (mounted.current && request===current.current) dispatch({type:"failed",generation,message:loadoutError(error)}); }
  }
  useEffect(() => {
    mounted.current = true;
    const modal = dialog.current!;
    modal.showModal();
    void check(0,[]);
    const timer = setInterval(() => tick(Date.now()),500);
    return () => {
      mounted.current = false;
      ++current.current;
      clearInterval(timer);
      modal.close();
      void discard().catch(() => { /* SaveSession keeps the plan and error visible. */ });
    };
  },[]);

  function choose(ref:LocalId, choice_ref:string) {
    if (!editable || !choice_ref) return;
    choices.current = [...choices.current.filter(c => c.ref !== ref),{ref,choice_ref}];
    if (reviewed) recheck(reviewed.family);
  }
  function recheck(family:Family) {
    if (!editable || !reviewed) return;
    const generation = state.generation+1;
    dispatch({type:"check",generation,family});
    void check(generation,choices.current,family);
  }

  async function prepare() {
    const started = Date.now();
    if (!allowPrepare || state.phase !== "reviewed" || !canPrepare(state,started)) return;
    dispatch({type:"prepare",now:started});
    try {
      const plan = await session.prepareLoadoutItems(target,{review_ref:state.result.review_ref,
        family:state.family,selected_refs:state.refs});
      owner.current = plan.plan_id;
      if (!mounted.current) { await discard(); return; }
      const preview = plan.preview.loadout as Preview | undefined;
      if (!preview || preview.family !== state.family || preview.count !== state.refs.length ||
          plan.kind !== (state.family === "equipment" ? "edit" : "install_many") ||
          JSON.stringify(preview.selected_refs) !== JSON.stringify(state.refs)) throw Error("LOADOUT_STALE");
      dispatch({type:"prepared",planId:plan.plan_id,expires:session.getSnapshot().planExpiresAt!});
    } catch (error) {
      dispatch({type:"failed",generation:state.generation,message:loadoutError(error)});
    }
  }

  async function submit() {
    const recovery = state.phase === "uncertain";
    const started = Date.now();
    if (!recovery && (state.phase !== "prepared" || !state.acknowledged || started >= state.expires)) return;
    dispatch(recovery ? {type:"recover"} : {type:"commit",now:started});
    try {
      const receipt = state.phase === "prepared" ? await session.commit(state.planId) : await session.recoverReceipt();
      if (session.getSnapshot().uncertainOperationId) { dispatch({type:"uncertain"}); return; }
      const message = receipt.commit_status === "committed_with_warning" ? "已写入但有警告。请核对存档后再继续。" :
        receipt.commit_status === "committed" ? "已添加物品。请在游戏内装备。" : "未确认添加成功，请重新读取存档。";
      dispatch({type:"done",generation:state.generation,message});
    } catch (error) {
      if (session.getSnapshot().uncertainOperationId) { dispatch({type:"uncertain"}); return; }
      dispatch({type:"failed",generation:state.generation,message:loadoutError(error)});
    }
    if (!session.getSnapshot().inventory) {
      try { await session.refresh(); } catch (error) { setProblem(loadoutError(error)); }
    }
  }

  const seen = new Set<LocalId>();
  function difference(style:string,title:React.ReactNode, before:LocalId|null, ref:LocalId|null, index:number) {
    if (!pkg || !reviewed || (!before && !ref)) return null;
    const {result,refs,family} = reviewed;
    const row = result.rows.find(r => r.ref === ref);
    const first = ref && !seen.has(ref);
    if (ref) seen.add(ref);
    const selected = ref && refs.includes(ref);
    const record = pkg.records.find(r=>r.ref===ref);
    const id = "lo-" + style + "-" + index;
    const labels = "lo-style-" + style + " " + id + "-slot " + id + "-item";
    const manual = row?.audit==="modded" && row.status==="missing";
    const other = row?.exclusion==="other_family" || (row?.eligible && row.eligible!==family);
    return <div className="lo-diff" key={index}>
      <span id={id+"-slot"}>{title}</span>
      <span>{item(active.package,before)} → <span id={id+"-item"}>{item(pkg,ref)}</span>
        {record && record.effects.some(Boolean) && <details className="lo-recipe">
          <summary>查看词条详情</summary>
          {record.effects.map((effect,i)=>{
            if (!effect) return null;
            const name = effects.get(effect.effect_id);
            return <div key={i}>{name ? nameLabel(name) : "不可用（缺少名称）"} · {localizeFormat("词条数值 {value} · 浮动 {roll}%",{value:effect.value,roll:effect.roll})}</div>;
          })}
        </details>}
      </span>
      <span>{row && bindings[row.status]} {row && <small className="lo-badge">{manual ? "手动构造" : audits[row.audit]}</small>}</span>
      <span className="lo-action">
        {row && !first ? "其他栏位已列出此物品" :
          row?.status === "ambiguous" ? <select aria-labelledby={labels} value=""
          disabled={!editable} onChange={e => choose(row.ref,e.target.value)}>
          <option value="">请选择</option>
          {row.choices.map((choice,i) => <option key={choice} value={choice}>{localizeFormat("候选 {n}",{n:i+1})}</option>)}
        </select> : other ? <small className="lo-switch-hint">{record?.kind==="scroll" ? "切换至“绘卷”以选择" : "切换至“装备与魂核”以选择"}</small> :
          row?.exclusion ? <small className="lo-exclusion-reason" data-exclusion={row.exclusion}>{localize(exclusionReasonText(row.exclusion))}</small> :
          row && eligible(result,family).includes(row.ref) ? <label>
          <input type="checkbox" aria-labelledby={labels} checked={!!selected} disabled={!editable || (!selected && refs.length >= selectionLimit)}
            onChange={() => dispatch({type:"select",family,refs:selected ? refs.filter(r => r !== ref) : [...refs,row.ref]})}/>
          {selected ? "待创建" : "未选中"}</label> : "不变"}
      </span>
    </div>;
  }
  const result = reviewed?.result;
  const totals = reviewed && reviewTotals(reviewed.result,reviewed);
  return <dialog className="lo-dialog" ref={dialog} aria-labelledby="lo-heading" onCancel={e => {e.preventDefault();void cancel();}}
    onKeyDown={e => {
      if (e.key !== "Tab") return;
      const nodes = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[tabindex='0'],button:enabled,select:enabled,input:enabled,summary"));
      const index = nodes.indexOf(document.activeElement as HTMLElement);
      if (index < 0 || (e.shiftKey ? index === 0 : index === nodes.length-1)) {
        e.preventDefault();
        (e.shiftKey ? nodes.at(-1) : nodes[0])?.focus();
      }
    }}>
    <header>
      <h2 id="lo-heading">{localizeFormat("目标角色等级 {level} · 存档 {slot}",{level:active.summary.character.level,slot})}</h2>
      <strong>仅补齐物品，需在游戏内装备。</strong>
    </header>
    <div className="lo-scroll" tabIndex={0} role="region" aria-label="导入并检查">
      {busy && <p role="status">正在核对配装…</p>}
      {state.phase === "uncertain" && <p role="alert">无法确认写入结果。请核对记录，切勿重复添加。</p>}
      {"message" in state && <p role="status">{state.message}</p>}
      {problem && <p role="alert">{problem}</p>}
      {!allowPrepare && <p role="alert">当前版本或来源不支持此配装操作。</p>}
      {pkg && reviewed && result && totals && <>
        <div className="lo-stats">
          <span>匹配 <b>{totals.matched}</b></span><span>仓库中 <b>{totals.storage}</b></span>
          <span>可创建物品 <b>{totals.eligible}</b></span><span>已选择 <b className="lo-selected">{totals.selected}</b></span>
          <span>有歧义 <b>{totals.ambiguous}</b></span><span>不可用 <b>{totals.excluded}</b></span>
          <span>不变 <b>{totals.unchanged}</b></span>
        </div>
        <p>装备状态、角色进度与其他设置不变。仓库物品不会移出。</p>
        {pkg.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
        {!!result.eligible_families.length && <div className="lo-actions">
          <select aria-label="创建类别" value={reviewed.family} disabled={!editable} onChange={e => {
            const family = e.target.value === "scroll" ? "scroll" : "equipment";
            recheck(family);
          }}>{result.eligible_families.map(f => <option key={f} value={f}>{f === "equipment" ? "装备与魂核" : "绘卷"}</option>)}</select>
          <small>最多选择 16 件同类物品。</small>
        </div>}
        <b>当前 → 请求</b>
        {pkg.styles.map((style,i) => <section key={i}>
          <h3 id={"lo-style-"+i}>{i === 0 ? localizeFormat("武士{suffix}",{suffix:""}) : "忍者"}</h3>
          {style.positions.map((p,j) => difference(String(i),localize(slotLabels[j]),active.styles[i].positions[j].ref,p.ref,j))}
        </section>)}
        <h3 id="lo-style-cores">共用魂核</h3>
        {pkg.cores.map((c,i) => difference("cores",<span>{coreLabel(i)} {i < 2 ? i+1 : i-1}</span>,active.cores[i].ref,c.ref,i))}
      </>}
    </div>
    <footer>
      {expired ? <span role="alert">计划已过期，请关闭并重新导入。</span> :
        state.phase === "prepared" ? <>
          <span>写入前会自动备份目标存档。</span>
          <label><input type="checkbox" checked={state.acknowledged}
            onChange={e => dispatch({type:"acknowledge",value:e.target.checked})}/>游戏已停在标题界面</label>
          <button className="primary" disabled={!state.acknowledged} onClick={() => void submit()}>
            {state.refs.length === 1 ? "备份并添加 1 件" : localizeFormat("备份并添加 {n} 件",{n:state.refs.length})}</button>
        </> : allowPrepare && state.phase === "reviewed" && state.result.counts.eligible > 0 ? <>
          <span>{state.result.counts.ambiguous ? "先选择匹配的物品，再准备添加。" : localizeFormat("已选择 {n} 件",{n:state.refs.length})}</span>
          <button className="primary" disabled={!canPrepare(state,now)} onClick={() => void prepare()}>检查添加计划</button>
        </> : state.phase === "uncertain" ? <button onClick={() => void submit()}>核对上次写入结果</button> : null}
      <button disabled={busy} onClick={() => void cancel()}>{state.phase === "prepared" || result?.counts.eligible ? "取消" : "关闭"}</button>
    </footer>
  </dialog>;
}
