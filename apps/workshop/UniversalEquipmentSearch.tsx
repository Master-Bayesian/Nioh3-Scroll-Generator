import { journeyLabel } from "./journey";
import React, { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { pc30001 } from "../tauri/pc30001-data";
import { affixQueryVersion } from "./desktop-bridge";
import { currentLocale, localize, localizeFormat, useUiLocale } from "./presentation";
import { ADD_CATALOG, localizedAddSets, nameLabel } from "./equipment-facets";
import { EffectPicker, EMPTY_EFFECT, pickerScope, pickerLabel } from "./EffectPicker";
import { DropMode } from "./DropMode";
import { saveObserver, saveSession } from "./save-workspace";
import { errorText, publicError } from "./public-errors";
import { SavePicker } from "./CartActions";
import { data } from "./model";
import { plainGameText } from "./game-text";
import {
  decodeAffix,
  groups,
  liveAllowed,
  sameFields,
  type Adoption,
  type AffixQuery,
  type AffixPage,
  type AffixRow,
  type AffixHit,
} from "../../packages/contracts/equipment-affix";
import taxonomy from "../../packages/contracts/equipment-taxonomy.json";
import "./universal-equipment-search.css";

export type WantedRows = {id: number}[];
type Props = {
  target: "save" | "live";
  locked: boolean;
  difficulty?: number;
  hasPageRefresh?: boolean;
  refreshEpoch?: number;
  onAdopt: (a: Adoption, rows: WantedRows) => void;
  children: React.ReactNode;
};
type Owner = { epoch: number; jobId?: string; cancelled: boolean };
type Phase =
  "draft" | "starting" | "running" | "cancelling" | "results" | "validating" | "cancelled" | "blocked" | "failed";
const names = new Map(data.editorEffects.map((e) => [Number(e.id), plainGameText(e.name)]));
const roster = new Map(ADD_CATALOG.map((row) => [row.id, row]));
const empty = () => null;
const subscribe = () => () => {};
const majors = { weapon: "武器", armor: "防具", accessory: "饰品", core: "魂核" };
function stop(owner: Owner | null) {
  if (!owner || owner.cancelled) return;
  owner.cancelled = true;
  if (owner.jobId && saveObserver?.getSnapshot().job?.job_id === owner.jobId) void saveObserver.cancel();
}
function formatHit(h: AffixHit) {
  return h.slots
    .filter((s) => s.effect_id !== EMPTY_EFFECT)
    .map((s) => (
      <span key={s.index}>
        {s.star ? "✦ " : ""}
        {nameLabel(names.get(s.effect_id) ?? localize("未识别词条"))} {s.value} <small>({s.roll})</small>
      </span>
    ));
}
export function wantedLabel(ids: readonly number[], rows: WantedRows | null, effects: readonly {effect_id:number}[] = []) {
  const label = ({id}:{id:number}) => names.get(id) ?? "未识别词条";
  // Without the original scope, show exact IDs instead of renumbering selected siblings.
  const exactIds = rows === null;
  const scope = pickerScope(rows ?? [],label,currentLocale());
  return ids.map(id => (effects.some(e => e.effect_id === id) ? "✓ " : "") +
    pickerLabel({id},label,scope,exactIds).text).join(" " + localize("或者") + " ");
}
export function UniversalEquipmentSearch({ target, locked, difficulty, hasPageRefresh = false, refreshEpoch = 0, onAdopt, children }: Props) {
  const locale = useUiLocale();
  const sets = useMemo(localizedAddSets, [locale]);
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState({
    major: "weapon" as AffixQuery["major"],
    subtype: 0,
    school: 0,
    set: 0,
    level: pc30001 ? "200" : "180",
    plus: "0",
    rarity: 4,
    difficulty: difficulty ?? 0,
    mask: 1 as 1 | 2 | 4,
    hell: false,
    setPlus: "any" as AffixQuery["set_plus"],
    want: [] as number[][],
    grace: 0,
  });
  const [phase, setPhase] = useState<Phase>("draft");
  const [catalog, setCatalog] = useState<AffixPage | null>(null);
  const [result, setResult] = useState<AffixPage | null>(null);
  const [rows, setRows] = useState<AffixRow[]>([]);
  const [message, setMessage] = useState("");
  const [or, setOr] = useState(false);
  const [alternatives, setAlternatives] = useState(false);
  const [automatic, setAutomatic] = useState(false);
  const [progress, setProgress] = useState(0);
  const panel = useRef<HTMLElement>(null);
  const scroll = useRef(0);
  const autoPasses = useRef(0);
  const owned = useRef<Owner | null>(null);
  const epoch = useRef(0);
  const state = useSyncExternalStore(
    saveSession?.subscribe ?? subscribe,
    saveSession?.getSnapshot ?? empty,
    empty,
  );
  const inventory = state?.inventory as
    (NonNullable<typeof state>["inventory"] & { context_digest?: string; highest_played?: number }) | null;
  const ng =
    draft.difficulty || difficulty || inventory?.highest_played || state?.selected?.summary?.playthrough || 3;
  const source = JSON.stringify([
    ng, pc30001,
    state?.selected?.save_id,
    inventory?.snapshot_id,
    inventory?.source_sha256,
    inventory?.context_digest,
    target,
    refreshEpoch,
  ]);
  const available =
    !!inventory?.context_digest &&
    inventory.save_id === state?.selected?.save_id &&
    !state?.busy &&
    !state?.uncertainOperationId &&
    !state?.plan;
  const active = open && !locked;
  const running = ["starting", "running", "cancelling", "validating"].includes(phase);
  function detach() {
    ++epoch.current;
    stop(owned.current);
    owned.current = null;
  }
  function invalidate() {
    detach();
    scroll.current = 0;
    autoPasses.current = 0;
    setRows([]);
    setResult(null);
    setMessage("");
    setProgress(0);
    setPhase("draft");
  }
  useLayoutEffect(() => {
    invalidate();
    if (total) setRetained(displayRows);
    setCatalog(null);
    return detach;
  }, [source]);
  useLayoutEffect(() => {
    if (active && panel.current) panel.current.scrollTop = scroll.current;
    if (!active) {
      detach();
      setAutomatic(false);
      setPhase(result ? result.termination === "blocked" ? "blocked" : "results" : "draft");
    }
  }, [active]);
  useEffect(
    () =>
      saveObserver?.subscribe(() => {
        const job = saveObserver?.getSnapshot().job;
        if (!job || job.job_id !== owned.current?.jobId) return;
        const n = (job.progress as { scanned?: number } | null)?.scanned;
        if (typeof n === "number") setProgress(n);
      }),
    [],
  );
  function update(change: Partial<typeof draft>, reset = true) {
    invalidate();
    if (reset) setCatalog(null);
    const hasWanted = (change.want ?? draft.want).length > 0 || !!(change.grace ?? draft.grace);
    if (reset && hasWanted) setRetained(displayRows);
    else if (!hasWanted && retained.length) setRetained([]);
    setDraft((prev) => ({ ...prev, ...change }));
  }
  const valid =
    /^\d+$/.test(draft.level) &&
    Number(draft.level) > 0 &&
    Number(draft.level) <= (pc30001 ? 200 : 180) &&
    /^\d+$/.test(draft.plus) &&
    Number(draft.plus) <= (pc30001 ? (draft.rarity < 3 ? 0 : 120) : 65535);
  const total = draft.want.length + Number(!!draft.grace);
  const canSearch = valid && available && !running && total <= 7 && (total > 0 || draft.setPlus !== "any");
  const choices = useMemo(() => new Map(catalog?.choices), [catalog]);
  const scopeRows = useMemo(() => Array.from(choices.keys()).filter(id => names.has(id)).map(id => ({id})), [choices]);
  const label = ({ id }: { id: number }) => names.get(id) ?? "未识别词条";
  // Retain IDs only. Availability belongs to the active catalog, labels to the current locale.
  const [retained, setRetained] = useState<WantedRows>([]);
  const displayRows = useMemo(() => {
    const rows = !scopeRows.length ? retained : !retained.length ? scopeRows
      : [...scopeRows, ...retained.filter(row => !choices.has(row.id))];
    return draft.grace && !rows.some(row => row.id === draft.grace) ? [...rows, {id: draft.grace}] : rows;
  }, [scopeRows, retained, choices, draft.grace]);
  const scope = useMemo(() => pickerScope(displayRows, label, locale), [displayRows, locale]);
  const describe = (id:number) => pickerLabel({id},label,scope,false).text;
  async function submit(action: AffixQuery["action"], cursor?: string, pick?: AffixHit, auto = false) {
    if (!inventory?.context_digest || !available || !active || !valid || owned.current || !saveObserver) return;
    if (
      (cursor || pick) &&
      (!result ||
        result.query.source_sha256 !== inventory.source_sha256 ||
        result.query.snapshot_id !== inventory.snapshot_id)
    )
      return;
    const ticket = epoch.current;
    const ready = () => epoch.current === ticket && !owned.current && saveSession?.getSnapshot().inventory === inventory &&
      saveSession.getSnapshot().selected?.save_id === inventory.save_id && !saveSession.getSnapshot().busy &&
      !saveSession.getSnapshot().plan && !saveSession.getSnapshot().uncertainOperationId;
    if (!auto && !pick && saveObserver.getSnapshot().phase === "interrupted") {
      await saveObserver.readyForRead(ready);
      if (!ready()) return;
    }
    if (!saveObserver.canStart()) {
      setAutomatic(false);
      setMessage(publicError("AFFIX_BUSY"));
      return;
    }
    if (!auto) autoPasses.current = 0;
    else autoPasses.current++;
    const owner: Owner = { epoch: ++epoch.current, cancelled: false };
    owned.current = owner;
    const query: AffixQuery = {
      save_id: inventory.save_id,
      snapshot_id: inventory.snapshot_id,
      source_sha256: inventory.source_sha256,
      context_digest: inventory.context_digest,
      version: affixQueryVersion(),
      target,
      action,
      revision: cursor || pick ? result!.query.revision : owner.epoch,
      ...(alternatives
        ? { policy: { seeds: 4096, evaluations: 500000, millis: 5000, items: 40, alternatives: 3 } }
        : {}),
      major: draft.major,
      difficulty: ng,
      rarity: draft.rarity,
      level: Number(draft.level),
      plus: Number(draft.plus),
      hell: draft.hell,
      set_plus: draft.setPlus,
      want: action === "catalog" ? [] : draft.want,
      ...(action !== "catalog" && draft.grace ? { grace: draft.grace } : {}),
      ...(pc30001 ? { mode_mask: draft.mask } : {}),
      ...(draft.subtype ? { subtype: draft.subtype } : {}),
      ...(draft.school ? { school: draft.school as 2048 | 4096 } : {}),
      ...(draft.set ? { set_id: draft.set } : {}),
      ...(cursor ? { cursor } : {}),
      ...(pick
        ? { pick: { seed: pick.seed, item_id: pick.item_id, candidate_digest: pick.candidate_digest } }
        : {}),
    };
    const current = () =>
      owner.epoch === epoch.current &&
      owned.current === owner &&
      saveSession?.getSnapshot().inventory === inventory &&
      saveSession.getSnapshot().selected?.save_id === query.save_id;
    setMessage("");
    setProgress(0);
    setPhase(pick ? "validating" : "starting");
    if (pick) setAutomatic(false);
    if (!cursor && !pick) {
      setResult(null);
      setRows([]);
    }
    try {
      const raw = await saveObserver.run(async () => {
        const ack = await window.operations.execute({ method: "save.equipment_affix_search", params: query });
        if (!ack || !("job_id" in ack) || ack.kind !== "save.equipment_affix_search" || !ack.job_id)
          throw Error("AFFIX_PREVIEW");
        owner.jobId = ack.job_id;
        if (!current() || owner.cancelled) {
          if (ack.state === "running") {
            const cancelled = await window.operations.cancel("save", ack.job_id);
            if (cancelled.job_id !== ack.job_id || cancelled.kind !== ack.kind) throw Error("AFFIX_PREVIEW");
            return cancelled;
          }
        } else if (!pick) setPhase("running");
        return ack;
      });
      if (!current()) return;
      if (owner.cancelled) {
        setPhase("cancelled");
        return;
      }
      const page = decodeAffix(raw, owner.jobId!, query);
      if (page.termination === "cancelled") {
        setPhase("cancelled");
        return;
      }
      if (pick) {
        if (
          page.termination !== "verified" ||
          page.rows.length !== 1 ||
          !sameFields(page.rows[0].outcomes[0], pick) ||
          !sameFields(page.progress, result?.progress) ||
          !roster.has(pick.item_id) ||
          (target === "live" && !liveAllowed(query, pick))
        )
          throw Error("AFFIX_PREVIEW");
        onAdopt({
          query,
          hit: pick,
          progress: page.progress,
          skills: page.rows[0].hell_skills,
          covered: rows.find((r) => r.item_id === pick.item_id)!.covered,
        }, displayRows);
        scroll.current = panel.current?.scrollTop ?? 0;
        setPhase("results");
        setOpen(false);
      } else if (action === "catalog") {
        if (page.termination !== "catalog") throw Error("GENERATION_UNAVAILABLE");
        if (total) setRetained(displayRows);
        setCatalog(page);
        setPhase("draft");
      } else {
        if (["catalog", "verified"].includes(page.termination)) throw Error("AFFIX_PREVIEW");
        setRows((old) => {
          const merged = new Map((cursor ? old : []).map((r) => [r.item_id, r]));
          for (const row of page.rows) if (roster.has(row.item_id)) merged.set(row.item_id, row);
          return [...merged.values()].sort(
            (a, b) => b.outcomes[0].quality - a.outcomes[0].quality || a.item_id - b.item_id,
          );
        });
        setResult(page);
        setPhase(page.termination === "blocked" ? "blocked" : "results");
      }
    } catch (e) {
      if (current()) {
        setAutomatic(false);
        if (cursor && errorText(e).includes("CURSOR_STALE")) setResult(old => old && {...old, cursor:null});
        setPhase(owner.cancelled ? "cancelled" : "failed");
        if (!owner.cancelled) setMessage(publicError(errorText(e), "equipment"));
      }
    } finally {
      if (owned.current === owner) owned.current = null;
    }
  }
  useEffect(() => {
    if (!active || !automatic || phase !== "results" || !result?.cursor) return;
    if (!result.advanced || autoPasses.current >= 8) {
      setAutomatic(false);
      setMessage(!result.advanced ? "本轮搜索没有进展，已停止自动搜索。" : "已自动续搜 8 轮，可手动继续。");
      return;
    }
    const timer = setTimeout(() => void submit("search", result.cursor!, undefined, true), 250);
    return () => clearTimeout(timer);
  }, [result, automatic, phase, active]);
  function toggle(value: boolean) {
    if (!locked) {
      if (!value) scroll.current = panel.current?.scrollTop ?? 0;
      setOpen(value);
    }
  }
  const scopeTypes = !active
    ? []
    : taxonomy
        .map((row, i) => ({ ...row, id: i + 1 }))
        .filter((r) =>
          draft.major === "weapon"
            ? r.mode <= 2
            : draft.major === "armor"
              ? r.mode === 3 && r.key !== 0
              : draft.major === "accessory" && r.key === 0 && ADD_CATALOG.some((a) => a.type === r.label),
        );
  return (
    <>
      <div className="affix-switch" role="group" aria-label={localize("搜索方式")}>
        {["指定装备搜索", "通用装备词条搜索"].map((text, i) => (
          <button
            type="button"
            key={text}
            disabled={locked}
            data-action={i ? "universal-mode" : "specified-mode"}
            aria-pressed={active === !!i}
            onClick={() => toggle(!!i)}
            onKeyDown={(e) => {
              if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
                e.preventDefault();
                const next = e.key === "Home" ? 0 : e.key === "End" ? 1 : 1 - i;
                toggle(!!next);
                e.currentTarget.parentElement?.querySelectorAll("button")[next]?.focus();
              }
            }}
          >
            {localize(text)}
          </button>
        ))}
      </div>
      {!active ? (
        children
      ) : (
        <section ref={panel} className="affix-search" data-phase={phase}>
          {target === "live" && <SavePicker compact refresh={!hasPageRefresh} />}
          {!available && <p>{localize("请先选择并读取存档。")}</p>}
          <div className="affix-fields">
            <label>
              类别
              <select
                value={draft.major}
                onChange={(e) =>
                  update({
                    major: e.target.value as AffixQuery["major"],
                    subtype: 0,
                    school: 0,
                    set: 0,
                    hell: false,
                    grace: 0,
                    setPlus: "any",
                    want: [],
                  })
                }
              >
                {Object.entries(majors).map(([k, v]) => (
                  <option key={k} value={k}>
                    {localize(v)}
                  </option>
                ))}
              </select>
            </label>
            {scopeTypes.length > 0 && (
              <label>
                类型
                <select value={draft.subtype} onChange={(e) => update({ subtype: Number(e.target.value) })}>
                  <option value={0}>全部</option>
                  {scopeTypes.map((t) => (
                    <option value={t.id} key={t.id}>
                      {localize(t.label)}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {draft.major === "armor" && (
              <label>
                流派
                <select value={draft.school} onChange={(e) => update({ school: Number(e.target.value) })}>
                  <option value={0}>全部</option>
                  <option value={2048}>武士</option>
                  <option value={4096}>忍者</option>
                </select>
              </label>
            )}
            {draft.major !== "core" && (
              <label>
                套装
                <select data-field="affix-set" value={draft.set} onChange={(e) => update({ set: Number(e.target.value) })}>
                  <option value={0}>全部</option>
                  {sets.map(({name, id, count}) => (
                    <option key={id} value={id}>
                      {name} ({count})
                    </option>
                  ))}
                </select>
              </label>
            )}
            <label>
              周目
              <select value={ng} onChange={(e) => update({ difficulty: Number(e.target.value) })}>
                {[1, 2, 3, 4, 5].map((d) => (
                  <option key={d} value={d}>{localize(journeyLabel(d))}</option>
                ))}
              </select>
            </label>
            <label>
              稀有度
              <select value={draft.rarity} onChange={(e) => update({ rarity: Number(e.target.value) })}>
                {[0, 1, 2, 3, 4, 5].map((r) => (
                  <option key={r}>{r}</option>
                ))}
              </select>
            </label>
            <label>
              等级
              <input
                type="number"
                min={1}
                max={pc30001 ? 200 : 180}
                value={draft.level}
                onChange={(e) => update({ level: e.target.value })}
              />
            </label>
            <label>
              +值
              <input
                type="number"
                min={0}
                max={pc30001 ? 120 : 65535}
                value={draft.plus}
                onChange={(e) => update({ plus: e.target.value })}
              />
            </label>
            {pc30001 && draft.major !== "core" && (
              <label>
                套装效果+
                <select
                  value={draft.setPlus}
                  onChange={(e) => update({ setPlus: e.target.value as AffixQuery["set_plus"] })}
                >
                  <option value="any">不限</option>
                  <option value="required">必须有</option>
                  <option value="excluded">排除</option>
                </select>
              </label>
            )}
            {draft.major === "weapon" && (
              <label>
                <input type="checkbox" checked={draft.hell} onChange={(e) => update({ hell: e.target.checked })} />
                地狱武器
              </label>
            )}
          </div>
          {pc30001 && draft.major !== "core" && (
            <DropMode value={draft.mask} onChange={(mask) => update({ mask })} />
          )}
          <div className="affix-actions">
            <button
              data-action="affix-catalog"
              disabled={!valid || running || !available}
              onClick={() => void submit("catalog")}
            >
              读取可选词条
            </button>
            {catalog && (
              <EffectPicker
                value=""
                candidates={scopeRows}
                indexedScope={scope}
                availability={choices}
                label={label}
                disabled={total >= 7 && !or}
                accessibleName="点这里添加想要的词条"
                placeholder="点这里添加想要的词条"
                onPick={({ id }) => {
                  if (!choices.has(id) || id === EMPTY_EFFECT) return;
                  const want = structuredClone(draft.want);
                  if (or && want.length) {
                    const last = want[want.length - 1];
                    if (!last.includes(id) && last.length < 16) last.push(id);
                  } else if (total < 7) want.push([id]);
                  update({ want }, false);
                }}
              />
            )}
            {draft.want.length > 0 && (
              <label>
                <input type="checkbox" checked={or} onChange={(e) => setOr(e.target.checked)} />
                与上一项任选其一
              </label>
            )}
            {draft.major !== "core" && catalog && (
              <label>
                恩宠
                <select value={draft.grace} onChange={(e) => update({ grace: Number(e.target.value) }, false)}>
                  <option value={0}>不限</option>
                  {catalog.graces
                    .filter((id) => names.has(id))
                    .map((id) => (
                      <option key={id} value={id}>
                        {localize(names.get(id)!)}
                      </option>
                    ))}
                </select>
              </label>
            )}
          </div>
          <div className="affix-actions">
            {groups({ want: draft.want, grace: draft.grace || undefined }).map((ids, i) => (
              <button
                key={i}
                onClick={() =>
                  update(
                    i === draft.want.length ? { grace: 0 } : { want: draft.want.filter((_, k) => k !== i) },
                    false,
                  )
                }
              >
                {ids.map(describe).join(" " + localize("或者") + " ")} ×
              </button>
            ))}
          </div>
          <div className="affix-actions">
            <button
              className="primary"
              data-action="affix-search"
              disabled={!canSearch}
              onClick={() => void submit("search")}
            >
              开始搜索
            </button>
            {result?.cursor && phase === "results" && (
              <button data-action="affix-continue" onClick={() => void submit("search", result.cursor!)}>
                继续搜索
              </button>
            )}
            <label>
              <input
                type="checkbox"
                checked={alternatives}
                onChange={(e) => {
                  invalidate();
                  setAlternatives(e.target.checked);
                }}
              />
              显示备选种子
            </label>
            <label>
              <input type="checkbox" checked={automatic} onChange={(e) => setAutomatic(e.target.checked)} />
              自动继续搜索
            </label>
            {(running || (automatic && result?.cursor)) && (
              <button
                data-action="affix-cancel"
                onClick={() => {
                  setAutomatic(false);
                  if (owned.current) {
                    stop(owned.current);
                    setPhase("cancelling");
                  }
                }}
              >
                取消搜索
              </button>
            )}
          </div>
          <p role="status">
            {!valid
              ? localize("请核对装备等级和加值。")
              : message
                ? localize(message)
                : running
                  ? localizeFormat("已检查 {count} 个种子", { count: progress })
                  : phase === "cancelled"
                    ? localize("已取消搜索")
                    : result
                      ? localizeFormat(
                          "已检查 {count} 个种子，匹配 {matched} 件，待查 {pending} 件，排除 {excluded} 件，无法验证 {blocked} 件。",
                          {
                            count: result.counts.scanned,
                            matched: result.counts.matched,
                            pending: result.counts.pending,
                            excluded: result.counts.excluded,
                            blocked: result.counts.unsupported + result.counts.blocked,
                          },
                        )
                      : null}
          </p>
          {result && !rows.length && !running && <p>暂未找到匹配装备</p>}
          {rows.map((row) => (
            <article key={row.item_id}>
              <h4>{nameLabel(roster.get(row.item_id)!.name)}</h4>
              {row.outcomes.map((hit) => (
                <div className="affix-hit" key={hit.candidate_digest}>
                  <b>
                    #{hit.seed} · {hit.level} +{hit.plus} {hit.set_bonus_plus ? localize("套装效果+") : ""}
                  </b>
                  {formatHit(hit)}
                  {target === "live" && result && !liveAllowed(result.query, hit) ? (
                    <small>仅限存档</small>
                  ) : (
                    <button
                      data-action="affix-adopt"
                      disabled={running || !available || !result || !["results", "blocked"].includes(phase)}
                      onClick={() => void submit("verify", undefined, hit)}
                    >
                      选择并预览
                    </button>
                  )}
                </div>
              ))}
            </article>
          ))}
        </section>
      )}
    </>
  );
}
