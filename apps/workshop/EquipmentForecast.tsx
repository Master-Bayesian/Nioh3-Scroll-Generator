import React, { useEffect, useRef, useState } from "react";
import type {
  GraceCharacterEquipment,
  GraceSearch,
} from "../../packages/contracts/grace-seeker";
import { isGraceSearchResult } from "../../packages/contracts/grace-seeker";
import { localize, useUiLocale } from "./presentation";

import type { SaveInventory } from "../../packages/contracts/protected-responses";
import { installedEffects } from "../tauri/pc30001-data";
import { facetsOf, itemCatalog, setOf } from "./equipment-facets";
import { localizeName } from "./presentation";
import { errorText } from "./public-errors";
import { scrollEffectName } from "./scroll-effect-labels";
import { readForecastEquipment } from "./forecast-session";
import { saveObserver } from "./save-workspace";
import { useForecastVisible } from "./forecast-session";
import { ItemCard, RarityMark } from "./ItemCard";
import "./equipment-forecast.css";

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
  GRACE_STALE: "存档已更新，请重新读取存档。",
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
    error instanceof Error
      ? error.message
      : typeof error === "string"
        ? error
        : String(error);
  const match = message.match(
    /\b(GRACE_(?:STALE|DIFFICULTY|VERSION|ITEM|MENU|TARGET|MASK))\b/,
  );
  return match ? match[1] : null;
}

function failureMessage(error: unknown): string {
  const code = extractErrorCode(error);
  if (code) return localize(GRACE_ERRORS[code]);
  return localize("读取失败，请重新读取存档后再试。");
}

const SAMURAI_MELEE = ["刀", "双刀", "枪", "大太刀", "斧", "薙刀镰", "手甲", "盾矛"];
const NINJA_MELEE = ["忍刀", "忍双刀", "锁镰", "手甲钩", "手斧", "旋棍", "机关棍", "忍盾矛"];
const RANGED_TYPES = ["弓", "火枪", "大炮"];

