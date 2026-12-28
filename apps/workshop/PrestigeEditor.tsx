/** @jsxRuntime classic */
/** @jsx React.createElement */
// These components resolve UI strings and official title text before rendering.
import React, { useEffect, useMemo, useReducer, useRef, useState } from "react";
import type {
  PrestigeSnapshot,
  PrestigeEdit,
} from "../../packages/contracts/player-editor";
import { runtimeObserver } from "./save-workspace";
import { Notice } from "./Notice";
import { canSubmit, clearMatching, editorChoice, editRequest, legacyTitleStatus, reconcileTitleHint, retain, terminal as titleTerminal,
  titleReducer, titleStatus, titleStorageKey, type Receipt, type TitleView } from "./title-progress-model";
import { errorText, publicError, runtimeBindingMessage, titleMutationError } from "./public-errors";
import { localize, localizeFormat, useUiLocale } from "./presentation";
import { TITLE_CATEGORIES, TitleProgressPanel } from "./TitleProgressPanel";
import "./prestige-editor.css";

const storageKey = "nioh3-prestige-operation-v1";
const labels: Record<number, string> = Object.fromEntries(TITLE_CATEGORIES);
type Snapshot = PrestigeSnapshot["prestige"];
type Result = PrestigeEdit["prestige_edit"];
function remainingBudget(cap?:number, spent?:number) {
  if (cap === undefined || spent === undefined || !Number.isSafeInteger(cap) ||
      !Number.isSafeInteger(spent) || cap < 0 || spent < 0 || spent > cap) return undefined;
  return Math.max(0, cap - spent);
}
function validAmount(text:string, max:number | undefined) {
  return max !== undefined && /^\d+$/.test(text) && Number.isSafeInteger(Number(text)) && Number(text) <= max;
}
type Review = { snapshot: Snapshot; category: Snapshot["categories"][number]; available: number };
function pendingId() {
  try {
    const value = localStorage.getItem(storageKey);
    return value && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(value) ? value : null;
  } catch { return null; }
}
const terminal = (state: Result["state"]) => state !== "uncertain";

/** Unified 9-category Prestige Points editor & gated Title Progress editor.
 *  One category at a time; response loss retains its UUID and never replays a write. */
