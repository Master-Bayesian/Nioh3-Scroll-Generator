import React, { useLayoutEffect, useRef, useState } from "react";
import { Notice } from "./Notice";
import { errorText } from "./public-errors";
import { localize, localizeFormat } from "./presentation";
import { ScrollEffectLabel } from "./scroll-effect-labels";
import { branchOf, FIRST_ROUNDS, MAX_ROUNDS, type Choice, type CompletionForecast,
  type Forecast, type Offer, type Prediction, type Row } from "./completion-forecast";
import { finishingResult, parseScrollRecordSlots } from "./scroll-route-ui";
import "./completion-forecast.css";

type Names = (id: number) => string;

function EffectResult({ effect, name }: { effect: Offer; name: Names }) {
  return <>
    <ScrollEffectLabel effect={{ id: effect.effect_id, name: name(effect.effect_id) }} />
    <small>原始数值</small><span>{effect.value}</span>
    <small>数值评分</small><small>{effect.roll}</small>
  </>;
}

function actionLabel(row: Row, choice: Choice, name: Names) {
  const offer = row.prediction.candidates.find(item => item.slot === choice);
  return offer ? localizeFormat("第 {slot} 位换成 {name}", { slot: offer.slot + 1, name: name(offer.effect_id) })
    : localize("不替换词条");
}

function Offers({ step, name, chosen, reference }: {
  step: Prediction;
  name: Names;
  chosen?: Choice;
  reference?: Prediction;
}) {
  return <span className="forecast-offers">
    {!step.candidates.length && <span>{localize("本轮没有可替换的词条")}</span>}
    {step.candidates.map(item => {
      const changed = reference && !reference.candidates.some(other =>
        other.slot === item.slot && other.effect_id === item.effect_id &&
        other.roll === item.roll && other.value === item.value);
      return <span key={item.slot} className="forecast-offer" data-changed={changed || undefined}
        data-picked={chosen === item.slot || undefined}>
        <span className="forecast-slot">{item.slot + 1}</span>
        <span>{name(item.effect_id)}</span><small>{item.roll}</small>
      </span>;
    })}
  </span>;
}

function forecastProblem(error: unknown) {
  const raw = String(error);
  if (/COMPLETION_CONTEXT_CHANGED/.test(raw)) return localize("游戏数据已更新，请重新观星。");
  if (/COMPLETION_RESULT_EXPECTED/.test(raw)) return localize("本轮预测与所选绘卷不一致，请重新读取。");
  if (/matching PC|UnsupportedContext/.test(raw)) return localize("请核对当前游戏版本和绘卷数据。");
  if (/NoAttempts|no attempts/.test(raw)) return localize("这张绘卷已没有挑战次数。");
  if (/UnknownRecordSemantics|UnknownEffect|CounterOverflow|EmptyPool/.test(raw)) {
    return localize("这张绘卷的数据暂不能可靠预测。");
  }
  return errorText(error);
}

