import { SoulCoreForecast } from "./SoulCoreForecast";
import React, { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { installedEffects, pc30001 } from "../tauri/pc30001-data";
import {
  isScrollRoutePlanResult,
  type ScrollRoutePlan,
  type ScrollRouteStep,
} from "../../packages/contracts/scroll-route";
import { SavePicker } from "./CartActions";
import { ItemCard, RarityMark } from "./ItemCard";
import { Equipment } from "./EquipmentForecast";
import { ScrollCompletion } from "./ScrollCompletion";
import { Notice } from "./Notice";
import { StarIcon, LockMark } from "./StarIcon";
import { data } from "./model";
import { errorText } from "./public-errors";
import { localize, localizeFormat, useUiLocale } from "./presentation";
import { saveSession, saveObserver } from "./save-workspace";
import { useForecastPicker, ForecastVisibilityProvider, useForecastVisible } from "./forecast-session";
import { ScrollEffectLabel, scrollEffectName } from "./scroll-effect-labels";
import { acceptedIds, effectVariants, ForecastChoice, targetDetail, type ForecastTarget } from "./ForecastTargets";
import {
  finishingResult,
  parseScrollRecordSlots,
  scrollRouteStatusText,
  scrollRouteReasonText,
  SCROLL_ROUTE_MAX_DEPTH,
} from "./scroll-route-ui";
import type { Offer } from "./completion-forecast";
import "./affix-forecast-hub.css";
import "./page-chrome.css";

const slots = Array.from({ length: 7 }, (_, i) => i);
const names = (id: number) =>
  scrollEffectName({ id, name: installedEffects.get(id)?.name ?? localize("未知词条") });
function effect(id?: number | null, star = id && installedEffects.get(id)?.star, variant?: string) {
  return id ? (
    <>
      {star ? "★ " : null}
      <ScrollEffectLabel effect={{ id, name: names(id) }} metadata={variant} />
    </>
  ) : (
    "—"
  );
}
const tabs = ["绘卷洗练与添画", "装备恩宠预测", "魂核预测"];
export function AffixForecastHub() {
  const [tab, setTab] = useState(0);
  const [visited, visit] = useState([true, false, false]);
  useUiLocale();
  return (
    <main className="affix-hub">
     <div className="page-bar">
      <nav className="af-bar">
        {tabs.map((t, i) => (
          <button key={t} aria-pressed={tab === i} onClick={() => { setTab(i); visit((v) => v.map((x, n) => x || n === i)); }}>
            {localize(t)}
          </button>
        ))}
      </nav>
      {saveSession && pc30001 && <div className="af-save"><SavePicker /></div>}
     </div>
      {saveSession && pc30001 ? (
        <>
          {visited[0] && <div className="af-tab-panel" style={{ display: tab === 0 ? "contents" : "none" }}><ForecastVisibilityProvider visible={tab === 0}><Workspace equipment={false} /></ForecastVisibilityProvider></div>}
          {visited[1] && <div className="af-tab-panel" style={{ display: tab === 1 ? "contents" : "none" }}><ForecastVisibilityProvider visible={tab === 1}><Workspace equipment /></ForecastVisibilityProvider></div>}
          {visited[2] && <div className="af-tab-panel" style={{ display: tab === 2 ? "contents" : "none" }}><ForecastVisibilityProvider visible={tab === 2}><SoulCoreForecast /></ForecastVisibilityProvider></div>}
        </>
      ) : (
        <Notice text="最短路径规划仅支持已验证并加载游戏资源的 PC 3.x 版本。" />
      )}
    </main>
  );
}

function Workspace({ equipment }: { equipment: boolean }) {
  const visible = useForecastVisible();
  const state = useSyncExternalStore(saveSession!.subscribe, saveSession!.getSnapshot);
  const inv = state.inventory;
  const [find, search] = useState("");
  const [pinned, pin] = useState(false);
  const [selected, select] = useState<number>();
  const [simulation, simulate] = useState<{ record: string; seed: number }>();
  const intent = useRef(0);
  const [message, report] = useState("");
  const [pending, setPending] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const entries = inv?.entries ?? [];
  const active = entries.find((e) => e.slot_index === selected) ?? entries[0];
  const record = simulation?.record ?? active?.record_hex;
  const owner = simulation ? ["simulation", simulation.seed] :
    [inv?.save_id, inv?.source_sha256, active?.slot_index];
  const busy = !!state.busy || pending;
  function choose(index: number) {
    select(index);
    simulate(undefined);
    report("");
  }
  async function locate() {
    const current = ++intent.current;
    setPending(true);
    try {
      const r = await window.operations.execute({ method: "runtime.menu_selection", params: {} });
      if (intent.current !== current || saveSession!.getSnapshot().inventory !== inv) return;
      if (r && "menu_open" in r && r.menu_open && r.container === "scroll") {
        const e = entries.find((e) => e.slot_index === r.slot_index);
        const hex = e?.record_hex;
        if (e && hex && parseInt(hex.slice(2, 4) + hex.slice(0, 2), 16) === r.item_id) {
          search("");
          pin(false);
          choose(e.slot_index);
          requestAnimationFrame(() =>
            document.querySelector(".affix-hub .inventory-list .selected")?.scrollIntoView({ block: "nearest" }),
          );
          return;
        }
      }
      report("请在游戏背包中选中已保存的绘卷，然后重新读取。");
    } catch (e) {
      if (intent.current === current) report(errorText(e));
    } finally {
      if (intent.current === current) setPending(false);
    }
  }
  async function preview(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const seed = Number(form.get("seed"));
    const tier = String(form.get("tier"));
    const tag = (seed >>> 28) & 3;
    const deep = tier === "auto" ? tag !== 1 : tier === "deep";
    if (tag !== 0 && deep !== !!(tag & 2)) {
      report("绘卷 ID 与所选战界层级不符，请使用自动识别。");
      return;
    }
    const current = ++intent.current;
    setPending(true);
    try {
      const r = await window.review.preview({
        seed,
        rarity: Number(form.get("rarity")) as 3 | 4 | 5,
        level: Number(form.get("level")),
        revision: 2,
        playthrough: 5,
        calamity_extra: deep,
        retain: false,
        forecast: true,
      });
      if (intent.current !== current) return;
      if (!r.forecast_record || !parseScrollRecordSlots(r.forecast_record) || r.reference_id != null)
        throw Error("AFFIX_PREVIEW");
      simulate({ record: r.forecast_record, seed: r.candidate.seed });
      report("");
      dialog.current?.close();
    } catch (e) {
      if (intent.current === current) report(errorText(e));
    } finally {
      if (intent.current === current) setPending(false);
    }
  }
  function cancelPending() {
    ++intent.current;
    setPending(false);
  }
  useEffect(() => {
    if (!visible) cancelPending();
    return () => { ++intent.current; };
  }, [visible]);
  return equipment ? (
    inv ? (
      <Equipment key={JSON.stringify([inv.save_id, inv.source_sha256, inv.snapshot_id])} inv={inv} busy={busy} />
    ) : (
      <section className="af-card" role="status">{state.busy ? "正在读取存档…" : "请在上方选择目标存档。"}</section>
    )
  ) : (
    <div className="af-body">
      <aside className="inventory-pane af-card">
        <h2><span className="step" aria-hidden="true">1</span>我的绘卷</h2>
        <input placeholder="查找绘卷 ID 或词条" value={find} onChange={(e) => search(e.target.value)} />
        <label className="pinned-filter">
          <input type="checkbox" checked={pinned} onChange={(e) => pin(e.target.checked)} />
          只看收藏
        </label>
        <div className="inventory-list">
          {entries
            .filter(
              (e) =>
                (!pinned || e.favorite) &&
                [String(e.header.seed), ...e.effects.map((x) => names(x.effect_id))].some((x) =>
                  x.toLowerCase().includes(find.trim().toLowerCase()),
                ),
            )
            .map((e) => (
              <button
                key={e.slot_index}
                disabled={busy}
                className={"item-tile rarity-" + e.header.rarity + (!simulation && active === e ? " selected" : "")}
                onClick={() => choose(e.slot_index)}
              >
                <small>
                  #{e.slot_index + 1} <RarityMark rarity={e.header.rarity} />{" "}
                  {e.locked && <LockMark />}
                  <StarIcon filled={e.favorite} />
                </small>
                <b>{effect(e.effects[0]?.effect_id)}</b>
                <small>ID {e.header.seed}</small>
              </button>
            ))}
        </div>
        <footer>
          {message && <Notice text={message} />}
          <button disabled={busy || !inv} onClick={locate}>
            定位游戏里选中的绘卷
          </button>
          <button
            disabled={busy}
            onClick={() => {
              report("");
              dialog.current?.showModal();
            }}
          >
            + 按绘卷 ID 模拟新绘卷
          </button>
        </footer>
        <dialog ref={dialog} className="af-card" onCancel={cancelPending} aria-labelledby="af-simulation-title">
          <form onSubmit={preview}>
            <h3 id="af-simulation-title">按绘卷 ID 模拟新绘卷</h3>
            <strong>四周目 · 战界绘卷 · 首通后</strong>
            <p>按首通揭示后的词条模拟，不会添加绘卷。</p>
            <label>
              战界层级
              <select name="tier" defaultValue="auto">
                <option value="auto">自动识别（无标记按深层）</option>
                <option value="normal">普通修罗（≤20）</option>
                <option value="deep">{"深层修罗（>20）"}</option>
              </select>
            </label>
            <label>
              种子
              <input name="seed" type="number" required min={0} max={4294967295} />
            </label>
            <label>
              稀有度
              <select name="rarity" defaultValue="4">
                {[3, 4, 5].map((n) => (
                  <option key={n} value={n}>
                    R{n}
                  </option>
                ))}
              </select>
            </label>
            <label>
              等级
              <input name="level" type="number" required min={1} max={200} defaultValue={200} />
            </label>
            {message && <Notice text={message} />}
            <button disabled={pending}>模拟</button>
            <button type="button" onClick={() => {cancelPending(); dialog.current?.close();}}>
              取消
            </button>
          </form>
        </dialog>
      </aside>
      <section className="af-scroll">
        {record && parseScrollRecordSlots(record) ? (
          <>
            <Planner key={JSON.stringify([...owner, record])} record={record} seed={simulation?.seed} />
            <ScrollCompletion identity={JSON.stringify(owner)} recordHex={record} pending={busy} />
          </>
        ) : (
          <p className="empty-state">请选择绘卷，或按绘卷 ID 模拟新绘卷。</p>
        )}
      </section>
    </div>
  );
}

function Planner({ record, seed }: { record: string; seed?: number }) {
  const visible = useForecastVisible();
  const root = parseScrollRecordSlots(record)!;
  const { rarity, painted } = root;
  const [goals, setGoals] = useState<ForecastTarget[]>([]);
  const targets = goals.map((goal) => goal.id);
  const [expanded, expand] = useState<string>();
  const [targetQuery, setTargetQuery] = useState("");
  const { pickerOpen, openPicker, picker } = useForecastPicker();
  const locale = useUiLocale();
  const [mask, lock] = useState(0);
  const [fixedPaint, fix] = useState(false);
  const [depth, setDepth] = useState(10);
  const [extra, extend] = useState(true);
  const [count, setCount] = useState(3);
  const [threshold, setThreshold] = useState(0);
  const [plan, setPlan] = useState<ScrollRoutePlan>();
  const [offers, setOffers] = useState<Offer[]>();
  const [problem, report] = useState("");
  const [pending, wait] = useState(false);
  const [collapsed, collapse] = useState(false);
  const [paintHover, setPaintHover] = useState(false);
  const [projection, setBaseline] = useState<{
    loading: boolean;
    reason?: string;
    firstExtra?: number;
    ft?: { step: number; rarity: number; graceId: number };
    paint?: { step: number; effectId: number; slot: number };
  }>({ loading: false });

  // The keep-only sequence is identical up to the first refill. Toggling
  // incense only changes the visible horizon, never the underlying sequence.
  const cutoff = extra ? Infinity : projection.firstExtra ?? Infinity;
  const baseline = {
    ...projection,
    ft: projection.ft && projection.ft.step < cutoff ? projection.ft : undefined,
    paint: projection.paint && projection.paint.step < cutoff ? projection.paint : undefined,
  };
  const needsRefill = !!projection.paint && !baseline.paint;
  // Automatically project keep-only Finishing Touches (Grace) and Painting from the current record state.
  useEffect(() => {
    if (!visible) {
      setBaseline({ loading: false });
      return;
    }
    const hasMasterpiece = root.slots.some((s) => s.effect_id === 1);
    if (painted && !hasMasterpiece) {
      setBaseline({ loading: false });
      return;
    }
    let cancelled = false;
    setBaseline({ loading: true });
    void (async () => {
      try {
        const { context } = await window.nioh.handshake();
        if (
          cancelled ||
          !context.production_authority ||
          !["3.0.1.0", "3.0.2.0", "3.1.1.0"].includes(context.game_file_version) ||
          !/^[a-f0-9]{64}$/.test(context.context_digest)
        ) {
          if (!cancelled) setBaseline({ loading: false, reason: "未能读取预测数据，请重新读取绘卷。" });
          return;
        }
        let cur = record;
        let firstExtra: number | undefined;
        let ft: { step: number; rarity: number; graceId: number } | undefined;
        let paint: { step: number; effectId: number; slot: number } | undefined;
        for (let step = 1; step <= depth; step++) {
          if (cancelled) return;
          const curParsed = parseScrollRecordSlots(cur);
          if (!curParsed) throw Error("INVALID_RECORD");
          if (!curParsed.attempts) firstExtra ??= step;
          const curHasMp = curParsed.slots.some((s) => s.effect_id === 1);
          const curPainted = curParsed.painted;
          if (!curHasMp && curPainted) break;
          // Ensure at least 1 attempt on the read-only copy so 0-attempt scrolls still project.
          const probeHex =
            curParsed.attempts > 0 ? cur : cur.slice(0, 102) + "01" + cur.slice(104);
          // Share the observer with the planners. A cancelled job can still
          // be releasing the save worker when a different tab becomes active.
          const r = await saveObserver!.run(async () => cancelled ? null : window.operations.execute({
            method: "save.scroll_completion_predict",
            params: { record_hex: probeHex, context_digest: context.context_digest, preservation_threshold: threshold },
          }));
          if (cancelled) return;
          if (!r || !("completion_prediction" in r)) throw Error("INVALID_PREDICTION");
          const cp = r.completion_prediction;
          const keep = cp.branches.find((b) => b.choice === null);
          if (!keep) throw Error("INVALID_BRANCH");
          if (curHasMp && !ft) {
            const transition = finishingResult(curParsed, keep.record_hex);
            if (transition?.kind === "finished") ft = { step, rarity: transition.rarity, graceId: transition.graceId };
          }
          if (keep.painting_effect && !paint) {
            paint = {
              step,
              effectId: keep.painting_effect.effect_id,
              slot: keep.painting_effect.slot,
            };
          }
          if (!curHasMp && !cp.painting.eligible) break;
          if ((!curHasMp || ft) && (curPainted || paint)) break;
          cur = keep.record_hex;
        }
        if (!cancelled) setBaseline({ loading: false, ft, paint, firstExtra });
      } catch (error) {
        if (!cancelled) setBaseline({ loading: false, reason: errorText(error, "未能读取预测数据，请重新读取绘卷。") });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [record, painted, visible, depth, threshold]);

  // Merge scroll-rollable effects by localized name (no NG/scope clutter, no non-scroll effects).
  const mergedCandidates = React.useMemo(() => {
    const byName = new Map<
      string,
      { name: string; primaryId: number; ids: number[]; star: boolean; special: boolean; tier: number }
    >();
    for (const [id, entry] of installedEffects.entries()) {
      if (id <= 1 || id >= 65535 || entry.grace) continue;
      if (((entry.scope ?? 0) & 32) === 0 && !entry.scroll_special) continue;
      const label = names(id);
      const existing = byName.get(label);
      const tier = entry.raw_rarity_tier ?? 0;
      if (!existing) {
        byName.set(label, {
          name: label,
          primaryId: id,
          ids: [id],
          star: !!entry.star,
          special: !!entry.scroll_special,
          tier,
        });
      } else {
        existing.ids.push(id);
        if (entry.star) existing.star = true;
        if (entry.scroll_special) existing.special = true;
        if (tier > existing.tier) {
          existing.primaryId = id;
          existing.tier = tier;
        }
      }
    }
    // Use the installed Chinese identity even when displaying another locale.
    const rank = (candidate: { primaryId: number; special: boolean; star: boolean }) => {
      const entry = installedEffects.get(candidate.primaryId);
      const name = entry?.names?.["zh-CN"] ?? entry?.name ?? "";
      if (candidate.special || name.endsWith("的指引")) return 0;
      if (name.endsWith("之深奥")) return 1;
      if (name.startsWith("精髓并存")) return 2;
      return candidate.star ? 3 : 4;
    };
    return Array.from(byName.values()).sort(
      (a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name, locale),
    );
  }, [locale]);

  const level = parseInt(record.slice(14, 16) + record.slice(12, 14), 16);
  const variants = React.useMemo(
    () => effectVariants(mergedCandidates.flatMap((c) => c.ids), names, level, rarity),
    [mergedCandidates, level, rarity],
  );

  const filteredCandidates = React.useMemo(() => {
    const q = targetQuery.trim().toLowerCase();
    return mergedCandidates.filter(
      (c) => !goals.some((goal) => c.ids.includes(goal.id)) && (!q || c.name.toLowerCase().includes(q)),
    );
  }, [mergedCandidates, targetQuery, goals]);
  const groups = (data.editorIdentities ?? {}) as Record<string, { prefix: number }>;
  const present = root.slots.map((s) => s.effect_id);
  const required = Array.from(
    new Set([...targets, ...root.slots.filter((s) => s.fixed || mask & (1 << s.slot)).map((s) => s.effect_id)]),
  );
  const alternatives = (id: number) => {
    const goal = goals.find((x) => x.id === id);
    return goal ? acceptedIds(goal) : [id];
  };
  const clash = (a: number, b: number) => {
    if (a === b || (present.includes(a) && present.includes(b))) return false;
    if (groups[a]?.prefix && groups[a].prefix === groups[b]?.prefix) return true;
    const x = installedEffects.get(a), y = installedEffects.get(b);
    return !!(x && y && ((x.scroll_special && y.scroll_special) ||
      ((x.conflict_lo ?? 0) & (y.conflict_lo ?? 0)) || ((x.conflict_hi ?? 0) & (y.conflict_hi ?? 0))));
  };
  const conflicts = required.flatMap((a, i) => required.slice(i + 1).map(b => [a, b]))
    .filter(([a,b]) => alternatives(a).every(x => alternatives(b).every(y => clash(x,y))));
  const conflictIds = new Set(conflicts.flat());
  if (plan?.reason_code === "conflict_mask" || plan?.reason_code === "conflict_group") {
    for (const id of required) {
      if (alternatives(id).some(x => plan.reason_effect_ids.includes(x))) conflictIds.add(id);
    }
  }
  const conflictMessage = conflicts.map(([a,b]) => names(a) + " 与 " + names(b)).join("；");
  const attemptReason = !extra && !root.attempts ? "剩余次数为 0，请勾选「允许百夜香续次」。" : "";
  const planReason = conflictMessage ? "词条互斥：" + conflictMessage + "。请移除其中一项或解除锁定。"
    : attemptReason || (!targets.length ? "请先添加至少一个目标词条。"
    : fixedPaint && baseline.loading ? "正在核对锁定的添画，完成后即可计算。"
    : fixedPaint && !baseline.paint ? "当前条件下无法锁定添画，请允许动态添画或调整次数和步数。" : "");
  const request = useRef<AbortController | null>(null);
  useEffect(() => { if (!visible) { request.current?.abort(); request.current = null; wait(false); } return () => request.current?.abort(); }, [visible]);
  function changeGoals(next: ForecastTarget[]) {
    request.current?.abort();
    request.current = null;
    wait(false);
    setGoals(next);
    setPlan(undefined);
    setOffers(undefined);
    report("");
    collapse(false);
  }
  function reset() {
    setPlan(undefined);
    setOffers(undefined);
    report("");
    collapse(false);
  }
  async function run(next: boolean) {
    if (!visible || request.current || (next ? attemptReason : planReason)) return;
    openPicker(false);
    const controller = new AbortController();
    request.current = controller;
    const { signal } = controller;
    wait(true);
    reset();
    try {
      const { context } = await window.nioh.handshake();
      signal.throwIfAborted();
      if (
        !context.production_authority ||
        !["3.0.1.0", "3.0.2.0", "3.1.1.0"].includes(context.game_file_version) ||
        !/^[a-f0-9]{64}$/.test(context.context_digest)
      )
        throw Error("UnsupportedContext");
      const record_hex =
        extra && root.attempts < depth
          ? record.slice(0, 102) + depth.toString(16).padStart(2, "0") + record.slice(104)
          : record;
      const base = { record_hex, context_digest: context.context_digest };
      if (next) {
        const r = await saveObserver!.run(async () => signal.aborted ? null : window.operations.execute({
          method: "save.scroll_completion_predict", params: { ...base, preservation_threshold: threshold },
        }));
        if (!r || !("completion_prediction" in r)) throw Error("COMPLETION_RESULT_EXPECTED");
        if (!signal.aborted) setOffers(r.completion_prediction.candidates);
      } else {
        collapse(true);
        const raw = await saveObserver!.run(async () => {
          if (signal.aborted) return null;
          const r = await window.operations.execute({
            method: "save.scroll_completion_plan",
            params: {
              ...base,
              target_effect_ids: targets,
              target_effect_groups: goals.map(acceptedIds),
              locked_mask: mask,
              max_depth: depth,
              max_solutions: count,
              preservation_threshold: threshold,
              ...(fixedPaint && baseline.paint ? { lock_default_painting: true } : {}),
            },
          });
          if (r && "job_id" in r && r.kind === "save.scroll_completion_plan") {
            if (r.state === "running" && r.cancellable) {
              const cancel = () => {
                void window.operations.cancel("save", r.job_id).catch(() => {});
              };
              if (signal.aborted) cancel();
              else signal.addEventListener("abort", cancel, { once: true });
            }
            if (r.result) return r.result;
          }
          return r;
        });
        signal.throwIfAborted();
        if (!isScrollRoutePlanResult(raw)) throw Error("INVALID_SCROLL_ROUTE_PLAN");
        if (raw.reason_code === "conflict_mask" || raw.reason_code === "conflict_group") collapse(false);
        setPlan(raw);
      }
    } catch (e) {
      if (request.current === controller) {
        report(signal.aborted ? "已取消搜索。" : errorText(e));
        collapse(false);
      }
    } finally {
      if (request.current === controller) {
        request.current = null;
        wait(false);
      }
    }
  }
  return (
    <>
      <section className="af-card">
        <div className="af-bar af-summary-bar">
          <div className="af-bar">
            <strong>
              {seed === undefined ? "我的绘卷" : localizeFormat("已选定战界绘卷 ID {seed}", {seed: String(seed)})}
            </strong>
            <span className="af-pill af-pill-gold">R{rarity}</span>
            <span className="af-pill">{localizeFormat("剩余 {count} 次", {count: root.attempts})}</span>
            <span className={`af-pill ${painted ? "" : "af-pill-green"}`}>{painted ? "已添画" : "未添画"}</span>
            {collapsed && (
              <>
                <span className="af-pill af-pill-blue">
                  ≤ S{depth} · {targets.map(names).join(" + ")}
                </span>
              </>
            )}
          </div>
          {collapsed && (
            <button className="af-btn-ghost" disabled={pending} onClick={reset}>
              展开修改条件 ▾
            </button>
          )}
        </div>
        {!collapsed && (
          <fieldset disabled={pending} className="af-config-split">
            <div className="af-config-left">
              <div className="af-target-section" ref={picker}
                onBlur={(e) => { if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) openPicker(false); }}
                onKeyDown={(e) => { if (e.key === "Escape" && pickerOpen) { e.preventDefault(); openPicker(false); } }}>
                <div className="af-target-head">
                  <label className="af-target-label" htmlFor="af-target-query">
                    <strong>想要的词条（{targets.length}/7）</strong>
                  </label>
                  {targets.length === 7 ? (
                    <span className="af-muted">已选满 7 项，移除一项后可继续添加。</span>
                  ) : (
                    <input
                      id="af-target-query"
                      type="search"
                      className="af-target-input"
                      value={targetQuery}
                      placeholder={localize("点这里添加想要的词条")}
                      aria-expanded={pickerOpen}
                      aria-controls="af-candidates"
                      onFocus={() => openPicker(true)}
                      onClick={() => openPicker(true)}
                      onChange={(e) => {setTargetQuery(e.target.value); openPicker(true);}}
                    />
                  )}
                </div>
                {pickerOpen && targets.length < 7 && (
                  <div className="af-target-list" id="af-candidates" role="group" aria-label="绘卷词条">
                    {filteredCandidates.map((c) => (
                      <ForecastChoice key={c.primaryId} {...c} variants={variants}
                        open={expanded === c.name} onOpen={(open) => expand(open ? c.name : undefined)}
                        onPick={(goal) => {
                          changeGoals([...goals, goal]);
                          setTargetQuery("");
                          expand(undefined);
                          openPicker(false);
                        }}>
                        {effect(c.primaryId, c.star)}
                      </ForecastChoice>
                    ))}
                    {!filteredCandidates.length && <div className="af-target-empty">没有匹配的绘卷词条</div>}
                  </div>
                )}
              </div>
              <div className="af-config-details">
                {targets.length > 0 && (
                  <div className="af-target-chips">
                    {goals.map((goal) => {
                      const { id } = goal;
                      return <button key={id} type="button"
                        className={"af-target-chip" + (conflictIds.has(id) ? " is-conflict" : "")}
                        aria-describedby={conflictIds.has(id) ? "af-plan-reason" : undefined}
                        onClick={() => changeGoals(goals.filter((x) => x !== goal))}>
                        {effect(id, undefined, targetDetail(goal, variants))} <span aria-hidden="true">×</span>
                      </button>;
                    })}
                  </div>
                )}
              {!painted && (
                <div
                  className="af-paint-panel"
                  data-linked={paintHover || fixedPaint || undefined}
                  onMouseEnter={() => setPaintHover(true)}
                  onMouseLeave={() => setPaintHover(false)}
                >
                  <div className="af-bar af-paint-info">
                    {baseline.loading && !baseline.paint ? (
                      <span className="af-muted">正在推演当前条件下的默认添画…</span>
                    ) : baseline.paint ? (
                      <>
                        <span className="af-pill af-pill-green">
                          ✎ {localizeFormat("保留当前词条，预计第 {step} 轮添画至 #{slot}", {step: baseline.paint.step, slot: baseline.paint.slot + 1})} ·{" "}
                          {effect(baseline.paint.effectId)}
                        </span>
                        <span className="af-muted af-paint-hint">中途换词条会改变添画结果</span>
                      </>
                    ) : (
                      <span className="af-muted">{baseline.reason ?? (needsRefill ? "剩余次数不足以触发添画，允许百夜香续次后可查看。" : root.slots.length === 7 ? "槽位已满，无法继续添画" : "当前步数和次数条件下未预测到添画")}</span>
                    )}
                  </div>
                  {(projection.paint || fixedPaint) && (
                    <div className="af-bar">
                      <span>未添画策略</span>
                      <button type="button" aria-pressed={!fixedPaint} onClick={() => fix(false)}>
                        允许动态添画
                      </button>
                      <button type="button" aria-pressed={fixedPaint} disabled={!baseline.paint} onClick={() => fix(true)}>
                        锁定此添画{projection.paint && "（" + names(projection.paint.effectId) + "）"}
                      </button>
                    </div>
                  )}
                </div>
              )}
              </div>
              {planReason && <div id="af-plan-reason" role="status"
                className={conflictMessage || attemptReason ? "af-red af-plan-reason" : "af-muted af-plan-reason"}>
                {planReason}
              </div>}
              <div className="af-bar af-params-bar">
                <label>
                  最大步数
                  <input
                    type="number"
                    min={1}
                    max={SCROLL_ROUTE_MAX_DEPTH}
                    value={depth}
                    onChange={(e) => {
                      const v = Math.min(SCROLL_ROUTE_MAX_DEPTH, Math.max(1, Math.trunc(+e.target.value) || 1));
                      setDepth(v);
                      setOffers(undefined);
                    }}
                  />
                </label>
                <label>
                  最多方案数
                  <select value={count} onChange={(e) => setCount(+e.target.value)}>
                    {[1, 2, 3, 4, 5].map((n) => (
                      <option key={n}>{n}</option>
                    ))}
                  </select>
                </label>
                <label>
                  通关不扣次数的概率（100 = 1%）
                  <input
                    type="number"
                    min={0}
                    max={10000}
                    value={threshold}
                    onChange={(e) => {reset(); setThreshold(Math.min(10000, Math.max(0, Math.trunc(+e.target.value) || 0)));}}
                  />
                </label>
                <label>
                  <input
                    type="checkbox"
                    checked={extra}
                    onChange={(e) => {
                      extend(e.target.checked);
                      setOffers(undefined);
                    }}
                  />
                  允许百夜香续次
                </label>
              </div>
              <div className="af-bar af-config-actions">
                <button type="button" disabled={!!attemptReason} title={attemptReason || undefined} onClick={() => run(true)}>
                  仅看下一轮候选
                </button>
                <button type="button" className="primary" disabled={!!planReason} aria-describedby={planReason ? "af-plan-reason" : undefined} title={planReason || undefined} onClick={() => run(false)}>
                  计算最短路径
                </button>
              </div>
            </div>

            <div className="af-config-right">
              <div className="af-slots-head">
                <strong>当前词条（勾选锁定不换）</strong>
                <span className="af-muted af-paint-hint">共 {root.slots.length} / 7 槽</span>
              </div>
              <div className="af-matrix-vertical">
                {slots.map((i) => {
                  const s = root.slots.find((x) => x.slot === i);
                  const isMp = s?.effect_id === 1;
                  return (
                    <label key={i} className={"af-matrix-row" + (s && (s.fixed || mask & (1 << i)) && conflictIds.has(s.effect_id) ? " is-conflict" : "")}
                      title={!s ? "空槽不能锁定" : s.fixed ? "固定词条不能替换" : undefined}>
                      <input
                        type="checkbox"
                        disabled={!s || s.fixed} aria-label={!s ? "空槽不能锁定" : s.fixed ? "固定词条不能替换" : "锁定" + names(s.effect_id)}
                        checked={!!s && (s.fixed || !!(mask & (1 << i)))}
                        onChange={() => {reset(); lock(mask ^ (1 << i));}}
                      />
                      <span className="af-slot-num">#{i + 1}</span>
                      {isMp && baseline.ft ? (
                        <span className="af-mp-label">
                          {effect(1, false)}
                          <span className="af-mp-grace">（{effect(baseline.ft.graceId)}）</span>
                          <span className="af-pill af-pill-gold">
                            S{baseline.ft.step} → R{baseline.ft.rarity}
                          </span>
                        </span>
                      ) : (
                        effect(s?.effect_id)
                      )}
                      {s?.fixed && <LockMark />}
                    </label>
                  );
                })}
                {!painted && projection.paint && (
                  <div className="af-matrix-row af-matrix-paint-preview"
                    data-linked={paintHover || fixedPaint || undefined}
                    onMouseEnter={() => setPaintHover(true)}
                    onMouseLeave={() => setPaintHover(false)}
                    title="预测的是交换后的位置，当前词条保持原样。">
                    {needsRefill && <span className="af-pill af-pill-red">需百夜香</span>}
                    <span className="af-pill af-pill-green">{localizeFormat("✎ 第 {step} 轮添画 → #{slot}", {
                      step: projection.paint.step, slot: projection.paint.slot + 1,
                    })}</span>
                    {effect(projection.paint.effectId)}
                    {fixedPaint && <LockMark />}
                  </div>
                )}
              </div>
            </div>
          </fieldset>
        )}
        {pending && <div role="status" className="af-bar">{collapsed ? "正在计算最短路径…" : "正在读取下一轮候选…"}<button onClick={() => request.current?.abort()}>取消搜索</button></div>}
        {problem && <Notice text={problem} />}
        {offers && (
          <div className="af-bar">
            S1{" "}
            {offers.length
              ? offers.map((o) => (
                  <span key={o.slot}>
                    #{o.slot + 1} {effect(o.effect_id, undefined, variants.get(o.effect_id))}
                  </span>
                ))
              : localize("本轮没有可替换的词条")}
          </div>
        )}
      </section>
      {plan &&
        (plan.solutions.some((s) => s.steps.length) ? (
          <Results plan={plan} variants={variants} rootSlots={root.slots} rarity={rarity} attempts={root.attempts} />
        ) : (
          <Notice
            text={[scrollRouteStatusText(plan.status), scrollRouteReasonText(plan.reason_code)]
              .map(localize)
              .join(" ")}
          />
        ))}
    </>
  );
}

// The search may project extra attempts to explore a longer route. Mark the
// first actual refill instead of guessing from the synthetic attempt count.
function firstRefill(steps: ScrollRouteStep[], attempts: number) {
  for (const step of steps) {
    if (attempts === 0) return step.step;
    if (!step.attempt_preserved) attempts--;
  }
  return undefined;
}

function Results({
  plan,
  variants,
  rootSlots,
  rarity,
  attempts,
}: {
  plan: ScrollRoutePlan;
  variants: ReadonlyMap<number, string>;
  rootSlots: readonly { slot: number; effect_id: number; fixed: boolean }[];
  rarity: number;
  attempts: number;
}) {
  const [choice, choose] = useState(0);
  const [focus, select] = useState(0);
  const [checks, check] = useState<Record<string, boolean>>({});
  const steps = plan.solutions[choice].steps;
  const current = steps[focus];
  const refill = firstRefill(steps, attempts);
  const page = Math.floor(focus / 10);
  const visible = steps.slice(page * 10, page * 10 + 10);
  const doneCount = steps.filter((s) => checks[choice + "-" + s.step]).length;
  const currentRarity = steps
    .slice(0, focus + 1)
    .reduce((r, s) => (s.finishing_success && s.finishing_new_rarity ? s.finishing_new_rarity : r), rarity);

  const shortName = (id?: number | null) => {
    if (!id) return "";
    const text = names(id).replace(/^通往/, "").replace(/的指引$/, "");
    return text.length > 5 ? text.slice(0, 5) : text;
  };

  const badges = (s: ScrollRouteStep, short = false) => (
    <>
      {s.finishing_success && (
        <span className="af-pill af-pill-gold">
          ✦
          {!short && (
            <>
              {" "}点睛 R{rarity}→R{s.finishing_new_rarity} {effect(s.finishing_grace_effect_id)}
            </>
          )}
        </span>
      )}
      {s.painting_effect_id && (
        <span className="af-pill af-pill-green">
          ✎{!short && <> 添画 {effect(s.painting_effect_id)}</>}
        </span>
      )}
      {s.attempt_preserved && !short && <span className="af-pill af-pill-blue">已保留次数</span>}
      {s.step === refill && <span className="af-pill af-pill-red">{short ? "香" : "百夜香"}</span>}
    </>
  );

  function events(s: ScrollRouteStep, i: number) {
    const row = s.result_effects.find((x) => x.slot === i);
    const grace = !!(row && s.finishing_grace_effect_id && row.effect_id === s.finishing_grace_effect_id);
    const paint = s.painting_slot === i;
    const swap = !!(s.action === "replace" && row && s.gained_effect_id && row.effect_id === s.gained_effect_id);
    const hl = swap ? "swap" : paint ? "paint" : grace ? "ft" : "";
    return { row, grace, paint, swap, hl };
  }

  return (
    <>
      <div className="af-plan-grid">
        {plan.solutions.map((sol, i) => {
          const swaps = sol.steps.filter((s) => s.action === "replace").length;
          const ftStep = sol.steps.find((s) => s.finishing_success);
          const paintStep = sol.steps.find((s) => s.painting_effect_id);
          const needsIncense = firstRefill(sol.steps, attempts) !== undefined;
          return (
            <button
              key={i}
              className="af-plan-card"
              aria-pressed={choice === i}
              onClick={() => {
                choose(i);
                select(0);
              }}
            >
              <div className="af-plan-head">
                <strong>方案 {i + 1}</strong>
                <span className="af-pill af-pill-blue">
                  {localizeFormat("共 {steps} 步 · 替换 {swaps} 次", {steps: sol.steps.length, swaps})}
                </span>
              </div>
              <div className="af-plan-tags">
                {ftStep && (
                  <span className="af-pill af-pill-gold">
                    S{ftStep.step} 点睛 → R{ftStep.finishing_new_rarity}
                  </span>
                )}
                {paintStep && (
                  <span className="af-pill af-pill-green">
                    S{paintStep.step} 添画：{names(paintStep.painting_effect_id!)}
                  </span>
                )}
                {needsIncense && <span className="af-pill af-pill-red">需百夜香</span>}
              </div>
            </button>
          );
        })}
      </div>

      <section className="af-card">
        <div className="af-section-head">
          <div className="af-bar">
            <strong>每一步的词条变化</strong>
            {steps.length > 10 && (
              <div className="af-pager">
                <button disabled={!page} onClick={() => select(0)}>
                  ‹
                </button>
                {[0, 10]
                  .filter((i) => i < steps.length)
                  .map((i) => (
                    <button key={i} aria-pressed={page === i / 10} onClick={() => select(i)}>
                      S{i + 1}–S{Math.min(steps.length, i + 10)}
                    </button>
                  ))}
                <button disabled={page === 1 || steps.length <= 10} onClick={() => select(10)}>
                  ›
                </button>
              </div>
            )}
          </div>
          <div className="af-legend">
            <span><i className="af-dot af-dot-gold" />点睛 / 强化</span>
            <span><i className="af-dot af-dot-green" />自动添画</span>
            <span><i className="af-dot af-dot-blue" />主动替换</span>
            <span><i className="af-dot af-dot-line" />保持不变</span>
          </div>
        </div>
        <div className="af-track">
          <table className="af-swimlane">
            <thead>
              <tr>
                <th className="af-col-start">起点槽位</th>
                {visible.map((s) => (
                  <th
                    key={s.step}
                    className={s === current ? "is-selected" : ""}
                    onClick={() => select(s.step - 1)}
                  >
                    <span>S{s.step}</span> {badges(s, true)}
                  </th>
                ))}
                <th className="af-col-end">最终成品</th>
              </tr>
            </thead>
            <tbody>
              {slots.map((i) => {
                const startRow = rootSlots.find((x) => x.slot === i);
                const last = events(steps.at(-1)!, i).row;
                return (
                  <tr key={i}>
                    <td className="af-cell-start" title={startRow ? names(startRow.effect_id) : ""}>
                      <span className="af-slot-num">#{i + 1}</span>
                      {startRow ? effect(startRow.effect_id) : <span className="af-muted">(空槽)</span>}
                    </td>
                    {visible.map((s) => {
                      const { row, grace, paint, swap } = events(s, i);
                      const emptyLine = !row && !paint && !grace;
                      return (
                        <td
                          key={s.step}
                          className={`af-rail-cell ${s === current ? "is-selected" : ""}`}
                          title={row ? `S${s.step} #${i + 1}: ${names(row.effect_id)}` : `S${s.step} #${i + 1}`}
                          onClick={() => select(s.step - 1)}
                        >
                          <span className={`af-rail-line ${emptyLine ? "is-empty" : ""}`} />
                          {swap && <span className="af-node af-node-swap">● {shortName(row?.effect_id)}</span>}
                          {!swap && paint && <span className="af-node af-node-paint">✎ {shortName(row?.effect_id)}</span>}
                          {!swap && !paint && grace && (
                            <span className="af-node af-node-ft">
                              ✦ 恩宠{s.finishing_new_rarity ? ` ↑R${s.finishing_new_rarity}` : ""}
                            </span>
                          )}
                        </td>
                      );
                    })}
                    <td className="af-cell-end" title={last ? names(last.effect_id) : ""}>
                      {last ? effect(last.effect_id, last.star, variants.get(last.effect_id)) : <span className="af-muted">(空槽)</span>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      <div className="af-split">
        <section className="af-card">
          <div className="af-section-head">
            <strong>逐轮操作清单</strong>
            <span className="af-pill">
              已完成 {doneCount} / {steps.length}
            </span>
          </div>
          <div className="af-step-list">
            {visible.map((s) => {
              const key = choice + "-" + s.step;
              const isDone = !!checks[key];
              return (
                <div key={key} className={`af-step ${isDone ? "is-done" : ""}`} data-active={s === current}>
                  <input
                    aria-label={"S" + s.step}
                    type="checkbox"
                    checked={isDone}
                    onChange={(e) => {
                      select(s.step - 1);
                      check({ ...checks, [key]: e.target.checked });
                    }}
                  />
                  <button
                    className="af-step-btn"
                    onClick={() => select(s.step - 1)}
                    title={[
                      "S" + s.step,
                      "counter " + s.counter_after,
                      s.replaced_effect_id && names(s.replaced_effect_id),
                      s.gained_effect_id && names(s.gained_effect_id),
                      s.painting_effect_id && names(s.painting_effect_id),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  >
                    <span className="af-step-num">S{s.step}</span>
                    {s.target_slot == null ? (
                      <span className="af-step-keep">保留当前词条</span>
                    ) : (
                      <span className="af-step-swap">
                        <span className="af-muted">换 #{s.target_slot + 1}</span>
                        {effect(s.replaced_effect_id)}
                        <span className="af-arrow">→</span>
                        <span className="af-gained">{effect(s.gained_effect_id, undefined, variants.get(s.gained_effect_id ?? 0))}</span>
                      </span>
                    )}
                    <span className="af-step-badges">{badges(s)}</span>
                  </button>
                </div>
              );
            })}
          </div>
        </section>
        <aside>
         <ItemCard title={<>S{current.step} 结算后 · 7 槽对照</>} rarity={currentRarity}>
          <section>
            {slots.map((i) => {
              const { row, grace, paint, swap, hl } = events(current, i);
              return (
                <div key={i} className={"effect-line" + (hl ? " is-changed" : "")} data-hl={hl || undefined}>
                  <span className="slot-mark">{i + 1}</span>
                  <div>
                    {row ? effect(row.effect_id, row.star, variants.get(row.effect_id)) : <span className="af-muted">(空槽)</span>}
                  </div>
                  <div className="af-slot-right">
                    {swap && <span className="af-delta af-delta-swap">替换</span>}
                    {paint && <span className="af-delta af-delta-paint">添画</span>}
                    {!swap && !paint && grace && (
                      <span className="af-delta af-delta-ft">
                        点睛{current.finishing_new_rarity ? ` ↑R${current.finishing_new_rarity}` : ""}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </section>
         </ItemCard>
        </aside>
      </div>
    </>
  );
}
