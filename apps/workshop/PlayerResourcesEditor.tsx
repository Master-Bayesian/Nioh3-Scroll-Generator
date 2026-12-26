import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { PlayerEdit } from "../../packages/contracts/player-editor";
import { runtimeObserver } from "./save-workspace";
import { retainedId } from "./title-progress-model";
import { Notice } from "./Notice";
import { localize } from "./presentation";
import {
  canEditIngot,
  formatClockUnavailableMessage,
  formatCurrentClanMissingRecordMessage,
  formatGloryEditBlockedMessage,
  formatIngotOwnershipUnavailableMessage,
  formatModuleUnavailableMessage,
  formatPlayerResourcesError,
  modulesForSection,
  normalizePlayerResourcesSnapshot,
  playerReceiptDisposition,
  playerResourceCause,
  type PlayerReceiptTarget,
  resolveIngotOwnershipState,
  type NormalizedPlayerResources,
  type ResourceSection,
} from "./player-resources-model";
import catalog from "./player-clans.json";

export type { ResourceSection };

type Result = PlayerEdit["player_edit"];
type Field = NonNullable<Result["field"]>;

const titles: Record<Field, string> = {
  ingot: "灵银地金储存的精华",
  fragments: "常世的残思",
  glory: "持有武功",
  clan_rank: "武家阶级",
};
const key = "nioh3-player-resource-operation-v1";
const isOperationId = (value: unknown): value is string =>
  typeof value === "string" && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(value);
const reference = () => {
  try {
    const s = localStorage.getItem(key);
    return isOperationId(s) ? s : null;
  } catch {
    return null;
  }
};
// The browser reference stays UUID-only. Retain the review in memory across route changes.
let submitted: { id: string; target: PlayerReceiptTarget; cause: string | null } | null = null;

type Discovery =
  | { kind: "checking" | "failed" | "ready" | "prestige_blocked" }
  | { kind: "pending"; id: string; missing: boolean };

function playerResult(reply: unknown): Result {
  if (!reply || typeof reply !== "object" || !("player_edit" in reply) || !reply.player_edit) {
    throw Error("PLAYER_RESULT_EXPECTED");
  }
  return (reply as PlayerEdit).player_edit;
}
const clanName = (id: number) => catalog.clans.find(c => c.id === id)?.name ?? "未隶属武家";
const rankName = (rank: number) => catalog.ranks.find(r => r.index === rank)?.name ?? "—";

type Review = {
  processId: number;
  processBirth: string;
  snapshotId: string;
  field: Field;
  clan: number;
  before: string;
  after: string;
  stored?: string;
};

