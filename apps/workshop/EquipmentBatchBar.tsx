import React, { useId, useRef, useState } from "react";
import type { Action, Collection, Container, Item, Policy, Selection } from "../../packages/contracts/equipment-batch";
import type { SavePlan } from "../../packages/contracts/protected-responses";
import { applyOnce, defaultPolicy, identityOptions, emptyFilter, inverted, matches, selectRows, starEffectOptions, toggle, type Filter, type Stage, type Trait } from "./equipment-batch-model";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";
import { errorText, publicError } from "./public-errors";
import "./equipment-batch.css";

const actions = { unlock: "批量解除保护", lock: "批量加锁保护", favorite: "批量加入喜好", unfavorite: "批量移出喜好" };
const traits = { set_bonus_plus: "套装+", hell: "地狱武技", enhanced_skill: "强化武技", has_star: "星标词条", defiled: "污秽" };
const classes = { "": "全部", melee: "近战", ranged: "远程", armor: "防具", accessory: "饰品", soul_core: "魂核" };
const ranges = { minLevel: "最低等级", maxLevel: "最高等级", minPlus: "最低+值", maxPlus: "最高+值" };
const dimensions = {
  locked: { label: "保护", options: { true: "已保护", false: "未保护" } },
  favorite: { label: "喜好项目", options: { true: "喜好项目", false: "非喜好项目" } },
  equipped: { label: "装备中", options: { true: "装备中", false: "未装备" } },
  legality: { label: "判定", options: { natural: "自然", unverified: "待确认", unnatural: "非自然" } },
};
type Props = { source: { save_id: string; source_sha256: string } | { process_id: number }; disabled: boolean;
  catalogName: (id: number) => string | undefined; item: (id: number) => string; effect: (id: number) => string; select: (slot: number) => void;
  prepared: (plan: SavePlan) => void; refresh: () => void; busy: (busy: boolean) => void };

export function EquipmentBatchBar(props: Props) {
  const modal = useRef<HTMLDialogElement>(null);
  const [collection, setCollection] = useState<Collection>();
  const [failure, setFailure] = useState("");
  const [loading, setLoading] = useState(false);
  const invalidate = useRef(false);
  async function open() {
    setFailure(""); setCollection(undefined); setLoading(true); props.busy(true);
    modal.current?.showModal();
    try {
      const source = props.source;
      const result = "save_id" in source
        ? await saveObserver!.run(() => window.operations.execute({ method: "save.equipment_collection", params: { save_id: source.save_id } }))
        : await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.equipment_collection", params: {} }));
      if (!result || !("equipment_collection" in result)) throw new Error("EQUIPMENT_BATCH_STALE_TARGET");
      const data = result.equipment_collection;
      if ("save_id" in source ? !("source_sha256" in data) || data.source_sha256 !== source.source_sha256
        : !("process_id" in data) || data.process_id !== source.process_id) throw new Error("EQUIPMENT_BATCH_STALE_TARGET");
      setCollection(data);
    } catch (e) { setFailure(errorText(e, "equipment")); }
    finally { setLoading(false); props.busy(false); }
  }
  function close() {
    modal.current?.close(); setCollection(undefined);
    if (invalidate.current) { invalidate.current = false; props.refresh(); }
  }
  return <>
    <button type="button" disabled={props.disabled} onClick={() => void open()}>筛选与批量选择</button>
    <dialog ref={modal} className="equipment-batch" aria-label="筛选与批量选择" onCancel={e => { if (loading || props.disabled) e.preventDefault(); else close(); }}>
      {collection ? <BatchPanel {...props} data={collection} close={close} onDispatch={() => { invalidate.current = true; }} /> : <>
        <p role="status">{failure || "正在读取装备"}</p><button disabled={loading} onClick={close}>关闭</button>
      </>}
    </dialog>
  </>;
}

