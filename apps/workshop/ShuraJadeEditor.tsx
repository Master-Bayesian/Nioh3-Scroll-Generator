import { commitWarning } from "./operation-feedback";
import React, { useRef, useState, useSyncExternalStore } from "react";
import type {
  LiveShuraJade, SaveShuraJade, ShuraJadeChange, ShuraJadeEdit, ShuraJadeField, ShuraJadeValues,
} from "../../packages/contracts/player-editor";
import { SavePicker } from "./CartActions";
import { requestReplacement, useReviewDraft } from "./review-departure";
import { Notice } from "./Notice";
import { localize, localizeFormat } from "./presentation";
import { jadeAbsoluteLimits, jadeGainAvailability, jadeGainMessages, jadeProgress, previewJadeGain } from "./shura-jade-model";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";

const fields: ShuraJadeField[] = ["quantity", "count_a", "count_b", "stat"];
const labels: Record<ShuraJadeField, string> = {
  quantity: "道具栏修罗血玉",
  count_a: "战界恩惠强化总额度",
  count_b: "血玉石累计获得数量",
  stat: "修罗血玉获取统计",
};
const hints: Record<ShuraJadeField, string> = {
  quantity: "仅修改道具栏中现有堆栈的数量。",
  count_a: "可用血玉石等于强化总额度减去战界恩惠已消耗与修罗商人已消耗之和。",
  count_b: "用于计算累积恩惠档位、下一档门槛和攻防加成。",
  stat: "单独记录获取量，修改后可用余额与累积恩惠进度保持原值。",
};
const pendingKey = "nioh3-shura-jade-pending";
type Mode = "save" | "live";
type Review = {
  before: ShuraJadeValues;
  after: ShuraJadeValues;
  phase: "reviewing" | "confirmed";
  change: ShuraJadeChange;
} & (
  | { mode: "save"; planId: string }
  | { mode: "live"; snapshot: LiveShuraJade }
);

function pendingOperation() {
  try {
    const id = localStorage.getItem(pendingKey);
    return id && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id) ? id : null;
  } catch {
    return null;
  }
}

function valueText(values: ShuraJadeValues, field: ShuraJadeField) {
  const value = values[field];
  if (value !== null) return String(value);
  return localize(field === "quantity" ? "未持有" : "此存档没有该统计项");
}

const unavailable = "无法读取";
const projectedText = (value?: number | null) => value ?? unavailable;

function editable(values: ShuraJadeValues, field: ShuraJadeField) {
  return values[field] !== null && (field !== "count_a" || values.paid != null);
}

function ChangeList({before, after, showGainProjection}: {
  before: ShuraJadeValues; after: ShuraJadeValues; showGainProjection: boolean;
}) {
  return <dl>
    {fields.filter(field => before[field] !== after[field]).map(field => <div key={field}>
      <dt>{localize(labels[field])}</dt>
      <dd>{valueText(before, field)} → {valueText(after, field)}</dd>
    </div>)}
    {(showGainProjection || before.count_a !== after.count_a) && <div>
      <dt>战界恩惠可用血玉石</dt>
      <dd>{projectedText(before.available)} → {projectedText(after.available)}</dd>
    </div>}
    {(showGainProjection || before.count_b !== after.count_b) && <>
      <div><dt>累积恩惠进度</dt><dd>{projectedText(after.cumulative_tier)}/100</dd></div>
      <div><dt>下一档门槛</dt><dd>{after.next_threshold === null ? "已达最高档" : projectedText(after.next_threshold)}</dd></div>
      <div><dt>攻击力加成</dt><dd>+{projectedText(after.attack_bonus)}</dd></div>
      <div><dt>防御力加成</dt><dd>+{projectedText(after.defense_bonus)}</dd></div>
    </>}
    {before.notification_pending === false && after.notification_pending === true && <div>
      <dt>战界恩惠待查看标记</dt><dd>待查看</dd>
    </div>}
  </dl>;
}

