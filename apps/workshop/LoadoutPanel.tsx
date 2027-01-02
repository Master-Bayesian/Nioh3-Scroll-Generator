import React, { useEffect, useMemo, useRef, useState } from "react";
import type { LoadoutIndex, LoadoutDetail, LoadoutV1, Selection, RecordV1 } from "../../packages/contracts/loadout";
import type { SaveSessionState, ViewSnapshot } from "../desktop/src/save-session";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";
import { currentLocale, listSeparator, localizeFormat, loadoutDate, localize, useUiLocale } from "./presentation";
import { loadoutError } from "./public-errors";
import { LegacyFormatNotice, ReadFeedback, readStatus, type ReadStatus } from "./ReadFeedback";
import { itemCatalog, nameLabel } from "./equipment-facets";
import {
  bonusSets, copyShareFrame, collectSets, combineRaw, effectKey, reducesRequirement, rewardGroups, setMarker,
  importPermissions, shareErrors, audits, bindings, byteLimit, coreLabel, coverageText, parseLoadoutPackage, portableText,
  slotLabels, suggestedExportName, type CachedDraft,
} from "./loadout-model";
import {
  decodeShareCode, encodeLoadoutShareCode, encodeSingleItemShareCode, ShareCodeError, singleItemToLoadoutPackage,
} from "../desktop/src/loadout-share-code";
import { LoadoutReview } from "./LoadoutReview";
import { openLoadouts, subscribeLoadouts, needsDraftSave, type DraftState } from "./loadout-drafts";
import guardians from "./loadout-guardians.json";
import soulCoreOnmyo from "./soul-core-onmyo.json";
import { RarityMark } from "./ItemCard";
import "./loadout.css";
import { CombatOptimizer } from "./CombatOptimizer";
import { optimizerGate, optimizerHints } from "./optimizer-entry";

type Props = {
  mode: "live" | "save"; save: SaveSessionState | null; effects: Map<number, string>;
  optimizerRequested: boolean; onOptimizerOpened: () => void; onUseSave: () => void;
};
type Source = { index: LoadoutIndex; active: LoadoutDetail; preset: LoadoutDetail | null };
type SourceKey = "active" | `preset:${number}` | `draft:${string}`;

function selectedDetail(source: Source | null, key: SourceKey) {
  if (!source) return null;
  if (key === "active") return source.active;
  const detail = source.preset;
  return detail?.selection.kind === "preset" && key === `preset:${detail.selection.index}` ? detail : null;
}
type Import = {
  allowPrepare: boolean;
  allowPreparePreset: boolean;
  allowPrepareEquip: boolean;
  allowPrepareEquipWithCores: boolean;
  singleItemImport: boolean;
  file: File;
  target: ViewSnapshot;
  active: LoadoutDetail;
  slot: number;
};
type ExportNotice = { kind: "native"; path: string } | { kind: "browser"; filename: string };
type PanelModal = { kind: "none" } | { kind: "effects" } | { kind: "import" };
type StyleIdx = 0 | 1;

type WorkingStats = { level: number; attributes: number[] };

type AggregatedEffect = {
  effectId: number;
  name: string;
  sum: number;
  hasValue: boolean;
  sources: { slot: string; itemName: string; value: number }[];
};

const ATTRIBUTES = ["体", "心", "刚", "武", "技", "智", "咒"] as const;
const MAX_ATTR = 200;
const BASE_LEVEL_OFFSET = 35;

// Two-column equipment grid layout (null inserts a spacer to preserve slot groups).
const EQUIP_GRID_SLOTS: (number | null)[] = [
  0, 1,       // Melee Weapon 1 | Melee Weapon 2
  2, null,    // Ranged Weapon
  3, 4,       // Head | Torso
  5, 6,       // Arms | Legs
  7, null,    // Feet
  8, 9,       // Accessory 1 | Accessory 2
  10, null,   // Scroll
];

const PINNED_STORAGE_KEY = "nioh3-workshop-pinned-effects-v1";
const COMMON_STORAGE_KEY = "nioh3-workshop-common-effects-v1";

const SOUL_CORE_YIN_MAP = soulCoreOnmyo.cores as Record<string, { yin_item_id: number; yang_item_id: number }>;
const GUARDIAN_MAP = guardians as Record<string, string[]>;

function loadJsonStorage<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function saveJsonStorage(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore quota / restricted storage failures.
  }
}

async function readDetail(index: LoadoutIndex, selection: Selection, save_id?: string) {
  const params = { snapshot_ref: index.snapshot_ref, selection };
  const result = index.source_kind === "save"
    ? await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_detail", params: { ...params, save_id: save_id! } }))
    : await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.loadout_detail", params }));
  if (!result || !("loadout_detail" in result) || !result.loadout_detail?.selection) throw Error("INVALID_LOADOUT_RESULT");
  const detail = result.loadout_detail;
  if (detail.selection.kind !== selection.kind || (selection.kind === "preset" &&
      detail.selection.kind === "preset" && detail.selection.index !== selection.index)) throw Error("LOADOUT_STALE");
  if (detail.package.origin !== (selection.kind === "active" ? "active" : "shrine") ||
      detail.package.character.level !== detail.summary.character.level) throw Error("LOADOUT_STALE");
  return detail;
}

