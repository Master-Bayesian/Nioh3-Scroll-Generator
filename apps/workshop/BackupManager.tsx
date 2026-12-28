import { commitWarning } from "./operation-feedback";
import {backupOwner, sessionRead} from "../desktop/src/session-reads";
import { pc30001, resourceEpoch } from "../tauri/pc30001-data";
import { Notice } from "./Notice";
import React, {
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { SavePicker } from "./CartActions";
import { saveSession, saveObserver } from "./save-workspace";
import { desktop } from "./desktop-bridge";
import { errorText } from "./public-errors";
type Backup = {
  backup_id: string;
  timestamp: string;
  action: string;
  file_count: number;
  // The base generated type predates the required desktop extension.
  // A missing value cannot authorize a recycle.
  recycle_status?: "ready" | "required" | "unverified";
};
/** Unix milliseconds from the worker, shown in local time; older workers sent the directory name. */
function backupTime(timestamp: string) {
  if (!/^\d{10,}$/.test(timestamp)) return timestamp || "—";
  const date = new Date(Number(timestamp));
  const pad = (value: number) => String(value).padStart(2, "0");
  return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) + " " +
    pad(date.getHours()) + ":" + pad(date.getMinutes()) + ":" + pad(date.getSeconds());
}
const newestFirst = (items: Backup[]) =>
  [...items].sort((left, right) => (Number(right.timestamp) || 0) - (Number(left.timestamp) || 0));