export function ShuraJadeEditor({ onBusy, titleBlocked = false, initialMode = "save" }: { initialMode?: Mode; titleBlocked?: boolean; onBusy: (busy: boolean) => void }) {
  const session = saveSession!;
  const save = useSyncExternalStore(session.subscribe, session.getSnapshot);
  const [mode, setMode] = useState<Mode>(initialMode);
  const [loaded, setLoaded] = useState<SaveShuraJade | LiveShuraJade | null>(null);
  const [field, setField] = useState<ShuraJadeField>("count_a");
  const [draft, setDraft] = useState("");
  const [review, setReview] = useState<Review | null>(null);
  const [delta, setDelta] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState(pendingOperation);
  const [receipt, setReceipt] = useState<ShuraJadeEdit["shura_jade_edit"] | null>(null);
  const running = useRef(false);
  const saveId = save.selected?.save_id;
  const [draftSaveId, setDraftSaveId] = useState(saveId);
  if (mode === "save" && draftSaveId !== saveId) {
    setDraftSaveId(saveId);
    setLoaded(null);
    setDelta("");
    setDraft("");
    setReview(null);
    setMessage("");
  }
  const current = loaded && ("process_id" in loaded || loaded.save_id === save.selected?.save_id)
    ? loaded : null;
  const displayedReview = review?.mode === "save" && save.plan?.plan_id !== review.planId ? null : review;

  async function run(action: (isCurrent: () => boolean) => Promise<void>) {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    onBusy(true);
    setMessage("");
    let currentSelection = true;
    const unsubscribe = mode === "save" ? session.subscribe(() => {
      // Once invalidated, an in-flight result stays stale even after A → B → A.
      if (session.getSnapshot().selected?.save_id !== saveId) currentSelection = false;
    }) : undefined;
    try {
      await action(() => currentSelection);
    } catch (error) {
      if (!currentSelection) return;
      const message = String(error);
      const gainCode = (Object.keys(jadeGainMessages) as (keyof typeof jadeGainMessages)[])
        .find(code => message.includes(code));
      setMessage(gainCode ? localize(jadeGainMessages[gainCode]) : message);
    } finally {
      unsubscribe?.();
      running.current = false;
      setBusy(false);
      onBusy(false);
    }
  }

  function acceptReceipt(result: ShuraJadeEdit["shura_jade_edit"]) {
    const id = result.state === "uncertain" ? result.operation_id : null;
    if (id) localStorage.setItem(pendingKey, id);
    else localStorage.removeItem(pendingKey);
    setPending(id);
    setReceipt(result.operation_id ? result : null);
  }

  async function read(isCurrent: () => boolean) {
    setLoaded(null);
    setReview(null);
    setDelta("");
    if (mode === "save") {
      const inventory = await session.refresh();
      if (!isCurrent()) return;
      const result = await saveObserver!.run(() => window.operations.execute({
        method: "save.shura_jade_snapshot", params: { save_id: inventory.save_id },
      }));
      if (!isCurrent()) return;
      if (!result || !("shura_jade" in result) || !("save_id" in result) ||
          result.save_id !== inventory.save_id || result.source_sha256 !== inventory.source_sha256) {
        throw Error(localize("存档已变化，请重新读取修罗血玉。"));
      }
      setLoaded(result);
      setDraft(String(result.shura_jade[field] ?? ""));
    } else {
      const status = await window.operations.execute({
        method: "runtime.shura_jade_status", params: pending ? { operation_id: pending } : {},
      });
      if (!("shura_jade_edit" in status)) throw Error("SHURA_JADE_RECEIPT_EXPECTED");
      acceptReceipt(status.shura_jade_edit);
      const result = await window.operations.execute({ method: "runtime.shura_jade_snapshot", params: {} });
      if (!("shura_jade" in result) || !("process_id" in result)) throw Error("SHURA_JADE_SNAPSHOT_EXPECTED");
      setLoaded(result);
      setDraft(String(result.shura_jade[field] ?? ""));
    }
  }

  async function reviewChange(change: ShuraJadeChange, after: ShuraJadeValues, isCurrent: () => boolean) {
    if (!current) return;
    const phase = "reviewing";
    if ("save_id" in current) {
      const plan = await session.prepareShuraJade(change, current);
      if (!isCurrent()) return;
      setReview({mode: "save", phase, change, planId: plan.plan_id, ...plan.review.shura_jade});
    } else {
      setReview({mode: "live", phase, snapshot: current, change, before: current.shura_jade, after});
    }
  }

  function prepareAdvanced() {
    void run(async isCurrent => {
      if (!current || !editable(current.shura_jade, field)) return;
      if (!/^(0|[1-9][0-9]{0,19})$/.test(draft) || BigInt(draft) > jadeAbsoluteLimits[field]) {
        throw Error(localize("请输入允许范围内的整数。"));
      }
      const before = current.shura_jade;
      const value = field === "stat" ? draft : Number(draft);
      const after: ShuraJadeValues = { ...before, [field]: value };
      if (field === "count_a" && before.paid != null) {
        const totalSpent = before.paid + (before.merchant_spent ?? 0);
        if (after.count_a < totalSpent) {
          throw Error(localize(jadeGainMessages.JADE_BUDGET_UNDERFLOW));
        }
        after.available = after.count_a - totalSpent;
      }
      if (before[field] === after[field]) {
        throw Error(localize("没有需要修改的内容。"));
      }
      if (field === "count_b") Object.assign(after, jadeProgress(after.count_b));
      await reviewChange({field, value: draft}, after, isCurrent);
    });
  }

  function apply() {
    void run(async isCurrent => {
      if (displayedReview?.phase !== "confirmed" || (mode === "live" && titleBlocked)) return;
      if (displayedReview.mode === "save") {
        const result = await session.commit(displayedReview.planId).finally(() => {
          if (session.getReview()?.planId !== displayedReview.planId) {
            setReview(null);
            setLoaded(null);
          }
        });
        if (!isCurrent()) return;
        if (result.commit_status.startsWith("committed")) setMessage(commitWarning(result) || "修罗血玉修改已写入存档。");
        else setMessage(result.warning || "请查看存档操作记录。");
        return;
      }
      setReview(null);
      setLoaded(null);
      const operationId = crypto.randomUUID();
      localStorage.setItem(pendingKey, operationId);
      setPending(operationId);
      const { snapshot, change } = displayedReview;
      const result = await runtimeObserver!.run(() => window.operations.execute({
        method: "runtime.shura_jade_edit", params: {
          ...change, operation_id: operationId, process_id: snapshot.process_id,
          process_birth: snapshot.process_birth, snapshot_id: snapshot.snapshot_id, confirmed: true,
        },
      }));
      if (!result || !("shura_jade_edit" in result) || result.shura_jade_edit.operation_id !== operationId) {
        throw Error("SHURA_JADE_RECEIPT_MISMATCH");
      }
      acceptReceipt(result.shura_jade_edit);
    });
  }

  function recoverLive() {
    void run(async () => {
      if (!pending) return;
      const result = await runtimeObserver!.run(() => window.operations.execute({
        method: "runtime.shura_jade_recover", params: { operation_id: pending },
      }));
      if (!result || !("shura_jade_edit" in result) || result.shura_jade_edit.operation_id !== pending) {
        throw Error("SHURA_JADE_RECEIPT_MISMATCH");
      }
      acceptReceipt(result.shura_jade_edit);
    });
  }

  const dirtyField = !!current && draft !== String(current.shura_jade[field] ?? "");
  const dirty = !!current && (!!delta || dirtyField || !!displayedReview);
  useReviewDraft("jade", dirty, React.useMemo(() => [draft, delta, displayedReview], [draft, delta, displayedReview]));
  const disabled = busy || save.busy || Boolean(displayedReview);
  const writeFenced = mode === "live" ? !!pending || titleBlocked : !!(save.uncertainOperationId || save.pendingDiscard);
  const gainAvailability = current && jadeGainAvailability(current.shura_jade);
  const gain = current && delta ? previewJadeGain(current.shura_jade, delta) : null;
  const gainIssue = gainAvailability?.kind === "blocked" ? gainAvailability : gain?.kind === "blocked" ? gain : null;
  return <section className="player-resources jade-resources" aria-label="修罗血玉与累计恩惠">
    <header className="character-toolbar">
      <h2>修罗血玉与累计恩惠</h2>
      <label>编辑模式
        <select value={mode} disabled={disabled} onChange={event => {
          const next = event.target.value === "live" ? "live" : "save";
          requestReplacement(dirty, () => {
            setMode(next);
            setLoaded(null);
            setDelta("");
            setMessage("");
          });
        }}>
          <option value="save">存档模式</option>
          <option value="live">实时模式（PC 3.0.2.0 / 3.1.1.0）</option>
        </select>
      </label>
      <button disabled={disabled || (mode === "save" && !save.selected)} onClick={() => requestReplacement(dirty, () => void run(read))}>
        读取修罗血玉
      </button>
    </header>
    {mode === "save" && <fieldset disabled={busy || Boolean(displayedReview)}><SavePicker compact refresh={false} /></fieldset>}
    {mode === "live" && pending && <div className="player-recovery">
      <p>上次实时写入尚待核对。</p>
      <button disabled={busy} onClick={recoverLive}>核对上次操作</button>
    </div>}
    {mode === "live" && receipt && <Notice
      text={receipt.state === "verified" ? "实时修改已生效，并已核对。" :
        receipt.state === "uncertain" ? "上次实时写入尚待核对。" : "实时操作核对已结束。"}
      tone={receipt.state === "verified" ? "success" : "info"} />}
    {message && <Notice text={message} />}
    {current && <div className="player-resource-grid">
      <div className="player-resource-card">
        <h3>当前数值</h3>
        <dl>
          {fields.map(key => <div key={key}><dt>{localize(labels[key])}</dt><dd>{valueText(current.shura_jade, key)}</dd></div>)}
          <div><dt>战界恩惠已消耗</dt><dd>{projectedText(current.shura_jade.paid)}</dd></div>
          {current.shura_jade.merchant_spent != null && <div><dt>修罗商人已消耗</dt><dd>{projectedText(current.shura_jade.merchant_spent)}</dd></div>}
          <div><dt>战界恩惠可用血玉石</dt><dd>{projectedText(current.shura_jade.available)}</dd></div>
          <div><dt>累积恩惠进度</dt><dd>{current.shura_jade.cumulative_tier === undefined
            ? unavailable : `${current.shura_jade.cumulative_tier}/100`}</dd></div>
          <div><dt>下一档门槛</dt><dd>{current.shura_jade.next_threshold === null
            ? "已达最高档" : projectedText(current.shura_jade.next_threshold)}</dd></div>
          <div><dt>攻击力加成</dt><dd>{current.shura_jade.attack_bonus === undefined
            ? unavailable : `+${current.shura_jade.attack_bonus}`}</dd></div>
          <div><dt>防御力加成</dt><dd>{current.shura_jade.defense_bonus === undefined
            ? unavailable : `+${current.shura_jade.defense_bonus}`}</dd></div>
        </dl>
      </div>
      <div className="player-resource-card jade-edit-card">
        <form onSubmit={event => {
          event.preventDefault();
          if (gain?.kind === "preview") void run(isCurrent => reviewChange({kind: "gain", delta}, gain.after, isCurrent));
        }}>
          <h3>增加修罗血玉</h3>
          <div className="jade-delta-row">
            <label>增加数量
              <input inputMode="numeric" value={delta} disabled={disabled || writeFenced || gainAvailability?.kind !== "ready"}
                aria-describedby="jade-gain-limit" onChange={event => setDelta(event.target.value)} />
            </label>
            <p id="jade-gain-limit" className="character-hint">
              {localizeFormat("当前最多可同步增加 {count} 个", {count: gainAvailability?.maximum ?? 0})}
            </p>
          </div>
          {gainIssue && <p className="character-hint" role="status">{localize(jadeGainMessages[gainIssue.code])}</p>}
          {gain?.kind === "preview" && <>
            <h4>增加后预览</h4>
            <ChangeList before={current.shura_jade} after={gain.after} showGainProjection />
          </>}
          <div className="jade-submit-row">
            <button type="submit" className="primary" disabled={disabled || writeFenced || gain?.kind !== "preview"}>核对增加</button>
          </div>
        </form>
        <details className="jade-advanced">
          <summary>高级：单项微调</summary>
          <form onSubmit={event => { event.preventDefault(); prepareAdvanced(); }}>
            <label>修改项目
              <select value={field} disabled={disabled} onChange={event => {
                const selected = event.target.value as ShuraJadeField;
                requestReplacement(dirtyField, () => {
                  setField(selected);
                  setDraft(String(current.shura_jade[selected] ?? ""));
                });
              }}>
                {fields.map(key => <option key={key} value={key} disabled={!editable(current.shura_jade, key)}>
                  {localize(labels[key])}
                </option>)}
              </select>
            </label>
            <label>新数值
              <input inputMode="numeric" value={draft} maxLength={20} disabled={disabled || !editable(current.shura_jade, field)}
                onChange={event => setDraft(event.target.value)} />
            </label>
            <p className="character-hint">{hints[field]}</p>
            {field === "count_a" && current.shura_jade.paid == null && <p className="character-hint">
              无法验证已消耗数量，暂不能修改强化总额度。
            </p>}
            <button type="submit" disabled={disabled || writeFenced || !editable(current.shura_jade, field)}>核对修改</button>
          </form>
        </details>
      </div>
    </div>}
    {displayedReview && <section className="player-review" aria-label="核对修罗血玉修改">
      <h3>核对修罗血玉修改</h3>
      <ChangeList before={displayedReview.before} after={displayedReview.after}
        showGainProjection={"kind" in displayedReview.change} />
      <label><input type="checkbox" checked={displayedReview.phase === "confirmed"} onChange={event =>
        setReview({...displayedReview, phase: event.target.checked ? "confirmed" : "reviewing"})} />
        {displayedReview.mode === "save" ? "我已退出游戏并核对修改。" : "我已核对实时修改。"}
      </label>
      <div className="character-actions">
        <button disabled={displayedReview.phase !== "confirmed" || busy || writeFenced} onClick={apply}>
          {displayedReview.mode === "save" ? "写入存档" : "写入游戏"}
        </button>
        <button disabled={busy} onClick={() => void run(async () => {
          if (displayedReview.mode === "save") {
            setReview({...displayedReview, phase: "reviewing"});
            if (!await session.discardReviewed("jade", displayedReview.planId)) return;
          }
          setReview(null);
        })}>取消</button>
      </div>
    </section>}
  </section>;
}
