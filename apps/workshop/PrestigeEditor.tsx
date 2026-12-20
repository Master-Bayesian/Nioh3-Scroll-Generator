import React, { useEffect, useRef, useState } from "react";
import type { PrestigeSnapshot, PrestigeEdit, TitleProgressSnapshot, TitleProgressEdit } from "../../packages/contracts/protected-responses";
import { runtimeObserver } from "./save-workspace";
import { Notice } from "./Notice";
import "./prestige-editor.css";

const categories = [
  [50152, "武士"], [19338, "忍者"], [41583, "战法"], [29207, "讨伐"], [60307, "强敌"],
  [1486, "地狱"], [18917, "探索"], [50326, "设施"], [41813, "收集"],
] as const;
const labels = new Map<number, string>(categories);
const storageKeys = { points: "nioh3-prestige-operation-v1", progress: "nioh3-title-progress-operation-v1" };
const pageSize = 6;
const format = new Intl.NumberFormat().format;
const featuredTitles = new Map<number, number[]>([
  [50326, [17846, 27644]], [41813, [45733, 52874, 4067, 18914, 8443]],
]);
type BudgetSnapshot = PrestigeSnapshot["prestige"];
type TitleSnapshot = TitleProgressSnapshot["title_progress"];
type Category = BudgetSnapshot["categories"][number];
type Title = TitleSnapshot["titles"][number];
type Mode = keyof typeof storageKeys;
type Pending = { mode: Mode; id: string };
type Review =
  | { mode: "points"; snapshot: BudgetSnapshot; category: Category }
  | { mode: "progress"; snapshot: TitleSnapshot; category: Category; title: Title };

function savedOperation(mode: Mode): Pending | null {
  try {
    const id = localStorage.getItem(storageKeys[mode]);
    return id && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id) ? { mode, id } : null;
  } catch { return null; }
}

function previewRewards(title: Title, target: number, snapshot: TitleSnapshot, budgets: BudgetSnapshot) {
  const attained = snapshot.titles.filter(other =>
    title.group === other.group && !other.acquired && target >= other.threshold);
  const changes = budgets.categories.flatMap(category => {
    const reward = attained.filter(other => other.category_id === category.category_id)
      .reduce((sum, other) => sum + other.fame, 0);
    if (!reward) return [];
    const cap = snapshot.ranks.at(-1)?.fame ?? 1100;
    const rank = [...snapshot.ranks].reverse().find(row => row.fame <= Math.min(cap, category.fame + reward));
    return [{
      name: labels.get(category.category_id),
      fame: Math.min(cap, category.fame + reward) - category.fame,
      points: (rank?.points ?? 0) - (snapshot.ranks[category.rank]?.points ?? 0),
    }];
  });
  return { attained, changes };
}