const categories = [
  "全部",
  "近战",
  "远程",
  "头盔",
  "胸甲",
  "护手",
  "腿甲",
  "足具",
];
function category(row: GraceCharacterEquipment) {
  const { major, type } = facetsOf(row.item_id, row.type_class);
  if (major === "武器") return RANGED_TYPES.includes(type) ? 2 : 1;
  const armor = ["头部", "身体", "手臂", "腿部", "足部"].indexOf(type);
  return major === "防具" && armor >= 0 ? armor + 3 : 0;
}
function schoolOfRow(row: GraceCharacterEquipment): "" | "武士" | "忍者" {
  const { major, type, school } = facetsOf(row.item_id, row.type_class);
  if (major === "防具") return school === "武士" || school === "忍者" ? school : "";
  if (major === "武器") {
    if (SAMURAI_MELEE.includes(type)) return "武士";
    if (NINJA_MELEE.includes(type)) return "忍者";
  }
  return "";
}
function label(id: number) {
  const name = installedEffects.get(id)?.name;
  return name ? scrollEffectName({ id, name }) : localize("未知词条");
}
function describe(row: GraceCharacterEquipment) {
  const raw = itemCatalog[String(row.item_id)]?.[0] ?? String(row.item_id);
  const { type } = facetsOf(row.item_id, row.type_class);
  const grace = row.effects.find(
    (e) => installedEffects.get(e.effect_id)?.grace,
  );
  const stars = row.effects
    .filter((e) => e.star && !installedEffects.get(e.effect_id)?.grace && e.effect_id > 0 && e.effect_id < 0xffff)
    .map((e) => label(e.effect_id));
  return {
    row,
    kind: category(row),
    subType: type,
    school: schoolOfRow(row),
    title: localizeName(raw) ?? raw,
    grace: grace ? label(grace.effect_id) : "—",
    stars,
  };
}
type Props = { inv: SaveInventory; busy: boolean };
export function Equipment({ inv, busy }: Props) {
  const visible = useForecastVisible();
  useUiLocale();
  const [rows, setRows] = useState<GraceCharacterEquipment[]>([]);
  const [selected, pick] = useState<number>();
  const [school, setSchool] = useState<"" | "武士" | "忍者">("");
  const [kind, filter] = useState(0);
  const [subType, setSubType] = useState("");
  const [query, search] = useState("");
  const [loading, setLoading] = useState(true);
  const [problem, report] = useState("");
  const { save_id, source_sha256 } = inv;
  useEffect(() => {
    if (!visible) return;
    let current = true;
    setLoading(true);
    report("");
    readForecastEquipment(inv)
      .then((equipment) => {
        if (!current) return;
        setRows(
          (equipment as GraceCharacterEquipment[]).filter(
            (e) =>
              e.grace_candidate === true &&
              setOf(e.item_id) == null &&
              category(e) > 0,
          ),
        );
      })
      .catch((e) => {
        if (current) report(errorText(e));
      })
      .finally(() => {
        if (current) setLoading(false);
      });
    return () => {
      current = false;
    };
  }, [inv, save_id, source_sha256, visible]);
  const needle = query.trim().toLowerCase();
  const weaponSubTypes =
    kind === 1
      ? school === "武士"
        ? SAMURAI_MELEE
        : school === "忍者"
          ? NINJA_MELEE
          : []
      : kind === 2 && school !== ""
        ? RANGED_TYPES
        : [];
  const describedRows = React.useMemo(() => rows.map(describe), [rows]);
  const items = React.useMemo(() => describedRows
    .filter(
      (i) =>
        (!school || !i.school || i.school === school) &&
        (!kind || i.kind === kind) &&
        (!subType || i.subType === subType) &&
        [i.title, i.grace, i.subType].some((t) => t.toLowerCase().includes(needle)),
    ), [describedRows, school, kind, subType, needle]);
  const active = (selected === undefined ? undefined : describedRows.find((i) => i.row.slot_index === selected)) ?? describedRows[0];
  return (
    <div className="ef-layout">
      <aside className="af-card ef-sidebar">
        <h2><span className="step" aria-hidden="true">1</span>选装备</h2>
        <input
          type="search"
          placeholder="查找装备名称或当前恩宠"
          value={query}
          onChange={(e) => search(e.target.value)}
        />
        <small>已自动过滤套装装备，仅显示可洗恩宠的武器与防具</small>
        <div className="ef-school-tabs" role="group" aria-label="流派筛选">
          {(["", "武士", "忍者"] as const).map((s) => (
            <button
              key={s || "all"}
              type="button"
              aria-pressed={school === s}
              onClick={() => {
                setSchool(s);
                setSubType("");
              }}
            >
              {s || "全部"}
            </button>
          ))}
        </div>
        <div className="ef-browser">
          <nav>
            {categories.map((c, i) => (
              <button
                key={c}
                aria-pressed={kind === i}
                onClick={() => {
                  filter(i);
                  setSubType("");
                }}
              >
                {c}
              </button>
            ))}
          </nav>
          <div className="ef-list-wrap">
            {weaponSubTypes.length > 0 && (
              <div className="ef-subtypes">
                <button
                  type="button"
                  aria-pressed={!subType}
                  onClick={() => setSubType("")}
                >
                  全部
                </button>
                {weaponSubTypes.map((wt) => (
                  <button
                    key={wt}
                    type="button"
                    aria-pressed={subType === wt}
                    onClick={() => setSubType(wt)}
                  >
                    {wt}
                  </button>
                ))}
              </div>
            )}
            <div className="ef-list">
              {items.map(({ row, title, grace, kind: k, subType: st, stars }) => (
                <button
                  key={row.slot_index}
                  className={"item-tile rarity-" + row.rarity}
                  aria-pressed={row === active?.row}
                  disabled={busy || loading}
                  onClick={() => pick(row.slot_index)}
                >
                  <span className="ef-card-top">
                    <small>{st || categories[k]}</small>
                    <strong title={title}>{title}</strong>
                    <span className="ef-card-lv">
                      Lv.{row.level}
                      {row.plus ? "+" + row.plus : ""}
                    </span>
                    <RarityMark rarity={row.rarity} />
                  </span>
                  <span className="ef-card-bot">
                    <span className="ef-card-stars" title={stars.join(" · ")}>
                      {stars.length > 0 ? `★ ${stars.join(" · ")}` : ""}
                    </span>
                    <b className="ef-gold" title={grace}>{grace.replace(/的恩宠$/, "")}</b>
                  </span>
                </button>
              ))}
            </div>
          </div>
        </div>
      </aside>
      {active ? (
        <Forecast
          key={active.row.slot_index}
          row={active.row}
          title={active.title}
          inv={inv}
          busy={busy}
        />
      ) : (
        <section className="af-card" role="status">
          {problem ||
            (loading
              ? "正在读取…"
              : rows.length
                ? "没有匹配的装备。"
                : "没有可预测的装备。")}
        </section>
      )}
    </div>
  );
}
const shortGrace = (id?: number) => (id ? label(id).replace(/的恩宠$/, "") : "—");
function Forecast({
  row,
  title,
  inv,
  busy,
}: Props & { row: GraceCharacterEquipment; title: string }) {
  const visible = useForecastVisible();
  const { save_id: saveId, source_sha256: digest } = inv;
  const [step, select] = useState(-1); // -1 = current state, 0..N-1 = after S(step+1)
  const [done, check] = useState<number[]>([]);
  const mountedRef = useRef(true);
  const epochRef = useRef(0);
  const identity = [saveId, digest, row.slot_index].join(":");
  const identityRef = useRef(identity);
  identityRef.current = identity;
  type Invocation = {
    epoch: number;
    identity: string;
    jobId: string | null;
    cancelled: boolean;
  };
  const active = useRef<Invocation | null>(null);
  const [result, setResult] = useState<GraceSearch | null>(null);
  const [mask, setMask] = useState(0);
  const [target, setTarget] = useState(0);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const editableMask = result?.editable_mask ?? 0;

  function invalidateActiveRequest() {
    epochRef.current += 1;
    const request = active.current;
    active.current = null;
    if (!request) return;
    request.cancelled = true;
    if (
      request.jobId &&
      saveObserver?.getSnapshot().job?.job_id === request.jobId
    ) {
      void saveObserver.cancel();
    }
  }

  function cancelOwnedJob() {
    invalidateActiveRequest();
    setPending(false);
    setError(localize(OUTCOMES.cancelled));
    setResult(
      (previous) => previous && { ...previous, moves: [], status: "cancelled" },
    );
  }

  useEffect(() => {
    if (!visible) {
      invalidateActiveRequest();
      setPending(false);
      return;
    }
    mountedRef.current = true;
    if (!result) void load(0);
    return () => {
      mountedRef.current = false;
      invalidateActiveRequest();
    };
  }, [visible]);
  function resetRoute() {
    select(-1);
    check([]);
    setError("");
    if (result) setResult({ ...result, moves: [], status: "preview" });
  }
  function changeTarget(value: number) {
    invalidateActiveRequest();
    setPending(false);
    setTarget(value);
    setResult((previous) => previous && { ...previous, moves: [], status: "preview" });
    select(-1);
    check([]);
    setError("");
  }

  async function load(goal: number) {
    if (!saveObserver || pending) return;
    select(-1);
    check([]);
    const epoch = ++epochRef.current;
    const requestIdentity = identity;
    const invocation: Invocation = {
      epoch,
      identity: requestIdentity,
      jobId: null,
      cancelled: false,
    };
    active.current = invocation;
    setPending(true);
    setError("");
    try {
      const response = await saveObserver.run(async () => {
        if (
          invocation.cancelled ||
          epochRef.current !== invocation.epoch ||
          identityRef.current !== invocation.identity
        )
          return null;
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
          if (
            invocation.cancelled &&
            reply.state === "running" &&
            reply.cancellable
          ) {
            return window.operations.cancel("save", reply.job_id);
          }
        }
        return reply;
      });
      if (
        !mountedRef.current ||
        epoch !== epochRef.current ||
        identityRef.current !== requestIdentity
      ) {
        return;
      }
      if (!isGraceSearchResult(response)) {
        throw new Error("INVALID_GRACE_RESULT");
      }
      setResult(response);
      if (!goal) {
        setTarget(response.sequence[1] ?? response.targets[0] ?? 0);
      } else if (response.moves.length > 0) {
        select(0);
      }
    } catch (reason) {
      if (
        !mountedRef.current ||
        epoch !== epochRef.current ||
        identityRef.current !== requestIdentity
      ) {
        return;
      }
      if (extractErrorCode(reason) === "GRACE_STALE") {
        setResult(null);
      }
      setError(failureMessage(reason));
    } finally {
      if (
        mountedRef.current &&
        epoch === epochRef.current &&
        identityRef.current === requestIdentity
      ) {
        active.current = null;
        setPending(false);
      }
    }
  }

  const current = result?.sequence[0];
  const start = result?.cycle_start ?? -1;
  const effects = row.effects.filter(
    (e) => e.effect_id > 0 && e.effect_id < 0xffff,
  );
  const paddingCount = effects.filter((e) => e.index !== result?.grace_slot && !!(editableMask & mask & (1 << e.index))).length;
  const path = result?.moves ?? [];
  const statusText = busy ? "存档正在读取，请稍候。" : pending
    ? localize(result ? "正在搜索…" : "正在读取…")
    : error ||
      (result && !target && result.status === "preview" ? "请选择目标恩宠。" : result && OUTCOMES[result.status]
        ? localize(OUTCOMES[result.status])
        : "");

  const valid = result && start >= 0;
  const move = step >= 0 ? path[step] : undefined;
  const leadIn = result && start > 0 ? result.sequence.slice(0, start) : [];
  const loopNodes = result && start >= 0 ? result.sequence.slice(start) : [];

  function stateAt(slot: number, count: number) {
    let id =
      slot === result?.grace_slot
        ? current
        : effects.find((e) => e.index === slot)?.effect_id;
    for (const m of path.slice(0, count)) if (m.slot === slot) id = m.effect;
    return id ? (slot === result?.grace_slot ? shortGrace(id) : label(id)) : "—";
  }

  return (
    <div className="ef-right-split">
      <div className="ef-main">
        {/* Top: Target + Rho-shaped Grace Loop */}
        <section className="af-card ef-card-stack">
          <h2><span className="step" aria-hidden="true">2</span>选目标恩宠</h2>
          <div className="ef-target-row">
            <span className="ef-pill ef-pill-blue" title={current ? label(current) : ""}>
              当前：{shortGrace(current)}
            </span>
            <span className="ef-arrow">→</span>
            <select
              aria-label="目标恩宠"
              className="ef-target-select"
              value={target}
              disabled={!valid || pending}
              onChange={(e) => {
                changeTarget(Number(e.target.value));
              }}
            >
              {result?.targets.map((id) => (
                <option key={id} value={id}>
                  {label(id)}
                </option>
              ))}
            </select>
            {pending ? (
              <button onClick={cancelOwnedJob}>取消</button>
            ) : !result ? (
              <button disabled={busy} onClick={() => void load(0)}>
                重试
              </button>
            ) : (
              <button
                className="primary"
                disabled={busy || !valid || !target || (!paddingCount && !result.sequence.includes(target))}
                onClick={() => void load(target)}
              >
                搜索最短路径
              </button>
            )}
          </div>

          {valid && (
            <div className="ef-rho">
              {leadIn.length > 0 && (
                <div className="ef-rho-lead">
                  <span className="ef-rho-tag">入口</span>
                  {leadIn.map((id, i) => (
                    <React.Fragment key={i}>
                      {i > 0 && <span className="ef-arrow">→</span>}
                      <button
                        type="button"
                        disabled={pending || busy}
                        className={`ef-node ${id === target ? "is-target" : i === 0 ? "is-current" : ""}`}
                        title={label(id)}
                        onClick={() => {
                          changeTarget(id);
                        }}
                      >
                        {shortGrace(id)}
                      </button>
                    </React.Fragment>
                  ))}
                  <span className="ef-arrow">→</span>
                </div>
              )}
              <div className="ef-rho-loop">
                <span className="ef-rho-tag ef-rho-tag-loop">↻ 循环周期 {loopNodes.length}</span>
                {loopNodes.map((id, i) => (
                  <React.Fragment key={i}>
                    {i > 0 && <span className="ef-arrow">→</span>}
                    <button
                      type="button"
                      disabled={pending || busy}
                        className={`ef-node ${id === target ? "is-target" : start === 0 && i === 0 ? "is-current" : ""}`}
                      title={label(id)}
                      onClick={() => {
                        changeTarget(id);
                      }}
                    >
                      {shortGrace(id)}
                    </button>
                  </React.Fragment>
                ))}
                <span className="ef-rho-return">↩ 回到 {shortGrace(loopNodes[0])}</span>
              </div>
            </div>
          )}

          {statusText && (
            <div className="ef-status" role="status">
              {statusText}
            </div>
          )}
        </section>

        <section className="af-card ef-card-stack">
          <div className="ef-head-row">
            <h2>
              <span className="step" aria-hidden="true">3</span>最短路径{path.length > 0 ? ` · ${done.length} / ${path.length}` : ""}
            </h2>
            {path.length > 0 && (
              <span className="ef-hint">点击步骤查看装备变化</span>
            )}
          </div>
          {!path.length ? (
            <div className="ef-empty">
              {result?.status === "found"
                ? "当前已是目标恩宠，无需加工。"
                : "选择目标恩宠（或在右侧勾选保护词条）后点击搜索。"}
            </div>
          ) : (
            <div className="ef-steps">
              {path.map((m, i) => {
                const isGrace = m.slot === result?.grace_slot;
                const isLast = i === path.length - 1;
                const isDone = done.includes(i);
                const fromName = stateAt(m.slot, i);
                const toName = isGrace ? shortGrace(m.effect) : label(m.effect);
                return (
                  <div
                    key={i}
                    className={`ef-step ${isGrace ? "is-grace" : "is-pad"} ${step === i ? "is-active" : ""} ${isDone ? "is-done" : ""}`}
                  >
                    <button
                      type="button"
                      className="ef-step-btn"
                      aria-pressed={step === i}
                      onClick={() => select(i)}
                    >
                      <span className="ef-step-num">{i + 1}</span>
                      <span className="ef-step-info">
                        <span className="ef-step-meta">
                          <strong>{isGrace ? "洗恩宠" : `垫刀 · 槽位 #${m.slot + 1}`}</strong>
                          {isGrace && isLast ? (
                            <span className="ef-gold">目标达成</span>
                          ) : !isGrace && m.next > 0 ? (
                            <span>下次恩宠 · {shortGrace(m.next)}</span>
                          ) : null}
                        </span>
                        <span className="ef-step-text">
                          <span>{fromName}</span>
                          <strong><span className="ef-arrow">→</span>{toName}</strong>
                        </span>
                      </span>
                    </button>
                    <label className="ef-step-check">
                      <input
                        type="checkbox"
                        aria-label={"完成 S" + (i + 1)}
                        checked={isDone}
                        onChange={(e) => {
                          select(i);
                          check(
                            e.target.checked
                              ? [...done, i]
                              : done.filter((n) => n !== i),
                          );
                        }}
                      />
                      {isDone ? "已完成" : "完成"}
                    </label>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>

      {/* Single unified right-side equipment card (Current | S1 | S2 ...) */}
      <aside className="ef-equip-card">
       <ItemCard title={title} rarity={row.rarity} facts={[["等级", row.level], ["+值", row.plus ?? 0]]}>
        <section>
        <h3>{step < 0 ? "当前词条（勾选保护）" : `S${step + 1} 后装备`}</h3>
        <div className="ef-head-row">
          {step < 0 && valid && <div className="ef-step-tabs"><button type="button" disabled={pending} onClick={() => {resetRoute();setMask(editableMask);}}>全部允许</button><button type="button" disabled={pending} onClick={() => {resetRoute();setMask(0);}}>全部保护</button></div>}
          {path.length > 0 && (
            <div className="ef-step-tabs">
              <button type="button" disabled={pending} aria-pressed={step < 0} onClick={() => select(-1)}>
                当前
              </button>
              {path.map((_, i) => (
                <button key={i} type="button" disabled={pending} aria-pressed={step === i} onClick={() => select(i)}>
                  S{i + 1}
                </button>
              ))}
            </div>
          )}
        </div>
        {result && (
          <div className="ef-affix-list">
            {step < 0 && <p className="ef-hint" role="status">允许垫刀 {paddingCount} 个槽位{!paddingCount && (result.sequence.includes(target) ? " · 仅连续加工恩宠" : " · 目标不在循环链上，请先解除至少一项保护")}</p>}
            {effects
              .filter((e) => e.index !== result.grace_slot)
              .map(({ index }) => {
                const bit = 1 << index;
                const editable = !!(result.editable_mask & bit);
                const changed = step >= 0 && move?.slot === index;
                const at = step < 0 ? 0 : step + 1;
                return (
                  <label
                    key={index}
                    className={`effect-line ${changed ? "is-changed" : ""}`}
                  >
                    {step < 0 && (
                      <input
                        type="checkbox"
                        disabled={!editable || pending || !valid}
                        checked={!(mask & bit)}
                        onChange={() => {
                          setMask(mask ^ bit);
                          resetRoute();
                        }}
                      />
                    )}
                    <span className="slot-mark">{index + 1}</span>
                    <div><span>{stateAt(index, at)}</span></div>
                    {changed ? (
                      <span className="ef-badge-pad">垫刀</span>
                    ) : step < 0 && !editable ? (
                      <span className="ef-hint">固定</span>
                    ) : null}
                  </label>
                );
              })}
            <div
              className={`effect-line grace-line ${step >= 0 && move?.slot === result.grace_slot ? "is-changed" : ""}`}
            >
              <span className="slot-mark">✦</span>
              <div><span>{stateAt(result.grace_slot, step < 0 ? 0 : step + 1)}</span></div>
              {step >= 0 && move?.slot === result.grace_slot && (
                <span className="ef-badge-grace">洗恩宠</span>
              )}
            </div>
          </div>
        )}
        </section>
       </ItemCard>
      </aside>
    </div>
  );
}