export function BackupManager() {
  if (!desktop)
    return (
      <section className="backup-page">
        <h2>存档管理</h2>
        <p>请在桌面版中查看本机备份。</p>
      </section>
    );
  return <ConnectedBackups />;
}
const listing = sessionRead<Backup[]>();
function ConnectedBackups() {
  const state = useSyncExternalStore(
    saveSession!.subscribe,
    saveSession!.getSnapshot,
  );
  const operation = useSyncExternalStore(
    saveObserver!.subscribe,
    saveObserver!.getSnapshot,
  );
  const [items, setItems] = useState<Backup[]>([]),
    [selected, setSelected] = useState<string[]>([]),
    [busy, setBusy] = useState(false),
    [message, setMessage] = useState(""),
    [plan, setPlan] = useState<{ id: string; backup: string } | null>(null),
    [confirmed, setConfirmed] = useState(false),
    [resign, setResign] = useState<{ id: string; preview: Record<string, unknown> } | null>(null),
    [resignConfirmed, setResignConfirmed] = useState(false);
  const [staleAfterCommit, setStaleAfterCommit] = useState(false);
  const [history, setHistory] = useState<"idle" | "reading" | "ready" | "failed">("idle");
  const loadedSnapshot = useRef("");
  const locked = busy || state.busy || !saveObserver!.canStart();
  const readBlocked = busy || state.busy || (!saveObserver!.canStart() &&
    !(operation.phase === "interrupted" && !operation.operationId));
  const owner = backupOwner(state,resourceEpoch);
  const recyclable = history === "ready" && selected.length > 0 && selected.every(id =>
    items.some(item => item.backup_id === id && item.recycle_status === "ready"));
  const canRestore = history === "ready" && !!state.inventory && !state.uncertainOperationId &&
    selected.length === 1 && items.some(item => item.backup_id === selected[0] && item.recycle_status === "ready");
  const reviewId = plan?.id ?? resign?.id;
  const reviewing = !!state.plan || !!state.pendingDiscard;
  function isCurrent(id: string) {
    const review = saveSession!.getReview();
    return review?.owner === "backups" && review.planId === id &&
      review.snapshotId === state.inventory?.snapshot_id && !saveSession!.getSnapshot().pendingDiscard;
  }
  useEffect(() => {
    if (!reviewId || (state.planOwner === "backups" && state.plan?.plan_id === reviewId)) return;
    setPlan(null); setConfirmed(false); setResign(null); setResignConfirmed(false);
  }, [reviewId, state.planOwner, state.plan]);
  useEffect(() => {
    if (state.inventory) setStaleAfterCommit(false);
  }, [state.inventory]);
  const request = useRef(0);
  async function load(refresh = true) {
    const snapshot = saveSession!.getSnapshot();
    const key = backupOwner(snapshot, resourceEpoch);
    if (!snapshot.selected || !key) return;
    const save_id = snapshot.selected.save_id;
    const generation = ++request.current;
    setHistory("reading");
    setBusy(true);
    try {
      const rows = await listing.read(key,async () => {
        const result = await saveObserver!.run(() => window.operations.execute({method:"save.backups",params:{save_id}}));
        if (!result || !("backups" in result)) throw Error("BACKUP_LIST_EXPECTED");
        return newestFirst(result.backups);
      },refresh);
      if (generation !== request.current || key !== backupOwner(saveSession!.getSnapshot(),resourceEpoch)) return;
      setItems(rows);
      setHistory("ready");
      // A list refresh is a read. Keep the original review and recheck its
      // eligibility, even when the source disappeared from the new listing.
      if (!plan || !isCurrent(plan.id)) setSelected([]);
      else if (!rows.some(row => row.backup_id === plan.backup && row.recycle_status === "ready"))
        setConfirmed(false);
    } catch {
      if (generation === request.current) setHistory("failed");
    } finally {
      if (generation === request.current) setBusy(false);
    }
  }
  useEffect(() => {
    loadedSnapshot.current = "";
    setHistory("idle");
    setItems([]); setSelected([]); setPlan(null); setConfirmed(false);
    setResign(null); setResignConfirmed(false);
    setBusy(false);
    return () => { request.current++; };
  },[owner]);
  useEffect(() => {
    if (owner && !readBlocked && loadedSnapshot.current !== owner) {
      loadedSnapshot.current = owner;
      void load(false);
    }
  }, [owner, readBlocked]);
  async function prepare() {
    if (!canRestore || locked || reviewing) return;
    setBusy(true);
    try {
      setResign(null);
      setResignConfirmed(false);
      const p = await saveSession!.prepareRestore(selected[0]);
      setPlan({ id: p.plan_id, backup: selected[0] });
      setConfirmed(false);
      setMessage("恢复会替换当前角色存档，执行前会自动备份当前状态。");
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  async function refreshAfterCommit() {
    try {
      await saveSession!.refresh();
      loadedSnapshot.current = backupOwner(saveSession!.getSnapshot(),resourceEpoch);
      await load();
    } catch {
      // A failed read must not replace the authoritative write result.
      setStaleAfterCommit(true);
    }
  }
  async function restore() {
    if (!plan || !confirmed || locked || !canRestore || plan.backup !== selected[0] || !isCurrent(plan.id)) return;
    setBusy(true);
    try {
      const receipt = await saveSession!.commit(plan.id);
      setPlan(null);
      setMessage(
        commitWarning(receipt) || (receipt.commit_status === "not_committed"
          ? "已确认：上次写入没有写进存档，存档保持原样，已解锁。"
          : receipt.commit_status.startsWith("committed")
          ? "备份已恢复。"
          : "恢复结果尚未确认，请核对操作回执。"),
      );
      if (receipt.commit_status.startsWith("committed")) await refreshAfterCommit();
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  async function prepareResign() {
    if (reviewing || locked || !state.inventory) return;
    setBusy(true);
    setResign(null);
    setResignConfirmed(false);
    setPlan(null);
    setConfirmed(false);
    try {
      const p = await saveSession!.prepareResign();
      setResign({ id: p.plan_id, preview: (p as { preview?: Record<string, unknown> }).preview ?? {} });
      setMessage("");
    } catch (e) {
      if (!String(e).includes("RESIGN_CANCELLED")) setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  async function cancelReview(nextSelection?: string[]) {
    if (!reviewId || locked) return;
    setBusy(true);
    setConfirmed(false);
    setResignConfirmed(false);
    try {
      if (!await saveSession!.discardReviewed("backups", reviewId)) return;
      setPlan(null);
      setResign(null);
      setMessage("");
      if (nextSelection) setSelected(nextSelection);
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBusy(false);
    }
  }
  async function commitResign() {
    if (!resign || !resignConfirmed || locked || !isCurrent(resign.id)) return;
    setBusy(true);
    try {
      const receipt = await saveSession!.commit(resign.id);
      setResign(null);
      setMessage(
        commitWarning(receipt) || (receipt.commit_status === "not_committed"
          ? "已确认：上次写入没有写进存档，存档保持原样，已解锁。"
          : receipt.commit_status.startsWith("committed")
          ? "改签完成。进游戏读取这个存档即可；原来的内容已备份，可以在上方列表恢复。"
          : "改签结果尚未确认，请核对操作回执。"),
      );
      if (receipt.commit_status.startsWith("committed")) await refreshAfterCommit();
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  async function recycle() {
    if (!recyclable || locked || reviewing) return;
    listing.clear();
    setBusy(true);
    try {
      const result = await saveObserver!.run(() =>
        window.operations.execute({
          method: "save.recycle_backups",
          params: {
            save_id: state.selected!.save_id,
            backup_ids: selected as [string, ...string[]],
          },
        }),
      );
      if (result && "backups" in result) {
        setItems(newestFirst(result.backups));
        setSelected([]);
        setPlan(null);
        setMessage("选中的备份已移入回收站。");
      }
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  const labels: Record<string, string> = {
    "scroll-install": "添加绘卷",
    "local-effect-edit": "编辑绘卷",
    "local-scroll-delete": "删除绘卷",
    "restore-backup": "恢复前备份",
    "pre-restore-checkpoint": "恢复前备份",
    "v2-local-edit": "编辑绘卷",
    "v2-local-delete": "删除绘卷",
    "v2-cart-install": "添加绘卷",
    "v2-live-add": "游戏内实时添加",
    "v2-count-edit": "当前可挑战次数",
    "v2-scroll-edit": "绘卷实时修改",
    // The save transaction's own kinds (scroll and character edits share edit).
    edit: "修改存档",
    delete: "删除绘卷",
    install: "添加绘卷",
    install_many: "添加绘卷",
    restore: "恢复前备份",
    resign: "存档改签",
  };
  return (
    <section className="backup-page" aria-busy={readBlocked}>
      <div className="page-bar">
        <h2>存档管理</h2>
        <SavePicker refresh={!!state.inventory} />
      </div>
      {state.selected && !state.inventory && !state.busy && <div role="status">
        <p>存档内容读取失败。仍可查看备份，恢复前需重新读取存档。</p>
        <button disabled={readBlocked || !!state.plan} onClick={() =>
          void saveSession!.refresh().catch(error => setMessage(errorText(error)))}>重新读取存档内容</button>
      </div>}
      {state.uncertainOperationId && <p role="status">请先核对未完成的操作，再恢复存档。</p>}
      <div className="backup-toolbar">
        <span className="backup-toolbar-gap" aria-hidden="true" />
        <button
          disabled={locked || !state.inventory}
          onClick={() =>
            void window.review
              .openSaveFolder({
                save_id: state.inventory!.save_id,
                snapshot_id: state.inventory!.snapshot_id,
              })
              .catch((e) => setMessage(errorText(e)))
          }
        >
          打开存档文件夹
        </button>
        {(["open", "set", "reset"] as const).map((action, i) => (
          <button
            key={action}
            disabled={
              locked ||
              (action !== "open" &&
                !!(state.uncertainOperationId || state.plan))
            }
            onClick={() =>
              void window.review
                .dataDirectory(action)
                .then((value) => {
                  if (value)
                    setMessage(
                      value.restart_required
                        ? "数据目录将在重启应用后生效，原目录中的备份会保留。"
                        : action === "open"
                          ? `已打开数据文件夹：${value.data_directory}`
                          : `当前数据目录：${value.data_directory}`,
                    );
                })
                .catch((e) => setMessage(errorText(e)))
            }
          >
            {["打开数据文件夹", "更改数据目录", "恢复默认目录"][i]}
          </button>
        ))}
        <button
          className="backup-action"
          disabled={readBlocked || !state.selected || !owner}
          onClick={() => void load()}
        >
          刷新备份
        </button>
        <button
          className="backup-action"
          disabled={locked}
          onClick={() =>
            void window.review
              .openBackupFolder()
              .catch((e) => setMessage(errorText(e)))
          }
        >
          打开备份文件夹
        </button>
        <button
          className="backup-action primary"
          disabled={locked || reviewing || !canRestore}
          onClick={() => void prepare()}
        >
          恢复选中备份
        </button>
        <button
          className="backup-action"
          disabled={locked || reviewing || !recyclable}
          onClick={() => void recycle()}
        >
          移入回收站
        </button>
      </div>
      <div className="backup-list">
        {history === "failed" ? <p role="alert">备份列表读取失败。请点击“刷新备份”重试。</p>
          : history !== "ready" && state.selected ? <p role="status">正在读取备份列表…</p>
          : items.length ? (
          <table>
            <thead>
              <tr>
                <th>选择</th>
                <th>备份时间</th>
                <th>操作</th>
                <th>文件数</th>
              </tr>
            </thead>
            <tbody>
              {items.map((item) => (
                <tr key={item.backup_id}>
                  <td>
                    <input
                      type="checkbox"
                      disabled={locked || history !== "ready" || item.recycle_status !== "ready"}
                      aria-label={"选择备份" + item.backup_id}
                      checked={selected.includes(item.backup_id)}
                      onChange={(e) => {
                        const next = e.target.checked
                          ? [...selected, item.backup_id]
                          : selected.filter((id) => id !== item.backup_id);
                        if (plan) void cancelReview(next);
                        else setSelected(next);
                      }}
                    />
                  </td>
                  <td title={item.backup_id}>{backupTime(item.timestamp)}</td>
                  <td>{labels[item.action] || "存档备份"}
                    {item.recycle_status !== "ready" && <div>{item.recycle_status === "required"
                      ? "等待操作核对，暂时保留" : "暂时无法核实备份用途，刷新后重试"}</div>}
                  </td>
                  <td>{item.file_count}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <p>
            {state.selected ? "这个存档暂无备份。" : "选择存档后显示对应备份。"}
          </p>
        )}
      </div>
      {plan && (
        <div className="backup-confirm">
          <p>
            将恢复：{backupTime(items.find((b) => b.backup_id === plan.backup)?.timestamp ?? "")}
          </p>
          <label>
            <input
              type="checkbox"
              disabled={locked || !canRestore || !isCurrent(plan.id)}
              checked={confirmed}
              onChange={(e) => setConfirmed(e.target.checked)}
            />
            {"游戏已回到标题界面"}
          </label>
          <button
            disabled={!confirmed || locked || !canRestore || plan.backup !== selected[0] || !isCurrent(plan.id)}
            onClick={() => void restore()}
          >
            确认恢复存档
          </button>
          <button disabled={locked} onClick={() => void cancelReview()}>取消</button>
        </div>
      )}
      <section className="resign-panel">
        <h3>存档改签</h3>
        {pc30001 ? <p>改签支持旧版和新版存档。请先回到标题界面，目标会自动备份。旧档保留原格式，由游戏读档时更新。其他玩家分享的绘卷保留原主人。</p> : (
          <p>
            把其他账号（或朋友分享）的角色存档导入到上方选中的存档位，并改成当前账号的签名，之后就能在这个账号下读取。
            这个存档位原来的内容会先自动备份。别人分享给你的绘卷保持原主人不变。
          </p>
        )}
        <button disabled={locked || reviewing || !state.inventory} onClick={() => void prepareResign()}>
          选择要导入的存档…
        </button>
        {resign && (
          <div className="backup-confirm">
            <dl className="resign-preview">
              <dt>来源文件</dt><dd><code>{String(resign.preview.source_path ?? "")}</code></dd>
              <dt>原账号</dt><dd>{String(resign.preview.from_account ?? "")}</dd>
              <dt>改签为</dt><dd>{String(resign.preview.to_account ?? "")}</dd>
              <dt>改为当前账号的绘卷</dt><dd>{String(resign.preview.rebound_scrolls ?? 0)} 张</dd>
            </dl>
            <label>
              <input type="checkbox" disabled={locked || !isCurrent(resign.id)} checked={resignConfirmed} onChange={(e) => setResignConfirmed(e.target.checked)} />
              {"游戏已回到标题界面，确认用这个存档替换上方选中的存档位"}
            </label>
            <button className="primary" disabled={!resignConfirmed || locked || !isCurrent(resign.id)} onClick={() => void commitResign()}>
              确认改签
            </button>
            <button disabled={locked} onClick={() => void cancelReview()}>取消</button>
          </div>
        )}
      </section>
      <Notice text={message} />
      {staleAfterCommit && <p role="alert">写入已完成，重新读取失败。请重新读取存档，不要重复写入。</p>}
    </section>
  );
}
