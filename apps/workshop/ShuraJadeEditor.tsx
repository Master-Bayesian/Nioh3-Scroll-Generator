import React, { useRef, useState, useSyncExternalStore } from "react";
import type {
  LiveShuraJade, SaveShuraJade, ShuraJadeChange, ShuraJadeEdit, ShuraJadeField, ShuraJadeValues,
} from "../../packages/contracts/player-editor";
import { SavePicker } from "./CartActions";
import { Notice } from "./Notice";
import { localize } from "./presentation";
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
  count_a: "可用血玉石等于强化总额度减去已消耗数量。",
  count_b: "用于计算累积恩惠档位、下一档门槛和攻防加成。",
  stat: "单独记录获取量，修改后可用余额与累积恩惠进度保持原值。",
};
const limits: Record<ShuraJadeField, bigint> = {
  quantity: 9999n,
  count_a: 4294967295n,
  count_b: 9999n,
  stat: 18446744073709551615n,
};
const pendingKey = "nioh3-shura-jade-pending";
type Mode = "save" | "live";
type Review = {
  before: ShuraJadeValues;
  after: ShuraJadeValues;
} & (
  | { mode: "save"; planId: string }
  | { mode: "live"; snapshot: LiveShuraJade; change: ShuraJadeChange }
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

function ChangeList({ before, after }: { before: ShuraJadeValues; after: ShuraJadeValues }) {
  return <dl>
    {fields.filter(field => before[field] !== after[field]).map(field => <div key={field}>
      <dt>{localize(labels[field])}</dt>
      <dd>{valueText(before, field)} → {valueText(after, field)}</dd>
    </div>)}
    {before.count_a !== after.count_a && <div>
      <dt>战界恩惠可用血玉石</dt>
      <dd>{projectedText(before.available)} → {projectedText(after.available)}</dd>
    </div>}
  </dl>;
}

export function ShuraJadeEditor({ onBusy }: { onBusy: (busy: boolean) => void }) {
  const session = saveSession!;
  const save = useSyncExternalStore(session.subscribe, session.getSnapshot);
  const [mode, setMode] = useState<Mode>("save");
  const [loaded, setLoaded] = useState<SaveShuraJade | LiveShuraJade | null>(null);
  const [field, setField] = useState<ShuraJadeField>("count_a");
  const [draft, setDraft] = useState("");
  const [review, setReview] = useState<Review | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState(pendingOperation);
  const [receipt, setReceipt] = useState<ShuraJadeEdit["shura_jade_edit"] | null>(null);
  const running = useRef(false);
  const current = loaded && ("process_id" in loaded || loaded.save_id === save.selected?.save_id)
    ? loaded : null;
  const displayedReview = review?.mode === "save" && save.plan?.plan_id !== review.planId ? null : review;

  async function run(action: () => Promise<void>) {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    onBusy(true);
    setMessage("");
    try {
      await action();
    } catch (error) {
      setMessage(String(error));
    } finally {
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

  async function read() {
    setLoaded(null);
    setReview(null);
    setConfirmed(false);
    if (mode === "save") {
      const inventory = await session.refresh();
      const result = await saveObserver!.run(() => window.operations.execute({
        method: "save.shura_jade_snapshot", params: { save_id: inventory.save_id },
      }));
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

  function prepare() {
    void run(async () => {
      if (!current || !editable(current.shura_jade, field)) return;
      if (!/^(0|[1-9][0-9]{0,19})$/.test(draft) || BigInt(draft) > limits[field]) {
        throw Error(localize("请输入允许范围内的整数。"));
      }
      const before = current.shura_jade;
      const value = field === "stat" ? draft : Number(draft);
      const after: ShuraJadeValues = { ...before, [field]: value };
      if (field === "count_a" && before.paid != null) {
        if (after.count_a < before.paid) {
          throw Error("战界恩惠强化总额度不能低于已消耗数量。");
        }
        after.available = after.count_a - before.paid;
      }
      if (before[field] === after[field]) {
        throw Error(localize("没有需要修改的内容。"));
      }
      const change: ShuraJadeChange = { field, value: draft };
      if ("save_id" in current) {
        const plan = await session.prepareShuraJade(change, current);
        setReview({ mode: "save", planId: plan.plan_id, before, after });
      } else {
        setReview({ mode: "live", snapshot: current, change, before, after });
      }
      setConfirmed(false);
    });
  }

  function apply() {
    void run(async () => {
      if (!displayedReview || !confirmed) return;
      setReview(null);
      setConfirmed(false);
      setLoaded(null);
      if (displayedReview.mode === "save") {
        const result = await session.commit(displayedReview.planId);
        if (result.commit_status.startsWith("committed")) setMessage("修罗血玉修改已写入存档。");
        else setMessage(result.warning || "请查看存档操作记录。");
        return;
      }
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

  const disabled = busy || save.busy || Boolean(displayedReview);
  return <section className="player-resources" aria-label="修罗血玉与累计恩惠">
    <header className="character-toolbar">
      <h2>修罗血玉与累计恩惠</h2>
      <label>编辑模式
        <select value={mode} disabled={disabled} onChange={event => {
          setMode(event.target.value === "live" ? "live" : "save");
          setLoaded(null);
          setMessage("");
        }}>
          <option value="save">存档模式</option>
          <option value="live">实时模式（PC 3.0.2.0）</option>
        </select>
      </label>
      <button disabled={disabled || (mode === "save" && !save.selected)} onClick={() => void run(read)}>
        读取修罗血玉
      </button>
    </header>
    {mode === "save" && <fieldset disabled={busy || Boolean(displayedReview)}><SavePicker compact refresh={false} /></fieldset>}
    {mode === "live" && pending && <div className="player-recovery">
      <p>上次实时写入尚待核对。</p>
      <button disabled={busy} onClick={recoverLive}>核对上次操作</button>
    </div>}
    {mode === "live" && receipt && <Notice
      text={receipt.state === "verified" ? "实时修改已通过回读验证。" :
        receipt.state === "uncertain" ? "上次实时写入尚待核对。" : "实时操作核对已结束。"}
      tone={receipt.state === "verified" ? "success" : "info"} />}
    {message && <Notice text={message} />}
    {current && <div className="player-resource-grid">
      <div className="player-resource-card">
        <h3>当前数值</h3>
        <dl>
          {fields.map(key => <div key={key}><dt>{localize(labels[key])}</dt><dd>{valueText(current.shura_jade, key)}</dd></div>)}
          <div><dt>战界恩惠已消耗</dt><dd>{projectedText(current.shura_jade.paid)}</dd></div>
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
        {current.shura_jade.notification_pending != null && <details>
          <summary>战界恩惠待查看标记</summary>
          <p>{current.shura_jade.notification_pending ? "待查看" : "未标记"}</p>
        </details>}
      </div>
      <form className="player-resource-card" onSubmit={event => { event.preventDefault(); prepare(); }}>
        <h3>修改数值</h3>
        <label>修改项目
          <select value={field} disabled={disabled} onChange={event => {
            const selected = event.target.value as ShuraJadeField;
            setField(selected);
            setDraft(String(current.shura_jade[selected] ?? ""));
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
        <button type="submit" disabled={disabled || (mode === "live" ? !!pending : !!save.uncertainOperationId) ||
          !editable(current.shura_jade, field)}>核对修改</button>
      </form>
    </div>}
    {displayedReview && <section className="player-review" aria-label="核对修罗血玉修改">
      <h3>核对修罗血玉修改</h3>
      <ChangeList before={displayedReview.before} after={displayedReview.after} />
      <label><input type="checkbox" checked={confirmed} onChange={event => setConfirmed(event.target.checked)} />
        {displayedReview.mode === "save" ? "我已退出游戏并核对修改。" : "我已核对实时修改。"}
      </label>
      <div className="character-actions">
        <button disabled={!confirmed || busy} onClick={apply}>
          {displayedReview.mode === "save" ? "写入存档" : "写入游戏"}
        </button>
        <button disabled={busy} onClick={() => void run(async () => {
          setReview(null);
          setConfirmed(false);
          if (displayedReview.mode === "save") await session.discard();
        })}>取消</button>
      </div>
    </section>}
  </section>;
}