export function CompletionForecastPanel({ engine, state, name, disabled, recordHex, pc3, attempts, routeBusy }: {
  engine: CompletionForecast;
  state: Forecast;
  name: Names;
  disabled: boolean;
  recordHex?: string;
  pc3: boolean;
  attempts: number | undefined;
  routeBusy: boolean;
}) {
  const { rows, focus, activity, outcome, replenish, alternatives } = state;
  const hasRecord = Boolean(recordHex);
  const row = rows[focus];
  const upgrades = React.useMemo(() => pc3 ? rows.map((item, i) => {
    const input = i ? branchOf(rows[i - 1]).record_hex : recordHex;
    return finishingResult(parseScrollRecordSlots(input), branchOf(item).record_hex);
  }) : [], [pc3, rows, recordHex]);
  const upgrade = upgrades[focus];
  const busy = activity !== "idle";
  const locked = busy || routeBusy || disabled;
  const tail = rows[rows.length - 1];
  const needsExtra = !replenish && tail?.prediction.attempts === 1;
  const extend = !!tail && rows.length < MAX_ROUNDS;
  const compare = row && focus + 1 < MAX_ROUNDS &&
    (replenish || row.prediction.attempts > 1) && row.prediction.branches.length > 1;
  const painting = row && branchOf(row).painting_effect;
  const unchanged = alternatives.find(item => item.choice === null)?.next;
  const [expanded, setExpanded] = useState(false);
  const modal = useRef<HTMLDialogElement>(null);
  const expand = useRef<HTMLButtonElement>(null);
  const inspector = useRef<HTMLDivElement>(null);
  const selected = useRef<HTMLButtonElement>(null);
  const restore = useRef(false);
  useLayoutEffect(() => {
    const dialog = modal.current;
    if (expanded && dialog) {
      dialog.showModal();
      restore.current = true;
      return () => dialog.close();
    }
    if (restore.current) {
      restore.current = false;
      expand.current?.focus({ preventScroll: true });
    }
  }, [expanded]);
  function visit(index: number) {
    engine.visit(index);
    const element = inspector.current;
    if (!element) return;
    element.scrollTop = 0;
    if (element.parentElement && getComputedStyle(element.parentElement).display !== "grid") {
      element.focus({ preventScroll: true });
      element.scrollIntoView({ block: "start" });
    } else {
      requestAnimationFrame(() => selected.current?.scrollIntoView({ block: "nearest" }));
    }
  }
  function returnToPath() {
    selected.current?.focus({ preventScroll: true });
    selected.current?.scrollIntoView({ block: "center" });
  }
  const content = <div className="forecast-panel">
    {!rows.length && <>
      <p className="forecast-intro">{localize("观星按普通通关逐轮推演，默认保留词条。选一轮改换词条，后面的结果会跟着更新。")}</p>
      <p className="forecast-limit">{pc3
        ? localize("只做预览，不改存档。请从首次揭秘后开始，每轮按消耗 1 次挑战计算。")
        : localize("只做预览，不改存档。首次揭秘和画龙点睛另算，每轮按消耗 1 次挑战计算。")}</p>
    </>}
    {disabled ? <p>请先应用或撤销绘卷修改，再读取预测。</p> : !hasRecord ? <p>请先读取存档并选择一张绘卷。</p> : null}
    <div className="completion-actions">
      <button type="button" data-action="predict" className={rows.length ? "" : "primary"}
        disabled={locked || !hasRecord} onClick={() => void engine.start(attempts === 0)}>
        {attempts === 0 ? localize("按补充次数观星") : rows.length ? localize("从头预测")
          : localizeFormat("观星 · 预览 {n} 轮", { n: FIRST_ROUNDS })}
      </button>
      {state.canUndo && <button type="button" data-action="undo-forecast" disabled={locked}
        onClick={() => engine.undo()}>{localize("撤销改选")}</button>}
      {!busy && extend && <button type="button" className="primary" data-action="extend-forecast"
        disabled={locked} onClick={() => void engine.extend(needsExtra)}>
        {needsExtra ? localize("按补充次数继续") : rows.length < state.limit ? localize("继续预测")
          : localizeFormat("继续到第 {n} 轮", { n: MAX_ROUNDS })}
      </button>}
      {busy && <button type="button" data-action="stop-forecast" disabled={activity === "stopping"}
        onClick={() => engine.stop()}>{localize("停止预测")}</button>}
      {!expanded && hasRecord && !disabled && <button type="button" ref={expand} data-action="expand-forecast"
        aria-haspopup="dialog" onClick={() => setExpanded(true)}>{localize("展开观星")}</button>}
    </div>
    <div role="status" className="forecast-status">
      {busy ? activity === "comparing" ? localize("正在比较下一轮…") : localize("正在预测…")
        : outcome === "stopped" ? localize("预测已停止，已算出的结果仍可查看。")
        : needsExtra && extend ? localize("已预览完现有挑战次数。继续时只在模拟中补充次数。")
        : replenish ? localize("标为“模拟补充”的轮次假设你已在游戏中补充挑战次数。") : null}
    </div>
    {outcome === "error" && <Notice text={forecastProblem(state.error)} />}
    {row && <div className="completion-results">
      <div className="forecast-overview">
      <div className="forecast-head">
        <strong>{localize("每轮可替换的词条")}</strong>
        <small>{localize("左侧为位置，右侧为数值评分（满分 100）")}</small>
        <small className="forecast-assumptions">{localize("普通通关 · 默认不替换，每轮消耗 1 次")}</small>
      </div>
      <div className="forecast-trail" role="group" aria-label={localize("观星路线")}>
        {rows.map((item, index) => {
          const painted = branchOf(item).painting_effect;
          const finished = upgrades[index];
          return <button type="button" key={index} data-forecast-round={index + 1}
            ref={index === focus ? selected : undefined}
            aria-current={index === focus ? "step" : undefined} disabled={locked}
            onClick={() => visit(index)}>
            <span className="forecast-step">{localizeFormat("第 {n} 轮", { n: index + 1 })}
              {item.extra && <small data-extra>{localize("模拟补充")}</small>}
            </span>
            <span className="forecast-summary">
              <Offers step={item.prediction} name={name} chosen={item.choice} />
              {finished?.kind === "finished" && <small className="forecast-path">
                {localizeFormat("画龙点睛 · R{rarity}", { rarity: finished.rarity })} · {name(finished.graceId)}
              </small>}
              {(item.choice !== null || painted) && <small className="forecast-path">{actionLabel(item, item.choice, name)}
                {painted && <> · {localize("添画")} {name(painted.effect_id)}</>}</small>}
            </span>
          </button>;
        })}
      </div>
      </div>
      <div className="forecast-inspector" tabIndex={-1} ref={inspector}>
      <div className="completion-round" data-round={focus + 1}>
        <button type="button" className="forecast-back" onClick={returnToPath}>{localize("返回路线")}</button>
        <b>{localizeFormat("第 {n} 轮", { n: focus + 1 })}</b>
        {row.extra ? <span data-extra>{localize("模拟补充")}</span>
          : <span>{localizeFormat("剩余挑战次数 {n}", { n: row.prediction.attempts })}</span>}
        <button type="button" disabled={locked || !focus} data-action="previous" onClick={() => visit(focus - 1)}>
          {localize("上一轮")}
        </button>
        <button type="button" disabled={locked || focus + 1 >= rows.length} data-action="next"
          onClick={() => visit(focus + 1)}>{localize("下一轮")}</button>
      </div>
      <div className="completion-choices">
        <button type="button" className={row.choice === null ? "chosen" : ""} aria-pressed={row.choice === null}
          disabled={locked} onClick={() => void engine.choose(null)}>不替换词条</button>
        {row.prediction.candidates.map(effect => (
          <button type="button" key={effect.slot} className={row.choice === effect.slot ? "chosen" : ""}
            aria-pressed={row.choice === effect.slot} disabled={locked} onClick={() => void engine.choose(effect.slot)}>
            <span>替换位置</span><span>{effect.slot + 1}</span>
            <EffectResult effect={effect} name={name} />
          </button>
        ))}
      </div>
      {upgrade ? <div className="completion-painting" data-finishing={upgrade.kind}>
        {upgrade.kind === "finished" ? <>
          <b>{localizeFormat("画龙点睛 · R{rarity}", { rarity: upgrade.rarity })}</b>
          <p><ScrollEffectLabel effect={{ id: upgrade.graceId, name: name(upgrade.graceId) }} /></p>
        </> : <p>{localize("本轮未点睛，继续推演可查看后续结果。")}</p>}
      </div> : <div className="completion-painting">
        <b>本轮添画</b>
        {!row.prediction.painting.eligible ? <p>当前绘卷不满足添画条件。</p>
          : !row.prediction.painting.success ? <p>本轮不会添画。</p>
          : painting ? <p><EffectResult effect={painting} name={name} /></p> : null}
        <details>
          <summary>预测依据</summary>
          <p>抽签值 <span>{row.prediction.painting.draw}</span> · 触发门槛 <span>{row.prediction.painting.threshold}</span></p>
        </details>
      </div>}
      {compare && alternatives.length < row.prediction.branches.length && <button type="button" data-action="compare-forecast" disabled={locked}
        onClick={() => void engine.compare()}>{localize("比较各选项的下一轮")}</button>}
      {alternatives.length > 0 && <section className="forecast-comparison">
        <h4>{localizeFormat("改选后第 {n} 轮会出现什么", { n: focus + 2 })}</h4>
        <p>{localize("高亮表示与不替换相比有变化。选择一行即可改道。")}</p>
        {row.prediction.attempts === 1 && <small data-extra>{localize("模拟补充")}</small>}
        {alternatives.map(option => (
          <button type="button" key={option.choice ?? "keep"} data-compare-choice={option.choice ?? "keep"}
            aria-pressed={option.choice === row.choice} disabled={locked} onClick={() => void engine.choose(option.choice)}>
            <b>{actionLabel(row, option.choice, name)}</b>
            <Offers step={option.next} name={name} reference={unchanged} />
          </button>
        ))}
      </section>}
      </div>
    </div>}
  </div>;
  return expanded ? <dialog ref={modal} className="forecast-dialog" aria-labelledby="forecast-title"
    onCancel={event => { event.preventDefault(); setExpanded(false); }}>
    <header>
      <h3 id="forecast-title">{localize("绘卷观星")}</h3>
      <button type="button" data-action="collapse-forecast" aria-label={localize("收起观星")}
        title={localize("收起观星")} onClick={() => setExpanded(false)}>×</button>
    </header>
    {content}
  </dialog> : content;
}