export function PrestigeEditor({ onBusy }: { onBusy?: (value: boolean) => void }) {
  const locale = useUiLocale();
  const numberFormat = useMemo(() => new Intl.NumberFormat(locale), [locale]);
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [titleSnapshot, setTitleSnapshot] = useState<TitleView | null>(null);
  const [titleState, titleDispatch] = useReducer(titleReducer, {kind:"ReadOnly"});
  const [restoreId, setRestoreId] = useState<number | null>(null);
  const origin = useRef<{id:string; row:number} | null>(null);
  const restore = useRef<{owner:string; category:number; row:number} | null>(null);
  const legacyWorker = useRef(false);
  const titlePending = titleState.kind === "RecoveryRequired" || titleState.kind === "Submitting" || titleState.kind === "Checking";
  const [titleError, setTitleError] = useState("");
  const [titleLoading, setTitleLoading] = useState(false);
  const [selectedCategory, setSelectedCategory] = useState<number>(50152);
  const [editingCategory, setEditingCategory] = useState<number | null>(null);
  const choice = editorChoice(titleState,editingCategory);
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const [review, setReview] = useState<Review | null>(null);
  const [pending, setPending] = useState<string | null>(pendingId);
  const [result, setResult] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  const [resourcesPending, setResourcesPending] = useState(false);
  const [message, setMessage] = useState("");
  const titleGeneration = useRef(0);
  const titleOwner = useRef<Snapshot | null>(null);
  const mounted = useRef(false), running = useRef(false), callbacks = useRef(onBusy);
  callbacks.current = onBusy;
  const reviewHeading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; titleGeneration.current++; };
  }, []);
  useEffect(() => {
    if (!review) return;
    reviewHeading.current?.focus();
    const close = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !running.current) setReview(null);
    };
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, [review]);

  const titleStats = useMemo(() => {
    const map = new Map<number, { done: number; total: number }>();
    const activeTitles = snapshot && titleSnapshot && titleSnapshot.owner_binding === snapshot.owner_binding
      ? titleSnapshot.titles
      : null;
    if (!activeTitles) return map;
    for (const [id] of TITLE_CATEGORIES) {
      const rows = activeTitles.filter((row) => row.category_id === id);
      map.set(id, {
        done: rows.filter((row) => row.acquisition === "acquired").length,
        total: rows.length,
      });
    }
    return map;
  }, [snapshot, titleSnapshot]);

  async function run(task: () => Promise<void>) {
    if (running.current) return;
    running.current = true; setBusy(true); callbacks.current?.(true); setMessage("");
    try { await task(); }
    catch (error) {
      if (mounted.current) setMessage(pendingId()
        ? "操作结果尚未确认，请先核对上次操作，不要重复写入。"
        : errorText(error));
    } finally {
      running.current = false;
      if (mounted.current) setBusy(false);
      callbacks.current?.(false);
    }
  }
  async function readTitles(expected: Snapshot) {
    if (!mounted.current) return;
    const generation = ++titleGeneration.current;
    const current = () => {
      const owner = titleOwner.current;
      return mounted.current && generation === titleGeneration.current &&
        owner?.snapshot_id === expected.snapshot_id && owner.owner_binding === expected.owner_binding &&
        owner.process_id === expected.process_id && owner.process_birth === expected.process_birth;
    };
    titleDispatch({type:"load",enabled:false});
    setTitleLoading(true);
    setTitleError("");
    try {
      const legacy = () => window.operations.execute({method:"runtime.title_progress_snapshot",params:{}});
      const titles = legacyWorker.current ? await legacy() : await window.operations.execute({
        method:"runtime.title_progress_snapshot",params:{edit_version:1,prestige_snapshot_id:expected.snapshot_id},
      }).catch(error => {
        if (!current()) throw error;
        return legacy();
      });
      if (!current()) return;
      if (!titles || !("title_progress" in titles || "title_progress_review" in titles)) {
        throw Error("TITLE_PROGRESS_SNAPSHOT_EXPECTED");
      }
      const next = "title_progress_review" in titles ? titles.title_progress_review : titles.title_progress;
      if (
        !expected.owner_binding || next.owner_binding !== expected.owner_binding ||
        next.process_id !== expected.process_id ||
        next.process_birth !== expected.process_birth ||
        ("edit_version" in next && next.prestige_snapshot_id !== expected.snapshot_id)
      ) {
        setTitleSnapshot(null);
        setTitleError("角色已切换，请重新读取。");
        return;
      }
      setTitleSnapshot(next);
      if (restore.current?.owner === next.owner_binding) {
        setSelectedCategory(restore.current.category);
        setRestoreId(restore.current.row);
      }
      restore.current = null;
      titleDispatch({type:"load",enabled:"edit_version" in next && next.titles.some(row => row.editable)});
      setTitleError("");
    } catch (error) {
      if (!current()) return;
      setTitleSnapshot(null);
      const raw = errorText(error);
      const mapped = publicError(raw);
      setTitleError(
        runtimeBindingMessage(error) ?? (mapped === raw ? "暂时无法读取称号进度。可重新读取人物数据。" : mapped),
      );
    } finally {
      if (current()) setTitleLoading(false);
    }
  }
  async function read() {
    titleDispatch({type:"load",enabled:false});
    titleGeneration.current++;
    titleOwner.current = null;
    setSnapshot(null);
    setTitleSnapshot(null);
    setTitleError("");
    setReview(null);
    setEditingCategory(null);
    const reply = await window.operations.execute({ method: "runtime.prestige_snapshot", params: {} });
    if (!reply || !("prestige" in reply)) throw Error("PRESTIGE_SNAPSHOT_EXPECTED");
    if (!mounted.current) return;
    titleOwner.current = reply.prestige;
    setSnapshot(reply.prestige); setReview(null);
    setDrafts(Object.fromEntries(reply.prestige.categories.map(row => [row.category_id, String(row.available)])));
    // Title inspection failure must never disable valid Prestige Points or Resources editing.
    void readTitles(reply.prestige);
  }
  function adopt(reply: unknown, id: string) {
    if (!reply || typeof reply !== "object" || !("prestige_edit" in reply)) throw Error("PRESTIGE_RESULT_EXPECTED");
    const next = (reply as PrestigeEdit).prestige_edit;
    if (next.operation_id !== id) throw Error("PRESTIGE_RECEIPT_MISMATCH");
    // The durable reference remains valid even if navigation hid the component.
    if (terminal(next.state)) {
      try { if (localStorage.getItem(storageKey) === id) localStorage.removeItem(storageKey); }
      catch { /* A retained terminal UUID is safe: status never replays its write. */ }
    }
    if (!mounted.current) return next;
    setResult(next); setReview(null); setEditingCategory(null);
    if (terminal(next.state)) setPending(null);
    setMessage(next.state === "verified"
      ? "恩惠点数已写入并核对。请在游戏中确认效果，并正常存档。"
      : next.state === "uncertain"
        ? "操作结果尚未确认，请先核对上次操作，不要重复写入。"
        : next.state === "expired"
          ? "原游戏进程已结束。请重新读取当前角色并核对点数。"
          : next.state === "not_applied"
            ? "当前仍为修改前的点数，未重新执行写入。"
            : "本次未执行新的写入，请重新读取点数后核对。");
    return next;
  }
  async function check(id: string, recover = false) {
    const execute = () => window.operations.execute({
      method: recover ? "runtime.prestige_recover" : "runtime.prestige_status",
      params: { operation_id: id },
    });
    const reply = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
    const next = adopt(reply, id);
    if (mounted.current && next && terminal(next.state)) {
      titleGeneration.current++;
      titleOwner.current = null;
      setSnapshot(null); setDrafts({}); setEditingCategory(null);
    }
  }
  // Status is passive. Only the explicit recovery button may launch a recovery job.
  async function reconcile(id: string | null, recover = false, reply?: Receipt) {
    let found = id;
    try {
      const global = await titleStatus();
      legacyWorker.current = false;
      if (!mounted.current) return;
      const hint = reconcileTitleHint(localStorage, global);
      found ??= hint;
      if (!found && global.state === "none") {
        titleDispatch({type:"clearCheck"});
        return;
      }
      found ??= global.operation_id;
      if (!found) throw Error("TITLE_PROGRESS_RECEIPT_IO");
      titleDispatch({type:"check",id:found});
      let receipt = reply?.operation_id === found && titleTerminal(reply) ? reply : await titleStatus(found);
      if (!mounted.current || receipt.operation_id !== found) throw Error("TITLE_PROGRESS_ID_CONFLICT");
      if (recover && id === found && !titleTerminal(receipt) && (receipt.state === "none" || global.operation_id === found)) {
        const execute = () => window.operations.execute({method:"runtime.title_progress_recover",params:{operation_id:receipt.operation_id!}});
        const result = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
        if (!result || !("title_progress_edit" in result)) throw Error("TITLE_PROGRESS_RECOVERY_REQUIRED");
        receipt = result.title_progress_edit;
      }
      if (!mounted.current) return;
      if (receipt.operation_id !== found || !titleTerminal(receipt)) {
        titleDispatch({type:"pending",id:found});
        if (receipt.state === "uncertain") setMessage(titleMutationError(receipt.error));
        return false;
      }
      clearMatching(localStorage, receipt);
      ++titleGeneration.current;
      titleOwner.current = null;
      setTitleSnapshot(null);
      setSnapshot(null);
      setEditingCategory(null);
      setReview(null);
      setDrafts({});
      if (receipt.state === "verified" || receipt.state === "recovered") {
        // The wire intent identifies the group. After a remount, focus its first title.
        const row = origin.current?.id === found ? origin.current.row : receipt.plan.siblings[0]?.id;
        if (row) restore.current = {owner:receipt.owner_binding,category:receipt.plan.category_id,row};
      }
      origin.current = null;
      titleDispatch({type:"settle",receipt});
      setMessage(receipt.state === "expired" ? "原游戏进程已结束，请重新读取并核对称号进度。"
        : receipt.state === "rejected" ? titleMutationError(receipt.error)
        : receipt.outcome === "applied" ? "称号进度已核对，请在游戏中确认并正常存档。"
        : "称号进度未改变，未重复写入。");
      if (global.operation_id && global.operation_id !== found) {
        titleDispatch({type:"pending",id:global.operation_id});
      }
      return true;
    } catch (error) {
      if (!mounted.current) return;
      if (!found && !reply && legacyTitleStatus(error)) {
        try {
          if (localStorage.getItem(titleStorageKey) === null) {
            legacyWorker.current = true;
            titleDispatch({type:"clearCheck"});
            return;
          }
        } catch { /* Missing storage is not proof that no operation exists. */ }
      }
      titleDispatch({type:"pending",id:found});
      setMessage(titleMutationError(error));
    }
  }

  async function checkOtherEditors() {
    setResourcesPending(true);
    const resources = await window.operations.execute({method:"runtime.player_status",params:{}});
    const jade = await window.operations.execute({method:"runtime.shura_jade_status",params:{}});
    if (!mounted.current) return;
    const resourcesLocked = !resources || !("player_edit" in resources) || resources.player_edit.state === "uncertain";
    const jadeLocked = !jade || !("shura_jade_edit" in jade) || jade.shura_jade_edit.state === "uncertain";
    setResourcesPending(resourcesLocked || jadeLocked);
    if (resourcesLocked) setMessage("请到“灵银地金”、“武功与武家”或“常世的残思”核对上次操作。");
    else if (jadeLocked) setMessage("请到“修罗血玉”核对上次操作。");
  }

  async function reload() {
    titleDispatch({type:"cancel"});
    await reconcile(null);
    await refreshPlayer();
  }
  async function refreshPlayer() {
    await checkOtherEditors();
    if (pending) return check(pending);
    const reply = await window.operations.execute({ method: "runtime.prestige_status", params: {} });
    if (!reply || !("prestige_edit" in reply)) throw Error("PRESTIGE_RESULT_EXPECTED");
    const found = reply.prestige_edit.operation_id;
    if (found) {
      localStorage.setItem(storageKey, found);
      if (mounted.current) setPending(found);
      adopt(reply, found);
    } else await read();
  }
  useEffect(() => {
    // StrictMode re-runs effects; the running guard keeps one initial request.
    void run(reload);
  }, []);

  function submitTitle() {
    if (!canSubmit(titleState) || busy || running.current || pending || resourcesPending ||
        choice.kind !== "title" || review || editingCategory !== null || titleState.source !== titleSnapshot ||
        titleOwner.current !== snapshot || snapshot?.snapshot_id !== titleState.source.prestige_snapshot_id ||
        selectedCategory !== titleState.row.category_id) return;
    void run(async () => {
      let id: string;
      try {
        id = crypto.randomUUID();
        retain(localStorage, id);
      } catch {
        setMessage(titleMutationError("TITLE_PROGRESS_RECEIPT_IO"));
        titleDispatch({type:"cancel"});
        await reconcile(null);
        return;
      }
      titleDispatch({type:"submit",id});
      origin.current = {id,row:titleState.row.id};
      const execute = () => window.operations.execute(editRequest(titleState, id));
      let receipt: Receipt | undefined;
      try {
        const result = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
        if (result && "title_progress_edit" in result) receipt = result.title_progress_edit;
      } catch (error) {
        if (mounted.current) setMessage(titleMutationError(error));
      }
      if (!mounted.current) return;
      titleDispatch({type:"check",id});
      const settled = await reconcile(id,false,receipt);
      if (!mounted.current) return;
      if (settled) await refreshPlayer();
      else {
        await checkOtherEditors();
        const other = await window.operations.execute({method:"runtime.prestige_status",params:{}});
        if (mounted.current && other && "prestige_edit" in other && other.prestige_edit.state === "uncertain") {
          setPending(other.prestige_edit.operation_id);
        }
      }
    });
  }

  async function write() {
    if (!review || pending || resourcesPending || titlePending || choice.kind !== "points" || running.current) return;
    const selected = review;
    await run(async () => {
      const category = selected.category.category_id;
      const text = drafts[category]?.trim() ?? "";
      if (snapshot !== selected.snapshot || titleOwner.current !== snapshot ||
          snapshot.snapshot_id !== selected.snapshot.snapshot_id || !selectedCategoryInfo?.editable ||
          snapshot.process_id !== selected.snapshot.process_id || snapshot.process_birth !== selected.snapshot.process_birth ||
          !validAmount(text, remainingBudget(snapshot.max_budget, selectedCategoryInfo.spent)) ||
          selectedCategory !== category || editingCategory !== category ||
          !/^\d+$/.test(text) || Number(text) !== selected.available) {
        setReview(null);
        return;
      }
      const id = crypto.randomUUID();
      // Failure to retain the recovery reference aborts before any dispatch.
      localStorage.setItem(storageKey, id); setPending(id); setReview(null); setEditingCategory(null);
      const execute = () => window.operations.execute({
        method: "runtime.prestige_edit",
        params: {
          operation_id: id, snapshot_id: selected.snapshot.snapshot_id,
          process_id: selected.snapshot.process_id, process_birth: selected.snapshot.process_birth,
          category_id: selected.category.category_id, available: selected.available, confirmed: true,
        },
      });
      const reply = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
      const next = adopt(reply, id);
      if (next?.state === "verified" && mounted.current) {
        // Keep a verified write result even when the independent refresh fails.
        try { await read(); } catch { setSnapshot(null); }
      }
    });
  }
  function prepare(row: Snapshot["categories"][number]) {
    if (!snapshot || pending || resourcesPending || titlePending || choice.kind !== "points" || busy) return;
    const text = drafts[row.category_id]?.trim() ?? "";
    if (!validAmount(text, remainingBudget(snapshot.max_budget, row.spent)) || !row.editable) return;
    const available = Number(text);
    if (available === row.available) { setMessage("没有需要修改的内容。"); return; }
    setMessage(""); setResult(null);
    setReview({ snapshot, category: row, available });
  }

  const selectedCategoryInfo = snapshot?.categories.find((row) => row.category_id === selectedCategory) ?? null;
  const maxAvailable = remainingBudget(snapshot?.max_budget, selectedCategoryInfo?.spent);
  const hintId = `prestige-budget-${selectedCategory}`;
  const syntaxValid = /^\d+$/.test(drafts[selectedCategory] ?? "");
  const invalidAmount = !validAmount(drafts[selectedCategory] ?? "", maxAvailable);
  const selectedStats = titleStats.get(selectedCategory);
  const selectedLabel = labels[selectedCategory] ?? "";
  const isEditingSelected = editingCategory === selectedCategory && !!selectedCategoryInfo;
  const editDisabled = titlePending || choice.kind === "title" || !!review || busy || !!pending || resourcesPending || !selectedCategoryInfo?.editable;

  return <section className="prestige-editor" aria-label={localize("称号与恩惠点数")}>
    <div className="character-toolbar prestige-toolbar">
      <h2>{localize("称号与恩惠点数")}</h2>
      <button type="button" onClick={() => void run(()=>reload())} disabled={busy || !!pending || titlePending}>{localize("重新读取")}</button>
    </div>
    <p className="character-hint prestige-hint">{localize("写入后请在游戏内核对数值，并在神社正常存档。PC 3.0.2.0 已通过实机测试；PC 3.1.1.0 与 PC 2.0.2.0 写入后请自行核对保存与重载效果。")}</p>
    <Notice text={message} />
    {titleState.kind === "RecoveryRequired" && <section className="title-recovery player-recovery" role="alert">
      <h3>{localize("结果尚未确认，请核对上次修改，勿重复写入。")}</h3>
      <p>{localize("核对期间仅供查看，不会重复写入。")}</p>
      <button type="button" disabled={busy} onClick={() => void run(async () => {
        titleDispatch({type:"check",id:titleState.id});
        await reconcile(titleState.id,true);
        if (mounted.current) await refreshPlayer();
      })}>{localize("核对上次修改")}</button>
    </section>}
    <div role="status">{titleState.kind === "Submitting" ? localize("正在提高称号进度…")
      : titleState.kind === "Checking" ? localize("正在核对上次修改…") : null}</div>
    {pending && <section className="character-plan prestige-recovery" aria-label={localize("恩惠操作核对")}>
      <h3>{localize("有待核对的恩惠操作")}</h3>
      <p>{localize("重新读取操作记录或核对当前游戏，只会检查结果，不会重复写入。")}</p>
      <div className="character-actions">
        <button type="button" disabled={busy} onClick={() => void run(() => check(pending))}>{localize("读取操作记录")}</button>
        <button type="button" disabled={busy} onClick={() => void run(() => check(pending, true))}>{localize("恢复核对")}</button>
      </div>
    </section>}
    {review && <section className="character-plan prestige-review" aria-labelledby="prestige-review-title">
      <h3 id="prestige-review-title" ref={reviewHeading} tabIndex={-1}>{localize("确认恩惠点数修改")}</h3>
      <dl>
        <div><dt>{localize("类别")}</dt><dd>{localize(labels[review.category.category_id])}</dd></div>
        <div><dt>{localize("可用点数")}</dt><dd>{review.category.available} → {review.available}</dd></div>
        <div><dt>{localize("已分配点数")}</dt><dd>{review.category.spent}</dd></div>
      </dl>
      <p>{localize("仅修改所选类别的点数，不改变称号、名声阶级或已分配的恩惠。")}</p>
      <div className="character-actions">
        <button type="button" className="primary" disabled={busy} onClick={() => void write()}>{localize("确认写入恩惠点数")}</button>
        <button type="button" disabled={busy} onClick={() => setReview(null)}>{localize("取消")}</button>
      </div>
    </section>}

    {snapshot && (
      <div className="prestige-layout">
        <nav className="prestige-categories" aria-label={localize("称号类别")}>
          <div className="prestige-category-heading">
            <span>{localize("称号类别")}</span>
            <span>{localize("已取得")}</span>
          </div>
          {TITLE_CATEGORIES.map(([id, label]) => {
            const stat = titleStats.get(id);
            return (
              <button
                key={id}
                type="button"
                data-title-category={id}
                disabled={busy || !!review}
                aria-pressed={selectedCategory === id}
                onClick={() => {
                  titleDispatch({type:"cancel"});
                  setReview(null);
                  setSelectedCategory(id);
                  setEditingCategory(null);
                }}
              >
                <span>{localize(label)}</span>
                <span>
                  {stat
                    ? `${numberFormat.format(stat.done)} / ${numberFormat.format(stat.total)}`
                    : "—"}
                </span>
              </button>
            );
          })}
        </nav>

        <div className="prestige-unified-panel" data-prestige-category={selectedCategory}>
          <header className="prestige-category-summary">
            <div>
              <h3>{localize(selectedLabel)}</h3>
              {selectedCategoryInfo && (
                <p>
                  {localizeFormat("名声阶级 {rank} · 名声分数 {fame}", {
                    rank: selectedCategoryInfo.rank,
                    fame: numberFormat.format(selectedCategoryInfo.fame),
                  })}
                </p>
              )}
            </div>
            {selectedStats && (
              <span className="prestige-summary-count">
                {localizeFormat("已取得 {done} / {total}", {
                  done: numberFormat.format(selectedStats.done),
                  total: numberFormat.format(selectedStats.total),
                })}
              </span>
            )}
          </header>

          {selectedCategoryInfo && (
            <div className="prestige-points-strip" aria-label={localize("恩惠点数")}>
              <div className="prestige-points-metrics">
                <div className="prestige-points-stat">
                  <span>{localize("可用恩惠点数")}</span>
                  <strong data-testid="prestige-available">{numberFormat.format(selectedCategoryInfo.available)}</strong>
                </div>
                <div className="prestige-points-stat">
                  <span>{localize("已分配点数")}</span>
                  <strong data-testid="prestige-spent">{numberFormat.format(selectedCategoryInfo.spent)}</strong>
                </div>
              </div>
              <div className="prestige-points-actions">
                {!isEditingSelected ? (
                  <button
                    type="button"
                    data-action="edit-prestige-points"
                    disabled={editDisabled}
                    onClick={() => {
                      setDrafts(old => ({ ...old, [selectedCategoryInfo.category_id]: String(selectedCategoryInfo.available) }));
                      setReview(null);
                      setEditingCategory(selectedCategoryInfo.category_id);
                    }}
                  >
                    {localize("修改点数")}
                  </button>
                ) : (
                  <div className="prestige-points-inline-editor">
                    <label>
                      <span className="prestige-sr-only">{localize("目标可用点数")}</span>
                      <input
                        type="number" min={0} max={maxAvailable} step={1}
                        inputMode="numeric" aria-describedby={hintId} aria-invalid={invalidAmount}
                        aria-label={localize("目标可用点数")}
                        value={drafts[selectedCategoryInfo.category_id] ?? ""}
                        disabled={editDisabled}
                        onChange={event => {
                          const value = event.target.value;
                          setMessage("");
                          setDrafts(old => ({ ...old, [selectedCategoryInfo.category_id]: value }));
                          setReview(null);
                        }}
                      />
                      <small id={hintId} aria-live="polite">
                        {maxAvailable === undefined ? localize("不可用") :
                          localizeFormat("最多可输入 {max}", {max:numberFormat.format(maxAvailable)})}
                        {invalidAmount && maxAvailable !== undefined && <span role="alert">
                          {!syntaxValid ? localize("请输入有效的非负整数。") : localizeFormat("目标可用点数不得超过 {max}。", {max:numberFormat.format(maxAvailable)})}
                        </span>}
                      </small>
                    </label>
                    <button
                      type="button"
                      className="primary"
                      data-action="prepare-prestige-edit"
                      disabled={editDisabled || invalidAmount}
                      onClick={() => prepare(selectedCategoryInfo)}
                    >
                      {localize("核对修改")}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => {
                        setReview(null);
                        setDrafts(old => ({ ...old, [selectedCategoryInfo.category_id]: String(selectedCategoryInfo.available) }));
                        setEditingCategory(null);
                      }}
                    >
                      {localize("取消")}
                    </button>
                  </div>
                )}
              </div>
              {!selectedCategoryInfo.editable && (
                <p className="character-muted prestige-points-note">
                  {localize("该类别尚无可修改的点数记录。请先在游戏中获得对应称号。")}
                </p>
              )}
            </div>
          )}

          <TitleProgressPanel
            embedded
            actions={{state:titleState,dispatch:titleDispatch,submit:submitTitle,
              blocked:busy || titlePending || !!pending || resourcesPending || choice.kind === "points",
              restoreId:titlePending ? null : restoreId, restored:() => setRestoreId(null)}}
            selectedCategory={selectedCategory}
            onSelectCategory={(id) => {
              setReview(null);
              setSelectedCategory(id);
              setEditingCategory(null);
            }}
            snapshot={titleSnapshot}
            categories={snapshot.categories}
            ownerBinding={snapshot.owner_binding}
            loading={titleLoading}
            error={titleError}
            disabled={busy || !!pending || !!review}
            onReload={() => {
              setReview(null);
              void readTitles(snapshot);
            }}
          />
        </div>
      </div>
    )}

    {!snapshot && !busy && !pending && !result && !message && (
      <p className="character-empty">{localize("进入游戏后读取恩惠点数。")}</p>
    )}
  </section>;
}
