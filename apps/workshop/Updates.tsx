import { Notice } from "./Notice";
import { UpdateSupportPrompt } from "./SupportPrompt";
import { parseBackendError } from "../desktop/src/invoke-with-diagnostics";
import React, { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { UpdateAction, UpdateChannel, UpdateState } from "../desktop/src/update-state";
import { localize } from "./presentation";
import { StartupUpdateCheck } from "./startup-update-check";
import { updateFailure, type UpdateFailure } from "./update-messages";

const preference = "nioh3-update-channel";
let selection: UpdateChannel | undefined;
const subscribers = new Set<() => void>();
function subscribe(listener: () => void) {
  subscribers.add(listener);
  return () => { subscribers.delete(listener); };
}
function currentChannel(): UpdateChannel {
  if (selection) return selection;
  try {
    return localStorage.getItem(preference) === "beta" ? "beta" : "stable";
  } catch {
    return "stable";
  }
}
function publish(channel: UpdateChannel) {
  selection = channel;
  for (const listener of subscribers) listener();
  try {
    localStorage.setItem(preference, channel);
    return true;
  } catch {
    return false;
  }
}
function useChannel() {
  return useSyncExternalStore(subscribe, currentChannel);
}

export function UpdateNotice({ onOpen, onProfileHint }: { onOpen: () => void; onProfileHint: (show: boolean) => void }) {
  const channel = useChannel();
  const [available, setAvailable] = useState<UpdateChannel | null>(null);
  const onOpenRef = useRef(onOpen);
  useEffect(() => {
    onOpenRef.current = onOpen;
  }, [onOpen]);
  useEffect(() => {
    let stopped = false;
    const current = () => !stopped && currentChannel() === channel;
    const startup = new StartupUpdateCheck(
      (params) => window.review.update(params),
      () => { if (current()) onOpenRef.current(); },
    );
    async function poll() {
      try {
        const state = await startup.poll(channel);
        if (current()) {
          onProfileHint(state.legacyProfileHint === true);
          const relevant = !state.channel || state.channel === channel;
          setAvailable(relevant && ["available", "ready"].includes(state.phase) ? channel : null);
        }
      } catch { /* Background network failures must not interrupt editing. */ }
    }
    void poll();
    const timer = setInterval(() => void poll(), 3000);
    return () => { stopped = true; clearInterval(timer); };
  }, [channel, onProfileHint]);
  return available === channel ? <button className="update-notice" onClick={onOpen}>发现新版本</button> : null;
}

const idle: UpdateState = { phase: "idle", canApply: false };
export function Updates({ onClose, beforeApply }: {
  onClose?: () => void;
  beforeApply?: (apply: () => void) => void;
}) {
  const channel = useChannel();
  const [state, setState] = useState<UpdateState>(idle);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<UpdateFailure | null>(null);
  const [temporary, setTemporary] = useState(false);
  const sequence = useRef(0);
  const writing = useRef(false);

  useEffect(() => {
    let stopped = false;
    let polling = false;
    async function poll() {
      if (writing.current || polling) return;
      polling = true;
      const owner = ++sequence.current;
      try {
        const next = await window.review.update({ action: "status", channel });
        if (stopped || owner !== sequence.current || currentChannel() !== channel) return;
        if (next.channel && next.channel !== channel) {
          setState(idle);
          setTemporary(!publish(next.channel));
          return;
        }
        setState(next);
      } catch (e) {
        if (!stopped && owner === sequence.current && parseBackendError(e).code !== "APPLICATION_CLOSING") {
          setState(idle);
          setError(updateFailure(e));
        }
      } finally {
        polling = false;
      }
    }
    void poll();
    const timer = setInterval(() => void poll(), 1000);
    return () => { stopped = true; clearInterval(timer); };
  }, [channel]);

  async function action(action: Exclude<UpdateAction, "status">, requested = channel) {
    if (writing.current || currentChannel() !== channel) return;
    writing.current = true;
    ++sequence.current;
    setPending(true);
    setError(null);
    if (action === "select") setState(idle);
    try {
      const next = await window.review.update({
        action, channel: requested, generation: state.generation, version: state.version,
      });
      if (next.channel && next.channel !== requested) {
        setState(idle);
        setError(updateFailure("UPDATE_CANDIDATE_CHANGED"));
        return;
      }
      if (action === "select") setTemporary(!publish(requested));
      setState(next);
    } catch (e) {
      setState(idle);
      setError(updateFailure(e, action));
    } finally {
      writing.current = false;
      setPending(false);
    }
  }

  const busy = state.phase === "checking" || state.phase === "downloading";
  const locked = pending || state.phase === "applying";
  const retry = state.startup === "handshakeFailed" || state.startup === "cleanupPending";
  const failure = error ?? (state.error ? updateFailure(state.error) : null);
  const owned = state.channel === channel && state.generation !== undefined && !!state.version;
  return (
    <section className="update-panel">
      <label>
        更新通道
        <select
          value={channel}
          disabled={locked || busy || state.generation === undefined}
          onChange={(e) => void action("select", e.target.value as UpdateChannel)}
        >
          <option value="stable">正式版</option>
          <option value="beta">测试版</option>
        </select>
      </label>
      {temporary && <p>更新通道仅对本次启动生效。</p>}
      <p aria-live="polite">
        {
          {
            idle: "检查是否有新版本。",
            checking: "正在检查更新…",
            current: "当前没有可用的新版本。",
            available: localize("发现新版本") + " " + state.version +
              (state.canDownload ? " — " + localize("是否现在下载并安装？") : ""),
            downloading: "正在下载并校验更新…",
            ready: localize("更新已验证，等待确认安装。") + " " + state.version,
            applying: "正在安全退出并安装更新…",
            failed: "更新未完成，请重试。",
          }[state.phase]
        }
      </p>
      {state.notes && <p className="release-notes">{state.notes}</p>}
      {busy && (
        <progress
          max={state.total || 1}
          value={state.phase === "downloading" ? state.downloaded : undefined}
        />
      )}
      {state.startup === "starting" && <p>正在检查启动状态…</p>}
      {state.startup === "handshakeFailed" && <p>检查更新不受影响。游戏数据初始化失败，暂时无法下载或安装。</p>}
      {state.startup === "cleanupPending" && <p>上次更新尚未确认，已保留回滚文件。</p>}
      <div className="update-actions">
        <button disabled={locked || busy || state.phase === "ready" || state.canCheck === false} onClick={() => void action("check")}>
          检查更新
        </button>
        {retry && <button disabled={locked} onClick={() => void action("retryStartup")}>重新检查启动状态</button>}
        {(retry || failure) && (
          <button disabled={locked} onClick={() => void window.review.openLink("updates").catch((e) => setError(updateFailure(e)))}>打开正式版下载页</button>
        )}
        {state.phase === "available" && (
          <>
            {onClose && <button onClick={onClose}>稍后</button>}
            <button disabled={locked || !owned || !state.canDownload} onClick={() => void action("download")}>下载更新</button>
          </>
        )}
        {state.phase === "ready" && (
          <button disabled={locked || !owned || !state.canApply} onClick={() => {
            const apply = () => void action("apply");
            if (beforeApply) beforeApply(apply);
            else apply();
          }}>
            安全退出并安装更新
          </button>
        )}
      </div>
      {state.phase === "ready" && <p>切换通道会取消本次安装准备。</p>}
      {state.phase === "ready" && state.startup === "development" && (
        <p>源码启动版请使用发行包测试安装更新。</p>
      )}
      {!failure && ["available", "downloading", "ready"].includes(state.phase) && <UpdateSupportPrompt />}
      <Notice text={failure?.text ?? ""} technical={failure?.technical} tone="error" />
    </section>
  );
}