export function PrestigeEditor({ onBusy }: { onBusy?: (value: boolean) => void }) {
  const [budget, setBudget] = useState<BudgetSnapshot | null>(null);
  const [progress, setProgress] = useState<TitleSnapshot | null>(null);
  const [category, setCategory] = useState<number>(29207);
  const [page, setPage] = useState(0);
  const [review, setReview] = useState<Review | null>(null);
  const [draft, setDraft] = useState("");
  const [pending, setPending] = useState(() => savedOperation("points") ?? savedOperation("progress"));
  const [resourcesPending, setResourcesPending] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [progressError, setProgressError] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const mounted = useRef(false), running = useRef(false), callbacks = useRef(onBusy);
  callbacks.current = onBusy;

  async function run(task: () => Promise<void>) {
    if (running.current) return;
    running.current = true;
    setBusy(true); callbacks.current?.(true); setMessage("");
    try { await task(); }
    catch {
      if (mounted.current) setMessage(savedOperation("points") || savedOperation("progress")
        ? "操作结果尚未确认，请先核对上次操作。"
        : "未能读取或修改人物数据。请在支持的游戏版本中加载角色后重试。");
    } finally {
      running.current = false;
      if (mounted.current) setBusy(false);
      callbacks.current?.(false);
    }
  }

  async function read() {
    setReview(null);
    setBudget(null);
    setProgress(null);
    const points = await window.operations.execute({ method: "runtime.prestige_snapshot", params: {} });
    if (!points || !("prestige" in points)) throw Error("PRESTIGE_SNAPSHOT_EXPECTED");
    if (mounted.current) setBudget(points.prestige);
    try {
      const titles = await window.operations.execute({ method: "runtime.title_progress_snapshot", params: {} });
      if (!titles || !("title_progress" in titles) || titles.title_progress.process_id !== points.prestige.process_id ||
        titles.title_progress.process_birth !== points.prestige.process_birth) throw Error("TITLE_PROGRESS_SNAPSHOT_EXPECTED");
      if (mounted.current) { setProgress(titles.title_progress); setProgressError(false); }
    } catch {
      if (mounted.current) setProgressError(true);
    }
  }

  function adopt(operation: Pending, result: PrestigeEdit["prestige_edit"] | TitleProgressEdit["title_progress_edit"]) {
    if (result.operation_id !== operation.id) throw Error("PLAYER_EDIT_RECEIPT_MISMATCH");
    try {
      if (result.state === "uncertain") localStorage.setItem(storageKeys[operation.mode], operation.id);
      else {
        if (localStorage.getItem(storageKeys[operation.mode]) === operation.id) localStorage.removeItem(storageKeys[operation.mode]);
      }
    } catch { /* The durable worker receipt remains authoritative. */ }
    if (mounted.current) {
      setReview(null);
      setPending(result.state === "uncertain" ? operation : null);
      setMessage(result.state === "verified"
        ? operation.mode === "points" ? "恩惠点数已写入并核对。" : "称号进度已写入并核对。"
        : result.state === "uncertain" ? "操作结果尚未确认，请先核对上次操作。"
          : result.state === "expired" ? "原游戏进程已结束。请重新读取当前角色。"
            : "本次修改未应用，请重新读取人物数据。");
    }
    return result.state;
  }

  async function check(operation: Pending, recover = false) {
    const params = { operation_id: operation.id };
    const execute = () => operation.mode === "points"
      ? window.operations.execute({ method: recover ? "runtime.prestige_recover" : "runtime.prestige_status", params })
      : window.operations.execute({ method: recover ? "runtime.title_progress_recover" : "runtime.title_progress_status", params });
    const reply = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
    const result = reply && (operation.mode === "points" && "prestige_edit" in reply ? reply.prestige_edit
      : operation.mode === "progress" && "title_progress_edit" in reply ? reply.title_progress_edit : null);
    if (!result) throw Error("PLAYER_EDIT_RECEIPT_EXPECTED");
    if (adopt(operation, result) !== "uncertain" && mounted.current) {
      try { await read(); } catch { /* Keep the receipt outcome even if the process ended. */ }
    }
  }

  useEffect(() => {
    mounted.current = true;
    void run(async () => {
      const resources = await window.operations.execute({ method: "runtime.player_status", params: {} });
      if ("player_edit" in resources && resources.player_edit.state === "uncertain" && mounted.current) {
        setResourcesPending(true); setMessage("请先到人物资源分区核对上次操作。");
      }
      if (pending) return check(pending);
      const points = await window.operations.execute({ method: "runtime.prestige_status", params: {} });
      if ("prestige_edit" in points && points.prestige_edit.operation_id) {
        if (adopt({ mode: "points", id: points.prestige_edit.operation_id }, points.prestige_edit) === "uncertain") return;
      }
      try {
        const titles = await window.operations.execute({ method: "runtime.title_progress_status", params: {} });
        if ("title_progress_edit" in titles && titles.title_progress_edit.operation_id) {
          if (adopt({ mode: "progress", id: titles.title_progress_edit.operation_id }, titles.title_progress_edit) === "uncertain") return;
        }
      } catch { /* The existing prestige route remains available independently. */ }
      await read();
    });
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    if (review && dialog.current && !dialog.current.open) {
      dialog.current.showModal();
      input.current?.focus();
      input.current?.select();
    }
  }, [review]);

  const selected = budget?.categories.find(row => row.category_id === category);
  const categoryRows = progress?.titles.filter(title => title.category_id === category) ?? [];
  const featured = featuredTitles.get(category) ?? [];
  const rows = [
    ...featured.flatMap(id => categoryRows.filter(title => title.id === id)),
    ...categoryRows.filter(title => !featured.includes(title.id)),
  ];
  const completed = rows.filter(row => row.acquired).length;
  const pages = Math.max(1, Math.ceil(rows.length / pageSize));
  const currentPage = Math.min(page, pages - 1);
  const locked = busy || !!pending || resourcesPending;
  const current = review?.mode === "points" ? String(review.category.available) : review?.title.count ?? "";
  const maximum = review?.mode === "points" ? review.snapshot.max_budget - review.category.spent
    : review?.title.threshold ?? 0;
  const text = draft.trim();
  const target = /^\d+$/.test(text) ? Number(text) : NaN;
  const valid = Number.isInteger(target) && target >= 0 && target <= maximum;
  const changed = valid && BigInt(target) !== BigInt(current || "0");
  const impact = review?.mode === "progress" && budget && valid ? previewRewards(review.title, target, review.snapshot, budget) : null;

  function open(edit: Review) {
    if (locked) return;
    const value = edit.mode === "points" ? String(edit.category.available) : edit.title.count;
    setDraft(value);
    setReview(edit);
  }

  async function write() {
    if (!review || locked || !changed) return;
    const edit = review;
    await run(async () => {
      const operation = { mode: edit.mode, id: crypto.randomUUID() };
      localStorage.setItem(storageKeys[operation.mode], operation.id);
      setPending(operation); setReview(null);
      const params = {
        operation_id: operation.id, snapshot_id: edit.snapshot.snapshot_id,
        process_id: edit.snapshot.process_id, process_birth: edit.snapshot.process_birth, confirmed: true as const,
      };
      const execute = () => edit.mode === "points"
        ? window.operations.execute({ method: "runtime.prestige_edit", params: { ...params, category_id: edit.category.category_id, available: target } })
        : window.operations.execute({ method: "runtime.title_progress_edit", params: { ...params, title_id: edit.title.id, target } });
      const reply = runtimeObserver ? await runtimeObserver.run(execute) : await execute();
      const result = reply && (edit.mode === "points" && "prestige_edit" in reply ? reply.prestige_edit
        : edit.mode === "progress" && "title_progress_edit" in reply ? reply.title_progress_edit : null);
      if (!result) throw Error("PLAYER_EDIT_RECEIPT_EXPECTED");
      if (adopt(operation, result) !== "uncertain" && mounted.current) {
        try { await read(); } catch { /* The verified result stays visible. */ }
      }
    });
  }

  return <section className="prestige-editor" aria-label="称号恩惠">
    <div className="character-toolbar">
      <h2>称号与恩惠点数</h2>
      <button onClick={() => void run(read)} disabled={busy || !!pending}>重新读取</button>
    </div>
    <Notice text={message} />
    {pending && <section className="character-plan prestige-recovery" aria-label="人物修改核对">
      <h3>有待核对的人物修改</h3>
      <div className="character-actions">
        <button disabled={busy} onClick={() => void run(() => check(pending))}>读取操作记录</button>
        <button disabled={busy} onClick={() => void run(() => check(pending, true))}>恢复核对</button>
      </div>
    </section>}
    {budget && <div className="prestige-layout">
      <nav className="prestige-categories" aria-label="称号类别">
        <div className="prestige-category-heading"><span>称号类别</span><span>已取得</span></div>
        {categories.map(([id, label]) => {
          const group = progress?.titles.filter(title => title.category_id === id);
          return <button key={id} data-prestige-category={id} type="button" aria-pressed={category === id}
            onClick={() => { setCategory(id); setPage(0); }}>
            <span>{label}</span><span>{group ? `${group.filter(title => title.acquired).length} / ${group.length}` : "—"}</span>
          </button>;
        })}
      </nav>
      {selected && <section className="prestige-category">
        <header className="prestige-category-summary">
          <div><h3>{labels.get(category)}</h3><p>名声阶级 {selected.rank}　·　名声分数 {format(selected.fame)}</p></div>
          {progress && <span>已取得 {completed} / {rows.length}</span>}
        </header>
        <section className="prestige-budget" aria-label="当前类别的恩惠点数">
          <dl><div><dt>可用恩惠点数</dt><dd>{format(selected.available)}</dd></div>
            <div><dt>已分配点数</dt><dd>{format(selected.spent)}</dd></div></dl>
          <button disabled={locked || !selected.editable} onClick={() => open({ mode: "points", snapshot: budget, category: selected })}>修改点数</button>
        </section>
        <header className="prestige-list-heading"><h4>称号进度</h4>
          {!!rows.length && <span>{currentPage * pageSize + 1}–{Math.min((currentPage + 1) * pageSize, rows.length)} / {rows.length}</span>}
        </header>
        {progressError && <p className="character-muted">暂时无法读取称号进度。可重新读取人物数据。</p>}
        {!!rows.length && <>
          <div className="prestige-columns" aria-hidden="true"><span>称号与条件</span><span>完成进度</span><span>取得状态</span><span>操作</span></div>
          <ul className="prestige-titles">
            {rows.slice(currentPage * pageSize, (currentPage + 1) * pageSize).map(title => {
              const count = Math.min(Number(title.count), title.threshold);
              return <li key={title.id} data-title-id={title.id} className="prestige-title-row">
                <div className="prestige-title-info"><strong>{title.name}</strong><p>{title.condition}</p></div>
                <div className="prestige-progress">
                  <span>{!title.group.startsWith("1:") ? <>{format(count)} <small>/ {format(title.threshold)}</small></>
                    : count ? "条件达成" : "条件未达成"}</span>
                  <progress aria-label={title.name} value={count} max={title.threshold} />
                </div>
                <span className={`prestige-acquired${title.acquired ? " is-acquired" : ""}`}>{title.acquired ? "已取得" : "未取得"}</span>
                {title.editable
                  ? <button className="prestige-edit-title" aria-label={`修改进度：${title.name}`} disabled={locked}
                    onClick={() => progress && open({ mode: "progress", snapshot: progress, title, category: selected })}>修改进度</button>
                  : <span className="prestige-edit-title character-muted">{title.group.startsWith("1:") ? "事件条件" : "只读"}</span>}
              </li>;
            })}
          </ul>
          {pages > 1 && <div className="prestige-pager" aria-label="称号列表分页">
            <button disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>上一页</button>
            <span>{currentPage + 1} / {pages}</span>
            <button disabled={currentPage + 1 >= pages} onClick={() => setPage(currentPage + 1)}>下一页</button>
          </div>}
        </>}
      </section>}
    </div>}
    {!budget && !busy && !pending && <p className="character-empty">进入游戏后读取称号与恩惠点数。</p>}
    {review && <dialog ref={dialog} className="prestige-review" aria-labelledby="prestige-review-title"
      onCancel={event => { event.preventDefault(); if (!busy) setReview(null); }}>
      <form onSubmit={event => { event.preventDefault(); void write(); }}>
        <p className="character-muted">{labels.get(review.category.category_id)}</p>
        <h3 id="prestige-review-title">{review.mode === "points" ? "修改恩惠点数" : "修改称号进度"}</h3>
        {review.mode === "progress" && <p>{review.title.name} · {review.title.condition}</p>}
        <div className="prestige-review-values">
          <div><span>{review.mode === "points" ? "当前可用点数" : "当前累计值"}</span><strong>{format(BigInt(current))}</strong></div>
          <label>{review.mode === "points" ? "目标可用点数" : "目标累计值"}
            <input ref={input} inputMode="numeric" value={draft} onChange={event => setDraft(event.target.value)} />
          </label>
        </div>
        <p className="character-muted">可输入 0–{format(maximum)}</p>
        {text && !valid && <p role="alert">请输入范围内的整数。</p>}
        {review.mode === "points" && valid && <>
          <p>可用点数 {format(Number(current))} → {format(target)}</p>
          <p>已分配 {format(review.category.spent)}，修改后总点数 {format(review.category.spent + target)}。</p>
        </>}
        {review.mode === "progress" && valid && <>
          <p>显示进度 {format(Math.min(Number(current), maximum))} → {format(target)} / {format(maximum)}</p>
          {review.snapshot.titles.some(row => row.id !== review.title.id && row.group === review.title.group)
            && <p>共用同一统计项的称号会同步更新。</p>}
          {BigInt(target) < BigInt(current) && <p>已取得的称号及奖励会保留。</p>}
          {!!impact?.attained.length && <p>预计取得 {impact.attained.map(row => row.name).join("、")}</p>}
          {impact?.changes.map(change => <p key={change.name}>{change.name}名声 +{change.fame}　·　恩惠点数 +{change.points}</p>)}
        </>}
        <div className="character-actions">
          <button type="button" disabled={busy} onClick={() => setReview(null)}>取消</button>
          <button type="submit" className="primary" disabled={!changed || locked}>确认写入</button>
        </div>
      </form>
    </dialog>}
  </section>;
}
