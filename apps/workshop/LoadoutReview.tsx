import React, { useEffect, useReducer, useRef, useState } from "react";
import type {
  Family, LoadoutDetail, LoadoutParams, LoadoutResults, LoadoutV1, LocalId,
} from "../../packages/contracts/loadout";
import {
  isSavePreIntentRefusal, matchesInstalledSave, sameSnapshot, saveReceiptFacts, type ViewSnapshot,
} from "../desktop/src/save-session";
import { itemCatalog, nameLabel } from "./equipment-facets";
import { localize, localizeFormat } from "./presentation";
import { loadoutError } from "./public-errors";
import { saveSession, saveObserver } from "./save-workspace";
import {
  legalityLabels, legalityReasons, coreBlockers, equipScope,
  audits, bindings, byteLimit, canPrepare, canPrepareEquip, canPreparePreset, coreLabel,
  coverageText, directEquipCounts, eligible, equipBlockerText, equipPrepareParams, equipReviewBlockers,
  exclusionReasonText, inventoryNotes, itemBatch, markerRepairedText, parseLoadoutPackage, presetBlockerText, presetNameIssueText,
  presetNameLimit, presetPrepareParams, reduceLoadout, reviewParams, reviewTotals,
  selectionLimit, slotLabels, validatePresetName, type State, type WriteMode,
} from "./loadout-model";

type Props = {
  effects: Map<number, string>;
  allowPrepare: boolean;
  allowPreparePreset: boolean;
  allowPrepareEquip: boolean;
  allowPrepareEquipWithCores: boolean;
  singleItemImport: boolean;
  file: File;
  target: ViewSnapshot;
  active: LoadoutDetail;
  slot: number;
  close: () => void;
};
type Choice = LoadoutParams["save.loadout_review"]["choices"][number];
type ItemsPreview = LoadoutResults["save.prepare_loadout_items"]["preview"]["loadout"];

function item(pkg: LoadoutV1, ref: LocalId | null) {
  const row = pkg.records.find(r => r.ref === ref);
  if (!row) return "—";
  const name = itemCatalog[row.item_id]?.[0];
  return <span>{name ? nameLabel(name) : row.kind === "scroll" ? "绘卷" : "不可用（缺少名称）"}
    <small> · {row.fields.level}{"plus" in row.fields && row.fields.plus > 0 ? " +" + row.fields.plus : ""}</small></span>;
}

