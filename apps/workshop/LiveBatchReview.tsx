import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { LiveBatch } from "../../packages/contracts/protected-responses";
import { runtimeObserver } from "./save-workspace";
import {
  batchReport,
  batchUuid,
  childCheck,
  pendingChild,
  type ChildCheck,
  decodeMarker,
  readMarker,
  retireMarker,
  subscribeMarker,
  type BatchReminder,
  type BatchReport,
  type ItemState,
} from "./live-batch-receipt";
import { currentLocale, localize } from "./presentation";
import { Notice } from "./Notice";
import { UseSupportPrompt } from "./SupportPrompt";
import "./live-batch-review.css";

type Claim = { batch_id: string; claimed_at: number };
type History = { claims: Claim[]; more: boolean; page: number };
type Checked = { report: BatchReport } & (
  | { source: "owned"; raw: string; child: ChildCheck }
  | { source: "history" }
);
type Callbacks = {
  onAdded?: (keys: string[]) => void;
  onReviewed?: (keys: string[]) => void;
  onSelectRemaining?: (keys: string[]) => void;
  available?: string[];
};

const labels: Record<ItemState, string> = {
  verified: "添加成功",
  rejected: "没有写入",
  not_started: "未开始",
  unresolved: "待核对",
};

function useReminder() {
  const raw = useSyncExternalStore(subscribeMarker, readMarker);
  return useMemo(() => decodeMarker(raw), [raw]);
}

export function BatchReminderBanner({ open }: { open: () => void }) {
  const marker = useReminder();
  if (marker.kind === "none") return null;
  return (
    <aside className="batch-reminder-banner" role="status">
      <span>
        {marker.kind === "owned" ? "上次实时添加的结果还没有确认。" : "无法读取上次实时添加的本地记录。"}
      </span>
      <button type="button" data-action="open-batch-review" onClick={open}>
        核对上次实时添加
      </button>
    </aside>
  );
}

function ReceiptSummary({
  checked,
  disabled,
  onSelectRemaining,
  available,
}: Callbacks & { checked: Checked; disabled: boolean }) {
  const { batch, items, remainder, unresolved } = checked.report;
  const selectable = remainder.filter((key) => available?.includes(key));
  return (
    <section className="batch-summary" data-batch={batch.batch_id} role="status">
      <div className="batch-counts">
        {/* A zero beside "not written" reads as a failure, so only name what happened. */}
        {(Object.keys(labels) as ItemState[]).map((state) => {
          const count = items.filter((item) => item === state).length;
          return count > 0 && (
            <span key={state} data-item-state={state}>
              {localize(labels[state])} <strong>{count}</strong>
            </span>
          );
        })}
      </div>
      {unresolved && batch.state !== "prepared" && (
        checked.source === "owned" && checked.child.kind === "manual"
          ? <p data-child-check="manual">绘卷已发送给游戏，无法自动核实。请在背包里核对待确认的绘卷，切勿重复添加。</p>
          : checked.source === "owned" && checked.child.kind === "refresh"
          ? <p data-child-check="refresh">没有取得一致的单张回执。请重新核对批次，并查看游戏背包，不要重复添加。</p>
          : <p>请先在游戏背包中核对待确认的绘卷，不要重复添加。</p>
      )}
      {batch.state === "complete" && <p>绘卷已加入游戏背包。请在游戏里正常存档。</p>}
      {batch.state === "complete" && !unresolved && <UseSupportPrompt result={batch.batch_id} />}
      {batch.state === "cancelled" && <p>上次计划尚未执行，已取消，可以重新核对添加。</p>}
      <details>
        <summary>逐张查看添加结果</summary>
        <code>{batch.batch_id}</code>
        <ol>
          {items.map((value, i) => (
            <li key={i} data-result={value}>
              {localize(labels[value])}
            </li>
          ))}
        </ol>
      </details>
      {checked.source === "owned" && !unresolved && !!selectable.length && onSelectRemaining && (
        <button
          type="button"
          data-action="select-not-started"
          disabled={disabled}
          onClick={() => onSelectRemaining(selectable)}
        >
          仅勾选未开始的绘卷
        </button>
      )}
    </section>
  );
}

type Request = "inspect" | "recover" | "cancel";
async function status(batch_id: string) {
  const result = await runtimeObserver!.run(() =>
    window.operations.execute({ method: "runtime.live_batch_status", params: { batch_id } }),
  );
  if (!result || !("live_batch" in result)) throw Error("未取得添加回执。");
  return result.live_batch;
}

async function readChild(operationId: string): Promise<ChildCheck> {
  const reply = await runtimeObserver!.run(() =>
    window.operations.execute({ method: "runtime.live_add_status", params: { operation_id: operationId } }),
  ).catch(() => undefined);
  if (!reply || !("live_add" in reply)) return { kind: "refresh", operationId };
  return childCheck(operationId, reply.live_add);
}