export function BatchPanel({ data, close, onDispatch, ...props }: Props & { data: Collection; close: () => void; onDispatch: () => void }) {
  const drawer = useId();
  const [container, setContainer] = useState<Container>("bag");
  const [f, setFilter] = useState<Filter>(emptyFilter);
  const [expanded, expand] = useState(false);
  const [selected, select] = useState<Set<number>>(new Set());
  const [selecting, setSelecting] = useState(false);
  const [hidden, includeHidden] = useState(false);
  const [detail, show] = useState<Item>();
  const [sort, setSort] = useState<"level" | "rarity" | "slot">("slot");
  const [stage, setStage] = useState<Stage>({ state: "browsing" });
  const [failure, fail] = useState("");
  const [includeStarInput, setIncludeStarInput] = useState("");
  const [excludeStarInput, setExcludeStarInput] = useState("");
  const busy = stage.state === "loading" || stage.state === "applying";
  const reviewed = stage.state === "reviewed" || stage.state === "confirmed" ? stage : null;
  const update = (patch: Partial<Filter>) => setFilter({ ...f, ...patch });
  const clearFilters = () => {
    setFilter(emptyFilter);
    setIncludeStarInput("");
    setExcludeStarInput("");
  };
  const all = data.items.filter(row => row.container === container);
  const options = {
    graceId: identityOptions(all, "grace_id", props.catalogName),
    setId: identityOptions(all, "set_id", props.catalogName),
  };
  const starOptions = starEffectOptions(all, props.effect);
  const addStarFilter = (key: "includeStarEffects" | "excludeStarEffects", raw: string, clearInput: () => void) => {
    const trimmed = raw.trim();
    if (!trimmed) return;
    const lowered = trimmed.toLowerCase();
    const exact = starOptions.find(o => o.label === trimmed || o.label.toLowerCase() === lowered);
    const partial = exact ? undefined : starOptions.filter(o => o.label.toLowerCase().includes(lowered));
    const chosen = exact ?? (partial?.length === 1 ? partial[0] : undefined);
    if (!chosen) return;
    if (!f[key].includes(chosen.id)) update({ [key]: [...f[key], chosen.id] });
    clearInput();
  };
  const affixes = (r: Item) => r.effects.map(e => (e.star ? "✦ " : "") + props.effect(e.effect_id)).join(" · ");
  const rows = all.filter(r => matches(r, f, row => props.item(row.item_id) + " " + affixes(row)))
    .sort((a,b) => sort === "slot" ? a.slot-b.slot : b[sort]-a[sort]);
  const visible = rows.filter(r => selected.has(r.slot));
  const targets = (hidden ? all.filter(r => selected.has(r.slot)) : visible).map(r => r.record_ref);
  const chips: [string, () => void][] = [];
  for (const r of f.rarities) chips.push(["R" + r, () => update({ rarities: toggle(f.rarities,r) })]);
  for (const t of f.traits) chips.push([traits[t], () => update({ traits: toggle(f.traits,t) })]);
  for (const key of Object.keys(dimensions) as (keyof typeof dimensions)[]) {
    const value = Object.entries(dimensions[key].options).find(([k]) => k === f[key]);
    if (value) chips.push([value[1], () => update({ [key]: "" })]);
  }
  for (const k of Object.keys(ranges) as (keyof typeof ranges)[]) if (f[k]) chips.push([ranges[k] + " " + f[k], () => update({ [k]: "" })]);
  if (f.query) chips.push([f.query, () => update({ query: "" })]);
  for (const k of ["graceId", "setId"] as const) {
    const option = options[k].find(o => o.id === f[k]);
    if (option) chips.push([option.label, () => update({ [k]: null })]);
  }
  for (const id of f.includeStarEffects) {
    const label = starOptions.find(o => o.id === id)?.label ?? props.effect(id);
    chips.push(["✦ 含：" + label, () => update({ includeStarEffects: toggle(f.includeStarEffects, id) })]);
  }
  for (const id of f.excludeStarEffects) {
    const label = starOptions.find(o => o.id === id)?.label ?? props.effect(id);
    chips.push(["✦ 排除：" + label, () => update({ excludeStarEffects: toggle(f.excludeStarEffects, id) })]);
  }
  if (f.kind) chips.push([classes[f.kind as keyof typeof classes], () => update({ kind: "" })]);

  async function review(action: Action, policy: Policy = defaultPolicy(container, action)) {
    const selection: Selection = { action, policy, targets };
    fail(""); setStage({ state: "loading" }); props.busy(true);
    try {
      const source = props.source;
      const result = "save_id" in source
        ? await saveObserver!.run(() => window.operations.execute({ method: "save.equipment_batch_review", params: { ...source, ...selection } }))
        : "snapshot_id" in data && await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.equipment_batch_review",
          params: { process_id: data.process_id, process_birth: data.process_birth, snapshot_id: data.snapshot_id, ...selection } }));
      if (!result || !("equipment_batch_review" in result)) throw new Error("EQUIPMENT_BATCH_REVIEW_MISMATCH");
      setStage({ state: "reviewed", review: result.equipment_batch_review, selection });
    } catch (e) { fail(errorText(e, "equipment")); setStage({ state: "browsing" }); }
    finally { props.busy(false); }
  }

  async function apply() {
    if (stage.state !== "confirmed" || !stage.review.eligible) return;
    const { selection } = stage;
    const source = props.source;
    setStage({ state: "applying" }); props.busy(true);
    try {
      if ("save_id" in source) {
        const plan = await saveSession!.prepareEquipmentBatch(source.save_id, source.source_sha256, selection);
        close(); props.prepared(plan);
      } else if ("snapshot_id" in data) {
        const operation_id = crypto.randomUUID();
        let hostRefusal = false;
        onDispatch();
        setStage(await applyOnce(operation_id, stage.review.eligible,
          () => runtimeObserver!.run(() => window.operations.execute({ method: "runtime.apply_equipment_batch",
            params: { operation_id, process_id: data.process_id, process_birth: data.process_birth, snapshot_id: data.snapshot_id, ...selection, confirmed: true } })
            .catch((error: unknown) => {
              // Preserve structured submission errors before the observer stringifies them.
              if (error && typeof error === "object" && !(error instanceof Error) && "code" in error && "message" in error) {
                hostRefusal = true;
                throw new Error(errorText(error, "equipment"));
              }
              throw error;
            })),
          () => runtimeObserver!.run(() => window.operations.execute({ method: "runtime.equipment_batch_status", params: { operation_id } })),
          e => publicError(errorText(e, "equipment"), "equipment"), () => hostRefusal || runtimeObserver!.getSnapshot().phase === "failed"));
      }
    } catch (e) { setStage({ state: "save_id" in source ? "rejected" : "uncertain", message: errorText(e, "equipment") }); }
    finally { props.busy(false); }
  }
  function inspect(row: Item) {
    if (busy || reviewed) return;
    if (container === "bag") { close(); props.select(row.slot); }
    else show(row);
  }
  if ("message" in stage) return <div role="status"><h3>{stage.state === "verified" ? "解锁已验证，请在神社保存" : stage.state === "uncertain" ? "结果未确认，请刷新核对，勿重复执行" : "操作已拒绝"}</h3>
    <p>{stage.message}</p><button onClick={close}>关闭</button></div>;
  return <section className="batch-panel">
    <header><strong>筛选与批量选择</strong><span aria-live="polite">{rows.length} / {all.length}</span>
      <button disabled={busy} onClick={close}>关闭</button></header>
    <fieldset disabled={busy || !!reviewed}>
      <div>{(["bag","storehouse"] as const).map(c => <button key={c} aria-pressed={container === c}
        disabled={c === "storehouse" && !data.storehouse_available} onClick={() => {
          if (container === c) return;
          setContainer(c); select(new Set()); show(undefined); includeHidden(false); clearFilters();
        }}>{c === "bag" ? "背包" : "仓库"} ({data.items.filter(r => r.container === c).length})</button>)}
        {!data.storehouse_available && <small>仓库布局未验证，暂不可用</small>}
        <input aria-label="搜索物品名称或词条" placeholder="搜索物品名称或词条" value={f.query} onChange={e => update({ query: e.target.value })}/>
        <button aria-expanded={expanded} aria-controls={drawer} onClick={() => expand(!expanded)}><span>筛选</span> ({chips.length})</button>
        <button aria-pressed={selecting} onClick={() => { setSelecting(!selecting); select(new Set()); includeHidden(false); }}>批量选择</button>
      </div>
      <div>{Object.entries(classes).map(([kind,label]) => <button key={kind} aria-pressed={f.kind === kind} onClick={() => update({ kind })}>{label}</button>)}</div>
      <section id={drawer} hidden={!expanded}>
        <div><strong>稀有度</strong>{[0,1,2,3,4,5].map(n => <button key={n} aria-pressed={f.rarities.includes(n)} onClick={() => update({ rarities: toggle(f.rarities,n) })}>R{n}</button>)}
          {(Object.keys(traits) as Trait[]).map(t => <button key={t} aria-pressed={f.traits.includes(t)} onClick={() => update({ traits: toggle(f.traits,t) })}>{traits[t]}</button>)}</div>
        <div>{(Object.keys(dimensions) as (keyof typeof dimensions)[]).map(k => <label key={k}>{dimensions[k].label}
          <select disabled={k === "equipped" && container === "storehouse"} value={f[k]} onChange={e => update({ [k]: e.target.value })}>
            <option value="">{k === "equipped" && container === "storehouse" ? "仓库不适用" : "全部"}</option>
            {Object.entries(dimensions[k].options).map(([v,label]) => <option value={v} key={v}>{label}</option>)}</select></label>)}</div>
        <div>{(["graceId","setId"] as const).map(k => <label key={k}>{k === "graceId" ? "恩宠" : "套装"}
          <input key={container + k + String(f[k])} list={drawer+k} defaultValue={options[k].find(o => o.id === f[k])?.label ?? ""}
            onChange={e => {
              const value = e.currentTarget.value;
              const option = options[k].find(o => o.label === value);
              if (option || !value) update({ [k]: option?.id ?? null });
            }} onBlur={e => { e.currentTarget.value = options[k].find(o => o.id === f[k])?.label ?? ""; }}/>
          <datalist id={drawer+k}>{options[k].map(o => <option key={o.id} value={o.label}/>)}</datalist></label>)}
          {(Object.keys(ranges) as (keyof typeof ranges)[]).map(k => <label key={k}>{ranges[k]}<input type="number" min="0" value={f[k]} onChange={e => update({ [k]: e.target.value })}/></label>)}</div>
        <div className="batch-star-filters">
          <label>含星号词条
            <input list={drawer + "incStar"} value={includeStarInput} placeholder="搜索星号词条"
              aria-label="含星号词条"
              onChange={e => {
                const value = e.currentTarget.value;
                setIncludeStarInput(value);
                if (starOptions.some(o => o.label === value)) addStarFilter("includeStarEffects", value, () => setIncludeStarInput(""));
              }}
              onKeyDown={e => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  addStarFilter("includeStarEffects", includeStarInput, () => setIncludeStarInput(""));
                }
              }} />
            <datalist id={drawer + "incStar"}>{starOptions.filter(o => !f.includeStarEffects.includes(o.id)).map(o => <option key={o.id} value={o.label}>{o.label} ({o.count})</option>)}</datalist>
          </label>
          <label>排除星号词条
            <input list={drawer + "excStar"} value={excludeStarInput} placeholder="搜索星号词条"
              aria-label="排除星号词条"
              onChange={e => {
                const value = e.currentTarget.value;
                setExcludeStarInput(value);
                if (starOptions.some(o => o.label === value)) addStarFilter("excludeStarEffects", value, () => setExcludeStarInput(""));
              }}
              onKeyDown={e => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  addStarFilter("excludeStarEffects", excludeStarInput, () => setExcludeStarInput(""));
                }
              }} />
            <datalist id={drawer + "excStar"}>{starOptions.filter(o => !f.excludeStarEffects.includes(o.id)).map(o => <option key={o.id} value={o.label}>{o.label} ({o.count})</option>)}</datalist>
          </label>
        </div>
        {inverted(f) && <p role="alert">最小值不能大于最大值</p>}
      </section>
      {!!chips.length && <div className="batch-chips">{chips.map(([label,remove],i) => <button key={i} className={label.startsWith("✦ 排除：") ? "batch-chip-exclude" : label.startsWith("✦ 含：") ? "batch-chip-include" : undefined} onClick={remove}>{label} ×</button>)}<button onClick={clearFilters}>清空筛选</button></div>}
      {selecting && <>
        <div><button onClick={() => select(selectRows(selected, rows, false))}>全选当前筛选</button><button onClick={() => select(selectRows(selected, rows, true))}>反选</button>
          <button onClick={() => select(new Set())}>清空选择</button><span>可见已选 {visible.length}</span><span>隐藏已选 {selected.size-visible.length}</span>
          <label><input type="checkbox" checked={hidden} onChange={e => includeHidden(e.target.checked)}/>包含隐藏选择</label></div>
        <div>{(Object.keys(actions) as Action[]).map(a => <button key={a} disabled={!targets.length || !data.capabilities[a] || inverted(f)} onClick={() => void review(a)}>{actions[a]}</button>)}
          {!data.capabilities.lock && <small>实时模式仅支持解除保护</small>}</div>
        <small>解锁后可在游戏内前往铁匠铺批量分解或在神社奉纳。</small>
      </>}
    </fieldset>
    {failure && <p role="alert">{failure}</p>}
    {busy && <p role="status">正在核对装备，请稍候</p>}
    {reviewed && <article>
      <strong>{actions[reviewed.selection.action]}</strong>
      <div>{(["exclude_equipped","exclude_favorites"] as const).map(k => <label key={k}><input type="checkbox" checked={reviewed.selection.policy[k]}
        onChange={e => void review(reviewed.selection.action,{ ...reviewed.selection.policy, [k]: e.target.checked })}/>{k === "exclude_equipped" ? "排除装备中" : "排除喜好项目"}</label>)}</div>
      <div><span>已选择 {reviewed.review.selected}</span><span>可执行 {reviewed.review.eligible}</span><span>已排除 {reviewed.review.excluded}</span>
        <span>装备中 {reviewed.review.exclusions.equipped}</span><span>喜好项目 {reviewed.review.exclusions.favorite}</span><span>无需更改 {reviewed.review.unchanged}</span></div>
      <div><span>保护 +{reviewed.review.transitions.lock_set} −{reviewed.review.transitions.lock_cleared}</span><span>喜好项目 +{reviewed.review.transitions.favorite_set} −{reviewed.review.transitions.favorite_cleared}</span></div>
      {!reviewed.review.eligible && <p role="alert">没有符合条件的装备。</p>}
      <div><label><input type="checkbox" checked={reviewed.state === "confirmed"} onChange={e => setStage({ ...reviewed, state: e.target.checked ? "confirmed" : "reviewed" })}/>我已核对本次变更</label>
        <button onClick={() => setStage({ state: "browsing" })}>返回筛选</button>
        <button disabled={reviewed.state !== "confirmed" || !reviewed.review.eligible} onClick={() => void apply()}>{"save_id" in props.source ? "生成修改计划" : "确认执行"}</button></div>
    </article>}
    {detail && <article><strong>仓库装备详情（只读）</strong> {props.item(detail.item_id)} · {detail.level} +{detail.plus} · R{detail.rarity}
      <p>{detail.effects.map(e => (e.star ? "✦ " : "") + props.effect(e.effect_id) + " (" + e.value + ")").join(" · ")}</p><button onClick={() => show(undefined)}>关闭详情</button></article>}
    <main><table><thead><tr>{selecting && <th>选择</th>}<th>物品</th>
      <th><button onClick={() => setSort("level")}>等级</button></th><th><button onClick={() => setSort("rarity")}>稀有度</button></th><th>保护</th><th>喜好项目</th><th>装备中</th></tr></thead>
      <tbody>{rows.map(r => <tr key={r.slot} onClick={() => inspect(r)}>{selecting && <td onClick={event => event.stopPropagation()}><input type="checkbox" aria-label={props.item(r.item_id)} disabled={busy || !!reviewed} checked={selected.has(r.slot)} onChange={() => select(selectRows(selected,[r],true))}/></td>}
        <td><button disabled={busy || !!reviewed} onClick={event => { event.stopPropagation(); inspect(r); }}>{props.item(r.item_id)}</button><small>{affixes(r)}</small></td>
        <td>{r.level} +{r.plus}</td><td>R{r.rarity}</td><td>{r.locked ? "✓" : "—"}</td><td>{r.favorite ? "✓" : "—"}</td><td>{r.equipped == null ? "—" : r.equipped ? "✓" : "·"}</td>
      </tr>)}</tbody></table></main>
  </section>;
}