export function LoadoutReview({
  effects, allowPrepare, allowPreparePreset, allowPrepareEquip, allowPrepareEquipWithCores, singleItemImport, file, target, active, slot, close,
}: Props) {
  const session = saveSession!;
  const dialog = useRef<HTMLDialogElement>(null);
  const appliedCores = useRef(false);
  const owner = useRef<string | null>(null);
  const discarding = useRef<Promise<void>>(Promise.resolve());
  const discardingId = useRef<string | null>(null);
  const mounted = useRef(false);
  const raw = useRef("");
  const current = useRef(0);
  const choices = useRef<Choice[]>([]);
  const [activeTarget, setActiveTarget] = useState<ViewSnapshot>(target);
  const [activeDetail, setActiveDetail] = useState<LoadoutDetail>(active);
  const [canPrepareItems, setCanPrepareItems] = useState(allowPrepare);
  const [canPresetCap, setCanPresetCap] = useState(!singleItemImport && allowPreparePreset);
  const [canEquipCap, setCanEquipCap] = useState(!singleItemImport && allowPrepareEquip);
  const [coreCap, setCoreCap] = useState(!singleItemImport && allowPrepareEquipWithCores);
  const [state, dispatch] = useReducer(reduceLoadout, {
    phase: "checking",
    generation: 0,
    allowPreset: canPresetCap,
    allowEquip: canEquipCap,
  } as State);
  const [now, tick] = useState(Date.now);
  const [problem, setProblem] = useState("");
  const [pkg, setPackage] = useState<LoadoutV1 | null>(null);
  const busy = ["checking", "preparing", "committing", "recovering"].includes(state.phase);
  const reviewed = "result" in state ? state : null;
  const expired = reviewed && now >= reviewed.expires;
  const editable = canPrepareItems && state.phase === "reviewed" && !expired;
  const allowAnyPrepare = canPrepareItems || canPresetCap || canEquipCap || coreCap;

  async function discard() {
    await discarding.current;
    if (owner.current && session.getSnapshot().plan?.plan_id === owner.current) {
      const planId = owner.current;
      discardingId.current = planId;
      try {
        await session.discardReviewed("loadout", planId);
        if (owner.current === planId) owner.current = null;
      } finally {
        if (discardingId.current === planId) discardingId.current = null;
      }
    } else {
      owner.current = null;
    }
  }

  function discardInBackground() {
    const planId = owner.current;
    if (!planId || discardingId.current === planId) return;
    discardingId.current = planId;
    const task = (async () => {
      if (session.getSnapshot().plan?.plan_id === planId) {
        await session.discardReviewed("loadout", planId);
      }
      if (owner.current === planId) owner.current = null;
    })();
    discarding.current = task.catch((error) => {
      if (mounted.current) setProblem(loadoutError(error));
    }).finally(() => {
      if (discardingId.current === planId) discardingId.current = null;
    });
  }

  async function cancel() {
    if (busy) return;
    try {
      await discard();
      close();
    } catch (error) { setProblem(loadoutError(error)); }
  }

  async function check(
    generation: number,
    selection: Choice[],
    scope: Family | "all" = "all",
    reviewTarget: ViewSnapshot = activeTarget,
    presetCap: boolean = canPresetCap,
    equipCap: boolean = canEquipCap,
    allCap: boolean = coreCap,
  ) {
    const request = ++current.current;
    try {
      if (!generation) {
        if (file.size > byteLimit) throw Error("LOADOUT_PACKAGE");
        raw.current = new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer());
      }
      await discarding.current;
      if (!mounted.current || request !== current.current) return;
      const snapshot = session.getSnapshot();
      if (!snapshot.inventory || !sameSnapshot(reviewTarget, snapshot.inventory) || snapshot.uncertainOperationId || snapshot.plan)
        throw Error("LOADOUT_STALE");
      const params = reviewParams("save", reviewTarget, raw.current, selection, scope);
      const reply = await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_review", params }));
      if (!mounted.current || request !== current.current) return;
      if (!reply || !("loadout_review" in reply) || session.getSnapshot().inventory !== snapshot.inventory)
        throw Error("LOADOUT_STALE");
      // Only render a package accepted by the closed worker parser. Keep its original text for every review.
      if (!generation) setPackage(parseLoadoutPackage(raw.current));
      dispatch({
        type: "review",
        generation,
        result: reply.loadout_review,
        now: Date.now(),
        allowPreset: presetCap,
        allowEquip: !singleItemImport && equipCap,
        coreCap: !singleItemImport && allCap,
      });
    } catch (error) {
      if (mounted.current && request === current.current) {
        dispatch({ type: "failed", generation, message: loadoutError(error) });
      }
    }
  }

  useEffect(() => {
    mounted.current = true;
    const modal = dialog.current!;
    modal.showModal();
    void check(0, []);
    const timer = setInterval(() => tick(Date.now()), 500);
    return () => {
      mounted.current = false;
      ++current.current;
      clearInterval(timer);
      modal.close();
      void discard().catch(() => { /* SaveSession keeps the plan and error visible. */ });
    };
  }, []);

  function choose(ref: LocalId, choice_ref: string) {
    if (!reviewed || state.phase !== "reviewed" || expired) return;
    const retained = choices.current.filter(c => c.ref !== ref);
    choices.current = choice_ref ? [...retained, { ref, choice_ref }] : retained;
    recheck(reviewed.family, reviewed.mode === "items" ? reviewed.family : "all");
  }

  function recheck(family: Family, scope: Family | "all" = family) {
    if (!reviewed || state.phase !== "reviewed" || expired) return;
    const generation = state.generation + 1;
    dispatch({ type: "check", generation, family });
    void check(generation, choices.current, scope);
  }

  function changeEquipScope(includeCores: boolean) {
    if (singleItemImport || !coreCap || busy || expired ||
        (state.phase !== "reviewed" && state.phase !== "prepared") || state.mode !== "equip" ||
        (includeCores && !state.result.write_readiness.equip_all_ready)) return;
    if (state.phase === "prepared") discardInBackground();
    setProblem("");
    const generation = state.generation + 1;
    dispatch({ type: "check", generation, family: state.family, includeCores });
    void check(generation, choices.current, "all");
  }

  function switchMode(mode: WriteMode) {
    if (busy || expired || (state.phase !== "reviewed" && state.phase !== "prepared")) return;
    if (mode === "preset" && !state.allowPreset) return;
    if (mode === "equip" && !state.allowEquip) return;
    if (mode === state.mode) return;
    if (state.phase === "prepared") discardInBackground();
    setProblem("");
    dispatch({ type: "mode", mode });
  }

  function onModeTabKeyDown(e: React.KeyboardEvent<HTMLDivElement>) {
    if (!reviewed || busy || expired) return;
    const tabs = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]:enabled'));
    const focused = tabs.findIndex(tab => tab === document.activeElement);
    if (focused < 0 || tabs.length < 2) return;
    let next: number;
    switch (e.key) {
      case "ArrowRight": next = (focused + 1) % tabs.length; break;
      case "ArrowLeft": next = (focused + tabs.length - 1) % tabs.length; break;
      case "Home": next = 0; break;
      case "End": next = tabs.length - 1; break;
      default: return;
    }
    e.preventDefault();
    tabs[next].focus();
    tabs[next].click();
  }

  function editPreset(update: { presetIndex?: number | null; presetName?: string }) {
    if (busy || expired || (state.phase !== "reviewed" && state.phase !== "prepared")) return;
    if (state.phase === "prepared") discardInBackground();
    setProblem("");
    dispatch({ type: "preset", ...update });
  }

  async function freshReviewForPrepare(scope: Family | "all") {
    await discard();
    const snapshot = session.getSnapshot();
    if (!snapshot.inventory || !sameSnapshot(activeTarget, snapshot.inventory) || snapshot.uncertainOperationId || snapshot.plan) {
      throw Error("LOADOUT_STALE");
    }
    const params = reviewParams("save", activeTarget, raw.current, choices.current, scope);
    const reply = await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_review", params }));
    if (!reply || !("loadout_review" in reply) || session.getSnapshot().inventory !== snapshot.inventory) {
      throw Error("LOADOUT_STALE");
    }
    return reply.loadout_review;
  }

  async function prepareItems() {
    const started = Date.now();
    if (!canPrepareItems || state.phase !== "reviewed" || !canPrepare(state, started)) return;
    if (singleItemImport && (state.refs.length !== 1 || state.refs[0] !== pkg?.records[0]?.ref)) return;
    dispatch({ type: "prepare", now: started, kind: "items" });
    try {
      let reviewRef = state.result.review_ref;
      if (state.reviewConsumed) {
        const fresh = await freshReviewForPrepare(state.family);
        if (!mounted.current) return;
        const available = eligible(fresh, state.family);
        if (fresh.blocked || fresh.counts.ambiguous > 0 || state.refs.some(r => !available.includes(r))) {
          throw Error("LOADOUT_STALE");
        }
        reviewRef = fresh.review_ref;
      }
      const plan = await session.prepareLoadoutItems(activeTarget, {
        review_ref: reviewRef,
        family: state.family,
        selected_refs: state.refs,
      });
      owner.current = plan.plan_id;
      if (!mounted.current) { await discard(); return; }
      const preview = plan.preview.loadout as ItemsPreview | undefined;
      if (!preview || preview.family !== state.family || preview.count !== state.refs.length ||
          plan.kind !== (state.family === "equipment" ? "edit" : "install_many") ||
          JSON.stringify(preview.selected_refs) !== JSON.stringify(state.refs)) {
        await discard();
        throw Error("LOADOUT_STALE");
      }
      dispatch({
        type: "prepared",
        planId: plan.plan_id,
        expires: session.getSnapshot().planExpiresAt!,
        prepared: { kind: "items", family: state.family, refs: state.refs },
      });
    } catch (error) {
      if (mounted.current) dispatch({ type: "failed", generation: state.generation, message: loadoutError(error) });
    }
  }

  async function preparePreset() {
    if (singleItemImport) return;
    const started = Date.now();
    if (!canPresetCap || state.phase !== "reviewed" || !canPreparePreset(state, started)) return;
    dispatch({ type: "prepare", now: started, kind: "preset" });
    try {
      let reviewRef = state.result.review_ref;
      if (state.reviewConsumed) {
        const fresh = await freshReviewForPrepare("all");
        if (!mounted.current) return;
        if (
          !fresh.write_readiness.preset_ready ||
          state.preset.presetIndex === null ||
          !fresh.write_readiness.empty_preset_slots.includes(state.preset.presetIndex)
        ) {
          throw Error("LOADOUT_STALE");
        }
        reviewRef = fresh.review_ref;
      }
      const request = presetPrepareParams(reviewRef, state.preset);
      const plan = await session.prepareLoadoutPreset(activeTarget, request);
      owner.current = plan.plan_id;
      if (!mounted.current) { await discard(); return; }
      const preview = plan.preview.loadout_preset;
      if (
        plan.kind !== "edit" ||
        !preview ||
        preview.preset_index !== request.preset_index ||
        preview.preset_name !== request.preset_name ||
        preview.profile_source !== "target_save"
      ) {
        await discard();
        throw Error("LOADOUT_STALE");
      }
      dispatch({
        type: "prepared",
        planId: plan.plan_id,
        expires: session.getSnapshot().planExpiresAt!,
        prepared: { kind: "preset", preview },
      });
    } catch (error) {
      if (mounted.current) dispatch({ type: "failed", generation: state.generation, message: loadoutError(error) });
    }
  }

  async function prepareEquip() {
    const started = Date.now();
    if (singleItemImport || !equipCounts || state.phase !== "reviewed" || !canPrepareEquip(state, started)) return;
    dispatch({ type: "prepare", now: started, kind: "equip" });
    try {
      let reviewRef = state.result.review_ref;
      if (state.reviewConsumed) {
        const fresh = await freshReviewForPrepare("all");
        if (!mounted.current) return;
        if (state.withCores ? !fresh.write_readiness.equip_all_ready : !fresh.write_readiness.equip_ready) {
          throw Error("LOADOUT_STALE");
        }
        reviewRef = fresh.review_ref;
      }
      const request = equipPrepareParams(reviewRef, equipScope(state.result, state.withCores));
      const plan = await session.prepareLoadoutEquip(activeTarget, request, equipCounts);
      owner.current = plan.plan_id;
      if (!mounted.current) { await discard(); return; }
      const preview = plan.preview.loadout_equip;
      if (plan.kind !== "edit" || !preview || (!state.withCores && preview.soul_cores_untouched !== true)) {
        await discard();
        throw Error("LOADOUT_STALE");
      }
      dispatch({
        type: "prepared",
        planId: plan.plan_id,
        expires: session.getSnapshot().planExpiresAt!,
        prepared: { kind: "equip", preview },
      });
    } catch (error) {
      if (mounted.current) dispatch({ type: "failed", generation: state.generation, message: loadoutError(error) });
    }
  }

  async function submit() {
    const recovery = state.phase === "uncertain";
    const started = Date.now();
    if (!recovery && (state.phase !== "prepared" || !state.acknowledged || started >= state.expires)) return;
    const commitKind: WriteMode =
      state.phase === "prepared"
        ? state.prepared.kind
        : state.phase === "uncertain" && state.commitKind
          ? state.commitKind
          : "items";
    const presetSlot =
      state.phase === "prepared" && state.prepared.kind === "preset"
        ? state.prepared.preview.preset_index + 1
        : state.phase === "uncertain"
          ? (state.priorPreset?.presetIndex ?? 0) + 1
          : 1;
    if (state.phase === "prepared") appliedCores.current = state.prepared.kind === "equip" && !state.prepared.preview.soul_cores_untouched;
    dispatch(recovery ? { type: "recover" } : { type: "commit", now: started });
    try {
      const receipt = state.phase === "prepared" ? await session.commit(state.planId) : await session.recoverReceipt();
      if (session.getSnapshot().uncertainOperationId) { dispatch({ type: "uncertain" }); return; }
      // Inventory may have been inspected while the outcome was still unknown.
      // Read it again after settlement, before offering any continuation.
      let refreshed: ViewSnapshot | null = null;
      try {
        refreshed = await session.refresh();
      } catch (error) {
        if (mounted.current) setProblem(loadoutError(error));
      }
      if (!mounted.current) return;
      const facts = saveReceiptFacts(receipt);
      const installed = matchesInstalledSave(receipt, refreshed);
      let message: string;
      if (facts.status !== "committed" && facts.status !== "committed_with_warning") {
        message = commitKind === "preset"
          ? "未确认预设写入成功，请重新读取存档。"
          : commitKind === "equip"
            ? "未确认直接应用成功，请重新读取存档。"
            : "未确认添加成功，请重新读取存档。";
      } else if (facts.hasWarning) {
        message = "已写入但有警告。请核对存档后再继续。";
      } else if (!installed) {
        message = "无法核对写入回执与当前存档，请重新读取并检查配装。";
      } else {
        message = commitKind === "preset"
          ? localizeFormat("已写入神社战斗准备 {slot}。请进入游戏在神社应用此预设。", { slot: presetSlot })
          : commitKind === "equip"
            ? appliedCores.current ? "已应用配装，请重新载入存档确认效果。" : "已直接应用装备与绘卷到当前穿戴。请重新载入存档确认效果。"
            : "已添加物品。请在游戏内装备。";
      }
      const canChainAfterItems = commitKind === "items" && installed && !session.getSnapshot().uncertainOperationId;
      const canChainPreset = canChainAfterItems && canPresetCap;
      const canChainEquip = canChainAfterItems && (canEquipCap || coreCap);
      dispatch({ type: "done", generation: state.generation, message, canChainPreset, canChainEquip });
    } catch (error) {
      if (!mounted.current) return;
      if (session.getSnapshot().uncertainOperationId) { dispatch({ type: "uncertain" }); return; }
      const message = state.phase === "prepared" && isSavePreIntentRefusal(error, state.planId)
        ? loadoutError("SAVE_PRE_INTENT_REFUSED")
        : loadoutError(error);
      dispatch({ type: "failed", generation: state.generation, message });
      if (!session.getSnapshot().inventory) {
        try { await session.refresh(); } catch (refreshError) {
          if (mounted.current) setProblem(loadoutError(refreshError));
        }
      }
    }
  }

  async function chainRefresh() {
    if (busy || state.phase !== "done" || (!state.canChainPreset && !state.canChainEquip)) return;
    const generation = state.generation + 1;
    const request = ++current.current;
    setProblem("");
    choices.current = [];
    dispatch({ type: "chain", generation, allowPreset: canPresetCap, allowEquip: canEquipCap });
    try {
      const snapshot = session.getSnapshot();
      if (!snapshot.inventory || snapshot.inventory.save_id !== activeTarget.save_id || snapshot.uncertainOperationId ||
          snapshot.plan || !snapshot.receipt || snapshot.receipt.operation_id !== owner.current ||
          !matchesInstalledSave(snapshot.receipt, snapshot.inventory)) {
        throw Error("LOADOUT_STALE");
      }
      const freshTarget: ViewSnapshot = snapshot.inventory;
      const indexReply = await saveObserver!.run(() => window.operations.execute({
        method: "save.loadout_index",
        params: { save_id: freshTarget.save_id },
      }));
      if (!mounted.current || request !== current.current) return;
      if (!indexReply || !("loadout_index" in indexReply)) throw Error("LOADOUT_UNSUPPORTED");
      const index = indexReply.loadout_index;
      if (index.source_kind !== "save" || index.source_sha256 !== freshTarget.source_sha256) {
        throw Error("LOADOUT_STALE");
      }
      if (!index.capabilities.includes("inspect") || !index.capabilities.includes("review")) {
        throw Error("LOADOUT_UNSUPPORTED");
      }
      const detailReply = await saveObserver!.run(() => window.operations.execute({
        method: "save.loadout_detail",
        params: { save_id: freshTarget.save_id, snapshot_ref: index.snapshot_ref, selection: { kind: "active" } },
      }));
      if (!mounted.current || request !== current.current) return;
      if (!detailReply || !("loadout_detail" in detailReply) || detailReply.loadout_detail.selection.kind !== "active") {
        throw Error("LOADOUT_STALE");
      }
      const nextItemsCap = index.capabilities.includes("prepare_items");
      const nextPresetCap = index.capabilities.includes("prepare_preset");
      const nextEquipCap = index.capabilities.includes("prepare_equip");
      setActiveTarget(freshTarget);
      setActiveDetail(detailReply.loadout_detail);
      setCanPrepareItems(nextItemsCap);
      setCanPresetCap(nextPresetCap);
      const nextCoreCap = index.capabilities.includes("prepare_equip_with_cores");
      setCoreCap(nextCoreCap);
      setCanEquipCap(nextEquipCap);
      await check(generation, [], "all", freshTarget, nextPresetCap, nextEquipCap, nextCoreCap);
    } catch (error) {
      if (mounted.current && request === current.current) {
        dispatch({ type: "failed", generation, message: loadoutError(error) });
      }
    }
  }

  const seen = new Set<LocalId>();
  function difference(style: string, title: React.ReactNode, before: LocalId | null, ref: LocalId | null, index: number, showCreateControls: boolean) {
    if (!pkg || !reviewed || (!before && !ref) || (singleItemImport && !ref)) return null;
    const { result, refs, family } = reviewed;
    const row = result.rows.find(r => r.ref === ref);
    const first = ref && !seen.has(ref);
    if (ref) seen.add(ref);
    const selected = ref && refs.includes(ref);
    const record = pkg.records.find(r => r.ref === ref);
    const id = "lo-" + style + "-" + index;
    const labels = "lo-style-" + style + " " + id + "-slot " + id + "-item";
    const pending = !!row && !!notes?.pending.has(row.ref);
    const unread = !!row && !!notes?.unread.has(row.ref);
    const assessed = row && !pending && !unread;
    const manual = row?.audit === "modded" && row.status === "missing";
    const other = row?.exclusion === "other_family" || (row?.eligible && row.eligible !== family);
    const canChooseAmbiguous = state.phase === "reviewed" && !expired;
    return <div className="lo-diff" key={index}>
      <span id={id + "-slot"}>{title}</span>
      <span>{!singleItemImport && <>{item(activeDetail.package, before)} → </>}<span id={id + "-item"}>{item(pkg, ref)}</span>
        {record && record.effects.some(Boolean) && <details className="lo-recipe">
          <summary>查看词条详情</summary>
          {record.effects.map((effect, i) => {
            if (!effect) return null;
            const name = effects.get(effect.effect_id);
            return <div key={i}>{name ? nameLabel(name) : "不可用（缺少名称）"} · {localizeFormat("词条数值 {value} · 浮动 {roll}%", { value: effect.value, roll: effect.roll })}</div>;
          })}
        </details>}
      </span>
      <span>
        {pending ? localize("已在背包") : unread ? localize("仓库未读取") : row && bindings[row.status]}{" "}
        {assessed && <small className="lo-badge">{manual ? "手动构造" : audits[row.audit]}</small>}
        {assessed && <small className="lo-badge" data-legality={row.legality} style={{
          color: { verified_native: "green", verified_rules: "teal", unknown_legality: "darkgoldenrod", illegal_modded: "crimson" }[row.legality],
        }}>{localize(legalityLabels[row.legality])}</small>}
        {assessed && row.legality_reasons.map(reason => <small key={reason} style={{ display: "block" }}>{localize(legalityReasons[reason])}</small>)}
        {row?.markers_repaired && (
          <small className="lo-marker-warn" data-markers-repaired="true">
            {markerRepairedText(row.status)}
          </small>
        )}
      </span>
      <span className="lo-action">
        {row && first && canChooseAmbiguous && choices.current.some(choice => choice.ref === row.ref) && (
          <button type="button" data-clear-choice aria-describedby={labels} onClick={() => choose(row.ref, "")}>
            清空选择
          </button>
        )}
        {row && !first ? "其他栏位已列出此物品" :
          pending ? <small className="lo-exclusion-reason" data-exclusion="ineligible" data-awaiting-reveal>
            {localize("在游戏中揭秘后即可使用，无需再次添加。")}
          </small> : unread ? <small data-exclusion="unverified_coverage" /> :
          row?.status === "ambiguous" ? <select aria-labelledby={labels} value=""
            disabled={!canChooseAmbiguous} onChange={e => choose(row.ref, e.target.value)}>
            <option value="">请选择</option>
            {row.choices.map((choice, i) => <option key={choice} value={choice}>{localizeFormat("候选 {n}", { n: i + 1 })}</option>)}
          </select> : !showCreateControls ? (
            !row ? "空栏位"
              : row.exclusion && row.exclusion !== "other_family"
                ? <small className="lo-exclusion-reason" data-exclusion={row.exclusion}>{localize(exclusionReasonText(row.exclusion))}</small>
                : row.status === "missing" ? "缺少物品"
                  : row.status === "same_source_identity" || row.status === "equivalent_local_recipe" || row.status === "storage_only"
                    ? "已匹配"
                    : bindings[row.status]
          ) : other ? <small className="lo-switch-hint">{record?.kind === "scroll" ? "切换至“绘卷”以选择" : "切换至“装备与魂核”以选择"}</small> :
            row?.exclusion ? <small className="lo-exclusion-reason" data-exclusion={row.exclusion}>{localize(exclusionReasonText(row.exclusion))}</small> :
              row && eligible(result, family).includes(row.ref) ? <label>
                <input type="checkbox" aria-labelledby={labels} checked={!!selected} disabled={!editable || (!selected && refs.length >= selectionLimit)}
                  onChange={() => dispatch({ type: "select", family, refs: selected ? refs.filter(r => r !== ref) : [...refs, row.ref] })} />
                {selected ? "待创建" : "未选中"}</label> : "不变"}
      </span>
    </div>;
  }

  const result = reviewed?.result;
  const readiness = result?.write_readiness;
  const full = reviewed?.withCores;
  const equipCounts = pkg && result ? {
    ...directEquipCounts(pkg, result.rows, activeDetail),
    cores: {
      min: pkg.cores.filter((c, i) => Boolean(c.ref) !== Boolean(activeDetail.cores[i].ref)).length,
      max: pkg.cores.filter((c, i) => c.ref || activeDetail.cores[i].ref).length,
    },
  } : null;
  const equipIssues = readiness && equipCounts ? equipReviewBlockers(readiness.equip_blockers, equipCounts) : [];
  const clearAll = equipCounts?.positions === 0 && equipCounts.cleared > 0;
  const totals = reviewed && reviewTotals(reviewed.result, reviewed);
  const notes = reviewed && pkg && inventoryNotes(reviewed.result, pkg.records);
  const batch = reviewed && itemBatch(reviewed.result, reviewed);
  const pendingOnly = notes && notes.pending.size > 0 && result?.rows.every(row =>
    notes.pending.has(row.ref) || row.status === "same_source_identity" ||
    row.status === "equivalent_local_recipe" || row.status === "storage_only");
  const revealHelp = localize("绘卷已在背包中。请在游戏中揭秘并保存，再重新读取存档。");
  const nameCheck = reviewed ? validatePresetName(reviewed.preset.presetName) : null;
  const isPresetView = reviewed?.mode === "preset" && reviewed.allowPreset;
  const isEquipView = reviewed?.mode === "equip" && reviewed.allowEquip;
  const hasModeTabs = Boolean(reviewed && (reviewed.allowPreset || reviewed.allowEquip));
  const headingSubtitle =
    isPresetView || ("commitKind" in state && state.commitKind === "preset")
      ? "仅写入空的神社战斗准备栏位，不覆盖已有预设。"
      : isEquipView || ("commitKind" in state && state.commitKind === "equip")
        ? (full ?? appliedCores.current) ? "直接应用全部 30 栏" : "仅直接应用装备与绘卷到当前穿戴，魂核保持不变。"
        : "仅补齐物品，需在游戏内装备。";

  return <dialog className="lo-dialog" ref={dialog} aria-labelledby="lo-heading" onCancel={e => { e.preventDefault(); void cancel(); }}
    onKeyDown={e => {
      if (e.key !== "Tab") return;
      const nodes = Array.from(
        e.currentTarget.querySelectorAll<HTMLElement>("[tabindex='0'],button:enabled,select:enabled,input:enabled,summary"),
      ).filter(node => !node.matches(':disabled,[tabindex="-1"]') && node.getClientRects().length > 0);
      const index = nodes.indexOf(document.activeElement as HTMLElement);
      if (index < 0 || (e.shiftKey ? index === 0 : index === nodes.length - 1)) {
        e.preventDefault();
        (e.shiftKey ? nodes.at(-1) : nodes[0])?.focus();
      }
    }}>
    <header>
      <h2 id="lo-heading">{localizeFormat("目标角色等级 {level} · 存档 {slot}", { level: activeDetail.summary.character.level, slot })}</h2>
      <strong>{headingSubtitle}</strong>
    </header>
    <div className="lo-scroll" tabIndex={0} role="region" aria-label="导入并检查">
      {busy && <p role="status">正在核对配装…</p>}
      {state.phase === "uncertain" && (
        <p role="alert">
          {state.commitKind === "preset"
            ? "已提交预设写入但未收到回执；切勿重复写入预设，请先检查或重新读取存档。"
            : state.commitKind === "equip"
              ? "已提交直接应用但未收到回执；切勿重复写入，请先检查或重新读取存档。"
              : "无法确认写入结果。请核对记录，切勿重复添加。"}
        </p>
      )}
      {"message" in state && <p role={state.phase === "failed" ? "alert" : "status"}>{state.message}</p>}
      {problem && <p role="alert">{problem}</p>}
      {!allowAnyPrepare && <p role="alert">当前版本或来源不支持此配装操作。</p>}
      {pkg && reviewed && result && readiness && totals && notes && batch && <>
        {hasModeTabs && (
          <div className="lo-mode-tabs" role="tablist" aria-label="配装写入方式" onKeyDown={onModeTabKeyDown}>
            <button
              type="button"
              role="tab"
              id="lo-tab-items"
              tabIndex={reviewed.mode === "items" ? 0 : -1}
              aria-selected={reviewed.mode === "items"}
              aria-controls="lo-panel-items"
              className={reviewed.mode === "items" ? "primary" : ""}
              disabled={busy || Boolean(expired)}
              onClick={() => switchMode("items")}
            >
              补齐缺失物品
            </button>
            {reviewed.allowPreset && (
              <button
                type="button"
                role="tab"
                id="lo-tab-preset"
                tabIndex={reviewed.mode === "preset" ? 0 : -1}
                aria-selected={reviewed.mode === "preset"}
                aria-controls="lo-panel-preset"
                className={reviewed.mode === "preset" ? "primary" : ""}
                disabled={busy || Boolean(expired)}
                onClick={() => switchMode("preset")}
              >
                写入空神社预设
              </button>
            )}
            {reviewed.allowEquip && (
              <button
                type="button"
                role="tab"
                id="lo-tab-equip"
                tabIndex={reviewed.mode === "equip" ? 0 : -1}
                aria-selected={reviewed.mode === "equip"}
                aria-controls="lo-panel-equip"
                className={reviewed.mode === "equip" ? "primary" : ""}
                disabled={busy || Boolean(expired)}
                onClick={() => switchMode("equip")}
              >
                直接应用到当前穿戴
              </button>
            )}
          </div>
        )}

        {isPresetView && nameCheck ? (
          <div id="lo-panel-preset" role="tabpanel" aria-labelledby="lo-tab-preset" className="lo-preset-panel">
            {!readiness.preset_ready && (
              <div className="lo-preset-blockers" role="alert">
                <strong>当前尚无法写入神社战斗准备预设：</strong>
                <ul>
                  {readiness.preset_blockers.map(blocker => (
                    <li key={blocker} data-blocker={blocker}>{pendingOnly && blocker === "ineligible_items" ? revealHelp : localize(presetBlockerText(blocker))}</li>
                  ))}
                </ul>
                {readiness.preset_blockers.includes("missing_items") && result.counts.eligible > 0 && canPrepareItems && (
                  <button type="button" disabled={busy || Boolean(expired)} onClick={() => switchMode("items")}>
                    前往“补齐缺失物品”
                  </button>
                )}
              </div>
            )}

            {state.phase === "prepared" && state.prepared.kind === "preset" && (
              <div className="lo-write-card lo-preview-card" role="status">
                <strong>
                  {localizeFormat("预设写入计划已就绪：神社战斗准备 {slot}（{name}）", {
                    slot: state.prepared.preview.preset_index + 1,
                    name: state.prepared.preview.preset_name || localize("未命名"),
                  })}
                </strong>
                <p>
                  {localizeFormat(
                    "将写入 {positions} 个栏位（背包 {held}、仓库 {storage}、绘卷 {scroll}），新锁定 {locked} 件，原已锁定 {alreadyLocked} 件。",
                    {
                      positions: state.prepared.preview.positions_written,
                      held: state.prepared.preview.held_items,
                      storage: state.prepared.preview.storage_items,
                      scroll: state.prepared.preview.scroll_items,
                      locked: state.prepared.preview.items_newly_locked,
                      alreadyLocked: state.prepared.preview.items_already_locked,
                    },
                  )}
                </p>
              </div>
            )}

            <div className="lo-preset-form">
              <div className="lo-field">
                <div className="lo-field-head">
                  <label htmlFor="lo-preset-slot">目标空预设栏位</label>
                  <small className="lo-badge">
                    {localizeFormat("可用空栏位：{empty} / 20", { empty: readiness.empty_preset_slots.length })}
                  </small>
                </div>
                <select
                  id="lo-preset-slot"
                  value={reviewed.preset.presetIndex === null ? "" : String(reviewed.preset.presetIndex)}
                  disabled={busy || Boolean(expired) || readiness.empty_preset_slots.length === 0}
                  onChange={e => editPreset({ presetIndex: e.target.value === "" ? null : Number(e.target.value) })}
                >
                  {readiness.empty_preset_slots.length === 0 ? (
                    <option value="">无可用空栏位</option>
                  ) : (
                    readiness.empty_preset_slots.map(idx => (
                      <option key={idx} value={idx}>
                        {localizeFormat("神社战斗准备 {n}（空）", { n: idx + 1 })}
                      </option>
                    ))
                  )}
                </select>
              </div>

              <div className="lo-field">
                <div className="lo-field-head">
                  <label htmlFor="lo-preset-name">预设名称（可选，最多 32 字）</label>
                  <small id="lo-preset-name-count" className={nameCheck.ok ? "lo-counter" : "lo-counter lo-counter-invalid"}>
                    {localizeFormat("{len} / 32 字", { len: nameCheck.utf16Length })}
                  </small>
                </div>
                <input
                  id="lo-preset-name"
                  type="text"
                  maxLength={presetNameLimit}
                  value={reviewed.preset.presetName}
                  disabled={busy || Boolean(expired)}
                  aria-invalid={!nameCheck.ok}
                  aria-describedby={nameCheck.ok ? "lo-preset-name-count" : "lo-preset-name-count lo-preset-name-error"}
                  placeholder="留空则使用未命名"
                  onChange={e => editPreset({ presetName: e.target.value })}
                />
                {!nameCheck.ok && (
                  <small id="lo-preset-name-error" role="alert" className="lo-field-error">
                    {localize(presetNameIssueText(nameCheck.issue))}
                  </small>
                )}
              </div>
            </div>

            <div className="lo-write-card">
              <div className="lo-stats lo-write-stats">
                <span>写入栏位 <b>{readiness.occupied_positions_count}</b></span>
                <span>背包 <b>{readiness.resolved_held_count}</b></span>
                <span>{localizeFormat("仓库{suffix}", { suffix: "" })} <b>{readiness.resolved_storage_count}</b></span>
                <span>绘卷 <b>{readiness.resolved_scroll_count}</b></span>
                <span>将新锁定 <b>{readiness.to_lock_count}</b></span>
                <span>已锁定 <b>{readiness.already_locked_count}</b></span>
              </div>
              <p>
                {localizeFormat(
                  "仅写入当前存档已匹配的本地物品（背包 {held}、仓库 {storage}、绘卷 {scroll}），并自动保护锁定 {toLock} 件未锁定物品。",
                  {
                    held: readiness.resolved_held_count,
                    storage: readiness.resolved_storage_count,
                    scroll: readiness.resolved_scroll_count,
                    toLock: readiness.to_lock_count,
                  },
                )}
              </p>
              <p className="lo-write-scope">
                角色等级、属性、技能、恩惠、武家庇佑与按键配置保持当前存档不变，不导入他人角色进度。
              </p>
            </div>

            {pkg.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
            <b>当前 → 请求</b>
            {pkg.styles.map((style, i) => <section key={i}>
              <h3 id={"lo-style-" + i}>{i === 0 ? localizeFormat("武士{suffix}", { suffix: "" }) : "忍者"}</h3>
              {style.positions.map((p, j) => difference(String(i), localize(slotLabels[j]), activeDetail.styles[i].positions[j].ref, p.ref, j, false))}
            </section>)}
            <h3 id="lo-style-cores">共用魂核</h3>
            {pkg.cores.map((c, i) => difference("cores", <span>{coreLabel(i)} {i < 2 ? i + 1 : i - 1}</span>, activeDetail.cores[i].ref, c.ref, i, false))}
          </div>
        ) : isEquipView && equipCounts ? (
          <div id="lo-panel-equip" role="tabpanel" aria-labelledby="lo-tab-equip" className="lo-preset-panel">
            {coreCap && !singleItemImport && <label>
              <input type="checkbox" data-include-cores checked={!!full}
                disabled={busy || !!expired || !readiness.equip_all_ready}
                onChange={event => changeEquipScope(event.currentTarget.checked)} />
              同时穿戴魂核并重建备战阴阳术
            </label>}
            {!readiness.equip_all_ready && coreCap && readiness.equip_all_blockers.some(code =>
              !readiness.equip_blockers.some(gear => gear === code)) && <div className="lo-preset-blockers" data-core-blockers>
              <strong>{localize("仅应用装备和绘卷，魂核未应用的原因")}</strong>
              <ul>{readiness.equip_all_blockers.map(code => <li key={code}>{localize(
                code in coreBlockers ? coreBlockers[code as keyof typeof coreBlockers] : equipBlockerText(code as Parameters<typeof equipBlockerText>[0]),
              )}</li>)}</ul>
            </div>}
            {!full && !readiness.equip_ready && (
              <div className="lo-preset-blockers" role="alert">
                <strong>当前尚无法直接应用到当前穿戴：</strong>
                <ul>
                  {equipIssues.map(blocker => (
                    <li key={blocker} data-blocker={blocker}>{pendingOnly && blocker === "ineligible_items" ? revealHelp : localize(equipBlockerText(blocker))}</li>
                  ))}
                </ul>
                <div className="lo-actions">
                  {equipIssues.includes("missing_items") && result.counts.eligible > 0 && canPrepareItems && (
                    <button type="button" disabled={busy || Boolean(expired)} onClick={() => switchMode("items")}>
                      前往“补齐缺失物品”
                    </button>
                  )}
                  {equipIssues.includes("items_in_storage") && reviewed.allowPreset && (
                    <button type="button" disabled={busy || Boolean(expired)} onClick={() => switchMode("preset")}>
                      改用“写入空神社预设”
                    </button>
                  )}
                </div>
              </div>
            )}

            {equipCounts.cleared > 0 && (
              <div className="lo-preset-blockers" role="alert" data-equip-clear={clearAll ? "all" : "partial"}>
                {clearAll
                  ? localizeFormat("将卸下武士与忍者当前穿戴的全部装备和绘卷，清空 {count} 个栏位。物品仍保留在库存中。", { count: equipCounts.cleared })
                  : localizeFormat("配装中的空栏位会卸下对应的装备或绘卷，共清空 {count} 个栏位。", { count: equipCounts.cleared })}
              </div>
            )}
            {state.phase === "prepared" && state.prepared.kind === "equip" && (
              <div className="lo-write-card lo-preview-card" role="status">
                <strong>直接应用计划已就绪</strong>
                <p data-equip-changes>
                  {localizeFormat(
                    full ? "装备与绘卷变更 {changed} 栏（装备 {equip}、绘卷 {scrolls}），清空 {cleared} 栏，地狱武技绑定更新 {hell} 处。" : "共变更 {changed} 个栏位（装备 {equip}、绘卷 {scrolls}），其中清空 {cleared} 个。地狱武技绑定更新 {hell} 处。",
                    {
                      changed: state.prepared.preview.equipment_changed + state.prepared.preview.scrolls_changed,
                      cleared: equipCounts.cleared,
                      equip: state.prepared.preview.equipment_changed,
                      scrolls: state.prepared.preview.scrolls_changed,
                      hell: state.prepared.preview.hell_bindings_updated,
                    },
                  )}
                </p>
                {state.prepared.preview.active_melee_clamped && (
                  <p>已自动切换当前近战武器栏位以避免空手。</p>
                )}
                {!state.prepared.preview.soul_cores_untouched && <p data-core-preview>
                  {localizeFormat("魂核变更 {cores}，阴阳术写入 {magic}，消耗序号 {serials}，发现记录更新 {seen}。", {
                    cores: state.prepared.preview.soul_cores_changed, magic: state.prepared.preview.prepared_onmyo_written,
                    serials: state.prepared.preview.serials_consumed, seen: state.prepared.preview.seen_items_updated,
                  })}
                </p>}
                {full && state.prepared.preview.soul_cores_untouched && <p>{localize("魂核与阴阳术无需变更。")}</p>}
                {!full && state.prepared.preview.soul_cores_untouched && (
                  <p className="lo-write-scope">
                    本次仅直接应用装备与绘卷；魂核保持不变，如需同步魂核请改用“写入空神社预设”。
                  </p>
                )}
              </div>
            )}

            <div className="lo-write-card">
              <div className="lo-stats lo-write-stats">
                {full && <span>{localizeFormat("魂核占用 {occupied} 栏，卸下 {cleared} 栏", {
                  occupied: pkg.cores.filter(c => c.ref).length,
                  cleared: pkg.cores.filter((c, i) => !c.ref && activeDetail.cores[i].ref).length,
                })}</span>}
                {equipCounts.cleared > 0 && <span>将清空栏位 <b data-equip-cleared>{equipCounts.cleared}</b></span>}
                {!clearAll && <>
                  <span>应用后占用栏位 <b data-equip-occupied>{equipCounts.positions + (full ? pkg.cores.filter(c => c.ref).length : 0)}</b></span>
                  <span>背包 <b>{equipCounts.held}</b></span>
                  <span>{localizeFormat("仓库{suffix}", { suffix: "" })} <b>{equipCounts.storage}</b></span>
                  <span>绘卷 <b>{equipCounts.scroll}</b></span>
                </>}
              </div>
              {full ? <p>{localize("同步全部 30 个栏位，含魂核与阴阳术。空栏位会卸下对应物品。")}</p> : <>
              <p>
                仅直接更新武士与忍者的当前装备、绘卷及地狱武技绑定，不移动仓库物品，也不修改锁定状态。
              </p>
              <p className="lo-write-scope">
                魂核与阴阳术配装保持不变；如需应用完整魂核配置，请使用“写入空神社预设”并在神社切换。
              </p></>}
            </div>

            {pkg.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
            <b>当前 → 请求</b>
            {pkg.styles.map((style, i) => <section key={i}>
              <h3 id={"lo-style-" + i}>{i === 0 ? localizeFormat("武士{suffix}", { suffix: "" }) : "忍者"}</h3>
              {style.positions.map((p, j) => difference(String(i), localize(slotLabels[j]), activeDetail.styles[i].positions[j].ref, p.ref, j, false))}
            </section>)}
            <h3 id="lo-style-cores">共用魂核</h3>
            {pkg.cores.map((c, i) => difference("cores", <span>{coreLabel(i)} {i < 2 ? i + 1 : i - 1}</span>, activeDetail.cores[i].ref, c.ref, i, false))}
          </div>
        ) : (
          <div id="lo-panel-items" role={hasModeTabs ? "tabpanel" : undefined} aria-labelledby={hasModeTabs ? "lo-tab-items" : undefined}>
            <div className="lo-stats">
              <span>匹配 <b>{totals.matched}</b></span><span>仓库中 <b>{totals.storage}</b></span>
              <span>{result.eligible_families.length > 1 ? localize("本类可补齐") : localize("可创建物品")} <b>{totals.eligible}</b></span><span>已选择 <b className="lo-selected">{totals.selected}</b></span>
              <span>有歧义 <b>{totals.ambiguous}</b></span>
              {notes.pending.size > 0 && <span data-pending-total>{localize("待揭秘")} <b>{notes.pending.size}</b></span>}
              {notes.unread.size > 0 && <span data-unread-total>{localize("仓库未读取")} <b>{notes.unread.size}</b></span>}
              <span>不可用 <b>{Math.max(0, totals.excluded - notes.pending.size - notes.unread.size)}</b></span>
              <span>不变 <b>{totals.unchanged}</b></span>
            </div>
            {singleItemImport && <p data-single-item>{localize("单件码只向库存添加这一件物品，其他 29 个栏位保持不变。")}</p>}
            <p>装备状态、角色进度与其他设置不变。仓库物品不会移出。</p>
            {notes.pending.size > 0 && <p role="status" data-reveal-help>{revealHelp}</p>}
            {notes.unread.size > 0 && <p role="alert" data-unread-help>
              {localize("未读到目标存档的仓库。请在游戏中保存后重新读取，避免重复添加仓库已有的物品。")}
            </p>}
            {pkg.coverage.length > 0 && <details className="lo-source-notes">
              <summary>{localize("查看来源说明")}</summary>
              {pkg.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
            </details>}
            {!singleItemImport && !!result.eligible_families.length && <div className="lo-actions">
              <select aria-label="创建类别" value={reviewed.family} disabled={!editable} onChange={e => {
                const family = e.target.value === "scroll" ? "scroll" : "equipment";
                recheck(family);
              }}>{result.eligible_families.map(f => <option key={f} value={f}>{f === "equipment" ? "装备与魂核" : "绘卷"}</option>)}</select>
              {canPrepareItems && totals.eligible > 1 && <>
                {batch.refs.length > totals.selected && <button type="button" data-select-batch disabled={!editable}
                  onClick={() => dispatch({ type: "select", family: reviewed.family, refs: batch.refs })}>
                  {batch.manual ? localizeFormat("选择本批 {n} 件（含手动构造）", { n: batch.refs.length })
                    : localizeFormat("选择本批 {n} 件", { n: batch.refs.length })}
                </button>}
                {totals.selected > 0 && <button type="button" data-clear-batch disabled={!editable}
                  onClick={() => dispatch({ type: "select", family: reviewed.family, refs: [] })}>
                  {localize("清空本批选择")}
                </button>}
              </>}
              <small>最多选择 16 件同类物品。</small>
            </div>}
            {!singleItemImport && <b>当前 → 请求</b>}
            {pkg.styles.map((style, i) => singleItemImport && !style.positions.some(p => p.ref) ? null : <section key={i}>
              <h3 id={"lo-style-" + i}>{i === 0 ? localizeFormat("武士{suffix}", { suffix: "" }) : "忍者"}</h3>
              {style.positions.map((p, j) => difference(String(i), localize(slotLabels[j]), activeDetail.styles[i].positions[j].ref, p.ref, j, true))}
            </section>)}
            {(!singleItemImport || pkg.cores.some(c => c.ref)) && <h3 id="lo-style-cores">共用魂核</h3>}
            {pkg.cores.map((c, i) => difference("cores", <span>{coreLabel(i)} {i < 2 ? i + 1 : i - 1}</span>, activeDetail.cores[i].ref, c.ref, i, true))}
          </div>
        )}
      </>}
    </div>
    <footer>
      {expired ? <span role="alert">计划已过期，请关闭并重新导入。</span> :
        state.phase === "prepared" ? <>
          <span>写入前会自动备份目标存档。</span>
          <label><input type="checkbox" checked={state.acknowledged}
            onChange={e => dispatch({ type: "acknowledge", value: e.target.checked })} />游戏已停在标题界面</label>
          <button className="primary" disabled={!state.acknowledged} onClick={() => void submit()}>
            {state.prepared.kind === "preset"
              ? localizeFormat("备份并写入预设 {slot}", { slot: state.prepared.preview.preset_index + 1 })
              : state.prepared.kind === "equip"
                ? full ? localize("备份并应用全部 30 栏") : clearAll
                  ? localizeFormat("备份并清空 {count} 个栏位", { count: equipCounts.cleared })
                  : "备份并直接应用装备"
                : state.prepared.refs.length === 1
                  ? "备份并添加 1 件"
                  : localizeFormat("备份并添加 {n} 件", { n: state.prepared.refs.length })}
          </button>
        </> : isPresetView && state.phase === "reviewed" && readiness && nameCheck ? <>
          <span>
            {!nameCheck.ok
              ? "请先修正预设名称。"
              : !readiness.preset_ready
                ? "满足上方条件后即可写入预设。"
                : localizeFormat("将写入神社战斗准备 {slot}（{positions} 个栏位），新锁定 {locked} 件。", {
                    slot: (state.preset.presetIndex ?? 0) + 1,
                    positions: readiness.occupied_positions_count,
                    locked: readiness.to_lock_count,
                  })}
          </span>
          <button className="primary" disabled={!canPreparePreset(state, now)} onClick={() => void preparePreset()}>
            检查预设写入计划
          </button>
        </> : isEquipView && state.phase === "reviewed" && readiness ? <>
          <span>
            {full ? localize("直接应用全部 30 栏") : !readiness.equip_ready
              ? equipIssues.length === 1 && equipIssues[0] === "no_changes"
                ? equipBlockerText("no_changes")
                : "满足上方条件后即可直接应用。"
              : clearAll
                ? localizeFormat("将清空 {count} 个栏位，魂核保持不变。", { count: equipCounts.cleared })
                : localizeFormat("将直接应用当前存档已匹配的装备与绘卷（背包 {held}、绘卷 {scroll}），魂核保持不变。", {
                    held: equipCounts?.held ?? 0,
                    scroll: equipCounts?.scroll ?? 0,
                  })}
          </span>
          <button className="primary" disabled={!canPrepareEquip(state, now)} onClick={() => void prepareEquip()}>
            检查直接应用计划
          </button>
        </> : canPrepareItems && state.phase === "reviewed" && state.result.counts.eligible > 0 ? <>
          <span>{state.result.counts.ambiguous ? "先选择匹配的物品，再准备添加。" :
                state.refs.length > 0 && (state.result.counts.eligible > state.refs.length || state.result.eligible_families.length > 1)
                  ? localizeFormat("已选 {n} 件，写入后可继续补齐其余物品。", { n: state.refs.length })
                  : localizeFormat("已选择 {n} 件", { n: state.refs.length })}</span>
          <button className="primary" disabled={!canPrepare(state, now)} onClick={() => void prepareItems()}>检查添加计划</button>
        </> : state.phase === "uncertain" ? <button onClick={() => void submit()}>核对上次写入结果</button>
          : state.phase === "done" && (state.canChainPreset || state.canChainEquip) ? (
            <button className="primary" disabled={busy} onClick={() => void chainRefresh()}>
              {state.canChainPreset && state.canChainEquip
                ? "刷新并重新检查配装"
                : state.canChainPreset ? "刷新并继续写入预设" : "刷新并继续直接应用"}
            </button>
          ) : null}
      <button disabled={busy} onClick={() => void cancel()}>
        {state.phase === "prepared" || (state.phase === "reviewed" && (isPresetView ? canPreparePreset(state, now) : isEquipView ? canPrepareEquip(state, now) : Boolean(result?.counts.eligible))) ? "取消" : "关闭"}
      </button>
    </footer>
  </dialog>;
}