/** Explicitly selected history is read-only and never retires a damaged
 * reminder. Only the exact owner may cancel a preview or reconcile a child. */
export function useBatchReview(callbacks: Callbacks, externalBusy = false, inspectOnMount = false) {
  const marker = useReminder();
  const pending = marker.kind !== "none";
  const [checked, setChecked] = useState<Checked | null>(null);
  const [history, setHistory] = useState<History | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [dropping, setDropping] = useState<string | null>(null);
  const active = useRef(false);
  const mounted = useRef(true);
  const surface = useRef<HTMLElement | null>(null);
  function connect(element: HTMLElement | null) {
    surface.current = element;
  }
  // A dialog stops being open synchronously. The close event, React unmount
  // and passive effect cleanup can all happen after a worker response.
  const visible = () =>
    mounted.current && !!surface.current?.isConnected && surface.current.closest("dialog")?.open !== false;
  const disabled = busy || externalBusy;

  async function accept(batch: LiveBatch, owner: Extract<BatchReminder, { kind: "owned" }>) {
    const report = batchReport(batch, owner.ref, owner.keys);
    if (!visible()) return;
    if (readMarker() !== owner.raw) throw Error("添加回执不匹配。");
    const id = pendingChild(report);
    const child: ChildCheck = id ? await readChild(id) : { kind: "none" };
    if (!visible()) return;
    if (readMarker() !== owner.raw) throw Error("添加回执不匹配。");
    setChecked({ report, source: "owned", raw: owner.raw, child });
    callbacks.onReviewed?.(report.correlated);
    if (report.verified.length) callbacks.onAdded?.(report.verified);
    if (!report.unresolved && !retireMarker(owner)) setMessage("无法更新本地记录。请重新读取添加状态。");
  }

  function clear() {
    setMessage("");
    setChecked(null);
    setDropping(null);
    setHistory(null);
  }
  async function run(action: () => Promise<void>) {
    if (active.current || externalBusy) return;
    active.current = true;
    setBusy(true);
    setMessage("");
    setDropping(null);
    try {
      await action();
    } catch (error) {
      if (mounted.current) setMessage(String(error instanceof Error ? error.message : error));
    } finally {
      active.current = false;
      if (mounted.current) setBusy(false);
    }
  }

  async function list(page = 0) {
    setChecked(null);
    const source = await window.review.liveBatchHistory?.(page);
    if (
      !source ||
      !Array.isArray(source.claims) ||
      source.claims.length > 12 ||
      !source.claims.every(
        (c) =>
          batchUuid(c.batch_id) &&
          Number.isSafeInteger(c.claimed_at) &&
          c.claimed_at >= 0 &&
          c.claimed_at <= 8640000000000000,
      ) ||
      typeof source.more !== "boolean"
    )
      throw Error("无法读取本地批次记录。");
    if (mounted.current) setHistory({ ...source, page });
  }

  function inspect(action: Request = "inspect") {
    return run(async () => {
      const owner = decodeMarker(readMarker());
      if (owner.kind === "none") {
        setMessage("没有待核对的实时添加。");
        return;
      }
      if (owner.kind !== "owned") {
        await list();
        return;
      }
      const { batch_id } = owner.ref;
      const current = () => visible() && readMarker() === owner.raw;
      await runtimeObserver!.recover();
      if (!current()) return;
      const report = batchReport(await status(batch_id), owner.ref, owner.keys);
      if (!current()) return;
      if (action === "inspect") {
        await accept(report.batch, owner);
        return;
      }
      if (
        checked?.source !== "owned" ||
        checked.raw !== owner.raw ||
        checked.report.batch.batch_id !== batch_id ||
        checked.report.batch.plan_digest !== owner.ref.plan_digest
      )
        throw Error("添加回执不匹配。");
      if (action === "cancel") {
        if (report.batch.state !== "prepared") {
          await accept(report.batch, owner);
          return;
        }
        const cancelled = await runtimeObserver!.run(() =>
          window.operations.execute({
            method: "runtime.live_batch_cancel",
            params: { batch_id },
          }),
        );
        if (!cancelled || !("live_batch" in cancelled) || cancelled.live_batch.state !== "cancelled")
          throw Error("未取得添加回执。");
        await accept(cancelled.live_batch, owner);
        return;
      }
      // A child can settle between display and click. Correlate both fresh
      // replies before any recovery. Never infer authority from a batch hole.
      const operation_id = pendingChild(report);
      if (!operation_id) {
        await accept(report.batch, owner);
        return;
      }
      if (checked.child.kind !== "recoverable" || checked.child.operationId !== operation_id)
        throw Error("添加回执不匹配。");
      const child = await readChild(operation_id);
      if (!current()) return;
      if (child.kind === "recoverable") {
        const reply = await runtimeObserver!.run(() =>
          window.operations.execute({ method: "runtime.live_add_recover", params: { operation_id } }),
        );
        if (!reply || !("live_add" in reply) || reply.live_add.operation_id !== operation_id)
          throw Error("添加回执不匹配。");
      }
      if (current()) await accept(await status(batch_id), owner);
    });
  }

  const started = useRef(false);
  useEffect(() => {
    mounted.current = true;
    if (inspectOnMount && !started.current) {
      started.current = true;
      void inspect();
    }
    return () => {
      mounted.current = false;
    };
  }, []);
  const matched = checked?.source === "owned" && marker.kind === "owned" && marker.raw === checked.raw;
  const prepared = matched && checked.report.batch.state === "prepared";
  const recoverable = matched && !prepared && checked.child.kind === "recoverable";
  const mayDismiss =
    (marker.kind === "damaged" || marker.kind === "owned") &&
    !prepared &&
    (history !== null || !!message || matched);
  // The marker of an addition still running in this view is not "the last one".
  // Ask about it only once the caller has stopped without settling it.
  const unanswered = pending && !externalBusy;
  const content = (unanswered || checked || message || history) && (
    <div className="batch-review">
      {unanswered && !matched && (
        <p>
          {marker.kind === "owned"
            ? "上次实时添加的结果还没有确认。请先点“核对上次实时添加”，确认后才能继续添加，避免重复。"
            : "无法读取上次实时添加的本地记录。请选择批次查看，程序不会再次添加。"}
        </p>
      )}
      {busy && <p role="status">正在读取添加状态…</p>}
      {unanswered && (
        <div className="batch-actions">
          <button
            type="button"
            data-action="inspect-batch"
            disabled={disabled}
            onClick={() => void inspect()}
          >
            核对上次实时添加
          </button>
          {prepared && (
            <button
              type="button"
              data-action="cancel-batch"
              disabled={disabled}
              onClick={() => void inspect("cancel")}
            >
              取消未执行的计划
            </button>
          )}
          {recoverable && (
            <button
              type="button"
              data-action="recover-batch"
              disabled={disabled}
              onClick={() => void inspect("recover")}
            >
              核对未确认操作
            </button>
          )}
        </div>
      )}
      {history && (
        <section className="batch-history">
          <h3>本地批次记录</h3>
          {!history.claims.length && <p>此配置下没有可供查询的批次。请先检查游戏背包。</p>}
          {history.claims.map((claim) => (
            <button
              type="button"
              key={claim.batch_id}
              disabled={disabled}
              data-claim={claim.batch_id}
              onClick={() =>
                void run(async () => {
                  setChecked(null);
                  const report = batchReport(await status(claim.batch_id), claim, null);
                  if (mounted.current) setChecked({ report, source: "history" });
                })
              }
            >
              <time>{new Date(claim.claimed_at).toLocaleString(currentLocale())}</time> <code>{claim.batch_id}</code>
            </button>
          ))}
          <div className="batch-actions">
            {!!history.page && (
              <button
                type="button"
                disabled={disabled}
                onClick={() => void run(() => list(history.page - 1))}
              >
                上一页
              </button>
            )}
            {history.more && (
              <button
                type="button"
                disabled={disabled}
                onClick={() => void run(() => list(history.page + 1))}
              >
                下一页
              </button>
            )}
          </div>
        </section>
      )}
      {checked && (!pending || matched || checked.source === "history") && (
        <ReceiptSummary {...callbacks} checked={checked} disabled={disabled} />
      )}
      <Notice text={message} />
      {mayDismiss &&
        !busy &&
        (dropping === marker.raw ? (
          <div className="cart-forget">
            <p>请先在游戏背包里确认上次的绘卷。放下记录只会关闭本地提醒，不会撤销或重新执行添加。</p>
            <div className="batch-actions">
              <button type="button" disabled={disabled} onClick={() => setDropping(null)}>
                继续保留
              </button>
              <button
                type="button"
                data-action="confirm-dismiss-batch"
                disabled={disabled}
                onClick={() => {
                  if (!retireMarker(marker)) {
                    setMessage("无法更新本地记录。请重新读取添加状态。");
                    return;
                  }
                  clear();
                  setMessage(
                    "已不再提醒上次的实时添加。继续添加前，请先在游戏背包里确认上次那张是否已经加进去，避免重复。",
                  );
                }}
              >
                不再核对，继续添加
              </button>
            </div>
          </div>
        ) : (
          <button
            type="button"
            data-action="dismiss-batch"
            disabled={disabled}
            onClick={() => setDropping(marker.raw)}
          >
            放下此记录
          </button>
        ))}
    </div>
  );
  return {
    pending,
    busy,
    accept,
    clear,
    connect,
    content,
    blocked: pending && marker.kind !== "unavailable",
  };
}

export function BatchReviewDialog(props: Callbacks) {
  const review = useBatchReview(props, false, true);
  return (
    <div className="batch-review-dialog" ref={review.connect}>
      {review.content}
    </div>
  );
}
