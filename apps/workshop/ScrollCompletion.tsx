import { installedEffects, pc30001, pc30001Problem } from "../tauri/pc30001-data";
import React, { useEffect, useMemo, useRef, useState } from "react";
import type { ScrollCompletionPrediction } from "../../packages/contracts/protected-responses";
import type { ScrollRoutePlan } from "../../packages/contracts/scroll-route";
import { isScrollRoutePlanResult } from "../../packages/contracts/scroll-route";
import { EffectPicker, pickerScope, pickerLabel, EMPTY_EFFECT, type PickerCandidate } from "./EffectPicker";
import { data } from "./model";
import { Notice } from "./Notice";
import { localize, localizeFormat, useUiLocale } from "./presentation";
import { errorText } from "./public-errors";
import { runtimeObserver, saveObserver } from "./save-workspace";
import { ScrollEffectLabel, scrollEffectName } from "./scroll-effect-labels";
import {
  clampRouteInt,
  parseScrollRecordSlots,
  SCROLL_ROUTE_DEFAULT_DEPTH,
  SCROLL_ROUTE_DEFAULT_SOLUTIONS,
  SCROLL_ROUTE_DEFAULT_THRESHOLD,
  SCROLL_ROUTE_MAX_DEPTH,
  SCROLL_ROUTE_MAX_SOLUTIONS,
  SCROLL_ROUTE_MAX_THRESHOLD,
  SCROLL_ROUTE_MIN_DEPTH,
  SCROLL_ROUTE_MIN_SOLUTIONS,
  scrollRouteMethod,
  scrollRouteReasonText,
  scrollRouteStatusText,
} from "./scroll-route-ui";
import "./scroll-route.css";
import "../desktop/src/api";
import "../desktop/src/operations-api";

type Prediction = ScrollCompletionPrediction["completion_prediction"];
type Effect = Prediction["candidates"][number];

const effectName = (id: number) => {
  const installed = installedEffects.get(id);
  if (installed) return scrollEffectName({ id, name: installed.name });
  return (!pc30001 && data.editorEffects.find((e) => e.id === String(id))?.name) || localize("未知词条");
};

function EffectResult({ effect }: { effect: Effect }) {
  return (
    <>
      <ScrollEffectLabel effect={{ id: effect.effect_id, name: effectName(effect.effect_id) }} />
      <small>原始数值</small>
      <span>{effect.value}</span>
      <small>分位</small>
      <small>{effect.roll}</small>
    </>
  );
}

type RouteInvocation = {
  epoch: number;
  planKey: string;
  role: "save" | "runtime";
  jobId: string | null;
  cancelled: boolean;
};

