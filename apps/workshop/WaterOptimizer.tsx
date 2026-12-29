import React, { useEffect, useMemo, useRef, useState } from "react";
import type { WaterPool, WaterItem } from "../../packages/contracts/loadout";
import { saveObserver } from "./save-workspace";
import { ReadFeedback, readStatus, type ReadStatus } from "./ReadFeedback";
import { itemCatalog } from "./equipment-facets";
import { bonusSets, slotLabels } from "./loadout-model";
import {
  candidatePools, contacts, describe, goals, marker, positions, search,
  type Comparison, type Goal, type Result,
} from "./water-search";
import { substitutionOptions, type Preview } from "./water-substitutions";
import "./water.css";

type Phase = { phase:"reading" } | { phase:"failed"; status:ReadStatus }
  | { phase:"searching"; pool:WaterPool }
  | { phase:"ready"; pool:WaterPool; result:Comparison };
type Props = { saveId:string; snapshot:string; level:number; close:()=>void };

function name(row: WaterItem) {
  return (itemCatalog[row.item]?.[0] ?? (row.mask & 1024 ? "绘卷" : "未收录名称")) +
    " · " + row.level + "级" + (row.plus ? " +" + row.plus : "");
}

const signalNames = {
  zero_tail: "组号和数值都为零",
  wide_id: "词条编号超出当前表范围",
  unknown_id: "词条不在当前版本的表内",
  value_range: "数值超出本次计算范围",
};

function wornLabel(pos:number) {
  if (pos >= 24) return "阴位 " + (pos - 23);
  if (pos >= 22) return "阳位 " + (pos - 21);
  return (pos < 11 ? "武士" : "忍者") + " · " + slotLabels[pos % 11];
}

function OmittedLines({pool}: {pool:WaterPool}) {
  const omitted = pool.read_notice?.ignored;
  if (!omitted) return null;
  return <details className="wo-omissions">
    <summary>{omitted.count === omitted.tails
      ? <>{omitted.count} 个零值栏位未计入，装备和其余词条已保留。</>
      : <>{omitted.count} 条词条未计入，仅按可识别词条比较。</>}</summary>
    {omitted.worn.length > 0 && <ul>
      {omitted.worn.map(({positions:slots,line,reason}) => {
        const row = pool.current[slots[0]];
        return <li key={slots.join("-") + "-" + line}>
          <span>{slots.map(wornLabel).join("、")}</span>
          <span>{row !== null && name(pool.rows[row])}</span>
          <span>第 {line} 格 · {signalNames[reason]}</span>
        </li>;
      })}
    </ul>}
    {omitted.count > omitted.worn.length && <div>未穿戴装备涉及 {omitted.count - omitted.worn.length} 格。</div>}
  </details>;
}

function piece(pool: WaterPool, id: number | null, slot: number) {
  if (id === null) return <span className="wo-dim">空位</span>;
  const row = pool.rows[id];
  const set = marker(row, slot);
  const detail = [set && bonusSets[set]["zh-CN"] + (row.enhanced ? "＋" : ""),
    slot !== 0 && slot !== 2 && describe(row)].filter(Boolean).join(" · ");
  return <><span>{name(row)}</span>{detail && <small>{detail}</small>}</>;
}

function tiers(result: Result) {
  return result.sets.filter(set => set.rewards.length).map(set =>
    bonusSets[set.id]["zh-CN"] + " " + set.total + "件" + (set.displayCount > set.total ? "（需求−1）" : "")
  ).join("、") || "无已激活套装";
}
function pct(value: number) { return (value * 100).toFixed(1) + "%"; }

