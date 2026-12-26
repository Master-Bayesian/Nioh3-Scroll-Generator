/** @jsxFrag React.Fragment */
/** @jsxRuntime classic */
/** @jsx React.createElement */
// These components resolve UI strings and official title text before rendering.
import React, { useEffect, useRef } from "react";
import { localize, localizeFormat } from "./presentation";
import { titleMutationError } from "./public-errors";
import {
  canSubmit, effectiveCurrent, group, predictedAward, shortcut, validTarget,
  type Editing, type Projection, type TitleEvent, type TitleState,
} from "./title-progress-model";

export interface TitleActions {
  state: TitleState;
  dispatch: React.Dispatch<TitleEvent>;
  submit: () => void;
  blocked: boolean;
  restoreId: number | null;
  restored: () => void;
}

const labels = { acquired: "已取得", unacquired: "未取得", absent: "缺失" };
export function TitleProjection({ plan, name }: {plan: Projection; name: (id: number) => string}) {
  const { before, expected } = plan;
  return <div className="title-projection">
    <strong>{localize("完成进度")} {plan.current} → {plan.target}</strong>
    {plan.siblings.length > 1 && <p>{localize("这些称号共用同一项进度。")}</p>}
    <ul>{plan.siblings.map(s => {
      const gained = s.before !== "acquired" && s.after === "acquired";
      return <li key={s.id}>
        <strong>{name(s.id)} · {localizeFormat("目标值 {target}", {target:s.threshold})}</strong>
        <span>{localize(labels[s.before])} → {localize(labels[s.after])}
          {gained && BigInt(s.threshold) <= BigInt(plan.current) && <> · {localize("此前已达标")}</>}</span>
        <span>{localizeFormat("名声 {nominal} · 实得 +{credit}", {nominal:s.nominal_fame, credit:s.credited_fame})}
          {gained && s.credited_fame < s.nominal_fame && <> · {localize("已达名声上限")}</>}</span>
      </li>;
    })}</ul>
    {!predictedAward(plan) && <p>{localize("本次不会取得新称号。")}</p>}
    <dl>
      <div><dt>{localize("名声分数")}</dt><dd>{before.fame} → {expected.fame} (+{plan.fame_delta})</dd></div>
      <div><dt>{localize("名声阶级")}</dt><dd>{before.rank} → {expected.rank}</dd></div>
      <div><dt>{localize("累计恩惠点数")}</dt><dd>{before.earned} → {expected.earned}</dd></div>
      <div><dt>{localize("可用恩惠点数")}</dt><dd>{before.available} → {expected.available}</dd></div>
      <div><dt>{localize("已分配点数（不变）")}</dt><dd>{before.spent}</dd></div>
    </dl>
  </div>;
}