/** Read-only ordinary completion simulation & shortest-path planner; never returns an install or write action. */
export function ScrollCompletion({ recordHex, identity, disabled = false }: {
  recordHex?: string;
  identity: string;
  disabled?: boolean;
}) {
  const locale = useUiLocale();
  const scope = JSON.stringify([identity, recordHex, disabled]);
  const latest = useRef(scope);
  latest.current = scope;
  const request = useRef(0);
  const [result, setResult] = useState<{ scope: string; prediction: Prediction; round: number } | null>(null);
  const [choice, setChoice] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  // Shortest-path planner state (read-only)
  const routeEpoch = useRef(0);
  const routeActive = useRef<RouteInvocation | null>(null);
  const mountedRef = useRef(true);
  const [targetIds, setTargetIds] = useState<number[]>([]);
  const [lockedMask, setLockedMask] = useState(0);
  const [maxDepth, setMaxDepth] = useState(SCROLL_ROUTE_DEFAULT_DEPTH);
  const [threshold, setThreshold] = useState(SCROLL_ROUTE_DEFAULT_THRESHOLD);
  const [maxSolutions, setMaxSolutions] = useState(SCROLL_ROUTE_DEFAULT_SOLUTIONS);
  const [routeBusy, setRouteBusy] = useState(false);
  const [routeError, setRouteError] = useState<{planKey: string; message: string} | null>(null);
  const [routePlan, setRoutePlan] = useState<{ planKey: string; plan: ScrollRoutePlan } | null>(null);
  const [solutionIndex, setSolutionIndex] = useState(0);

  const parsedRecord = useMemo(() => parseScrollRecordSlots(recordHex), [recordHex]);

  const [digest, setDigest] = useState("");
  useEffect(() => {
    setDigest("");
    if (!pc30001 || pc30001Problem || !installedEffects.size) return;
    let valid = true;
    void window.nioh.handshake().then(({ context }) => {
      if (valid && context.production_authority && ["3.0.1.0", "3.0.2.0", "3.1.1.0"].includes(context.game_file_version)
          && /^[a-f0-9]{64}$/.test(context.context_digest)) setDigest(context.context_digest);
    }).catch(() => { if (valid) setDigest(""); });
    return () => { valid = false; };
  }, [identity, recordHex]);
  const params = Object.freeze({
    record_hex: recordHex?.toLowerCase() ?? "",
    context_digest: digest,
    target_effect_ids: [...targetIds].sort((a, b) => a - b),
    locked_mask: lockedMask & 0x7f,
    preservation_threshold: clampRouteInt(threshold, 0, SCROLL_ROUTE_MAX_THRESHOLD, SCROLL_ROUTE_DEFAULT_THRESHOLD),
    max_depth: clampRouteInt(maxDepth, SCROLL_ROUTE_MIN_DEPTH, SCROLL_ROUTE_MAX_DEPTH, SCROLL_ROUTE_DEFAULT_DEPTH),
    max_solutions: clampRouteInt(maxSolutions, SCROLL_ROUTE_MIN_SOLUTIONS, SCROLL_ROUTE_MAX_SOLUTIONS, SCROLL_ROUTE_DEFAULT_SOLUTIONS),
  });
  const planKey = JSON.stringify([scope, params]);
  const latestKey = useRef(planKey);
  latestKey.current = planKey;

  const allTargets = useMemo<PickerCandidate[]>(() => [...installedEffects.keys()]
    .filter(id => id > 0 && id < 0xffff).map(id => ({ id })), []);
  const targetLabel = (candidate: PickerCandidate) => effectName(candidate.id);
  const targetContext = useMemo(() => ({
    level: recordHex ? parseInt(recordHex.slice(14, 16) + recordHex.slice(12, 14), 16) : undefined,
    rarity: recordHex ? parseInt(recordHex.slice(96, 98), 16) : undefined,
  }), [recordHex]);
  const selectedTargetMeta = useMemo(() => {
    const scope = pickerScope(allTargets,targetLabel,locale,true);
    return {get:(id:number) => pickerLabel({id},targetLabel,scope,false,targetContext,true).details};
  }, [allTargets,locale,targetContext]);

  function invalidateRouteRequest() {
    routeEpoch.current += 1;
    const active = routeActive.current;
    routeActive.current = null;
    if (!active) return;
    active.cancelled = true;
    const observer = active.role === "save" ? saveObserver : runtimeObserver;
    if (active.jobId && observer?.getSnapshot().job?.job_id === active.jobId) {
      void observer.cancel();
    } else if (active.jobId && window.operations?.cancel) {
      void window.operations.cancel(active.role, active.jobId).catch(() => {});
    }
  }

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      request.current++;
      invalidateRouteRequest();
    };
  }, []);

  useEffect(() => {
    request.current++;
    invalidateRouteRequest();
    setResult(null);
    setChoice(null);
    setBusy(false);
    setMessage("");
  }, [scope]);

  useEffect(() => {
    setLockedMask(0);
  }, [identity, recordHex]);

  useEffect(() => {
    invalidateRouteRequest();
    setRouteBusy(false);
    setRouteError(null);
    setRoutePlan(null);
    setSolutionIndex(0);
  }, [planKey]);

  const shown = result?.scope === scope && !disabled ? result : null;
  const shownRoute = routePlan?.planKey === planKey && !disabled ? routePlan.plan : null;
  const branch = shown?.prediction.branches.find((b) => b.choice === choice);
  const activeSolution = shownRoute?.solutions[solutionIndex] ?? shownRoute?.solutions[0] ?? null;

  async function predict(record = recordHex, round = 1) {
    if (!record || disabled || routeActive.current) return;
    const token = ++request.current;
    const started = scope;
    setBusy(true);
    setMessage("");
    try {
      const handshake = await window.nioh.handshake();
      const response = await window.operations.execute({
        method: pc30001 ? "save.scroll_completion_predict" : "runtime.scroll_completion_predict",
        params: { record_hex: record, context_digest: handshake.context.context_digest },
      });
      if (token !== request.current || latest.current !== started) return;
      if (!response || !("completion_prediction" in response)) throw Error("COMPLETION_RESULT_EXPECTED");
      setResult({ scope: started, prediction: response.completion_prediction, round });
      setChoice(null);
    } catch (error) {
      if (token === request.current && latest.current === started) {
        setResult(null);
        const raw = String(error);
        setMessage(
          /matching PC|UnsupportedContext/.test(raw)
            ? (pc30001
                ? "无法在当前 PC 3.00.01 游戏资源下预测这张绘卷，请核对版本和绘卷数据。"
                : "目前仅支持当前游戏版本的三周目稀有度 4 绘卷。")
            : /NoAttempts/.test(raw)
              ? "这张绘卷已没有挑战次数。"
              : /UnknownRecordSemantics|UnknownEffect|CounterOverflow|EmptyPool/.test(raw)
                ? "这张绘卷的数据暂不能可靠预测。"
                : errorText(error),
        );
      }
    } finally {
      if (token === request.current && latest.current === started) setBusy(false);
    }
  }

  async function planRoute() {
    if (!digest || !recordHex || disabled || busy || routeBusy || routeActive.current || targetIds.length === 0) return;
    const epoch = ++routeEpoch.current;
    const role: "save" | "runtime" = pc30001 ? "save" : "runtime";
    const observer = role === "save" ? saveObserver : runtimeObserver;
    const invocation: RouteInvocation = { epoch, planKey, role, jobId: null, cancelled: false };
    routeActive.current = invocation;
    setRouteBusy(true);
    setRouteError(null);
    setRoutePlan(null);
    setSolutionIndex(0);
    try {
      const runCall = async () => {
        if (invocation.cancelled || routeEpoch.current !== epoch || latestKey.current !== invocation.planKey) return null;
        const reply = await window.operations.execute({ method: scrollRouteMethod(pc30001), params });
        if (
          reply &&
          typeof reply === "object" &&
          "job_id" in reply &&
          (reply.kind === "save.scroll_completion_plan" || reply.kind === "runtime.scroll_completion_plan")
        ) {
          invocation.jobId = reply.job_id;
          if (invocation.cancelled && reply.state === "running" && reply.cancellable) {
            return window.operations.cancel(role, reply.job_id);
          }
          if ("result" in reply && reply.result) return reply.result;
        }
        return reply;
      };
      const raw = observer ? await observer.run(runCall) : await runCall();
      if (!mountedRef.current || routeEpoch.current !== epoch || latestKey.current !== planKey) return;
      if (!isScrollRoutePlanResult(raw)) {
        throw new Error("INVALID_SCROLL_ROUTE_PLAN");
      }
      setRoutePlan({ planKey, plan: raw });
      setSolutionIndex(0);
    } catch (error) {
      if (!mountedRef.current || routeEpoch.current !== epoch || latestKey.current !== planKey) return;
      setRouteError({ planKey, message: errorText(error) });
    } finally {
      if (mountedRef.current && routeEpoch.current === epoch && latestKey.current === planKey) {
        routeActive.current = null;
        setRouteBusy(false);
      }
    }
  }

  function cancelRoute() {
    invalidateRouteRequest();
    setRouteBusy(false);
    setRouteError(null);
    setRoutePlan((previous) =>
      previous?.planKey === planKey
        ? {
            planKey,
            plan: {
              ...previous.plan,
              status: "cancelled",
              reason_code: null,
              reason_detail: null,
              reason_effect_ids: [],
              solutions: [],
            },
          }
        : {
            planKey,
            plan: {
              status: "cancelled",
              reason_code: null,
              reason_detail: null,
              reason_effect_ids: [],
              solutions: [],
              metrics: {
                expanded_states: 0,
                discovered_states: 0,
                elapsed_ms: 0,
                deepest_complete_depth: 0,
                all_ties_enumerated: false,
              },
            },
          },
    );
  }

  return (
    <details className="module blue editor-section scroll-completion" name="editor-section">
      <summary>洗词条与添画预测</summary>
      <div className="editor-section-body">
        <p>预测下次普通通关可替换的词条，以及作出选择后的添画结果。</p>
        <p className="completion-boundary">首次通关可能是揭秘；揭秘条件与自动替换位置尚未确认，本面板只预测普通通关。</p>
        {disabled ? <p>请先应用或撤销绘卷修改，再读取预测。</p> : !recordHex ? <p>请先读取存档并选择一张绘卷。</p> : null}
        <button data-action="predict" className="primary" disabled={disabled || !recordHex || busy || routeBusy} onClick={() => void predict()}>
          {busy ? "正在预测…" : "预测下次普通通关"}
        </button>
        {message && <Notice text={message} />}
        {shown && (
          <div className="completion-results">
            <p className="completion-round" data-round={shown.round}>
              <b>模拟轮次</b> {shown.round}
              <span>剩余挑战次数</span> {shown.prediction.attempts}
            </p>
            <p>选择本轮操作，查看对应的添画，再继续预测下一轮。这里的选择只用于模拟。</p>
            <div className="completion-choices">
              <button className={choice === null ? "chosen" : ""} disabled={busy} onClick={() => setChoice(null)}>不替换词条</button>
              {shown.prediction.candidates.map((effect) => (
                <button key={effect.slot} className={choice === effect.slot ? "chosen" : ""} disabled={busy} onClick={() => setChoice(effect.slot)}>
                  <span>替换位置</span>
                  <span>{effect.slot + 1}</span>
                  <EffectResult effect={effect} />
                </button>
              ))}
            </div>
            <div className="completion-painting">
              <b>本轮添画</b>
              {!shown.prediction.painting.eligible ? (
                <p>当前绘卷不满足添画条件。</p>
              ) : !shown.prediction.painting.success ? (
                <p>本轮不会添画。</p>
              ) : branch?.painting_effect ? (
                <p><EffectResult effect={branch.painting_effect} /></p>
              ) : null}
              <details>
                <summary>预测依据</summary>
                <p>抽签值 <span>{shown.prediction.painting.draw}</span> · 触发门槛 <span>{shown.prediction.painting.threshold}</span></p>
              </details>
            </div>
            <div className="completion-actions">
              <button data-action="next" disabled={busy || routeBusy || !branch || shown.prediction.attempts <= 1 || shown.round >= 5} onClick={() => branch && void predict(branch.record_hex, shown.round + 1)}>按此选择预测下一轮</button>
              <button disabled={busy || routeBusy} onClick={() => void predict()}>从当前存档重新预测</button>
            </div>
            {shown.round >= 5 && <p>已模拟五轮；可从当前存档重新开始。</p>}
          </div>
        )}

        {!digest ? <p data-testid="planner-unavailable">最短路径规划仅支持已验证并加载游戏资源的 PC 3.x 版本。</p> : <section className="scroll-route-planner" data-testid="scroll-route-planner" aria-label="最短洗练路径">
          <h4>最短洗练路径</h4>
          <p className="scroll-route-note">
            {localize("只读规划，不会修改装备或存档。仅在已探索范围内计算所需普通通关次数最少的路径；若当前范围内未找到路径，不代表目标无法实现。")}
          </p>

          <div className="scroll-route-targets">
            <span className="scroll-route-note">{localizeFormat("目标词条（{count}/7）", { count: targetIds.length })}</span>
            <div className="scroll-route-chips">
              {targetIds.map((id) => (
                <span key={id} className="scroll-route-chip" data-target-effect={id}>
                  <ScrollEffectLabel effect={{ id, name: effectName(id) }} metadata={selectedTargetMeta.get(id)} />
                  <button
                    type="button"
                    aria-label={localize("移除")}
                    disabled={routeBusy || disabled}
                    onClick={() => setTargetIds((prev) => prev.filter((item) => item !== id))}
                  >
                    ×
                  </button>
                </span>
              ))}
              {targetIds.length < 7 && (
                <EffectPicker
                  value=""
                  disabled={disabled || routeBusy || busy}
                  valueContext={targetContext}
                  candidates={allTargets}
                  provideCandidates={() => allTargets.filter(row => !targetIds.includes(row.id))}
                  label={targetLabel}
                  scrollEffects
                  accessibleName={localize("添加目标词条")}
                  placeholder={localize("添加目标词条")}
                  onPick={(candidate) => {
                    if (disabled || busy || routeBusy || routeActive.current || candidate.id === EMPTY_EFFECT || candidate.id <= 0 || candidate.id >= 0xffff) return;
                    setTargetIds((prev) => (prev.includes(candidate.id) || prev.length >= 7 ? prev : [...prev, candidate.id]));
                  }}
                />
              )}
            </div>
          </div>

          {parsedRecord && parsedRecord.slots.length > 0 && (
            <div>
              <h5>{localize("必须保留的现有槽位")}</h5>
              <div className="scroll-route-locks">
                {parsedRecord.slots.map((slot) => {
                  const bit = 1 << slot.slot;
                  const checked = slot.fixed || (lockedMask & bit) !== 0;
                  return (
                    <label key={slot.slot} className="scroll-route-lock-item">
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={slot.fixed || routeBusy || disabled}
                        data-lock-slot={slot.slot}
                        onChange={() => setLockedMask((prev) => prev ^ bit)}
                      />
                      <span>
                        #{slot.slot + 1}{" "}
                        <ScrollEffectLabel metadata={selectedTargetMeta.get(slot.effect_id)} effect={{ id: slot.effect_id, name: effectName(slot.effect_id) }} />
                      </span>
                      <small>{localize(slot.fixed ? "固定不可换" : checked ? "锁定" : "可替换")}</small>
                    </label>
                  );
                })}
              </div>
              <p className="scroll-route-note">
                {localize("保留槽位会在搜索中禁止被替换；未锁定的槽位可作为过渡步骤暂时替换。")}
              </p>
            </div>
          )}

          <div className="scroll-route-params">
            <label>
              <span>{localize("最大通关深度")}</span>
              <input
                type="number"
                data-route-param="depth"
                min={SCROLL_ROUTE_MIN_DEPTH}
                max={SCROLL_ROUTE_MAX_DEPTH}
                value={maxDepth}
                disabled={routeBusy || disabled}
                onChange={(event) => setMaxDepth(clampRouteInt(Number(event.target.value), SCROLL_ROUTE_MIN_DEPTH, SCROLL_ROUTE_MAX_DEPTH, SCROLL_ROUTE_DEFAULT_DEPTH))}
              />
            </label>
            <label>
              <span>{localize("保留次数门槛")}</span>
              <input
                type="number"
                data-route-param="threshold"
                min={0}
                max={SCROLL_ROUTE_MAX_THRESHOLD}
                value={threshold}
                disabled={routeBusy || disabled}
                onChange={(event) => setThreshold(clampRouteInt(Number(event.target.value), 0, SCROLL_ROUTE_MAX_THRESHOLD, SCROLL_ROUTE_DEFAULT_THRESHOLD))}
              />
            </label>
            <label>
              <span>{localize("最多方案数")}</span>
              <select
                data-route-param="solutions"
                value={maxSolutions}
                disabled={routeBusy || disabled}
                onChange={(event) => setMaxSolutions(clampRouteInt(Number(event.target.value), SCROLL_ROUTE_MIN_SOLUTIONS, SCROLL_ROUTE_MAX_SOLUTIONS, SCROLL_ROUTE_DEFAULT_SOLUTIONS))}
              >
                {[1, 2, 3, 4, 5].map((count) => (
                  <option key={count} value={count}>{count}</option>
                ))}
              </select>
            </label>
          </div>

          <div className="scroll-route-actions">
            {routeBusy ? (
              <button type="button" data-action="cancel-route" onClick={cancelRoute}>
                {localize("取消搜索")}
              </button>
            ) : (
              <button
                type="button"
                className="primary"
                data-action="plan-route"
                disabled={disabled || !recordHex || targetIds.length === 0 || busy}
                onClick={() => void planRoute()}
              >
                {localize("计算最短路径")}
              </button>
            )}
          </div>

          {routeError?.planKey === planKey && <Notice text={routeError.message} />}

          {shownRoute && (
            <div className="scroll-route-status" data-status={shownRoute.status} role="status" aria-live="polite">
              <div><strong>{localize(scrollRouteStatusText(shownRoute.status))}</strong></div>
              {shownRoute.reason_code && (
                <p className="scroll-route-reason">{localize(scrollRouteReasonText(shownRoute.reason_code))}</p>
              )}
              {shownRoute.reason_effect_ids.length > 0 && (
                <div className="scroll-route-effects-row">
                  <small>{localize("相关词条")}</small>
                  {shownRoute.reason_effect_ids.map((id) => (
                    <span key={id} className="scroll-route-chip">
                      <ScrollEffectLabel effect={{ id, name: effectName(id) }} metadata={selectedTargetMeta.get(id)} />
                    </span>
                  ))}
                </div>
              )}
              <div className="scroll-route-metrics" data-testid="scroll-route-metrics">
                <span>{localizeFormat("已展开状态 {count}", { count: shownRoute.metrics.expanded_states })}</span>
                <span>{localizeFormat("完整搜索深度 {depth}", { depth: shownRoute.metrics.deepest_complete_depth })}</span>
                <span>{localizeFormat("耗时 {ms} ms", { ms: shownRoute.metrics.elapsed_ms })}</span>
                <span>
                  {localize(shownRoute.metrics.all_ties_enumerated ? "已枚举全部等长解" : "可能仍有未枚举的等长解")}
                </span>
              </div>
            </div>
          )}

          {shownRoute && shownRoute.solutions.length > 1 && (
            <div className="scroll-route-switcher" role="group" aria-label={localize("备选等长方案")}>
              <small>{localize("备选等长方案")}</small>
              {shownRoute.solutions.map((_, idx) => (
                <button
                  key={idx}
                  type="button"
                  data-solution-index={idx}
                  aria-pressed={idx === solutionIndex}
                  onClick={() => setSolutionIndex(idx)}
                >
                  {localizeFormat("方案 {index}", { index: idx + 1 })}
                </button>
              ))}
            </div>
          )}

          {activeSolution && activeSolution.steps.length > 0 && (
            <ol className="scroll-route-steps" data-testid="scroll-route-steps">
              {activeSolution.steps.map((step) => (
                <li key={step.step} className="scroll-route-step" data-step={step.step}>
                  <div className="scroll-route-step-head">
                    <strong>{localizeFormat("第 {step} 次普通通关", { step: step.step })}</strong>
                    <span className="scroll-route-badge">
                      {step.action === "keep"
                        ? localize("保留当前词条")
                        : localizeFormat("替换槽位 #{slot}", { slot: (step.target_slot ?? 0) + 1 })}
                    </span>
                    <span className="scroll-route-badge">
                      {localizeFormat("挑战次数 {before} → {after}", { before: step.attempts_before, after: step.attempts_after })}
                    </span>
                    {step.attempt_preserved && (
                      <span className="scroll-route-badge is-preserved">{localize("保留了挑战次数")}</span>
                    )}
                  </div>
                  {step.action === "replace" && step.gained_effect_id !== null && (
                    <div className="scroll-route-effects-row">
                      {step.replaced_effect_id !== null && (
                        <>
                          <ScrollEffectLabel metadata={selectedTargetMeta.get(step.replaced_effect_id)} effect={{ id: step.replaced_effect_id, name: effectName(step.replaced_effect_id) }} />
                          <span aria-hidden="true">→</span>
                        </>
                      )}
                      <ScrollEffectLabel metadata={selectedTargetMeta.get(step.gained_effect_id)} effect={{ id: step.gained_effect_id, name: effectName(step.gained_effect_id) }} />
                      {step.gained_value !== null && <small>{localizeFormat("数值 {value}", { value: step.gained_value })}</small>}
                      {step.gained_roll !== null && <small>{localizeFormat("分位 {roll}", { roll: step.gained_roll })}</small>}
                    </div>
                  )}
                  {step.painting_effect_id !== null && (
                    <div className="scroll-route-effects-row">
                      <span className="scroll-route-badge">
                        {localizeFormat("自动添画 · 槽位 #{slot}", { slot: (step.painting_slot ?? 0) + 1 })}
                      </span>
                      <ScrollEffectLabel metadata={selectedTargetMeta.get(step.painting_effect_id)} effect={{ id: step.painting_effect_id, name: effectName(step.painting_effect_id) }} />
                    </div>
                  )}
                  <div className="scroll-route-effects-row">
                    <small>{localize("步骤后词条")}</small>
                    {step.result_effects.map((eff) => (
                      <span key={eff.slot} className="scroll-route-chip">
                        #{eff.slot + 1}{" "}
                        <ScrollEffectLabel metadata={selectedTargetMeta.get(eff.effect_id)} effect={{ id: eff.effect_id, name: effectName(eff.effect_id) }}>
                          {eff.star ? "✦ " : ""}
                        </ScrollEffectLabel>
                        <small>{eff.value}</small>
                      </span>
                    ))}
                  </div>
                </li>
              ))}
            </ol>
          )}
        </section>}
      </div>
    </details>
  );
}
