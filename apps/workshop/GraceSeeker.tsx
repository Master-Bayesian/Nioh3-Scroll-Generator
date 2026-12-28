import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type {
  GraceCharacterEquipment,
  GraceSearch,
} from "../../packages/contracts/grace-seeker";
import { isGraceSearchResult } from "../../packages/contracts/grace-seeker";
import { localize, useUiLocale } from "./presentation";
import { saveObserver } from "./save-workspace";
import "./grace-seeker.css";

type Props = {
  row: GraceCharacterEquipment;
  saveId: string;
  digest: string;
  title: React.ReactNode;
  busy: boolean;
  effectText: (id: number) => string;
};

const OUTCOMES: Record<GraceSearch["status"], string> = {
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

const GRACE_ERRORS: Record<string, string> = {
  GRACE_STALE: "存档已更新，请关闭窗口并重新读取装备。",
  GRACE_DIFFICULTY: "只支持四周目的存档。请先在游戏里进入四周目并存档，再重新读取。",
  GRACE_VERSION: "恩宠搜索仅支持 PC 3.00.02 / 3.01.01。",
  GRACE_ITEM: "未识别到可预测的恩宠，请选择带有恩宠的武器或防具。",
  GRACE_MENU: "无法确认普通词条候选，请保护所有词条后重试。",
  GRACE_TARGET: "目标恩宠无效。",
  GRACE_MASK: "保护设置无效。",
};

function extractErrorCode(error: unknown): string | null {
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code in GRACE_ERRORS) return code;
  }
  const message =
    error instanceof Error ? error.message : typeof error === "string" ? error : String(error);
  const match = message.match(/\b(GRACE_(?:STALE|DIFFICULTY|VERSION|ITEM|MENU|TARGET|MASK))\b/);
  return match ? match[1] : null;
}

function failureMessage(error: unknown): string {
  const code = extractErrorCode(error);
  if (code) return localize(GRACE_ERRORS[code]);
  return localize("读取失败，请重新读取存档后再试。");
}

function labelForEffect(effectText: (id: number) => string, id: number): string {
  const label = effectText(id)?.trim();
  if (!label || /^0x[0-9a-f]+$/i.test(label)) return localize("未知词条");
  return label;
}

