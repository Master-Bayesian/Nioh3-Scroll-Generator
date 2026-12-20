import React, { useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { CharacterEquipment, GraceSearch } from "../../packages/contracts/protected-responses";
import { saveObserver } from "./save-workspace";
import "./grace-seeker.css";

type Props = {
  row: CharacterEquipment;
  saveId: string;
  digest: string;
  title: React.ReactNode;
  busy: boolean;
  effectText: (id: number) => string;
};

const outcomes: Record<GraceSearch["status"], string> = {
  preview: "",
  found: "",
  locked: "这件装备的恩宠已锁定，无法加工。",
  restricted: "当前恩宠不在可加工范围内。",
  unreachable: "在当前保护设置下无法到达目标。可取消保护部分普通词条后重试。",
  step_limit: "33 步内未找到路径。",
  state_limit: "已达到搜索上限。请保护更多普通词条后重试。",
  menu_unavailable: "无法确认普通词条候选，请保护所有词条后重试。",
  cancelled: "搜索已取消。",
};

function failure(error: unknown) {
  const message = String(error);
  if (message.includes("GRACE_STALE")) return "存档已更新，请关闭窗口并重新读取装备。";
  if (message.includes("GRACE_DIFFICULTY")) return "只支持难度字段为 4 的存档。";
  if (message.includes("GRACE_VERSION")) return "恩宠搜索仅支持 PC 3.00.02。";
  if (message.includes("GRACE_ITEM")) return "未识别到可预测的恩宠，请选择带有恩宠的武器或防具。";
  if (message.includes("GRACE_MENU")) return outcomes.menu_unavailable;
  return "读取失败，请重新读取存档后再试。";
}

export function GraceSeeker({ row, saveId, digest, title, busy, effectText }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [result, setResult] = useState<GraceSearch | null>(null);
  const [mask, setMask] = useState(0);
  const [target, setTarget] = useState(0);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");

  function resetRoute() {
    setError("");
    if (result) setResult({ ...result, moves: [], status: "preview" });
  }

  async function load(goal: number) {
    if (!saveObserver || pending) return;
    setPending(true);
    setError("");
    try {
      const response = await saveObserver.run(() => window.operations.execute({
        method: "save.grace_search",
        params: { save_id: saveId, source_sha256: digest, slot_index: row.slot_index,
          target: goal, replace_mask: goal ? mask : 0 },
      }));
      if (!response || !("grace_slot" in response)) throw new Error("INVALID_GRACE_RESULT");
      setResult(response);
      if (!goal) setTarget(response.sequence[1] ?? response.targets[0]);
    } catch (reason) {
      if (String(reason).includes("GRACE_STALE")) setResult(null);
      setError(failure(reason));
    } finally {
      setPending(false);
    }
  }

  const current = result?.sequence[0];
  const start = result?.cycle_start ?? -1;
  const effects = row.effects.filter(e => e.effect_id > 0 && e.effect_id < 0xffff);
  const path = result?.moves ?? [];
  return <>
    <button type="button" className="primary grace-seeker-launch" disabled={busy || pending}
      onClick={() => {
        setMask(0);
        setResult(null);
        dialog.current?.showModal();
        void load(0);
      }}>
      <svg aria-hidden="true" width="19" height="19" viewBox="0 0 24 24" fill="none"
        stroke="currentColor" strokeWidth="2" strokeLinecap="round">
        <circle cx="10" cy="10" r="7" />
        <path d="m15 15 6 6M10 7v6M7 10h6" />
      </svg>
      恩宠搜索
    </button>
    {createPortal(
      <dialog ref={dialog} className="grace-seeker" aria-labelledby="grace-title"
        onCancel={event => { if (pending) event.preventDefault(); }}>
        <header>
          <h2 id="grace-title">恩宠搜索</h2>
          <button type="button" disabled={pending} aria-label="关闭" onClick={() => dialog.current?.close()}>×</button>
        </header>
        <strong>{title} · Lv.{row.level}{row.plus ? "+" + row.plus : ""}</strong>
        <p className="grace-note">只读取已保存的装备，不包含编辑草稿。请在游戏内手动加工。</p>
        {result && <>
          <section>
            <h3>连续加工恩宠</h3>
            <div className="grace-chain">
              {result.sequence.map((id, i) => <React.Fragment key={i}>
                {i > 0 && <span aria-hidden="true">→</span>}
                <span className={i === 0 ? "grace-current" : ""}>{i === 0 && <small>当前</small>}{effectText(id)}</span>
              </React.Fragment>)}
              {start >= 0 && <strong>↩ {effectText(result.sequence[start])} · <span>循环周期</span> {result.sequence.length - start}</strong>}
            </div>
          </section>
          {start >= 0 && <>
            <section>
              <h3>普通词条保护</h3>
              <p className="grace-note">取消保护后，该词条可能被永久替换。</p>
              <div className="grace-slots">
                {effects.filter(e => e.index !== result.grace_slot).map(e => {
                  const bit = 1 << e.index;
                  const editable = !!(result.editable_mask & bit);
                  return <label key={e.index}>
                    <input type="checkbox" checked={!(mask & bit)} disabled={!editable || pending}
                      onChange={() => { setMask(mask ^ bit); resetRoute(); }} />
                    <span>{effectText(e.effect_id)}</span>
                    <small>{!editable ? "不可加工" : mask & bit ? "非保护" : "保护"}</small>
                  </label>;
                })}
              </div>
            </section>
            <div className="grace-controls">
              <label htmlFor="grace-target">目标恩宠</label>
              <select id="grace-target" value={target} disabled={pending}
                onChange={e => { setTarget(Number(e.target.value)); resetRoute(); }}>
                {result.targets.map(id => <option key={id} value={id}>{effectText(id)}</option>)}
              </select>
              {pending ? <button type="button" onClick={() => {
                if (saveObserver?.getSnapshot().job?.kind === "save.grace_search") void saveObserver.cancel();
              }}>取消搜索</button> :
                <button type="button" className="primary" onClick={() => void load(target)}>搜索最短路径</button>}
            </div>
            {!error && !pending && result.status === "found" && <section aria-live="polite">
              <h3><span>最短路径</span> · {path.length} <span>次加工</span></h3>
              {!path.length && <p>当前已是目标恩宠。</p>}
              <ol>{path.map((move, i) => {
                const previous = path.slice(0, i).reverse().find(m => m.slot === move.slot)?.effect
                  ?? (move.slot === result.grace_slot ? current : effects.find(e => e.index === move.slot)?.effect_id);
                return <li key={i}>
                  <span>{move.slot === result.grace_slot ? "恩宠" : "普通词条"} #{move.slot + 1}</span>
                  {previous && effectText(previous)} → <strong>{effectText(move.effect)}</strong>
                  {move.next > 0 && i + 1 < path.length && <small><span>下一候选</span> · {effectText(move.next)}</small>}
                </li>;
              })}</ol>
            </section>}
            <p className="grace-note">不计材料与金钱，排除需手册解锁的词条。若候选不符，请停止加工并重新读取存档。</p>
          </>}
        </>}
        <div role="status">{pending ? (result ? "正在搜索…" : "正在读取…") : error || (result && outcomes[result.status])}</div>
      </dialog>, document.body)}
  </>;
}