function Report({pool, result, goal, select}: {
  pool:WaterPool; result:Comparison; goal:Goal; select:(id:number)=>void;
}) {
  const original = result.choices[goal];
  const [preview, setPreview] = useState<Preview>({kind:"original"});
  const comparing = preview.kind === "comparing" && preview.origin === original;
  const next = comparing ? preview.value : original;
  const options = useMemo(() => comparing ? substitutionOptions(pool,next) : null, [pool,next,comparing]);
  const swaps = positions.filter(slot => next.picks[slot] !== original.picks[slot]).length;
  function replace(slot: number, id: number) {
    const candidate = options?.select(slot,id);
    if (candidate?.kind === "available") {
      setPreview({kind:"comparing",origin:original,value:candidate.value});
    }
  }
  const base = result.baseline;
  const ref = base.picks[1]!;
  const recommended = next.picks[1]!;
  const changedSword = recommended !== ref;
  const count = BigInt(result.covered).toLocaleString("zh-CN");
  const empty = positions.filter(slot => pool.current[slot] === null).length;
  const relative = next.factor / base.factor - 1;
  const change = Math.abs(relative) < 0.0005 ? "耗精不变" :
    (relative < 0 ? "每段耗精减少 " : "每段耗精增加 ") + pct(Math.abs(relative));
  const metrics = [
    ["武技伤害", pct(base.arts/1000), pct(next.arts/1000)],
    ["近距离攻击伤害", pct(base.melee/1000), pct(next.melee/1000)],
    ["耗精比例", pct(base.factor), pct(next.factor)],
    ["示例攻击段数", contacts(base.factor), contacts(next.factor)],
  ];
  return <>
    {changedSword && <div className="wo-weapon">
      <div><strong>词条排名选中了{name(pool.rows[recommended])}</strong>
        <small>这里没有计入武器攻击力。换刀后即使更省精力，整套伤害也可能下降。</small></div>
      <button type="button" onClick={() => select(ref)}>锁定对照双刀</button>
    </div>}
    <div className="wo-stats">{metrics.map(([label,before,after]) =>
      <div key={label}><small>{label}</small><span>{before} → <strong>{after}</strong></span></div>)}</div>
    <div className="wo-notes">
      <div><strong>{change}</strong>　{result.hand === null ? "当前没有装备双刀，模拟换上" : "对照双刀为"}{name(pool.rows[ref])}。{empty > 0 && <>当前有 {empty} 个空位，结果包含补齐空位的收益。</>}</div>
      <div>示例按上段水型剑持续到收招，精力固定为 1237，敏捷值 20，不回精。段数仅供比较，未计算实际伤害。</div>
      <details><summary>查看套装与恩宠变化</summary><div>对照　{tiers(base)}</div><div>推荐　{tiers(next)}</div></details>
    </div>
    <div className="wo-switch">
      <div>
        <button type="button" aria-pressed={comparing} onClick={() => setPreview(comparing
          ? {kind:"original"} : {kind:"comparing",origin:original,value:original})}>
          {comparing ? "结束替换" : "同分替换"}
        </button>
        {comparing && <button type="button" disabled={swaps === 0}
          onClick={() => setPreview({kind:"comparing",origin:original,value:original})}>还原推荐</button>}
      </div>
      <span aria-live="polite">{options
        ? <>已替换 {swaps} 处　{options.count ? <>可继续尝试 {options.count} 种单件替换</> : "没有可用的同分替换"}</>
        : "固定主用双刀，试换武技伤害、近战伤害和耗精比例相同的搭配。"}</span>
    </div>
    {comparing && <p className="wo-help">每换一件都会重新核对套装和物品占用。同分时实际伤害仍可能不同。切换目标、双刀或结束替换会还原推荐，存档不变。</p>}
    <div className="wo-title"><strong>{comparing ? "预览变更" : "建议调整"} {next.changes} 处</strong><small data-search="complete">
      {pool.read_notice?.ignored || pool.read_notice?.excluded ? <>按可识别词条检查了 {count} 种搭配</> : <>按词条公式完整覆盖 {count} 种搭配</>}
    </small></div>
    <table><thead><tr><th>部位</th><th>当前穿戴</th><th>{comparing ? "替换预览" : "推荐装备"}</th><th>候选</th></tr></thead>
      <tbody>{positions.map((slot,bit) => {
        const label = slot === 1 ? "近战武器 2（主用）" : slot === 0 ? "近战武器 1" : slotLabels[slot] ?? "阳位 " + (slot-21);
        const ids = options?.forSlot(slot) ?? [];
        const replaced = next.picks[slot] !== original.picks[slot];
        return <tr key={slot} data-change={pool.current[slot] !== next.picks[slot]} data-replaced={replaced}>
          <th>{label}{replaced && <small className="wo-tag">已替换</small>}</th>
          <td>{piece(pool,pool.current[slot],slot)}</td>
          <td>{pool.current[slot] === next.picks[slot] ? <span className="wo-dim">保留</span> : piece(pool,next.picks[slot],slot)}
            {ids.length > 0 && <select className="wo-choice" aria-label={label + "同分替换"} value=""
              onChange={event => { if (event.target.value) replace(slot,Number(event.target.value)); }}>
              <option value="" disabled>换一件 · {ids.length} 种同分选择</option>
              {ids.map(id => {
                const item = pool.rows[id];
                const set = marker(item,slot);
                const group = set ? bonusSets[set]["zh-CN"] + (item.enhanced ? "＋" : "") : "";
                return <option key={id} value={id}>
                  {name(item)}{group ? " · " + group : ""}{original.picks[slot] === id ? "（原推荐）" : ""}
                </option>;
              })}
            </select>}
          </td>
          <td>{result.pools[bit].length}</td>
        </tr>;
      })}</tbody>
    </table>
    <details><summary>计算范围与阴位词条说明</summary>
      <p>武士页搜索随身装备和绘卷，不搜仓库。忍者页和六个阴位保持不动，魂核只调整两个阳位。「阴座可用」指这条魂核词条放在阴位时也能生效。每条单独判断，还要满足阴位和词条各自的咒要求。放在阳位时无需该标记，仍要满足词条的咒要求。</p>
      {count && <p>已排除同一件物品重复占位的搭配。等效词条合并计算，显示的数量包括合并前的搭配。锁定双刀后只统计这把刀的方案。</p>}
      <p>均衡排序用（1 ＋ 武技伤害 ＋ 近距离攻击伤害）除以耗精比例。只比较上述伤害词条、普通耗精修正及相应套装奖励。另一个近战武器和远程武器只计套装。未计面板攻击力、负重、条件增益、敌人防御及实际命中情况。</p>
    </details>
  </>;
}