/** Decimal strings stay exact from input through review, transport and receipts. */
export function PlayerResourcesEditor({
  section,
  onBusy,
  titleBlocked = false,
  titleGeneration = 0,
  isTitleCheckCurrent,
  recheckTitle,
}: {
  titleBlocked?: boolean;
  titleGeneration?: number;
  isTitleCheckCurrent?: (check: number) => boolean;
  recheckTitle?: () => void;
  section: ResourceSection;
  onBusy?: (busy: boolean) => void;
}) {
  const [snapshot, setSnapshot] = useState<NormalizedPlayerResources | null>(null);
  const [message, setMessage] = useState("");
  const [writeNotice, setWriteNotice] = useState("");
  const [discovery, setDiscovery] = useState<Discovery>(() => {
    const id = reference();
    return id ? { kind: "pending", id, missing: false } : { kind: "checking" };
  });
  const pending = discovery.kind === "pending" ? discovery.id : null;
  const blocked = titleBlocked || discovery.kind !== "ready";
  const [review, setReview] = useState<Review | null>(null);
  const [busy, setBusy] = useState(false);
  const [draft, setDraft] = useState("");
  const [gloryDraft, setGloryDraft] = useState("");
  const [clan, setClan] = useState(0);
  const [targetRank, setTargetRank] = useState("0");

  const mounted = useRef(false);
  const discoveryRef = useRef(discovery);
  const fence = useRef({ titleBlocked, titleGeneration });
  const running = useRef(false);
  const readGeneration = useRef(0);
  const sectionRef = useRef<ResourceSection>(section);
  const pendingReadSection = useRef<ResourceSection | null>(null);
  const callbacks = useRef(onBusy);
  const heading = useRef<HTMLHeadingElement>(null);
  const clanSelection = useRef(0);
  useLayoutEffect(() => {
    callbacks.current = onBusy;
  }, [onBusy]);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useLayoutEffect(() => {
    sectionRef.current = section;
    readGeneration.current++;
    setSnapshot(null);
    setReview(null);
    setMessage("");
    setWriteNotice("");
  }, [section]);

  useLayoutEffect(() => {
    fence.current = { titleBlocked, titleGeneration };
    setReview(null);
  }, [titleBlocked, titleGeneration]);

  useEffect(() => {
    if (!review) return;
    heading.current?.focus();
    const close = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !running.current) setReview(null);
    };
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, [review]);

  function transition(next: Discovery) {
    discoveryRef.current = next;
    if (next.kind === "pending") {
      pendingReadSection.current = null;
      setWriteNotice("");
    }
    setDiscovery(next);
  }

  async function run(task: () => Promise<void>) {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    callbacks.current?.(true);
    try {
      await task();
    } catch (error) {
      if (mounted.current) {
        const current = discoveryRef.current;
        if (current.kind === "checking") transition({ kind: "failed" });
        setMessage(formatPlayerResourcesError(error, current.kind === "pending"));
      }
    } finally {
      running.current = false;
      if (mounted.current && canRead() && pendingReadSection.current) {
        const next = pendingReadSection.current;
        pendingReadSection.current = null;
        void run(() => read(next));
      } else {
        if (mounted.current) setBusy(false);
        callbacks.current?.(false);
      }
    }
  }

  function canRead() {
    return discoveryRef.current.kind === "ready" || discoveryRef.current.kind === "prestige_blocked";
  }

  async function read(targetSection: ResourceSection) {
    const gen = ++readGeneration.current;
    const current = () => mounted.current && gen === readGeneration.current && sectionRef.current === targetSection;
    setReview(null);
    setSnapshot(null);
    setMessage("");
    let normalized: NormalizedPlayerResources;
    try {
      const reply = await window.operations.execute({
        method: "runtime.player_resources",
        params: { modules: modulesForSection(targetSection) },
      });
      if (!current()) return;
      if (!reply || !("player_resources" in reply)) throw Error("PLAYER_RESOURCES_EXPECTED");
      normalized = normalizePlayerResourcesSnapshot(reply.player_resources);
    } catch (error) {
      if (current()) setMessage(formatPlayerResourcesError(error, false));
      return;
    }
    setSnapshot(normalized);
    if (targetSection === "ingot") {
      setDraft(normalized.modules.ingot.status === "available" ? normalized.modules.ingot.value : "");
    } else if (targetSection === "fragments") {
      setDraft(normalized.modules.fragments.status === "available" ? normalized.modules.fragments.value : "");
    } else {
      setGloryDraft(normalized.modules.glory.status === "available" ? normalized.modules.glory.value : "");
      const clansSlice = normalized.modules.clans;
      if (clansSlice.status === "available") {
        const rows = clansSlice.clans;
        const prevRow = rows.find(c => c.clan_id === clanSelection.current);
        const currentRow = rows.find(c => c.clan_id === clansSlice.current_clan_id);
        const firstEditable = rows.find(c => c.editable);
        const id = prevRow
          ? prevRow.clan_id
          : currentRow
            ? currentRow.clan_id
            : firstEditable?.clan_id ?? rows[0]?.clan_id ?? 0;
        clanSelection.current = id;
        setClan(id);
        const chosen = rows.find(c => c.clan_id === id);
        setTargetRank(String(chosen?.rank ?? 0));
      } else {
        clanSelection.current = 0;
        setClan(0);
        setTargetRank("0");
      }
    }
  }

  function adopt(result: Result, id: string, source: "observation" | "edit" = "observation"): boolean {
    if (!mounted.current) return false;
    const intent = submitted?.id === id ? submitted : null;
    const disposition = playerReceiptDisposition(result, id, intent?.target, source);
    if (disposition === "mismatch") throw Error("PLAYER_RECEIPT_MISMATCH");
    setReview(null);
    setSnapshot(null);
    setMessage("");
    if (disposition === "uncertain" || disposition === "missing") {
      transition({ kind: "pending", id, missing: disposition === "missing" });
      return false;
    }
    try {
      if (localStorage.getItem(key) === id) localStorage.removeItem(key);
    } catch { /* A retained terminal reference can be checked again. */ }
    if (intent) submitted = null;
    transition({ kind: "checking" });
    if (result.state === "verified") {
      setWriteNotice("人物数据已写入并回读核对。请在游戏内确认效果，并正常存档。");
    } else if (result.state === "expired") {
      setWriteNotice("原游戏进程已结束。请重新读取当前角色并核对点数。");
    } else if (disposition === "sealed") {
      setWriteNotice(playerResourceCause(result.error) ?? intent?.cause ?? "本次未执行新的写入，请重新读取数据后核对。");
    } else if (result.state === "not_applied") {
      setWriteNotice("当前仍为修改前的数据，未重新执行写入。");
    } else if (result.state === "rejected") {
      setWriteNotice(playerResourceCause(result.error) ?? intent?.cause ?? "本次未执行新的写入，请重新读取数据后核对。");
    }
    return true;
  }

  // Resolving a retained UUID does not imply there are no other outstanding operations.
  async function bootstrap(id: string | null = reference(), recover = false) {
    setMessage("");
    setReview(null);
    setSnapshot(null);
    if (id) {
      if (discoveryRef.current.kind !== "pending") transition({ kind: "pending", id, missing: false });
      const invoke = () => window.operations.execute({
        method: recover ? "runtime.player_recover" : "runtime.player_status",
        params: { operation_id: id },
      });
      const reply = recover && runtimeObserver ? await runtimeObserver.run(invoke) : await invoke();
      if (!adopt(playerResult(reply), id)) return;
    }
    transition({ kind: "checking" });
    const discovery = playerResult(await window.operations.execute({ method: "runtime.player_status", params: {} }));
    if (!mounted.current) return;
    if (discovery.state === "uncertain" && isOperationId(discovery.operation_id)) {
      const found = discovery.operation_id;
      transition({ kind: "pending", id: found, missing: false });
      try {
        if (!reference()) localStorage.setItem(key, found);
      } catch { /* The durable record is also discoverable by the next mount. */ }
      adopt(discovery, found);
      return;
    }
    // Only an empty discovery may use the legacy empty-success response. It cannot settle an ID.
    if (discovery.operation_id !== null || !["rejected", "verified"].includes(discovery.state) ||
        discovery.field !== null || discovery.clan_id !== 0 || discovery.before !== null ||
        discovery.after !== null || discovery.error !== null) throw Error("PLAYER_RESULT_EXPECTED");
    const other = await window.operations.execute({ method: "runtime.prestige_status", params: {} });
    if (!mounted.current) return;
    if (!other || !("prestige_edit" in other) || !other.prestige_edit ||
        !["verified", "rejected", "uncertain", "not_applied", "expired"].includes(other.prestige_edit.state)) {
      throw Error("PRESTIGE_RESULT_EXPECTED");
    }
    transition({ kind: other.prestige_edit.state === "uncertain" ? "prestige_blocked" : "ready" });
    pendingReadSection.current = null;
    await read(sectionRef.current);
  }

  function reload() {
    recheckTitle?.();
    void run(() => discoveryRef.current.kind === "ready" && !reference()
      ? read(sectionRef.current) : bootstrap());
  }

  useEffect(() => {
    void run(() => bootstrap());
  }, []);

  useEffect(() => {
    if (!canRead()) return;
    if (running.current) {
      pendingReadSection.current = section;
      return;
    }
    pendingReadSection.current = null;
    void run(() => read(section));
  }, [section]);

  function prepare(field: Field, text: string, clanId = 0) {
    if (!snapshot || busy || pending || blocked) return;
    if (!/^(0|[1-9][0-9]{0,19})$/.test(text)) {
      setMessage("请输入有效的非负整数。");
      return;
    }
    const n = BigInt(text);
    if (field === "ingot") {
      const mod = snapshot.modules.ingot;
      if (mod.status !== "available" || !canEditIngot(mod)) return;
      if (n > BigInt(mod.max)) {
        setMessage("目标数值超过游戏支持的上限。");
        return;
      }
      if (text === mod.value) {
        setMessage("没有需要修改的内容。");
        return;
      }
      setMessage("");
      setReview({
        processId: snapshot.process_id,
        processBirth: snapshot.process_birth,
        snapshotId: mod.snapshot_id,
        field,
        clan: 0,
        before: mod.value,
        after: text,
      });
      return;
    }
    if (field === "fragments") {
      const mod = snapshot.modules.fragments;
      if (mod.status !== "available") return;
      if (n > BigInt(mod.max)) {
        setMessage("目标数值超过游戏支持的上限。");
        return;
      }
      if (text === mod.value) {
        setMessage("没有需要修改的内容。");
        return;
      }
      setMessage("");
      setReview({
        processId: snapshot.process_id,
        processBirth: snapshot.process_birth,
        snapshotId: mod.snapshot_id,
        field,
        clan: 0,
        before: mod.value,
        after: text,
      });
      return;
    }
    if (field === "glory") {
      const mod = snapshot.modules.glory;
      if (mod.status !== "available" || !mod.editable) return;
      if (n > BigInt(mod.max)) {
        setMessage("目标数值超过游戏支持的上限。");
        return;
      }
      if (text === mod.value) {
        setMessage("没有需要修改的内容。");
        return;
      }
      setMessage("");
      setReview({
        processId: snapshot.process_id,
        processBirth: snapshot.process_birth,
        snapshotId: mod.snapshot_id,
        field,
        clan: 0,
        before: mod.value,
        after: text,
      });
      return;
    }
    const mod = snapshot.modules.clans;
    if (mod.status !== "available") return;
    if (n > 9n) {
      setMessage("目标数值超过游戏支持的上限。");
      return;
    }
    const row = mod.clans.find(c => c.clan_id === clanId);
    if (!row || !row.editable || row.rank === null || row.tenure === null) {
      setMessage("该武家尚无可修改的贡献记录。");
      return;
    }
    const before = String(row.rank);
    if (text === before) {
      setMessage("没有需要修改的内容。");
      return;
    }
    const threshold = BigInt(catalog.ranks[Number(n)].minimum);
    const tenure = BigInt(row.tenure);
    const next = threshold > tenure ? threshold - tenure : 0n;
    if (n < 9n && next + tenure >= BigInt(catalog.ranks[Number(n) + 1].minimum)) {
      setMessage("隶属时间贡献使该目标阶级不可用。");
      return;
    }
    setMessage("");
    setReview({
      processId: snapshot.process_id,
      processBirth: snapshot.process_birth,
      snapshotId: mod.snapshot_id,
      field,
      clan: clanId,
      before,
      after: text,
      stored: String(next),
    });
  }

  async function write() {
    if (!review || !snapshot || blocked || running.current) return;
    const selected = review;
    const generation = readGeneration.current;
    const clearance = fence.current;
    setReview(null);
    setMessage("");
    setWriteNotice("");
    await run(async () => {
      const id = crypto.randomUUID();
      let dispatched = false;
      const invoke = async () => {
        // The observer may have waited behind another job. Retain immediately before dispatch,
        // after revalidating the exact clearance under which the review was confirmed.
        if (!mounted.current || fence.current !== clearance || clearance.titleBlocked ||
            (isTitleCheckCurrent && !isTitleCheckCurrent(clearance.titleGeneration)) ||
            generation !== readGeneration.current || sectionRef.current !== section ||
            discoveryRef.current.kind !== "ready" || retainedId(localStorage) || reference()) {
          return null;
        }
        localStorage.setItem(key, id);
        if (reference() !== id) throw Error("PLAYER_RECEIPT_IO");
        submitted = { id, target: selected, cause: null };
        transition({ kind: "pending", id, missing: false });
        dispatched = true;
        return window.operations.execute({
          method: "runtime.player_edit",
          params: {
            operation_id: id,
            process_id: selected.processId,
            process_birth: selected.processBirth,
            snapshot_id: selected.snapshotId,
            field: selected.field,
            clan_id: selected.clan,
            value: selected.after,
            confirmed: true,
          },
        });
      };
      try {
        const reply = runtimeObserver ? await runtimeObserver.run(invoke) : await invoke();
        if (!mounted.current) return;
        if (!dispatched) {
          setWriteNotice("本次没有写入，请重新核对。");
          recheckTitle?.();
          await bootstrap();
          return;
        }
        if (!adopt(playerResult(reply), id, "edit")) return;
      } catch (error) {
        if (!dispatched || !mounted.current || submitted?.id !== id) throw error;
        // A transport error cannot establish how far the write progressed.
        // Retain the cause only for an authoritative refusal or legacy seal.
        submitted.cause = playerResourceCause(error);
        return;
      }
      await bootstrap(null);
    });
  }

  const disabled = busy || Boolean(pending) || blocked;
  const ingotMod = snapshot?.modules.ingot;
  const fragmentsMod = snapshot?.modules.fragments;
  const gloryMod = snapshot?.modules.glory;
  const clansMod = snapshot?.modules.clans;
  const ingotState = ingotMod?.status === "available" ? resolveIngotOwnershipState(ingotMod) : null;
  const ingotEditable = ingotMod?.status === "available" ? canEditIngot(ingotMod) : false;
  const selectedClan = clansMod?.status === "available" ? clansMod.clans.find(c => c.clan_id === clan) : undefined;
  const hasOtherEditableClans =
    clansMod?.status === "available" ? clansMod.clans.some(c => c.editable) : false;

  return (
    <section className="player-resources" data-resource-section={section} data-discovery={discovery.kind}>
      <div className="character-toolbar">
        <h2>{section === "glory" ? "武功与武家" : titles[section]}</h2>
        <button disabled={busy || Boolean(pending)} onClick={reload}>
          重新读取人物数据
        </button>
      </div>
      <p className="character-hint">
        {section === "ingot"
          ? "修改灵银地金内储存的精华，随身精华和道具数量保持不变。"
          : section === "fragments"
            ? "修改供养魂核获得、用于魂核和守护灵觉醒等操作的常世的残思。"
            : "武功余额和各武家的阶级分别修改。武家阶级会结合该武家的贡献与隶属时间计算。"}
      </p>
      <Notice
        tone="info"
        text="写入后请在游戏内核对数值，并在神社正常存档。PC 3.0.2.0 已通过实机测试；PC 3.1.1.0 与 PC 2.0.2.0 写入后请自行核对保存与重载效果。"
      />
      {section === "glory" && <Notice text="武功余额属于账号共用数据，随存档保存，联机同步不会覆盖或回滚。" />}
      {discovery.kind === "prestige_blocked" && <Notice text="请先到恩惠点数分区核对上次操作。" />}
      {!pending && <Notice className="player-write-result" text={writeNotice} />}
      <Notice className="player-read-result" text={message} />
      {pending && (
        <section className="character-plan player-recovery">
          <h3>有待核对的人物操作</h3>
          <p role="status">{discovery.kind === "pending" && discovery.missing
            ? "尚未找到操作记录，请点击“恢复核对”确认结果，不要重复写入。"
            : "操作结果尚未确认，请先核对上次操作，不要重复写入。"}</p>
          <p>重新读取操作记录或核对当前游戏，只会检查结果，不会重复写入。</p>
          <div className="character-actions">
            <button disabled={busy} onClick={() => void run(() => bootstrap(pending))}>
              读取操作记录
            </button>
            <button disabled={busy} onClick={() => void run(() => bootstrap(pending, true))}>
              恢复核对
            </button>
          </div>
        </section>
      )}
      {review && !blocked && (
        <section className="character-plan player-review">
          <h3 tabIndex={-1} ref={heading}>
            确认人物数据修改
          </h3>
          <dl>
            <div>
              <dt>修改项目</dt>
              <dd>{titles[review.field]}</dd>
            </div>
            {review.field === "clan_rank" && (
              <div>
                <dt>武家</dt>
                <dd>{clanName(review.clan)}</dd>
              </div>
            )}
            <div>
              <dt>修改前 → 修改后</dt>
              <dd>
                {review.field === "clan_rank"
                  ? localize(rankName(Number(review.before))) + " → " + localize(rankName(Number(review.after)))
                  : review.before + " → " + review.after}
              </dd>
            </div>
            {review.stored !== undefined && (
              <div>
                <dt>修改后的武家贡献</dt>
                <dd>{review.stored}</dd>
              </div>
            )}
          </dl>
          <div className="character-actions">
            <button className="primary" disabled={busy || blocked} onClick={() => void write()}>
              确认写入人物数据
            </button>
            <button disabled={busy} onClick={() => setReview(null)}>
              取消
            </button>
          </div>
        </section>
      )}
      {snapshot && (
        <div className="player-resource-grid">
          {section === "ingot" && ingotMod && ingotMod.status !== "not_requested" && (
            <section
              className="player-resource-card"
              data-resource-field="ingot"
              data-module-status={ingotMod.status}
              data-module-reason={ingotMod.status === "unavailable" ? ingotMod.reason_code : undefined}
            >
              <h3>{titles.ingot}</h3>
              {ingotMod.status === "available" ? (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>{ingotMod.value}</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>{ingotMod.max}</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input
                      inputMode="numeric"
                      aria-label="目标数量"
                      disabled={disabled || !ingotEditable}
                      value={draft}
                      onChange={e => {
                        setDraft(e.target.value);
                        setReview(null);
                      }}
                    />
                  </label>
                  <button disabled={disabled || !ingotEditable} onClick={() => prepare("ingot", draft)}>
                    核对修改
                  </button>
                  {ingotState === "absent" && (
                    <p className="character-hint" data-ingot-ownership="absent">
                      当前角色尚未持有灵银地金，不能修改储存精华。
                    </p>
                  )}
                  {ingotState === "unavailable" && (
                    <p
                      className="character-hint"
                      role="status"
                      data-ingot-ownership="unavailable"
                      data-ingot-reason={ingotMod.ingot_ownership_reason ?? "unknown"}
                    >
                      {formatIngotOwnershipUnavailableMessage(ingotMod.ingot_ownership_reason)}
                    </p>
                  )}
                </>
              ) : (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>—</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>—</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input inputMode="numeric" aria-label="目标数量" disabled value="" />
                  </label>
                  <button disabled>核对修改</button>
                  <p className="character-hint" role="status">
                    {formatModuleUnavailableMessage("ingot", ingotMod.reason_code)}
                  </p>
                </>
              )}
            </section>
          )}
          {section === "fragments" && fragmentsMod && fragmentsMod.status !== "not_requested" && (
            <section
              className="player-resource-card"
              data-resource-field="fragments"
              data-module-status={fragmentsMod.status}
              data-module-reason={fragmentsMod.status === "unavailable" ? fragmentsMod.reason_code : undefined}
            >
              <h3>{titles.fragments}</h3>
              {fragmentsMod.status === "available" ? (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>{fragmentsMod.value}</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>{fragmentsMod.max}</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input
                      inputMode="numeric"
                      aria-label="目标数量"
                      disabled={disabled}
                      value={draft}
                      onChange={e => {
                        setDraft(e.target.value);
                        setReview(null);
                      }}
                    />
                  </label>
                  <button disabled={disabled} onClick={() => prepare("fragments", draft)}>
                    核对修改
                  </button>
                </>
              ) : (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>—</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>—</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input inputMode="numeric" aria-label="目标数量" disabled value="" />
                  </label>
                  <button disabled>核对修改</button>
                  <p className="character-hint" role="status">
                    {formatModuleUnavailableMessage("fragments", fragmentsMod.reason_code)}
                  </p>
                </>
              )}
            </section>
          )}
          {section === "glory" && gloryMod && gloryMod.status !== "not_requested" && (
            <section
              className="player-resource-card"
              data-resource-field="glory"
              data-module-status={gloryMod.status}
              data-module-reason={gloryMod.status === "unavailable" ? gloryMod.reason_code : undefined}
            >
              <h3>{titles.glory}</h3>
              {gloryMod.status === "available" ? (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>{gloryMod.value}</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>{gloryMod.max}</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input
                      inputMode="numeric"
                      aria-label="目标数量"
                      disabled={disabled || !gloryMod.editable}
                      value={gloryDraft}
                      onChange={e => {
                        setGloryDraft(e.target.value);
                        setReview(null);
                      }}
                    />
                  </label>
                  <button
                    disabled={disabled || !gloryMod.editable}
                    onClick={() => prepare("glory", gloryDraft)}
                  >
                    核对修改
                  </button>
                  {!gloryMod.editable && (
                    <p
                      className="character-hint"
                      role="status"
                      data-glory-block-reason={gloryMod.edit_block_reason ?? "sequence_mismatch"}
                    >
                      {formatGloryEditBlockedMessage(gloryMod.edit_block_reason)}
                    </p>
                  )}
                </>
              ) : (
                <>
                  <dl>
                    <div>
                      <dt>当前数量</dt>
                      <dd>—</dd>
                    </div>
                    <div>
                      <dt>游戏上限</dt>
                      <dd>—</dd>
                    </div>
                  </dl>
                  <label>
                    目标数量
                    <input inputMode="numeric" aria-label="目标数量" disabled value="" />
                  </label>
                  <button disabled>核对修改</button>
                  <p className="character-hint" role="status">
                    {formatModuleUnavailableMessage("glory", gloryMod.reason_code)}
                  </p>
                </>
              )}
            </section>
          )}
          {section === "glory" && clansMod && clansMod.status !== "not_requested" && (
            <section
              className="player-resource-card"
              data-resource-field="clan_rank"
              data-module-status={clansMod.status}
              data-module-reason={clansMod.status === "unavailable" ? clansMod.reason_code : undefined}
            >
              <h3>武家阶级</h3>
              {clansMod.status === "available" ? (
                <>
                  <dl>
                    <div>
                      <dt>当前隶属武家</dt>
                      <dd data-current-clan-id={clansMod.current_clan_id}>
                        {clanName(clansMod.current_clan_id)}
                      </dd>
                    </div>
                  </dl>
                  {clansMod.current_clan_state === "record_missing" && (
                    <p className="character-hint" role="status" data-clan-state="record_missing">
                      {formatCurrentClanMissingRecordMessage(
                        clanName(clansMod.current_clan_id),
                        hasOtherEditableClans,
                      )}
                    </p>
                  )}
                  {clansMod.current_clan_state === "tenure_clock_unavailable" && (
                    <p
                      className="character-hint"
                      role="status"
                      data-clan-state="tenure_clock_unavailable"
                      data-clock-reason={clansMod.clock_reason ?? "unknown"}
                    >
                      {formatClockUnavailableMessage(clansMod.clock_reason)}
                    </p>
                  )}
                  <label>
                    武家
                    <select
                      aria-label="武家"
                      disabled={disabled || clansMod.clans.length === 0}
                      value={clan}
                      onChange={e => {
                        const id = Number(e.target.value);
                        clanSelection.current = id;
                        setClan(id);
                        setReview(null);
                        setTargetRank(String(clansMod.clans.find(c => c.clan_id === id)?.rank ?? 0));
                      }}
                    >
                      <option value={0}>请选择武家</option>
                      {catalog.clans.map(c => (
                        <option key={c.id} value={c.id} disabled={!clansMod.clans.some(r => r.clan_id === c.id)}>
                          {c.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <dl>
                    <div>
                      <dt>当前阶级</dt>
                      <dd>{selectedClan && selectedClan.rank !== null ? rankName(selectedClan.rank) : "—"}</dd>
                    </div>
                    <div>
                      <dt>武家贡献</dt>
                      <dd>{selectedClan?.stored ?? "—"}</dd>
                    </div>
                    <div>
                      <dt>隶属时间贡献</dt>
                      <dd>{selectedClan && selectedClan.tenure !== null ? selectedClan.tenure : "—"}</dd>
                    </div>
                  </dl>
                  <label>
                    目标阶级
                    <select
                      aria-label="目标阶级"
                      disabled={disabled || !selectedClan || !selectedClan.editable}
                      value={targetRank}
                      onChange={e => {
                        setTargetRank(e.target.value);
                        setReview(null);
                      }}
                    >
                      {catalog.ranks.map(r => (
                        <option key={r.index} value={r.index}>
                          {r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <button
                    disabled={disabled || !selectedClan || !selectedClan.editable}
                    onClick={() => prepare("clan_rank", targetRank, clan)}
                  >
                    核对修改
                  </button>
                  <p className="character-hint">仅修改所选武家的贡献，不改变隶属武家、庇佑选择或势力战得分。</p>
                </>
              ) : (
                <>
                  <label>
                    武家
                    <select aria-label="武家" disabled value={0}>
                      <option value={0}>请选择武家</option>
                    </select>
                  </label>
                  <dl>
                    <div>
                      <dt>当前阶级</dt>
                      <dd>—</dd>
                    </div>
                    <div>
                      <dt>武家贡献</dt>
                      <dd>—</dd>
                    </div>
                    <div>
                      <dt>隶属时间贡献</dt>
                      <dd>—</dd>
                    </div>
                  </dl>
                  <label>
                    目标阶级
                    <select aria-label="目标阶级" disabled value="0">
                      {catalog.ranks.map(r => (
                        <option key={r.index} value={r.index}>
                          {r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <button disabled>核对修改</button>
                  <p className="character-hint" role="status">
                    {formatModuleUnavailableMessage("clans", clansMod.reason_code)}
                  </p>
                </>
              )}
            </section>
          )}
        </div>
      )}
    </section>
  );
}