export function TitleProgressEditor({ state, dispatch, submit, name, blocked }: {
  state: Editing; name: (id: number) => string;
} & Pick<TitleActions,"dispatch"|"submit"|"blocked">) {
  const input = useRef<HTMLInputElement>(null), heading = useRef<HTMLHeadingElement>(null);
  const composing = useRef(false);
  const { row, target } = state;
  const current = effectiveCurrent(row);
  const siblings = group(state), hint = shortcut(row, siblings);
  const reviewing = state.kind === "Reviewing";
  const plan = state.kind === "Previewing" ? undefined : state.plan;
  const invalid = !validTarget(target, row);
  function cancel() {
    const origin = document.querySelector<HTMLButtonElement>('[data-title-id="' + row.id + '"] [data-action="edit-title"]');
    dispatch({type:"cancel"});
    requestAnimationFrame(() => origin?.focus());
  }
  useEffect(() => {
    const control = reviewing ? heading.current : input.current;
    control?.focus();
    control?.scrollIntoView({block:"nearest"});
  }, [reviewing]);
  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.isComposing && !composing.current && !blocked) cancel();
    };
    document.addEventListener("keydown", escape);
    return () => document.removeEventListener("keydown", escape);
  });
  useEffect(() => {
    if (blocked) return;
    if (state.kind === "Draft" && !state.composing && !invalid && !state.plan && !state.error) {
      const timer = setTimeout(() => dispatch({type:"preview",selection:state}), 250);
      return () => clearTimeout(timer);
    }
    if (state.kind !== "Previewing") return;
    let active = true;
    const { snapshot_id, prestige_snapshot_id } = state.source;
    void window.operations.execute({method:"runtime.title_progress_snapshot",params:{
      edit_version:1, prestige_snapshot_id, review:{kind:row.kind,key:row.key,snapshot_id,target},
    }}).then(reply => {
      if (active) dispatch({type:"reply",selection:state.request,
        response:reply && "title_progress_review" in reply ? reply.title_progress_review : undefined});
    }).catch(error => {
      if (active) dispatch({type:"reply",selection:state.request,error:titleMutationError(error)});
    });
    return () => { active = false; };
  }, [state, dispatch, blocked, row, target, invalid]);

  const change = (value: string) => dispatch({type:"input",target:value,composing:composing.current});
  return <section className="title-editor" aria-labelledby="title-editor-heading">
    <h5 id="title-editor-heading" ref={heading} tabIndex={-1}>
      {localize(reviewing ? "核对称号进度" : "提高进度")} · {name(row.id)}
    </h5>
    {row.availability === "absent" && <p id="title-insertion">{localize("首次提高进度时，将创建该敌人的讨伐记录，次数从 0 开始计算。")}</p>}
    {!reviewing && <>
      <p id="title-range">{localizeFormat("当前 {current} · 目标值 {threshold} · 可输入 {min}–{max} · 关联 {count} 个称号", {
        current, threshold:row.threshold, min:String(BigInt(current)+1n), max:row.max_target, count:siblings.length,
      })}</p>
      <div className="title-actions">
        <label>{localize("目标进度")}
          <input ref={input} type="text" inputMode="numeric" value={target} disabled={blocked}
            aria-describedby={row.availability === "absent" ? "title-insertion title-range title-validation" : "title-range title-validation"}
            aria-invalid={!!target && invalid && !composing.current}
            onCompositionStart={event => { composing.current = true; change(event.currentTarget.value); }}
            onCompositionEnd={event => { composing.current = false; change(event.currentTarget.value); }}
            onKeyDown={event => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                event.stopPropagation();
              }
            }}
            onChange={event => change(event.target.value)} />
        </label>
        {hint && <button type="button" data-action="title-shortcut" disabled={blocked}
          onClick={() => change(hint.target)}>{hint.gap === "0"
            ? localizeFormat("设为目标值 {target}", {target:hint.target})
            : localizeFormat("本次增加 {delta}", {delta:row.max_delta})}</button>}
        {hint && hint.gap !== "0" && <span>{localizeFormat("按此增加后还差 {gap}，不会自动继续。", {gap:hint.gap})}</span>}
      </div>
      <div id="title-validation" role="status">
        {state.kind === "Previewing" ? localize("正在核对奖励…") : !state.composing && (
          state.error ? localize(state.error) : target && invalid && localize("请在范围内输入半角正整数，不含空格、符号或前导零。"))}
      </div>
    </>}
    {plan && <TitleProjection plan={plan} name={name} />}
    {row.kind === 0 && <p>{localize("这项统计也可能用于其他游戏记录。")}</p>}
    <strong>{localize("取得的称号和奖励无法通过降低进度撤销。")}</strong>
    {reviewing && predictedAward(state.plan) && <label className="title-consent">
      <input type="checkbox" checked={state.consent} disabled={blocked}
        onChange={event => dispatch({type:"consent",checked:event.target.checked})} />
      {localize("我了解取得的称号和奖励无法撤销。")}
    </label>}
    <div className="title-actions">
      {reviewing ? <>
        <button type="button" className="primary" data-action="confirm-title"
          disabled={blocked || !canSubmit(state)} onClick={submit}>{localize("确认提高进度")}</button>
        <button type="button" disabled={blocked} onClick={() => dispatch({type:"back"})}>{localize("返回修改")}</button>
      </> : <button type="button" className="primary" data-action="review-title"
        disabled={blocked || !plan} onClick={() => dispatch({type:"review"})}>{localize("核对修改")}</button>}
      <button type="button" disabled={blocked} onClick={cancel}>{localize("取消")}</button>
    </div>
  </section>;
}