export function WaterOptimizer({saveId,snapshot,level,close}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [state, set] = useState<Phase>({phase:"reading"});
  const [goal, choose] = useState<Goal>("均衡");
  const [weapon, lock] = useState<number | null>(null);
  const pool = "pool" in state ? state.pool : null;
  const swords = useMemo(() => pool ? candidatePools(pool)[1] : [],[pool]);
  function selectWeapon(id:number | null) {
    // Reselecting the same hand does not change the search effect dependencies.
    if (!pool || id === weapon) return;
    lock(id);
    set({phase:"searching",pool});
  }
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    let disposed = false;
    async function read() {
      const result = await saveObserver!.run(() => window.operations.execute({
        method:"save.loadout_detail", params:{save_id:saveId,snapshot_ref:snapshot,selection:{kind:"active"},water:true},
      }));
      if (disposed) return;
      if (!result || !("loadout_detail" in result) || !result.loadout_detail?.water ||
          result.loadout_detail.selection?.kind !== "active" ||
          !Array.isArray(result.loadout_detail.water.rows) || result.loadout_detail.water.current?.length !== 30)
        throw Error("INVALID_LOADOUT_RESULT");
      set({phase:"searching",pool:result.loadout_detail.water});
    }
    void read().catch(error => {if (!disposed) set({phase:"failed",status:readStatus("optimizer",error)});});
    return () => { disposed = true; el.close(); };
  },[saveId,snapshot]);

  useEffect(() => {
    if (!pool) return;
    let disposed = false;
    void search(pool,weapon,() => disposed).then(result => {
      if (result && !disposed) set({phase:"ready",pool,result});
    }).catch(error => {
      if (!disposed) set({phase:"failed",status:error instanceof Error && error.message === "NO_DUAL"
        ? {stage:"search",code:"NO_DUAL",reason:"背包中没有可供武士使用的双刀，暂时无法推荐水型剑配装。"}
        : error instanceof Error && error.message === "INCOMPLETE_WATER_PROOF"
        ? {stage:"search",code:"LOADOUT_OPT_SEARCH",reason:"旧版词条对照未完成精确计算。请返回伤害比较。"}
        : readStatus("search","LOADOUT_OPT_SEARCH")});
    });
    return () => { disposed = true; };
  },[pool,weapon]);

  return <dialog className="wo-dialog" aria-label="装备优化器" ref={dialog} onCancel={close} data-phase={state.phase}>
    <div className="wo-top">
      <div className="wo-title"><h2>旧版词条对照 · 水形剑</h2><button type="button" onClick={close}>返回伤害比较</button></div>
      <div className="wo-dim">当前存档 · {level} 级{pool && <>　背包 {pool.held} 件　绘卷 {pool.scrolls} 张　可选双刀 {swords.length} 把</>}　|　只读预览</div>
      <div className="wo-dim">本页只按部分词条进行对照，不计算实际伤害。请勿据此拆掉套装。</div>
      {pool && <div className="wo-tools">
        <div>{goals.map(item => <button key={item} type="button" aria-pressed={goal === item}
          className={goal === item ? "primary" : ""} onClick={() => choose(item)}>{item}</button>)}</div>
        <select aria-label="主用双刀" value={weapon ?? ""} onChange={event => {
          selectWeapon(event.target.value === "" ? null : Number(event.target.value));
        }}>
          <option value="">自动选择双刀（仅按词条）</option>
          {swords.map(id => <option key={id} value={id}>{name(pool.rows[id])} {describe(pool.rows[id])}</option>)}
        </select>
      </div>}
    </div>
    <div className="wo-body">
      {state.phase === "reading" && <p role="status">正在读取当前穿戴和背包…</p>}
      {state.phase === "searching" && <p role="status">正在比较水型剑配装…</p>}
      {state.phase === "failed" && <ReadFeedback status={state.status} />}
      {pool?.read_notice && <div className="wo-notes wo-compat" role="note">
        <OmittedLines pool={pool} />
        {pool.read_notice.physical > 0 && <div>已按穿戴位置核实 {pool.read_notice.physical} 件标识不完整或重复的装备，仅用于只读比较。</div>}
        {pool.read_notice.excluded > 0 && <div>另有 {pool.read_notice.excluded} 件背包物品无法可靠识别，未参与推荐。</div>}
      </div>}
      {state.phase === "ready" && <Report key={JSON.stringify([saveId,snapshot,weapon,goal])} pool={state.pool} result={state.result} goal={goal} select={selectWeapon} />}
    </div>
  </dialog>;
}
