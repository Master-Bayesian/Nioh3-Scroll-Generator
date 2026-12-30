import React, {
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import type {
  CharacterEquipment,
  SaveInventory,
} from "../../packages/contracts/protected-responses";
import type { SoulCoreSearch } from "../../packages/contracts/soul-core";
import type { SoulCoreJob } from "../../packages/contracts/soul-core";
import { installedEffects } from "../tauri/pc30001-data";
import { Notice } from "./Notice";
import { facetsOf, itemCatalog } from "./equipment-facets";
import { maxStarMarkers } from "./pc3-equipment-edit";
import { localize, localizeFormat, localizeName, useUiLocale } from "./presentation";
import { scrollEffectName } from "./scroll-effect-labels";
import { saveObserver, saveSession } from "./save-workspace";
import { errorText } from "./public-errors";
import { readForecastEquipment, useForecastPicker, useForecastVisible } from "./forecast-session";
import { data } from "./model";
import { ItemCard, RarityMark } from "./ItemCard";
import { acceptedIds, effectVariants, ForecastChoice, targetDetail, type ForecastTarget } from "./ForecastTargets";
import "./soul-core-forecast.css";

const label = (id: number) =>
  scrollEffectName({ id, name: installedEffects.get(id)?.name ?? "未知词条" });
const title = (row: CharacterEquipment) => {
  const raw = itemCatalog[String(row.item_id)]?.[0] ?? localize("未知魂核");
  return localizeName(raw) ?? raw;
};
const effects = (row: CharacterEquipment) =>
  row.effects.filter((e) => e.effect_id > 0 && e.effect_id < 65535);
const heldStar = (e: CharacterEquipment["effects"][number]) =>
  e.index >= 2 && !!e.star && !!installedEffects.get(e.effect_id)?.star;
export function SoulCoreForecast() {
  const state = useSyncExternalStore(
    saveSession!.subscribe,
    saveSession!.getSnapshot,
  );
  const inv = state.inventory;
  return inv ? (
    <Browser
      key={JSON.stringify([inv.save_id, inv.source_sha256, inv.snapshot_id])}
      inv={inv}
      busy={!!state.busy}
    />
  ) : (
    <section className="af-card">
      <span role="status">{state.busy ? "正在读取存档…" : "请在上方选择目标存档。"}</span>
    </section>
  );
}
function Browser({ inv, busy }: { inv: SaveInventory; busy: boolean }) {
  useUiLocale();
  const visible = useForecastVisible();
  const [rows, setRows] = useState<CharacterEquipment[]>([]);
  const [star, filter] = useState(false);
  const [query, setQuery] = useState("");
  const [selected, select] = useState<number>();

  const [problem, report] = useState("");
  const [loading, wait] = useState(true);
  useEffect(() => {
    let live = true;
    wait(true);
    report("");
    (visible ? readForecastEquipment(inv) : Promise.resolve([]))
      .then((r) => {
        if (live && visible)
          setRows(
            r.filter((e) => facetsOf(e.item_id, e.type_class).major === "魂核"),
          );
      })
      .catch((e) => {
        if (live) report(errorText(e));
      })
      .finally(() => {
        if (live) wait(false);
      });
    return () => {
      live = false;
    };
  }, [inv, visible]);
  const list = useMemo(() => {
    const q = query.trim().toLowerCase();
    return rows
      .map((row) => ({
        row,
        name: title(row),
        stars: effects(row)
          .filter(heldStar)
          .map((e) => label(e.effect_id)),
      }))
      .filter(
        ({ name, stars }) =>
          (!star || stars.length > 0) &&
          (!q || [name, ...stars].some((s) => s.toLowerCase().includes(q))),
      );
  }, [rows, star, query]);
  const active = rows.find((row) => row.slot_index === selected) ?? rows[0];
  return (
    <div className="ef-layout sc-layout">
      <aside className="ef-sidebar af-card">
        <h2><span className="step" aria-hidden="true">1</span>我的魂核</h2>
        <input
          placeholder="查找魂核名称或星号词条"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className="af-bar">
          {["全部", "仅看带星号"].map((s, i) => (
            <button
              key={s}
              aria-pressed={star === !!i}
              onClick={() => filter(!!i)}
            >
              {s}
            </button>
          ))}
        </div>
        <div className="ef-list">
          {list.map(({ row, name, stars }) => (
            <button
              key={row.slot_index}
              className={"item-tile rarity-" + row.rarity}
              aria-pressed={active?.slot_index === row.slot_index}
              onClick={() => select(row.slot_index)}
            >
              <span className="ef-card-top">
                <strong title={name}>
                  {row.favorite ? "★ " : ""}{name}{row.locked ? " · 已锁" : ""}
                </strong>
                <span className="ef-card-lv">
                  Lv.{row.level}{row.plus ? "+" + row.plus : ""}
                </span>
                <RarityMark rarity={row.rarity} />
              </span>
              {stars.map((s, i) => (
                <span className="ef-card-bot" key={i}>
                  <span className="ef-card-stars" title={s}>★ {s}</span>
                </span>
              ))}
            </button>
          ))}
        </div>
      </aside>
      {active ? (
        <Planner key={active.slot_index} row={active} inv={inv} busy={busy} />
      ) : (
        <section className="af-card">
          <Notice
            text={
              problem || (loading ? "正在读取魂核…" : "没有符合条件的魂核。")
            }
          />
        </section>
      )}
    </div>
  );
}
const messages: Record<SoulCoreSearch["status"], string> = {
  preview: "选择目标后搜索最短路径。",
  found: "当前魂核已达成目标。",
  step_limit: "在指定步数内未找到路径。",
  state_limit: "已达到搜索上限，可调整保护槽位后重试。",
  unreachable: "当前保护设置下无法达成目标。",
  cancelled: "已取消搜索。",
  time_limit: "搜索达到时间上限，可调整条件后重试。",
};
function Planner({
  row,
  inv,
  busy,
}: {
  row: CharacterEquipment;
  inv: SaveInventory;
  busy: boolean;
}) {
  const visible = useForecastVisible();
  const [result, set] = useState<SoulCoreSearch>();
  const [depth, limit] = useState("10");
  const [cancelling, setCancelling] = useState(false);
  const [locked, lock] = useState(0);
  const [goals, pick] = useState<ForecastTarget[]>([]);
  const [expanded, expand] = useState<string>();
  const starLimit = maxStarMarkers(true, true, row.rarity);
  const full = starLimit > 0 && goals.length >= starLimit;
  const fullHint = starLimit === 1
    ? "这颗魂核只能选一个星号词条，移除后可更换。"
    : "已选满两项，移除一项后可更换目标。";
  const [query, search] = useState("");
  const [step, focus] = useState(0);
  const [checked, check] = useState<number[]>([]);
  const [pending, wait] = useState(false);
  const [problem, report] = useState("");
  const [progress, setProgress] = useState<{
    depth?: number;
    states?: number;
    elapsed_ms?: number;
    phase?: string;
  }>({});
  const startedAt = useRef(0);
  const request = useRef<AbortController | null>(null);
  const locale = useUiLocale();
  const { pickerOpen, openPicker, picker } = useForecastPicker();
  const options = useMemo(() => {
    const byName = new Map<string, number[]>();
    for (const id of new Set(result?.soul_core_pool ?? [])) {
      const n = label(id);
      const a = byName.get(n) ?? [];
      a.push(id);
      byName.set(n, a);
    }
    // Only the server pool supplies target IDs. Other catalog rows are for display only.
    if (result?.soul_core_pool) {
      const soulCoreScope = 1 << 4;
      for (const [id, effect] of installedEffects) {
        if (!effect.star || !((effect.scope ?? 0) & soulCoreScope)) continue;
        const name = label(id);
        if (!byName.has(name)) byName.set(name, []);
      }
    }
    return Array.from(byName, ([name, ids]) => ({ name, ids })).sort(
      (a, b) => Number(!a.ids.length) - Number(!b.ids.length) ||
        a.name.localeCompare(b.name, locale),
    );
  }, [result?.soul_core_pool, locale]);
  const variants = useMemo(
    () => effectVariants([...(result?.soul_core_pool ?? []), ...effects(row).filter(heldStar).map((e) => e.effect_id)],
      label, row.level, row.rarity),
    [result?.soul_core_pool, row, locale],
  );
  // A held star is one exact effect; name it the same way the picker does.
  const exactLabel = (id: number, star: boolean) =>
    [label(id), star && variants.get(id)].filter(Boolean).join(" · ");
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return options.filter((o) => o.name.toLowerCase().includes(q));
  }, [options, query]);
  const unavailableAt = filtered.findIndex((o) => !o.ids.length);
  const hasTargets = starLimit > 0 && options.some((o) => o.ids.length);
  const moves = result?.moves ?? [];
  const disabled = busy || pending;
  function reset() {
    focus(0);
    check([]);
    report("");
    if (result) set({ ...result, status: "preview", moves: [] });
  }
  async function run(preview: boolean) {
    request.current?.abort();
    const ctrl = new AbortController();
    request.current = ctrl;
    wait(true);
    setCancelling(false);
    startedAt.current = Date.now();
    setProgress({});
    reset();
    try {
      const reply = await saveObserver!.run(async () => {
        if (ctrl.signal.aborted) return null;
        const started = await window.operations.execute({
          method: "save.soul_core_search",
          params: {
            save_id: inv.save_id,
            source_sha256: inv.source_sha256,
            slot_index: row.slot_index,
            target_effect_ids: preview ? [] : goals.map((goal) => goal.id),
            target_effect_groups: preview
              ? []
              : goals.map(acceptedIds),
            replace_mask: preview ? 0 : (result?.editable_mask ?? 0) & ~locked,
            max_depth: Number(depth),
          },
        });
        if (started && "job_id" in started) {
          const job = started as SoulCoreJob;
          if (
            job.kind === "save.soul_core_search" &&
            job.state === "running" &&
            job.cancellable
          ) {
            const cancel = () => {
              void window.operations.cancel("save", job.job_id).catch(() => {});
            };
            if (ctrl.signal.aborted) cancel();
            else ctrl.signal.addEventListener("abort", cancel, { once: true });
          }
        }
        return started;
      });
      if (request.current !== ctrl) return;
      if (!reply || !("soul_core_pool" in reply))
        throw Error("INVALID_SOUL_CORE_RESULT");
      if (ctrl.signal.aborted) report("已取消搜索。");
      else set(reply as SoulCoreSearch);
    } catch (e) {
      if (request.current === ctrl)
        report(ctrl.signal.aborted ? "已取消搜索。" : errorText(e));
    } finally {
      if (request.current === ctrl) {
        request.current = null;
        wait(false);
      }
    }
  }
  useEffect(() => {
    if (visible && !result && !pending) void run(true);
    else if (!visible && request.current) {
      request.current.abort();
      request.current = null;
      wait(false);
    }
  }, [visible]);
  useEffect(
    () => () => {
      request.current?.abort();
      request.current = null;
    },
    [],
  );
  useEffect(() => {
    if (!pending) return;
    const timer = setInterval(() => {
      const p = (saveObserver!.getSnapshot().job?.progress ?? {}) as {
        depth?: number;
        states?: number;
        elapsed_ms?: number;
        phase?: string;
      };
      setProgress({
        ...p,
        elapsed_ms: p.elapsed_ms ?? Date.now() - startedAt.current,
      });
    }, 200);
    return () => clearInterval(timer);
  }, [pending]);
  const available = (result?.editable_mask ?? 0) & ~locked;
  const held = effects(row).filter((e) => !(available & (1 << e.index)));
  const usable = effects(row).length - held.length;
  const needed = goals
    .map(acceptedIds)
    .filter((ids) => !held.some((e) => heldStar(e) && ids.includes(e.effect_id)));
  const conflicts = (a: number, b: number) => {
    const x = installedEffects.get(a),
      y = installedEffects.get(b);
    const groups = data.editorIdentities as Record<string, { prefix: number }>;
    return !!(
      (groups[a]?.prefix && groups[a].prefix === groups[b]?.prefix) ||
      (x?.conflict_lo ?? 0) & (y?.conflict_lo ?? 0) ||
      (x?.conflict_hi ?? 0) & (y?.conflict_hi ?? 0)
    );
  };
  const candidates = needed.map((ids) =>
    ids.filter((a) => !held.some((e) => conflicts(a, e.effect_id))),
  );
  const badIds = new Set<number>();
  needed.forEach((ids, i) => {
    if (candidates[i].length) return;
    ids.forEach(id => badIds.add(id));
    held.filter(e => ids.some(id => conflicts(id, e.effect_id))).forEach(e => badIds.add(e.effect_id));
  });
  const pairConflict = candidates.length === 2 && candidates.every(ids => ids.length) &&
    candidates[0].every(a => candidates[1].every(b => conflicts(a, b)));
  if (pairConflict) goals.forEach(goal => badIds.add(goal.id));
  const blocked =
    !result || !goals.length
      ? ""
      : held.filter(heldStar).length + needed.length > starLimit
        ? "保护的星号词条已占满名额，请先取消保护或更换目标。"
        : needed.length > usable
          ? "可洗槽位不足，请取消部分保护。"
          : candidates.some((ids) => !ids.length)
            ? "目标与固定或已保护的词条互斥。"
            : pairConflict
              ? "这两个目标词条互斥，请更换其中一个。"
              : "";
  return (
    <div className="sc-work">
      <div className="sc-left">
        <form
          className="af-card sc-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (!disabled && result && goals.length && !blocked)
              void run(false);
          }}
        >
          <div className="af-bar">
            <h2><span className="step" aria-hidden="true">2</span>魂核词条规划</h2>
            <span className="af-muted">
              {result ? localizeFormat("可洗 {slots} 槽 · 最多 {limit} 颗星", { slots: usable, limit: starLimit }) : pending ? "正在核对可洗槽位" : "尚未读取槽位"}
            </span>
          </div>
          <div className="af-target-section" ref={picker}
            onBlur={(e) => { if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) openPicker(false); }}
            onKeyDown={(e) => { if (e.key === "Escape" && pickerOpen) { e.preventDefault(); openPicker(false); } }}>
            <div className="af-target-head">
              <label className="af-target-label" htmlFor="sc-target-query">{localizeFormat("目标星号词条（{count}/{limit}）", { count: goals.length, limit: starLimit })}</label>
              <input
                id="sc-target-query"
                type="search"
                className="af-target-input"
                placeholder="点这里添加想要的词条"
                value={query}
                disabled={!result || disabled || starLimit === 0}
                aria-expanded={pickerOpen}
                aria-controls="sc-candidates"
                onFocus={() => openPicker(true)}
                onClick={() => openPicker(true)}
                onChange={(e) => { search(e.target.value); openPicker(true); }}
                onKeyDown={(e) => { if (e.key === "Enter" && pickerOpen) e.preventDefault(); }}
              />
            </div>
            {pickerOpen && result && !disabled && (
              <div className="af-target-list sc-picker" id="sc-candidates" role="group" aria-label="魂核星号词条">
                {full && <div className="sc-picker-note">{fullHint}</div>}
                {filtered.map((o, i) => {
                  const selected = goals.some((goal) => o.ids.includes(goal.id));
                  return (
                    <React.Fragment key={o.name}>
                      {i === unavailableAt && (
                        <div className="sc-picker-note">以下词条现在洗不出来，可能受魂核种类、品级、解锁进度或固定词条限制。</div>
                      )}
                      <ForecastChoice {...o} primaryId={o.ids[0]} variants={variants}
                        disabled={selected || full || !o.ids.length}
                        open={expanded === o.name} onOpen={(open) => expand(open ? o.name : undefined)}
                        onPick={(goal) => {
                          reset();
                          pick([...goals, goal]);
                          search("");
                          expand(undefined);
                          openPicker(false);
                        }}
                      >
                        <span className={o.ids.length ? "sc-star" : undefined}>★ {o.name}</span>
                        {selected ? <small>已选</small> : !o.ids.length && <small>不可选</small>}
                      </ForecastChoice>
                    </React.Fragment>
                  );
                })}
                {!filtered.length && <div className="af-target-empty">没有匹配的魂核星号词条</div>}
              </div>
            )}
          </div>
          <div className="af-target-chips sc-chosen">
            {goals.map((goal, i) => (
              <button
                type="button"
                key={goal.id}
                className={"af-target-chip" + (badIds.has(goal.id) ? " is-conflict" : "")}
                disabled={disabled}
                onClick={() => {
                  reset();
                  pick(goals.filter((_, n) => n !== i));
                }}
              >
                <span className="sc-star">★ {[label(goal.id), targetDetail(goal, variants)].filter(Boolean).join(" · ")}</span> ×
              </button>
            ))}
          </div>
          {blocked && <Notice text={blocked} />}
          {!pending && !blocked && result && hasTargets && (busy || full || !goals.length) && (
            <div className="af-muted" role="status">
              {busy ? "存档正在读取，请稍候。" : full ? fullHint :
                goals.length === 0 ? "请先选择至少一个目标星号词条。" : ""}
            </div>
          )}
          {!pending && !result && (
            <button type="button" onClick={() => void run(true)}>
              重新预览
            </button>
          )}
          {result && !hasTargets && (
            <Notice text={starLimit ? "当前没有已解锁且适用的星号词条。" : "当前稀有度无法洗出星号词条，请选择稀有度 2 或更高的魂核。"} />
          )}
          {pending && (
            <p className="af-muted">
              {progress.phase === "shrine" ? "神社搜索" : "搜索中"} · 已查到第几步：{" "}
              {progress.depth ?? 0} · {progress.states ?? 0} 状态 ·{" "}
              {Math.floor((Date.now() - startedAt.current) / 1000)} 秒
            </p>
          )}
          {problem && <Notice text={problem} />}
          <div className="af-bar sc-actions">
            <label>
              最多找几步
              <input
                type="number"
                min={1}
                required
                max={20}
                value={depth}
                disabled={disabled}
                onChange={(e) => {
                  reset();
                  limit(e.target.value);
                }}
              />
            </label>
            <button
              className="primary"
              disabled={disabled || !goals.length || !result || !!blocked}
            >
              搜索最短路径
            </button>
            {pending && (
              <button
                type="button"
                onClick={() => {
                  setCancelling(true);
                  request.current?.abort();
                }}
              >
                {cancelling ? "正在取消…" : "取消搜索"}
              </button>
            )}
          </div>
        </form>
        <section className="af-card">
          <h2><span className="step" aria-hidden="true">3</span>最短路径</h2>
          {result && !pending && result.status !== "preview" && (
            <p className="af-muted">
              {moves.length
                ? `最短 ${moves.length} 步`
                : messages[result.status]}
              {result.states != null ? ` · ${result.states} 状态` : ""}
              {result.complete_depth != null
                ? ` · 已查完步数 ${result.complete_depth}`
                : ""}
              {result.elapsed_ms != null ? ` · ${result.elapsed_ms} 毫秒` : ""}
            </p>
          )}
          {moves.map((m, i) => (
            <div className="af-step" key={i} data-active={step === i + 1}>
              <input
                type="checkbox"
                aria-label={`S${i + 1}`}
                checked={checked.includes(i)}
                onChange={(e) => {
                  focus(i + 1);
                  check(
                    e.target.checked
                      ? [...checked, i]
                      : checked.filter((x) => x !== i),
                  );
                }}
              />
              <button className="af-step-btn" onClick={() => focus(i + 1)}>
                <b>S{i + 1}</b>
                <span className="af-pill">
                  #{m.slot + 1} ·{" "}
                  {m.choice === 0 ? "刷新候选" : `第 ${m.choice} 项`}
                </span>
                <span className="sc-text">
                  {m.choice === 0
                    ? "只刷新，不替换词条"
                    : <>{label(m.replaced_effect_id)} → <span className={m.star ? "sc-star" : undefined}>{m.star ? "★ " : ""}{exactLabel(m.effect_id, m.star)}</span></>}
                </span>
                {i === moves.length - 1 && (
                  <span className="af-pill af-pill-green">✦ 达成</span>
                )}
              </button>
            </div>
          ))}
        </section>
      </div>
      <aside>
       <ItemCard title={title(row)} rarity={row.rarity} facts={[["等级", row.level], ["+值", row.plus ?? 0]]}>
        <section>
        {moves.length > 0 && <div className="af-bar item-card-steps">
          {Array.from({ length: moves.length + 1 }, (_, i) => (
            <button key={i} aria-pressed={step === i} onClick={() => focus(i)}>
              {i ? "S" + i : "当前"}
            </button>
          ))}
        </div>}
        <h3>保护槽位（固定词条会立即标明）</h3>
        {effects(row).map((e) => {
          const bit = 1 << e.index;
          const fixed = !!result && !(result.editable_mask & bit);
          const m = moves
            .slice(0, step)
            .reverse()
            .find((x) => x.slot === e.index);
          const current = m?.effect_id ?? e.effect_id;
          const marked = m?.star ?? heldStar(e);
          return (
            <label
              className={"effect-line" + (moves[step - 1]?.slot === e.index ? " is-changed" : "") + (badIds.has(e.effect_id) ? " is-conflict" : "")}
              data-changed={moves[step - 1]?.slot === e.index}
              key={e.index}
            >
              <input
                type="checkbox"
                checked={fixed || !!(locked & bit)}
                disabled={fixed || disabled || !result}
                onChange={() => {
                  reset();
                  lock(locked ^ bit);
                }}
              />
              <span className="slot-mark">{e.index + 1}</span>
              <div><span className={marked ? "sc-star" : ""}>
                {marked ? "★ " : ""}
                {exactLabel(current, marked)}
              </span></div>
              <small>
                {fixed ? "受保护" : locked & bit ? "已锁定" : "可洗"}
              </small>
            </label>
          );
        })}
        </section>
       </ItemCard>
      </aside>
    </div>
  );
}