function downloadText(text: string, filename: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function effectIds(value: unknown): number[] {
  return Array.isArray(value) ? [...new Set(value.filter(Number.isSafeInteger).map(effectKey))] : [];
}

function readPinnedEffects(): Record<string, number[]> {
  const value = loadJsonStorage<unknown>(PINNED_STORAGE_KEY, {});
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  return Object.fromEntries(Object.entries(value).map(([key, ids]) => [key, effectIds(ids)]));
}

function setLabel(id: number) {
  return bonusSets[id][currentLocale()];
}

function getRecordSetTag(record: RecordV1) {
  const id = setMarker(record);
  if (!id) return null;
  const kind = bonusSets[id].kind;
  return { name: setLabel(id), kind, plus: kind === "set" && "set_bonus_plus" in record.fields && record.fields.set_bonus_plus };
}

function computeStyleSets(pkg: LoadoutV1, styleIdx: StyleIdx, effects: Map<number, string>) {
  const records = new Map(pkg.records.map(r => [r.ref, r]));
  const gear = pkg.styles[styleIdx].positions.flatMap(pos => pos.ref && records.has(pos.ref) ? [records.get(pos.ref)!] : []);
  return collectSets(gear, effects)
    .map(bank => ({ ...bank, name: setLabel(bank.id), kind: bonusSets[bank.id].kind }))
    .sort((a, b) => b.displayCount - a.displayCount || a.name.localeCompare(b.name, currentLocale()));
}

function aggregateStyleEffects(
  pkg: LoadoutV1,
  styleIdx: StyleIdx,
  effects: Map<number, string>,
): AggregatedEffect[] {
  const styleObj = pkg.styles[styleIdx];
  if (!styleObj) return [];
  const recMap = new Map(pkg.records.map(r => [r.ref, r]));
  const items: { slot: string; record: RecordV1 }[] = [];

  styleObj.positions.forEach((pos, idx) => {
    if (!pos.ref) return;
    const rec = recMap.get(pos.ref);
    if (rec) items.push({ slot: localize(slotLabels[idx]), record: rec });
  });

  // Include active Yang soul cores (Yang 1, Yang 2); Yin soul cores provide Onmyo talismans only.
  pkg.cores.slice(0, 2).forEach((core, idx) => {
    if (!core.ref) return;
    const rec = recMap.get(core.ref);
    if (rec) items.push({ slot: `${localize(coreLabel(idx))} ${idx + 1}`, record: rec });
  });

  const map = new Map<number, AggregatedEffect>();
  function add(effectId: number, name: string, slot: string, itemName: string, value: number) {
    const entry: AggregatedEffect = map.get(effectId) ?? { effectId, name, sum: 0, hasValue: false, sources: [] };
    entry.sum = combineRaw(effectId, entry.sum, value);
    entry.hasValue ||= value !== 0;
    entry.sources.push({ slot, itemName, value });
    map.set(effectId, entry);
  }
  for (const { slot, record } of items) {
    const rawItemName = itemCatalog[record.item_id]?.[0];
    const itemName = rawItemName
      ? localize(rawItemName)
      : (record.kind === "scroll" ? localize("绘卷") : localize("不可用（缺少名称）"));

    for (const ef of record.effects) {
      if (!ef) continue;
      const rawName = effects.get(ef.effect_id);
      if (bonusSets[ef.effect_id] || reducesRequirement(ef.effect_id, rawName)) continue;
      const key = effectKey(ef.effect_id);
      add(key, rewardGroups[-key]?.[currentLocale()] ?? localize(rawName ?? "不可用（缺少名称）"), slot, itemName, ef.value);
    }
  }

  for (const bank of [styleIdx, styleIdx === 0 ? 1 : 0] as const) {
    for (const set of computeStyleSets(pkg, bank, effects)) {
      for (const tier of set.rewards) {
        if (bank !== styleIdx && !tier.cross_style) continue;
        const group = rewardGroups[tier.reward_group_id];
        const name = group[currentLocale()];
        const pieces = localizeFormat("{count}件", { count: tier.pieces });
        const source = set.name + " (" + pieces + (tier.plus_only ? "+" : "") + ")";
        const style = bank === 0 ? localizeFormat("武士{suffix}", { suffix: "" }) : localize("忍者");
        add(-tier.reward_group_id, name, source, style + " · " + source, tier.value);
      }
    }
  }

  const sortLocale = currentLocale();
  return [...map.values()].sort((a, b) =>
    b.sources.length - a.sources.length
    || Number(b.hasValue) - Number(a.hasValue)
    || a.name.localeCompare(b.name, sortLocale),
  );
}

function draftIssue(state: Extract<DraftState, {phase: "failed"}>) {
  switch (state.issue) {
    case "changed": return "其他窗口已更改本地配装。为避免覆盖，请先导出你的草稿。";
    case "unconfirmed": return "无法核实本地保存结果。请重试。";
    case "quota": return "本地存储空间不足，请清理空间后重试。";
    case "damaged": return "部分本地配装无法读取，原始记录已保留。";
    case "unavailable": return "当前无法访问配装缓存，请检查存储权限后重试。";
  }
}

export function LoadoutPanel({ mode, save, effects, optimizerRequested, onOptimizerOpened, onUseSave }: Props) {
  const locale = useUiLocale();
  const [source, setSource] = useState<Source | null>(null);
  const [problem, setProblem] = useState<string | ReadStatus>("");
  const [reading, setReading] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [revealing, setRevealing] = useState(false);
  const [exportNotice, setExportNotice] = useState<ExportNotice | null>(null);
  const [review, setReview] = useState<Import | null>(null);

  // Selected source ("active" | "preset:<idx>" | "draft:<id>") and active style (0=Samurai, 1=Ninja).
  const [selectedKey, setSelectedKey] = useState<SourceKey>("active");
  const selectedKeyRef = useRef(selectedKey);
  selectedKeyRef.current = selectedKey;
  const [styleIdx, setStyleIdx] = useState<StyleIdx>(0);

  // Failed local saves belong to this window, independent of the current game or save.
  const [shelf] = useState(openLoadouts);
  const cache = React.useSyncExternalStore(subscribeLoadouts, shelf.snapshot);
  const { drafts } = cache;
  const setDrafts = shelf.edit;
  const unsaved = needsDraftSave(cache);
  const incoming = useRef(0);
  React.useLayoutEffect(() => () => { ++incoming.current; }, [mode, save?.inventory, selectedKey]);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState("");

  // Scratchpad attribute trial state (UI-only, never persisted to save).
  const [attrEdits, setAttrEdits] = useState<Record<string, WorkingStats>>({});

  // Key affixes: per-loadout pinned list + global reusable preset list.
  const [pinnedByKey, setPinnedByKey] = useState(readPinnedEffects);
  const [commonEffects, setCommonEffects] = useState(() => effectIds(loadJsonStorage<unknown>(COMMON_STORAGE_KEY, [])));
  const [panelModal, setPanelModal] = useState<PanelModal>({ kind: "none" });
  const [dlgSearch, setDlgSearch] = useState("");
  const [dlgFilter, setDlgFilter] = useState<"all" | "selected" | "numeric" | "special">("all");
  const [pasteText, setPasteText] = useState("");
  const [importErr, setImportErr] = useState("");

  const generation = useRef(0);
  const reviewFileInput = useRef<HTMLInputElement>(null);
  const draftFileInput = useRef<HTMLInputElement>(null);
  const effectsDialogRef = useRef<HTMLDialogElement>(null);
  const importDialogRef = useRef<HTMLDialogElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);

  const [optimizer, openOptimizer] = useState<string | null>(null);
  const target = mode === "save" ? save?.inventory : null;
  const live = mode === "live";
  const blocked = !live && !!save?.uncertainOperationId;
  const modalOpen = review !== null;
  const loaded = useRef<{ live: boolean; target: ViewSnapshot | null | undefined; blocked: boolean } | null>(null);
  const synced = !!loaded.current && loaded.current.live === live && loaded.current.target === target && loaded.current.blocked === blocked;

  const gate = optimizerGate({
    live, blocked, selected: !!target, saveBusy: !!save?.busy, synced, reading, failed: !!problem,
    build: source?.index.build ?? null,
  });
  // A request from the navigation waits for its save, then opens exactly once.
  const snapshot = source?.index.snapshot_ref ?? null;
  useEffect(() => {
    if (!optimizerRequested || gate !== "ready" || modalOpen) return;
    openOptimizer(snapshot);
    onOptimizerOpened();
  }, [optimizerRequested, gate, modalOpen, snapshot, onOptimizerOpened]);

  const effectsDlgOpen = panelModal.kind === "effects" && !modalOpen;
  const importDlgOpen = panelModal.kind === "import" && !modalOpen;
  React.useLayoutEffect(() => () => { ++incoming.current; }, [importDlgOpen]);

  useEffect(() => { saveJsonStorage(PINNED_STORAGE_KEY, pinnedByKey); }, [pinnedByKey]);
  useEffect(() => { saveJsonStorage(COMMON_STORAGE_KEY, commonEffects); }, [commonEffects]);

  useEffect(() => {
    const dlg = effectsDialogRef.current;
    if (!dlg) return;
    if (effectsDlgOpen && !dlg.open) dlg.showModal();
    else if (!effectsDlgOpen && dlg.open) dlg.close();
  }, [effectsDlgOpen]);

  useEffect(() => {
    const dlg = importDialogRef.current;
    if (!dlg) return;
    if (importDlgOpen && !dlg.open) dlg.showModal();
    else if (!importDlgOpen && dlg.open) dlg.close();
  }, [importDlgOpen]);

  useEffect(() => {
    if (modalOpen) return;
    if (loaded.current && loaded.current.live === live && loaded.current.target === target && loaded.current.blocked === blocked) return;
    loaded.current = { live, target, blocked };
    const id = ++generation.current;
    let settled = false;
    openOptimizer(null);
    setSource(null);
    setReading(false);
    setProblem("");
    setExportNotice(null);
    if (!selectedKeyRef.current.startsWith("draft:")) setSelectedKey("active");
    setAttrEdits(old => Object.fromEntries(Object.entries(old).filter(([key]) => key.startsWith("draft:"))));
    if ((!live && !target) || blocked) {
      settled = true;
      return;
    }
    let stage: ReadStatus["stage"] = "index";
    const read = async () => {
      const result = live
        ? await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.loadout_index", params: {} }))
        : await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_index", params: { save_id: target!.save_id } }));
      if (generation.current !== id) return;
      if (!result || !("loadout_index" in result) || !result.loadout_index) throw Error("INVALID_LOADOUT_RESULT");
      const index = result.loadout_index;
      if (index.source_kind !== (live ? "runtime" : "save") || (!live && index.source_sha256 !== target?.source_sha256))
        throw Error("LOADOUT_STALE");
      if (!index.capabilities.includes("inspect")) throw Error("LOADOUT_UNSUPPORTED");
      stage = "detail";
      const active = await readDetail(index, { kind: "active" }, target?.save_id);
      if (generation.current === id) setSource({ index, active, preset: null });
    };
    setReading(true);
    void read().catch(e => { if (generation.current === id) setProblem(live ? loadoutError(e) : readStatus(stage,e)); })
      .finally(() => {
        settled = true;
        if (generation.current === id) setReading(false);
      });
    return () => {
      generation.current++;
      if (!settled) loaded.current = null;
    };
  }, [live, target, blocked, modalOpen]);

  useEffect(() => {
    if (!review && restoreFocus.current && !reading && synced) {
      const button = trigger.current;
      if (button && !button.disabled) {
        button.focus();
        restoreFocus.current = false;
      } else if (blocked || problem) {
        document.querySelector<HTMLButtonElement>(".uncertain-operation button, .character-sections .active")?.focus();
        restoreFocus.current = false;
      }
    }
  }, [review, reading, synced, blocked, problem, source, save?.plan]);

  function choose(key: SourceKey) {
    // A draft can be selected while the initial source is loading. Invalidate
    // only an outstanding preset read and keep that initial load intact.
    if (source && synced && reading) {
      ++generation.current;
      setReading(false);
    }
    ++incoming.current;
    selectedKeyRef.current = key;
    setSelectedKey(key);
    setRenamingId(null);
    setProblem("");
    setImportErr("");
  }

  async function selectSourceItem(key: SourceKey) {
    if (key.startsWith("draft:")) { choose(key); return; }
    if (!source || !synced) return;
    if (key === "active") { choose(key); return; }
    if (reading) return;
    choose(key);
    const id = ++generation.current;
    setSource({ ...source, preset: null });
    setReading(true);
    try {
      const preset = await readDetail(source.index,
        { kind: "preset", index: Number(key.slice("preset:".length)) }, target?.save_id);
      if (id === generation.current && key === selectedKeyRef.current) setSource({ ...source, preset });
    } catch (error) {
      if (id === generation.current) { setProblem(live ? loadoutError(error) : readStatus("detail",error)); setSource(null); }
    } finally {
      if (id === generation.current) setReading(false);
    }
  }

  function nextId() {
    let value = Date.now();
    while (drafts.some(draft => draft.id === `d-${value}`)) ++value;
    return `d-${value}`;
  }

  function createNewDraft() {
    const nextIdx = drafts.length + 1;
    const draft: CachedDraft = {
      id: nextId(),
      name: localizeFormat("新建配装 {n}", { n: nextIdx }),
      updatedAt: Date.now(),
      rawJson: null,
      pkg: null,
    };
    setDrafts(prev => [draft, ...prev]);
    choose(`draft:${draft.id}`);
    setRenamingId(null);
  }

  function deleteDraft(draftId: string) {
    setDrafts(prev => prev.filter(d => d.id !== draftId));
    if (selectedKey === `draft:${draftId}`) choose("active");
    setAttrEdits(old => {
      const next = { ...old };
      delete next[`draft:${draftId}`];
      return next;
    });
  }

  function commitRename(draftId: string) {
    const trimmed = renameText.trim();
    if (trimmed) {
      setDrafts(prev => prev.map(d => d.id === draftId ? { ...d, name: trimmed, updatedAt: Date.now() } : d));
    }
    setRenamingId(null);
  }

  async function importRawIntoDraft(rawText: string, fileName?: string, request = ++incoming.current) {
    if (request !== incoming.current) return;
    if (!rawText.trimStart().startsWith("{") || /N3[LI]\d+(?:-START)?:|:N3[LI]\d+-END/.test(rawText)) {
      const decoded = await decodeShareCode(rawText);
      if (request !== incoming.current) return;
      if (decoded.kind === "item") {
        if (!canReview) throw Error("LOADOUT_UNSUPPORTED");
        const item = singleItemToLoadoutPackage(decoded);
        openReviewForFile(new File([JSON.stringify(item)], "item.json"), true);
        return;
      }
      rawText = JSON.stringify(decoded.package);
    }
    const pkg = parseLoadoutPackage(rawText);
    const cleanName = fileName ? fileName.replace(/\.json$/i, "") : "";
    const activeDraftId = selectedKey.startsWith("draft:") ? selectedKey.slice("draft:".length) : null;

    if (activeDraftId) {
      setDrafts(prev => prev.map(d => d.id === activeDraftId
        ? { ...d, name: cleanName || d.name, rawJson: rawText, pkg, updatedAt: Date.now() }
        : d));
      setAttrEdits(prev => {
        const next = { ...prev };
        delete next[selectedKey];
        return next;
      });
    } else {
      const draft: CachedDraft = {
        id: nextId(),
        name: cleanName || localizeFormat("导入配装 {n}", { n: drafts.length + 1 }),
        updatedAt: Date.now(),
        rawJson: rawText,
        pkg,
      };
      setDrafts(prev => [draft, ...prev]);
      choose(`draft:${draft.id}`);
    }
    setPanelModal({ kind: "none" });
    setImportErr("");
  }

  async function handleDraftFileChosen(chosen: File | undefined) {
    if (!chosen) return;
    const request = ++incoming.current;
    try {
      if (chosen.size > byteLimit) throw Error("LOADOUT_PACKAGE");
      const text = new TextDecoder("utf-8", { fatal: true }).decode(await chosen.arrayBuffer());
      await importRawIntoDraft(text, chosen.name, request);
    } catch (error) {
      if (request !== incoming.current) return;
      setImportErr(error instanceof ShareCodeError ? localize(shareErrors[error.code]) : loadoutError(error));
    }
  }

  const currentDraft = selectedKey.startsWith("draft:")
    ? drafts.find(d => `draft:${d.id}` === selectedKey) ?? null
    : null;
  const activeDetail = selectedDetail(synced ? source : null, selectedKey);
  const activePkg: LoadoutV1 | null = currentDraft ? currentDraft.pkg : activeDetail?.package ?? null;

  const baseStats: WorkingStats = useMemo(() => {
    if (!activePkg) return { level: 0, attributes: [0, 0, 0, 0, 0, 0, 0] };
    const ch = activeDetail ? activeDetail.summary.character : activePkg.character;
    return { level: ch.level, attributes: [...ch.attributes] };
  }, [activePkg, activeDetail]);

  const workingStats = attrEdits[selectedKey] ?? baseStats;

  function updateAttribute(idx: number, rawVal: string) {
    const val = Math.max(0, Math.min(MAX_ATTR, Math.trunc(Number(rawVal) || 0)));
    const nextAttrs = [...workingStats.attributes];
    nextAttrs[idx] = val;
    const sum = nextAttrs.reduce((a, b) => a + b, 0);
    const nextLevel = sum === 0 ? 0 : Math.max(1, sum - BASE_LEVEL_OFFSET);
    setAttrEdits(prev => ({ ...prev, [selectedKey]: { level: nextLevel, attributes: nextAttrs } }));
  }

  function resetAttributes() {
    if (currentDraft && !currentDraft.pkg) {
      setAttrEdits(prev => ({ ...prev, [selectedKey]: { level: 0, attributes: [0, 0, 0, 0, 0, 0, 0] } }));
    } else {
      setAttrEdits(prev => {
        const next = { ...prev };
        delete next[selectedKey];
        return next;
      });
    }
  }

  const styleLabels = [localizeFormat("武士{suffix}", { suffix: "" }), localize("忍者")];
  const currentStyleObj = activePkg?.styles[styleIdx] ?? null;
  const guardianNames = currentStyleObj ? GUARDIAN_MAP[String(currentStyleObj.guardian_id)] : undefined;
  const guardianName = guardianNames?.[locale === "zh-CN" ? 0 : locale === "en-US" ? 1 : 2];

  const styleSets = useMemo(
    () => (activePkg ? computeStyleSets(activePkg, styleIdx, effects) : []),
    [activePkg, styleIdx, effects, locale],
  );

  const allEffects = useMemo(
    () => (activePkg ? aggregateStyleEffects(activePkg, styleIdx, effects) : []),
    [activePkg, styleIdx, effects, locale],
  );

  const pinStorageKey = `${selectedKey}::${styleIdx}`;
  const pinnedIds = pinnedByKey[pinStorageKey] ?? [];
  const pinnedIdSet = useMemo(() => new Set(pinnedIds), [pinnedIds]);
  const allEffectMap = useMemo(() => new Map(allEffects.map(e => [e.effectId, e])), [allEffects]);
  const pinnedEntries = useMemo(
    () => pinnedIds.map(id => allEffectMap.get(id)).filter((e): e is AggregatedEffect => Boolean(e)),
    [pinnedIds, allEffectMap],
  );

  function setPinnedForCurrent(ids: number[]) {
    setPinnedByKey(prev => ({ ...prev, [pinStorageKey]: [...new Set(ids)] }));
  }

  function togglePinned(effectId: number) {
    if (pinnedIdSet.has(effectId)) {
      setPinnedForCurrent(pinnedIds.filter(id => id !== effectId));
    } else {
      setPinnedForCurrent([...pinnedIds, effectId]);
    }
  }

  function applyCommonEffects() {
    const avail = new Set(allEffects.map(e => e.effectId));
    const matched = commonEffects.filter(id => avail.has(id) && !pinnedIdSet.has(id));
    setPinnedForCurrent([...pinnedIds, ...matched]);
  }

  function saveAsCommonEffects() {
    if (pinnedIds.length > 0) setCommonEffects([...pinnedIds]);
  }

  function openEffectsModal() {
    if (!activePkg || review !== null) return;
    setDlgSearch("");
    setDlgFilter("all");
    setPanelModal({ kind: "effects" });
  }

  function openImportModal() {
    if (review !== null) return;
    setImportErr("");
    setPasteText("");
    setPanelModal({ kind: "import" });
  }

  const canReview = synced && !live && !!target && !save?.plan && !blocked && !!source?.index.capabilities.includes("review");
  const canSupplementDraft = canReview && !!currentDraft?.rawJson && !!source && !!save?.selected;

  function openReviewForFile(chosen: File, singleItemImport = false) {
    if (!canReview || !target || !source || !save?.selected) return;
    if (saveSession?.getSnapshot().inventory !== target) return;
    setPanelModal({ kind: "none" });
    setReview({
      file: chosen,
      target,
      active: source.active,
      slot: save.selected.save_slot + 1,
      singleItemImport,
      ...importPermissions(singleItemImport, source.index.capabilities),
    });
  }

  function openDraftSupplementReview() {
    if (!canSupplementDraft || !currentDraft?.rawJson) return;
    const f = new File([currentDraft.rawJson], `${currentDraft.name || "loadout"}.json`, { type: "application/json" });
    openReviewForFile(f);
  }

  async function exportLoadout() {
    if (exporting || reading || !activePkg) return;
    if (!currentDraft && (!activeDetail || !source?.index.capabilities.includes("export"))) return;
    if (currentDraft && !currentDraft.rawJson) return;
    setExporting(true);
    setProblem("");
    try {
      const content = currentDraft?.rawJson
        ? currentDraft.rawJson
        : portableText(activeDetail!);
      const filename = currentDraft
        ? `${currentDraft.name || "loadout"}.json`
        : suggestedExportName(activeDetail!.selection);
      if (window.review?.exportLoadout) {
        const result = await window.review.exportLoadout({ content, filename });
        if (result?.saved && typeof result.path === "string" && result.path.length > 0) {
          setExportNotice({ kind: "native", path: result.path });
        }
      } else {
        downloadText(content, filename);
        setExportNotice({ kind: "browser", filename });
      }
    } catch (error) {
      setProblem(loadoutError(error));
    } finally {
      setExporting(false);
    }
  }

  async function revealExported() {
    if (revealing || !window.review?.revealExportedLoadout) return;
    setRevealing(true);
    setProblem("");
    try {
      await window.review.revealExportedLoadout();
    } catch (error) {
      setProblem(loadoutError(error));
    } finally {
      setRevealing(false);
    }
  }

  const [copied, setCopied] = useState<number | "failed" | null>(null);
  useEffect(() => {
    if (copied === null) return;
    const timer = window.setTimeout(() => setCopied(null), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const [manual, setManual] = useState<{ frame: string; position: number } | null>(null);
  const copyRequest = useRef(0);
  const manualDialog = useRef<HTMLDialogElement>(null);
  const manualText = useRef<HTMLTextAreaElement>(null);
  React.useLayoutEffect(() => {
    setManual(null);
    setCopied(null);
    return () => { ++copyRequest.current; };
  }, [selectedKey, activePkg, source, mode]);

  React.useLayoutEffect(() => {
    if (!manual) return;
    manualDialog.current?.showModal();
    manualText.current?.select();
  }, [manual]);

  function dismissManual() {
    ++copyRequest.current;
    setManual(null);
  }

  async function copyFrame(frame: string, position: number, request: number) {
    if (request !== copyRequest.current) return;
    const result = await copyShareFrame(frame, navigator.clipboard);
    if (request !== copyRequest.current) return;
    setProblem("");
    if (result.kind === "manual") {
      setCopied(null);
      setManual({ frame: result.frame, position });
    } else {
      setManual(null);
      setCopied(position);
    }
  }

  function copyButton(position = -1, record?: RecordV1) {
    if (!activePkg) return null;
    const pkg = activePkg;
    return <button type="button" data-copy-position={position}
      title={localize("按住 Shift 复制旧版可读的分享码。")} aria-keyshortcuts="Shift+Enter"
      style={{ fontSize: "0.75rem", padding: "0.15rem 0.4rem", maxWidth: "100%", whiteSpace: "normal", overflowWrap: "anywhere" }}
      onClick={async event => {
        event.preventDefault();
        const request = ++copyRequest.current;
        try {
          const format = event.shiftKey ? "legacy" : "compact";
          const code = await (record ? encodeSingleItemShareCode({ build: pkg.build, position, record },format) : encodeLoadoutShareCode(pkg,format));
          await copyFrame(code, position, request);
        } catch (error) {
          if (request !== copyRequest.current) return;
          if (error instanceof ShareCodeError) setProblem(localize(shareErrors[error.code]));
          else setCopied("failed");
        }
      }}>{localize(copied === position ? "已复制" : record ? "复制单件码" : "复制配装码")}</button>;
  }

  function renderItemCard(slotTitle: string, ref: RecordV1["ref"] | null, key: React.Key, position: number) {
    const record = activePkg?.records.find(r => r.ref === ref);
    if (!record) {
      return (
        <div className="lo-item-card empty-slot" key={key}>
          <div className="lo-item-summary lo-item-empty">
            <div className="lo-item-top">
              <span className="lo-slot-name">{slotTitle}</span>
            </div>
            <div className="lo-item-main">
              <span className="lo-item-name lo-muted">{ref ? localize("缺少物品") : "—"}</span>
            </div>
          </div>
        </div>
      );
    }

    const rawName = itemCatalog[record.item_id]?.[0];
    const displayNameNode = rawName ? nameLabel(rawName) : record.kind === "scroll" ? localize("绘卷") : localize("不可用（缺少名称）");
    const displayNameText = rawName ? localize(rawName) : record.kind === "scroll" ? localize("绘卷") : localize("不可用（缺少名称）");
    const binding = activeDetail?.bindings.find(b => b.ref === ref);
    const audit = activeDetail?.audits.find(a => a.ref === ref);
    const setTag = getRecordSetTag(record);
    const starEffects = record.effects.filter((ef): ef is NonNullable<typeof ef> => Boolean(ef && ef.star));
    const rarity = Math.min(5, Math.max(0, record.fields.rarity ?? 0));
    const plusText = "plus" in record.fields && record.fields.plus > 0 ? ` +${record.fields.plus}` : "";

    return (
      <details className={`lo-item-card item-tile rarity-${rarity}`} key={key}>
        <summary className="lo-item-summary">
          <div className="lo-item-top">
            <span className="lo-slot-name">{slotTitle}</span>
            {copyButton(position, record)}
            <div className="lo-item-badges">
              {binding && binding.status !== "same_source_identity" && (
                <span className="lo-tag status">{binding.drift ? localize("物品已变化") : localize(bindings[binding.status])}</span>
              )}
              {setTag && (
                <span className={`lo-tag ${setTag.kind}`}>
                  {React.createElement("span", null, `${setTag.name}${setTag.plus ? "+" : ""}`)}
                </span>
              )}
            </div>
          </div>
          <div className="lo-item-main">
            <span className="lo-item-name" title={displayNameText}>{displayNameNode}</span>
            <span className="lo-item-lv">{record.fields.level}{plusText}</span>
            <RarityMark rarity={rarity} />
          </div>
          {starEffects.length > 0 && (
            <div className="lo-stars">
              {starEffects.map((ef, idx) => {
                const rawEf = effects.get(ef.effect_id);
                const efLabel = rawEf ? nameLabel(rawEf) : localize("不可用（缺少名称）");
                return (
                  <span className="lo-star-chip" key={idx}>
                    ★ {efLabel}{ef.value ? ` · ${ef.value}` : ""}
                  </span>
                );
              })}
            </div>
          )}
        </summary>
        <div className="lo-item-effects">
          {audit && <b className="lo-audit-tag">{localize(audits[audit.status])}</b>}
          {record.effects.map((ef, idx) => {
            if (!ef) return null;
            const rawEf = effects.get(ef.effect_id);
            const efLabel = rawEf ? nameLabel(rawEf) : localize("不可用（缺少名称）");
            return (
              <div className={`lo-effect-row ${ef.star ? "is-star" : ""}`} key={idx}>
                <span>{ef.star ? "★ " : ""}{efLabel}</span>
                {ef.value !== 0 && <span className="lo-effect-val">{ef.value}</span>}
              </div>
            );
          })}
        </div>
      </details>
    );
  }

  const filteredDialogEffects = useMemo(() => {
    const q = dlgSearch.trim().toLowerCase();
    return allEffects.filter(ef => {
      if (q && !ef.name.toLowerCase().includes(q)) return false;
      if (dlgFilter === "selected" && !pinnedIdSet.has(ef.effectId)) return false;
      if (dlgFilter === "numeric" && !ef.hasValue) return false;
      if (dlgFilter === "special" && ef.hasValue) return false;
      return true;
    });
  }, [allEffects, dlgSearch, dlgFilter, pinnedIdSet]);

  const currentTitle = currentDraft
    ? currentDraft.name
    : selectedKey === "active"
      ? localizeFormat("当前穿戴{suffix}", { suffix: "" })
      : (() => {
          const idx = Number(selectedKey.slice("preset:".length));
          const p = source?.index.presets.find(x => x.index === idx);
          return p ? `#${p.index + 1} ${p.name || localize("未命名")}` : localize("神社战斗准备");
        })();

  const canExport = !reading && !exporting && !!activePkg &&
    (currentDraft ? Boolean(currentDraft.rawJson) : Boolean(source?.index.capabilities.includes("export")));

  return (
    <section className="lo-panel" aria-label="配装">
      {exportNotice && (
        <div className="lo-export-notice" role="status">
          <span className="lo-export-summary">
            {exportNotice.kind === "native" ? (
              <>
                <span>已导出配装文件：</span>
                {React.createElement("code", { className: "lo-export-path" }, exportNotice.path)}
              </>
            ) : (
              React.createElement(
                "span",
                null,
                localizeFormat("已导出配装文件：{filename}（浏览器下载文件夹）", { filename: exportNotice.filename }),
              )
            )}
          </span>
          <span className="lo-export-actions">
            {exportNotice.kind === "native" && window.review?.revealExportedLoadout && (
              <button type="button" disabled={revealing} onClick={() => void revealExported()}>打开所在文件夹</button>
            )}
            <button type="button" onClick={() => setExportNotice(null)}>关闭</button>
          </span>
        </div>
      )}
      {live && <small className="lo-live-note">实时模式仅供查看和导出。请切换到存档模式并选择存档后再添加物品或写入预设。</small>}
      {reading && <p role="status">正在读取配装…</p>}
      {problem && (typeof problem === "string" ? <p role="alert">{problem}</p> : <ReadFeedback status={problem} />)}
      {cache.phase === "failed" && <div className="lo-cache-notice" role={unsaved ? "alert" : "status"} data-cache-issue={cache.issue}>
        <span>{unsaved && <strong>修改尚未保存，退出会丢失。</strong>}{" "}{localize(draftIssue(cache))}</span>
        <button type="button" data-action="retry-draft-save" onClick={shelf.retry}>
          {unsaved ? "重试保存" : "重新读取"}
        </button>
      </div>}

      <div className="lo-workspace">
        {/* Left column: New draft + active gear + local cached drafts + Shrine Battle Preparation presets */}
        <aside className="lo-pane lo-sidebar" aria-label="配装列表">
          {saveObserver && <div className="wo-entry" data-gate={gate}>
            <button type="button" className="wo-open" disabled={gate !== "ready"} aria-describedby="wo-entry-hint"
              onClick={() => openOptimizer(snapshot)}>装备优化器 <span className="co-beta">Beta</span></button>
            <p id="wo-entry-hint" role="status">{localize(optimizerHints[gate])}</p>
            {gate === "live" && <button type="button" className="wo-use-save" onClick={onUseSave}>改用存档文件</button>}
          </div>}
          {gate === "old_game" && <LegacyFormatNotice />}
          {optimizer && source && synced && !live && !blocked && target && source.index.snapshot_ref === optimizer &&
            <CombatOptimizer key={optimizer} saveId={target.save_id} snapshot={optimizer} level={source.active.summary.character.level}
              close={() => openOptimizer(null)} />}
          <button type="button" className="primary lo-new-btn" onClick={createNewDraft}>
            + 新建配装
          </button>

          <div className="lo-nav-group">
            <div className="lo-nav-label first">{localize("当前存档")}</div>
            <button
              type="button"
              data-loadout-source="active"
              className={`lo-nav-item ${selectedKey === "active" ? "selected" : ""}`}
              disabled={!source || !synced}
              onClick={() => void selectSourceItem("active")}
            >
              <span className="lo-nav-title">{localizeFormat("当前穿戴{suffix}", { suffix: "" })}</span>
              {source && (
                <span className="lo-nav-meta">
                  <span>Lv.{source.active.summary.character.level}</span>
                </span>
              )}
            </button>
          </div>

          <div className="lo-nav-group">
            <div className="lo-nav-label">
              <span>本地缓存配装</span>
              <span>{drafts.length}</span>
            </div>
            {drafts.length === 0 ? (
              <small className="lo-nav-empty">暂无缓存，点击上方新建</small>
            ) : (
              drafts.map(d => (
                <div
                  key={d.id}
                  data-loadout-source={`draft:${d.id}`}
                  data-draft-unsaved={!shelf.saved(d)}
                  className={`lo-nav-item ${selectedKey === `draft:${d.id}` ? "selected" : ""}`}
                  role="button"
                  tabIndex={0}
                  onClick={() => void selectSourceItem(`draft:${d.id}`)}
                  onKeyDown={e => { if (e.currentTarget === e.target && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); void selectSourceItem(`draft:${d.id}`); } }}
                >
                  <div className="lo-nav-row">
                    {React.createElement("span", { className: "lo-nav-title", title: d.name }, d.name)}
                    <span className="lo-nav-tools">
                      <button
                        type="button"
                        className="lo-mini-icon"
                        title="重命名"
                        onClick={e => {
                          e.stopPropagation();
                          choose(`draft:${d.id}`);
                          setRenamingId(d.id);
                          setRenameText(d.name);
                        }}
                      >✎</button>
                      <button
                        type="button"
                        className="lo-mini-icon danger"
                        title="删除"
                        onClick={e => { e.stopPropagation(); deleteDraft(d.id); }}
                      >✕</button>
                    </span>
                  </div>
                  <div className="lo-nav-meta">
                    <span>{d.pkg ? `Lv.${d.pkg.character.level}` : localize("空白草稿")}</span>
                    <span>{shelf.saved(d) ? "本地缓存" : "尚未保存"}</span>
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="lo-nav-group" data-loadout-presets>
            <div className="lo-nav-label">
              <span>{localize("神社战斗准备")}</span>
              <span>{source ? `${source.index.presets.filter(p => p.occupied).length}/20` : "0/20"}</span>
            </div>
            {source?.index.presets.filter(p => p.occupied).map(p => (
              <button
                key={p.index}
                type="button"
                data-loadout-source={`preset:${p.index}`}
                className={`lo-nav-item ${selectedKey === `preset:${p.index}` ? "selected" : ""}`}
                disabled={reading}
                onClick={() => void selectSourceItem(`preset:${p.index}`)}
              >
                {React.createElement("span", { className: "lo-nav-title" }, `#${p.index + 1} ${p.name || localize("未命名")}`)}
                <span className="lo-nav-meta">
                  <span>Lv.{p.level}</span>
                  <span>{loadoutDate(p.utc_seconds)}</span>
                </span>
              </button>
            ))}
          </div>
        </aside>

        {/* Center main workspace: style-switched equipment + shared Yang cores + shared Yin Onmyo preview */}
        <div className="lo-main">
          <section className="lo-pane lo-main-head">
            <div className="lo-head-left">
              <div className="lo-segmented" role="group" aria-label="角色形态">
                {styleLabels.map((label, idx) => (
                  <button
                    key={idx}
                    type="button"
                    aria-pressed={styleIdx === idx}
                    className={styleIdx === idx ? "active" : ""}
                    onClick={() => setStyleIdx(idx as StyleIdx)}
                  >
                    {React.createElement("span", null, label)}
                  </button>
                ))}
              </div>
              <span className="lo-guardian-pill">
                <span>守护灵</span>{" "}
                {React.createElement("b", null, guardianName || (activePkg ? localize("不可用（缺少名称）") : "—"))}
              </span>
            </div>

            <div className="lo-head-right">
              {currentDraft && renamingId === currentDraft.id ? (
                <input
                  type="text"
                  className="lo-title-input"
                  value={renameText}
                  autoFocus
                  onChange={e => setRenameText(e.target.value)}
                  onBlur={() => commitRename(currentDraft.id)}
                  onKeyDown={e => {
                    if (e.key === "Enter") commitRename(currentDraft.id);
                    if (e.key === "Escape") setRenamingId(null);
                  }}
                />
              ) : (
                <span className="lo-title-inline">
                  {React.createElement("span", null, currentTitle)}
                  {currentDraft && (
                    <button
                      type="button"
                      className="lo-mini-icon"
                      title="重命名"
                      onClick={() => { setRenamingId(currentDraft.id); setRenameText(currentDraft.name); }}
                    >✎</button>
                  )}
                </span>
              )}

              {canExport && copyButton()}
              {manual && <dialog ref={manualDialog} className="lo-dialog lo-import-dialog" data-manual-copy
                aria-labelledby="lo-manual-title" onCancel={dismissManual}>
                <h3 id="lo-manual-title">剪贴板不可用，请手动复制分享码</h3>
                <textarea ref={manualText} className="lo-paste-area" aria-labelledby="lo-manual-title"
                  readOnly spellCheck={false} value={manual.frame} />
                <footer>
                  <button type="button" onClick={() => manualText.current?.select()}>全选分享码</button>
                  <button type="button" onClick={() => void copyFrame(manual.frame, manual.position, ++copyRequest.current)}>重试复制</button>
                  <button type="button" onClick={dismissManual}>关闭</button>
                </footer>
              </dialog>}
              {copied === "failed" && <small role="alert">{localize("复制失败，请检查剪贴板权限。")}</small>}
              <button type="button" data-share-import onClick={openImportModal}>
                导入配装或单件
              </button>
              {currentDraft ? (
                <>
                  {canSupplementDraft && (
                    <button
                      ref={trigger}
                      type="button"
                      className="primary"
                      data-loadout-review-trigger="draft"
                      disabled={reading}
                      onClick={openDraftSupplementReview}
                    >
                      检查并补齐缺失物品
                    </button>
                  )}
                </>
              ) : (
                <button
                  ref={trigger}
                  type="button"
                  className="primary"
                  data-loadout-review-trigger="direct"
                  disabled={reading || !canReview}
                  onClick={() => reviewFileInput.current?.click()}
                >
                  导入并检查
                </button>
              )}

              <button
                type="button"
                data-loadout-export
                disabled={!canExport}
                onClick={() => void exportLoadout()}
              >
                导出 JSON
              </button>
            </div>
          </section>

          {currentDraft && !currentDraft.pkg ? (
            <section
              className="lo-pane lo-empty-wrap"
              onDragOver={e => e.preventDefault()}
              onDrop={e => {
                e.preventDefault();
                void handleDraftFileChosen(e.dataTransfer.files?.[0]);
              }}
            >
              <div className="lo-empty-import">
                {React.createElement("h3", null, localizeFormat("空白配装草稿 · {name}", { name: currentDraft.name }))}
                {!shelf.saved(currentDraft)
                  ? <p>草稿只保留在当前窗口。你仍可导入、编辑或导出配装。</p>
                  : <p>已保存在工具本地缓存中，不受游戏神社 20 个战斗准备槽位限制。你可以选择或拖入配装 JSON 文件，或直接粘贴 JSON 内容导入。</p>}
                <div className="lo-empty-actions">
                  <button type="button" className="primary" onClick={() => draftFileInput.current?.click()}>
                    选择 JSON 文件导入
                  </button>
                  <button type="button" data-share-import onClick={openImportModal}>
                    导入配装或单件
                  </button>
                </div>
                {importErr && <p role="alert">{importErr}</p>}
              </div>
            </section>
          ) : activePkg ? (
            <>
              <section className="lo-pane lo-section">
                <div className="lo-section-head">
                  {React.createElement("h3", null, localizeFormat("{style}装备", { style: styleLabels[styleIdx] }))}
                  <small>仅装备与守护灵按形态独立 · 点击任意栏位展开全部词条</small>
                </div>
                <div className="lo-equip-grid">
                  {EQUIP_GRID_SLOTS.map((slotIdx, gridIdx) => {
                    if (slotIdx === null) return <div className="lo-slot-spacer" key={`sp-${gridIdx}`} aria-hidden="true" />;
                    const pos = currentStyleObj?.positions[slotIdx];
                    return renderItemCard(localize(slotLabels[slotIdx]), pos?.ref ?? null, `slot-${slotIdx}`, styleIdx * 11 + slotIdx);
                  })}
                </div>
              </section>

              <section className="lo-pane lo-section">
                <div className="lo-section-head">
                  <h3>共用 · 阳魂核（生效词条）</h3>
                  <small>阳 ×2 · 武士与忍者共用</small>
                </div>
                <div className="lo-yang-grid">
                  {activePkg.cores.slice(0, 2).map((core, idx) =>
                    renderItemCard(`${localize(coreLabel(idx))} ${idx + 1}`, core.ref, `yang-${idx}`, 22 + idx),
                  )}
                </div>
              </section>

              <section className="lo-pane lo-section">
                <div className="lo-section-head">
                  <h3>共用 · 阴魂核 / 阴阳术预览</h3>
                  <small>阴 ×6 · 仅显示对应阴阳符与来源魂核</small>
                </div>
                <div className="lo-yin-grid">
                  {activePkg.cores.slice(2, 8).map((core, idx) => {
                    const rec = core.ref ? activePkg.records.find(r => r.ref === core.ref) : null;
                    const coreRawName = rec ? itemCatalog[rec.item_id]?.[0] : undefined;
                    const coreNameNode = coreRawName ? nameLabel(coreRawName) : rec ? localize("不可用（缺少名称）") : "—";
                    const coreNameText = coreRawName ? localize(coreRawName) : rec ? localize("不可用（缺少名称）") : "";
                    const yinId = rec ? SOUL_CORE_YIN_MAP[String(rec.item_id)]?.yin_item_id : undefined;
                    const yinRawName = yinId ? itemCatalog[yinId]?.[0] : undefined;
                    const yinName = yinRawName ? nameLabel(yinRawName) : "—";
                    return (
                      <div className="lo-onmyo-card" key={`yin-${idx}`}>
                        <div className="lo-onmyo-slot">
                          <span>{localize(coreLabel(idx + 2))} {idx + 1}</span>
                          <span>阴阳术</span>
                        </div>
                        {rec && copyButton(24 + idx, rec)}
                        <div className="lo-onmyo-name">{yinName}</div>
                        <div className="lo-onmyo-source" title={coreNameText}>{coreNameNode}</div>
                      </div>
                    );
                  })}
                </div>
              </section>

              {activeDetail && activeDetail.coverage.length > 0 && (
                <div className="lo-coverage">
                  {activeDetail.coverage.map(code => <small key={code}>{coverageText[code]} </small>)}
                </div>
              )}
            </>
          ) : null}
        </div>

        {/* Right column: level + 2x4 attributes & reset + sets/graces + pinned key affixes */}
        <aside className="lo-right" aria-label="属性与配装汇总">
          <section className="lo-pane lo-panel-block">
            <div className="lo-level-banner">
              <span>{localize("等级")}</span>
              <strong>{workingStats.level}</strong>
            </div>
            <div className="lo-attr-grid">
              {ATTRIBUTES.map((attr, idx) => (
                <div className="lo-attr-cell" key={attr}>
                  <label htmlFor={`lo-attr-${idx}`}>{attr}</label>
                  <input
                    id={`lo-attr-${idx}`}
                    type="number"
                    min={0}
                    max={MAX_ATTR}
                    value={workingStats.attributes[idx]}
                    onChange={e => updateAttribute(idx, e.target.value)}
                  />
                </div>
              ))}
              <button
                type="button"
                className="lo-reset-btn"
                title={currentDraft && !currentDraft.pkg ? "将等级与属性归 0" : "重置回该配装初始加点"}
                onClick={resetAttributes}
              >
                ↺ 重置
              </button>
            </div>
          </section>

          <section className="lo-pane lo-panel-block">
            <div className="lo-section-head">
              {React.createElement("h3", null, localizeFormat("{style} · 套装与恩宠", { style: styleLabels[styleIdx] }))}
              <small>
                {styleSets.length
                  ? React.createElement("span", null, localizeFormat("{count} 项", { count: styleSets.length }))
                  : localize("暂无")}
              </small>
            </div>
            {styleSets.length > 0 ? (
              <ul className="lo-set-list">
                {styleSets.map(s => (
                  <li className="lo-set-row" key={s.id}>
                    <span className="lo-set-left">
                      <span className={`lo-set-dot ${s.kind}`} />
                      {React.createElement(
                        "span",
                        { className: "lo-set-name", title: `${s.name}${s.plusCount ? " · " + localizeFormat("强化 {count} 件", { count: s.plusCount }) : ""}` },
                        `${s.name}${s.plusCount ? " · " + localizeFormat("强化 {count} 件", { count: s.plusCount }) : ""}`,
                      )}
                    </span>
                    {React.createElement(
                      "span",
                      { className: "lo-set-count" },
                      localizeFormat("{count}件", { count: s.displayCount }),
                    )}
                  </li>
                ))}
              </ul>
            ) : (
              <div className="lo-set-empty">当前形态暂无套装或恩宠</div>
            )}
          </section>

          <section className="lo-pane lo-panel-block">
            <div className="lo-section-head">
              {React.createElement("h3", null, localizeFormat("{style} · 关键词条", { style: styleLabels[styleIdx] }))}
              <button
                type="button"
                className="lo-kw-manage-btn"
                disabled={!activePkg}
                onClick={openEffectsModal}
              >
                {React.createElement("span", null, localizeFormat("选择 / 全部 ({count})", { count: allEffects.length }))}
              </button>
            </div>

            {!activePkg ? (
              <div className="lo-kw-empty">导入或选择配装后，可自选关键词条。</div>
            ) : pinnedEntries.length > 0 ? (
              <ul className="lo-kw-list">
                {pinnedEntries.map(ef => {
                  const tip = ef.sources.map(s => `${s.itemName}${s.value ? ` (${s.value})` : ""}`).join(listSeparator());
                  return (
                    <li className="lo-kw-row" key={ef.effectId} title={tip}>
                      <div className="lo-kw-name-wrap">
                        {React.createElement("span", { className: "lo-kw-name" }, ef.name)}
                        {React.createElement(
                          "span",
                          { className: "lo-kw-src" },
                          ef.sources.length > 1
                            ? localizeFormat(rewardGroups[-ef.effectId]?.max_mode_bit ? "{count} 个来源，取最高值" : "{count}件叠加", { count: ef.sources.length })
                            : ef.sources[0].slot,
                        )}
                      </div>
                      <div className="lo-kw-right">
                        <span className={`lo-kw-val ${ef.hasValue ? "" : "special"}`}>
                          {ef.hasValue ? ef.sum : localize("生效")}
                        </span>
                        <button
                          type="button"
                          className="lo-kw-remove"
                          title="移出关键词条"
                          onClick={() => togglePinned(ef.effectId)}
                        >✕</button>
                      </div>
                    </li>
                  );
                })}
              </ul>
            ) : (
              <div className="lo-kw-empty">
                {React.createElement(
                  "span",
                  null,
                  localizeFormat("尚未挑选关键词条，可从当前 {count} 条汇总词条中自由勾选。", { count: allEffects.length }),
                )}
                <div className="lo-kw-empty-actions">
                  <button type="button" onClick={openEffectsModal}>挑选词条</button>
                  {commonEffects.length > 0 && (
                    <button type="button" onClick={applyCommonEffects}>应用常用词条</button>
                  )}
                </div>
              </div>
            )}
          </section>
        </aside>
      </div>

      {/* Hidden file input for direct save-mode review & Module A preset write */}
      {!live && (
        <input
          ref={reviewFileInput}
          data-loadout-review-file
          type="file"
          accept=".json,application/json"
          hidden
          onChange={e => {
            const chosen = e.target.files?.[0];
            e.target.value = "";
            if (chosen) openReviewForFile(chosen);
          }}
        />
      )}

      {/* Hidden file input for importing JSON into local cached drafts */}
      <input
        ref={draftFileInput}
        data-loadout-draft-file
        type="file"
        accept=".json,application/json"
        hidden
        onChange={e => {
          const chosen = e.target.files?.[0];
          e.target.value = "";
          void handleDraftFileChosen(chosen);
        }}
      />

      {/* All-effects summary and key-affix selector modal */}
      <dialog
        ref={effectsDialogRef}
        className="lo-dialog lo-effects-dialog"
        aria-label="全部词条汇总"
        onClose={() => setPanelModal(prev => prev.kind === "effects" ? { kind: "none" } : prev)}
        onClick={e => { if (e.target === e.currentTarget) setPanelModal({ kind: "none" }); }}
      >
        <header>
          <h2>
            {React.createElement("span", null, localizeFormat("全部词条汇总 · {style}", { style: styleLabels[styleIdx] }))}{" "}
            <small>
              {React.createElement(
                "span",
                null,
                localizeFormat("共 {total} 项（已选 {selected} 项 · 含阳魂核）", {
                  total: allEffects.length,
                  selected: pinnedEntries.length,
                }),
              )}
            </small>
          </h2>
          <button type="button" className="lo-mini-icon" onClick={() => setPanelModal({ kind: "none" })}>✕</button>
        </header>
        <div className="lo-dlg-toolbar">
          <input
            type="search"
            className="lo-dlg-search"
            placeholder="搜索词条名称…"
            value={dlgSearch}
            onChange={e => setDlgSearch(e.target.value)}
          />
          <div className="lo-dlg-filters">
            {([
              ["all", "全部"],
              ["selected", "已选"],
              ["numeric", "数值叠加"],
              ["special", "特殊效果"],
            ] as const).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`lo-filter-chip ${dlgFilter === key ? "active" : ""}`}
                onClick={() => setDlgFilter(key)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
        <div className="lo-scroll lo-dlg-list">
          {filteredDialogEffects.length === 0 ? (
            <p className="lo-set-empty">没有符合筛选条件的词条</p>
          ) : (
            filteredDialogEffects.map(ef => {
              const checked = pinnedIdSet.has(ef.effectId);
              const srcSummary = ef.sources.map(s => `${s.itemName}${s.value ? ` ${s.value}` : ""}`).join(" · ");
              return (
                <label key={ef.effectId} data-effect-key={ef.effectId} className={`lo-dlg-row ${checked ? "checked" : ""}`}>
                  <input type="checkbox" checked={checked} onChange={() => togglePinned(ef.effectId)} />
                  <span className="lo-dlg-row-info">
                    {React.createElement("span", { className: "lo-dlg-row-name" }, ef.name)}
                    {React.createElement(
                      "span",
                      { className: "lo-dlg-row-src", title: srcSummary },
                      localizeFormat("{count}件 · {summary}", { count: ef.sources.length, summary: srcSummary }),
                    )}
                  </span>
                  <span className="lo-dlg-row-val">{ef.hasValue ? ef.sum : localize("生效")}</span>
                </label>
              );
            })
          )}
        </div>
        <footer>
          <div className="lo-dlg-foot-left">
            <button type="button" disabled={commonEffects.length === 0} onClick={applyCommonEffects}>
              {React.createElement("span", null, localizeFormat("应用常用词条 ({count})", { count: commonEffects.length }))}
            </button>
            <button type="button" disabled={pinnedIds.length === 0} onClick={saveAsCommonEffects}>
              存为常用
            </button>
          </div>
          <div className="lo-dlg-foot-right">
            <button type="button" disabled={pinnedIds.length === 0} onClick={() => setPinnedForCurrent([])}>
              清空已选
            </button>
            <button type="button" className="primary" onClick={() => setPanelModal({ kind: "none" })}>
              完成
            </button>
          </div>
        </footer>
      </dialog>

      {/* Draft JSON import modal (file picker + paste text) */}
      <dialog
        ref={importDialogRef}
        className="lo-dialog lo-import-dialog"
        aria-label="导入配装或单件"
        onClose={() => setPanelModal(prev => prev.kind === "import" ? { kind: "none" } : prev)}
        onClick={e => { if (e.target === e.currentTarget) setPanelModal({ kind: "none" }); }}
      >
        <header>
          <h2>导入配装或单件</h2>
          <button type="button" className="lo-mini-icon" onClick={() => setPanelModal({ kind: "none" })}>✕</button>
        </header>
        <div className="lo-scroll lo-import-body">
          <div className="lo-import-actions">
            <button type="button" className="primary" onClick={() => draftFileInput.current?.click()}>
              选择本地 .json 文件
            </button>
          </div>
          <textarea
            rows={10}
            className="lo-paste-area"
            placeholder="粘贴配装 JSON、配装码或单件码，可包含聊天文字。"
            value={pasteText}
            onChange={e => setPasteText(e.target.value)}
          />
          {importErr && <p role="alert">{importErr}</p>}
        </div>
        <footer>
          <button type="button" onClick={() => setPanelModal({ kind: "none" })}>取消</button>
          <button
            type="button"
            className="primary"
            onClick={async () => {
              try {
                await importRawIntoDraft(pasteText);
              } catch (error) {
                setImportErr(error instanceof ShareCodeError ? localize(shareErrors[error.code]) : loadoutError(error));
              }
            }}
          >
            解析并导入
          </button>
        </footer>
      </dialog>

      {/* Safe LoadoutReview modal (item supplement + Module A empty Shrine preset write) */}
      {review && (
        <LoadoutReview
          effects={effects}
          {...review}
          close={() => {
            restoreFocus.current = true;
            setReview(null);
          }}
        />
      )}
    </section>
  );
}