export function GraceSeeker({ row, saveId, digest, title, busy, effectText }: Props) {
  useUiLocale();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const launcherRef = useRef<HTMLButtonElement>(null);
  const mountedRef = useRef(true);
  const epochRef = useRef(0);
  const identity = [saveId, digest, row.slot_index].join(":");
  const identityRef = useRef(identity);
  identityRef.current = identity;
  type Invocation = { epoch: number; identity: string; jobId: string | null; cancelled: boolean };
  const active = useRef<Invocation | null>(null);
  const [result, setResult] = useState<GraceSearch | null>(null);
  const [mask, setMask] = useState(0);
  const [target, setTarget] = useState(0);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");

  function invalidateActiveRequest() {
    epochRef.current += 1;
    const request = active.current;
    active.current = null;
    if (!request) return;
    request.cancelled = true;
    if (request.jobId && saveObserver?.getSnapshot().job?.job_id === request.jobId) {
      void saveObserver.cancel();
    }
  }

  function cancelOwnedJob() {
    invalidateActiveRequest();
    setPending(false);
    setError(localize(OUTCOMES.cancelled));
    setResult(previous => previous && { ...previous, moves: [], status: "cancelled" });
  }

  function restoreFocus() {
    launcherRef.current?.focus();
  }

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      invalidateActiveRequest();
    };
  }, []);

  const prevIdentityRef = useRef(identity);
  useEffect(() => {
    if (prevIdentityRef.current === identity) return;
    prevIdentityRef.current = identity;
    invalidateActiveRequest();
    setResult(null);
    setMask(0);
    setTarget(0);
    setPending(false);
    setError("");
  }, [identity]);

  function resetRoute() {
    setError("");
    if (result) setResult({ ...result, moves: [], status: "preview" });
  }

  async function load(goal: number) {
    if (!saveObserver || pending) return;
    const epoch = ++epochRef.current;
    const requestIdentity = identity;
    const invocation: Invocation = { epoch, identity: requestIdentity, jobId: null, cancelled: false };
    active.current = invocation;
    setPending(true);
    setError("");
    try {
      const response = await saveObserver.run(async () => {
        if (invocation.cancelled || epochRef.current !== invocation.epoch || identityRef.current !== invocation.identity) return null;
        const reply = await window.operations.execute({
          method: "save.grace_search",
          params: {
            save_id: saveId,
            source_sha256: digest,
            slot_index: row.slot_index,
            target: goal,
            replace_mask: goal ? mask : 0,
          },
        });
        if (reply && "job_id" in reply && reply.kind === "save.grace_search") {
          invocation.jobId = reply.job_id;
          if (invocation.cancelled && reply.state === "running" && reply.cancellable) {
            return window.operations.cancel("save", reply.job_id);
          }
        }
        return reply;
      });
      if (!mountedRef.current || epoch !== epochRef.current || identityRef.current !== requestIdentity) {
        return;
      }
      if (!isGraceSearchResult(response)) {
        throw new Error("INVALID_GRACE_RESULT");
      }
      setResult(response);
      if (!goal) {
        setTarget(response.sequence[1] ?? response.targets[0] ?? 0);
      }
    } catch (reason) {
      if (!mountedRef.current || epoch !== epochRef.current || identityRef.current !== requestIdentity) {
        return;
      }
      if (extractErrorCode(reason) === "GRACE_STALE") {
        setResult(null);
      }
      setError(failureMessage(reason));
    } finally {
      if (mountedRef.current && epoch === epochRef.current && identityRef.current === requestIdentity) {
        active.current = null;
        setPending(false);
      }
    }
  }

  function closeDialog() {
    invalidateActiveRequest();
    setPending(false);
    dialogRef.current?.close();
    restoreFocus();
  }

  const current = result?.sequence[0];
  const start = result?.cycle_start ?? -1;
  const effects = row.effects.filter((e) => e.effect_id > 0 && e.effect_id < 0xffff);
  const path = result?.moves ?? [];
  const statusText = pending
    ? localize(result ? "正在搜索…" : "正在读取…")
    : error || (result && OUTCOMES[result.status] ? localize(OUTCOMES[result.status]) : "");

  return (
    <>
      <button
        ref={launcherRef}
        type="button"
        className="primary grace-seeker-launch"
        disabled={busy || pending}
        onClick={() => {
          setMask(0);
          setResult(null);
          setError("");
          dialogRef.current?.showModal();
          void load(0);
        }}
      >
        <svg
          aria-hidden="true"
          width="19"
          height="19"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
        >
          <circle cx="10" cy="10" r="7" />
          <path d="m15 15 6 6M10 7v6M7 10h6" />
        </svg>
        {localize("恩宠搜索")}
      </button>
      {createPortal(
        <dialog
          ref={dialogRef}
          className="grace-seeker"
          aria-labelledby="grace-title"
          onClose={() => {
            invalidateActiveRequest();
            setPending(false);
            restoreFocus();
          }}
          onCancel={(event) => {
            if (pending) {
              event.preventDefault();
              cancelOwnedJob();
            }
          }}
        >
          <header>
            <h2 id="grace-title">{localize("恩宠搜索")}</h2>
            <button
              type="button"
              disabled={pending}
              aria-label={localize("关闭")}
              onClick={closeDialog}
            >
              ×
            </button>
          </header>
          <strong>
            {title} · Lv.{row.level}
            {row.plus ? "+" + row.plus : ""}
          </strong>
          <p className="grace-note">
            {localize("只读取已保存的装备，不包含编辑草稿。请在游戏内手动加工。")}
          </p>
          <p className="grace-note">
            {localize("显示的是工具算出的最短做法。游戏里出现的选项对不上时，请停下并重新读取存档。")}
          </p>
          {result && (
            <>
              <section>
                <h3>{localize("连续加工恩宠")}</h3>
                <div className="grace-chain">
                  {result.sequence.map((id, i) => (
                    <React.Fragment key={i}>
                      {i > 0 && <span aria-hidden="true">→</span>}
                      <span className={i === 0 ? "grace-current" : ""}>
                        {i === 0 && <small>{localize("当前")}</small>}
                        {labelForEffect(effectText, id)}
                      </span>
                    </React.Fragment>
                  ))}
                  {start >= 0 && (
                    <strong>
                      ↩ {labelForEffect(effectText, result.sequence[start])} ·{" "}
                      <span>{localize("循环周期")}</span> {result.sequence.length - start}
                    </strong>
                  )}
                </div>
              </section>
              {start >= 0 && (
                <>
                  <section>
                    <h3>{localize("普通词条保护")}</h3>
                    <p className="grace-note">
                      {localize("取消保护后，该词条可能被永久替换。")}
                    </p>
                    <div className="grace-slots">
                      {effects
                        .filter((e) => e.index !== result.grace_slot)
                        .map((e) => {
                          const bit = 1 << e.index;
                          const editable = !!(result.editable_mask & bit);
                          return (
                            <label key={e.index}>
                              <input
                                type="checkbox"
                                checked={!(mask & bit)}
                                disabled={!editable || pending}
                                onChange={() => {
                                  setMask(mask ^ bit);
                                  resetRoute();
                                }}
                              />
                              <span>{labelForEffect(effectText, e.effect_id)}</span>
                              <small>
                                {localize(!editable ? "不可加工" : mask & bit ? "非保护" : "保护")}
                              </small>
                            </label>
                          );
                        })}
                    </div>
                  </section>
                  <div className="grace-controls">
                    <label htmlFor="grace-target">{localize("目标恩宠")}</label>
                    <select
                      id="grace-target"
                      value={target}
                      disabled={pending}
                      onChange={(e) => {
                        setTarget(Number(e.target.value));
                        resetRoute();
                      }}
                    >
                      {result.targets.map((id) => (
                        <option key={id} value={id}>
                          {labelForEffect(effectText, id)}
                        </option>
                      ))}
                    </select>
                    {pending ? (
                      <button type="button" onClick={cancelOwnedJob}>
                        {localize("取消搜索")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="primary"
                        onClick={() => void load(target)}
                      >
                        {localize("搜索最短路径")}
                      </button>
                    )}
                  </div>
                  {!error && !pending && result.status === "found" && (
                    <section aria-live="polite">
                      <h3>
                        <span>{localize("最短路径")}</span> · {path.length}{" "}
                        <span>{localize("次加工")}</span>
                      </h3>
                      {!path.length && <p>{localize("当前已是目标恩宠。")}</p>}
                      <ol>
                        {path.map((move, i) => {
                          const previous =
                            path
                              .slice(0, i)
                              .reverse()
                              .find((m) => m.slot === move.slot)?.effect ??
                            (move.slot === result.grace_slot
                              ? current
                              : effects.find((e) => e.index === move.slot)?.effect_id);
                          return (
                            <li key={i}>
                              <span>
                                {localize(move.slot === result.grace_slot ? "恩宠" : "普通词条")}{" "}
                                #{move.slot + 1}
                              </span>
                              {previous ? labelForEffect(effectText, previous) : ""} →{" "}
                              <strong>{labelForEffect(effectText, move.effect)}</strong>
                              {move.next > 0 && i + 1 < path.length && (
                                <small>
                                  <span>{localize("下一候选")}</span> ·{" "}
                                  {labelForEffect(effectText, move.next)}
                                </small>
                              )}
                            </li>
                          );
                        })}
                      </ol>
                    </section>
                  )}
                  <p className="grace-note">
                    {localize(
                      "不计材料与金钱，排除需手册解锁的词条。若候选不符，请停止加工并重新读取存档。",
                    )}
                  </p>
                </>
              )}
            </>
          )}
          <div role="status">{statusText}</div>
        </dialog>,
        document.body,
      )}
    </>
  );
}
