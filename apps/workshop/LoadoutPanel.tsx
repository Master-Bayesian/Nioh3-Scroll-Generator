import React, { useEffect, useMemo, useRef, useState } from "react";
import type { LoadoutIndex, LoadoutDetail, LoadoutV1, Selection, RecordV1 } from "../../packages/contracts/loadout";
import type { SaveSessionState, ViewSnapshot } from "../desktop/src/save-session";
import { runtimeObserver, saveObserver, saveSession } from "./save-workspace";
import { localizeFormat, loadoutDate, localize, useUiLocale } from "./presentation";
import { loadoutError } from "./public-errors";
import { itemCatalog, nameLabel } from "./equipment-facets";
import { audits, bindings, byteLimit, coreLabel, coverageText, exportName, portableText, slotLabels } from "./loadout-model";
import { LoadoutReview } from "./LoadoutReview";
import guardians from "./loadout-guardians.json";
import itemSets from "./item-sets.json";
import soulCoreOnmyo from "./soul-core-onmyo.json";
import catalogData from "./catalog.json";
import "./loadout.css";

type Props = { mode: "live" | "save"; save: SaveSessionState | null; effects: Map<number, string> };
type Source = { index: LoadoutIndex; active: LoadoutDetail; current: LoadoutDetail };
type Import = { allowPrepare: boolean; file: File; target: ViewSnapshot; active: LoadoutDetail; slot: number };
type StyleIdx = 0 | 1;

type CachedDraft = {
  id: string;
  name: string;
  updatedAt: number;
  rawJson: string | null;
  pkg: LoadoutV1 | null;
};

type WorkingStats = { level: number; attributes: number[] };

type SetSummary = {
  id: string;
  name: string;
  kind: "set" | "grace";
  count: number;
  displayCount: number;
  plus: boolean;
};

type AggregatedEffect = {
  effectId: number;
  name: string;
  sum: number;
  hasValue: boolean;
  sources: { slot: string; itemName: string; value: number }[];
};

const ATTRIBUTES = ["体", "心", "刚", "武", "技", "智", "咒"];
const BASE_LEVEL_OFFSET = 35;

// 双列装备栏排布（null 代表右侧留空，保持明确分组）
const EQUIP_GRID_SLOTS: (number | null)[] = [
  0, 1,       // 近战武器 1 | 近战武器 2
  2, null,    // 远程武器
  3, 4,       // 头部 | 身体
  5, 6,       // 手部 | 腿部
  7, null,    // 足部
  8, 9,       // 饰品 1 | 饰品 2
  10, null,   // 绘卷
];

const DRAFTS_STORAGE_KEY = "nioh3-workshop-cached-loadouts-v1";
const PINNED_STORAGE_KEY = "nioh3-workshop-pinned-effects-v1";
const COMMON_STORAGE_KEY = "nioh3-workshop-common-effects-v1";

const ITEM_SETS_MAP = itemSets.items as Record<string, number>;
const SOUL_CORE_YIN_MAP = soulCoreOnmyo.cores as Record<string, { yin_item_id: number; yang_item_id: number }>;
const GUARDIAN_MAP = guardians as Record<string, string[]>;

const GRACE_EFFECT_IDS: Set<number> = (() => {
  const ids = new Set<number>();
  const contexts = (catalogData as { contexts?: Record<string, { graces?: { id: string }[] }> }).contexts ?? {};
  for (const ctx of Object.values(contexts)) {
    for (const g of ctx.graces ?? []) ids.add(Number(g.id));
  }
  return ids;
})();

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
    // ignore quota / restricted storage
  }
}

async function readDetail(index: LoadoutIndex, selection: Selection, save_id?: string) {
  const params = { snapshot_ref: index.snapshot_ref, selection };
  const result = index.source_kind === "save"
    ? await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_detail", params: { ...params, save_id: save_id! } }))
    : await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.loadout_detail", params }));
  if (!result || !("loadout_detail" in result)) throw Error("LOADOUT_UNSUPPORTED");
  const detail = result.loadout_detail;
  if (detail.selection.kind !== selection.kind || (selection.kind === "preset" &&
      detail.selection.kind === "preset" && detail.selection.index !== selection.index)) throw Error("LOADOUT_STALE");
  return detail;
}

function downloadText(text: string, filename: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

function downloadDetail(detail: LoadoutDetail) {
  downloadText(portableText(detail), exportName);
}

function parseLoadoutPackage(rawText: string): LoadoutV1 {
  if (new TextEncoder().encode(rawText).length > byteLimit) throw Error("LOADOUT_PACKAGE");
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    throw Error("LOADOUT_PACKAGE");
  }
  const obj = parsed as { schema?: string; package?: { schema?: string } } | null;
  const pkg = obj?.schema === "nioh3-loadout/v1"
    ? (obj as unknown as LoadoutV1)
    : obj?.package?.schema === "nioh3-loadout/v1"
      ? (obj.package as unknown as LoadoutV1)
      : null;
  if (!pkg || !Array.isArray(pkg.styles) || !Array.isArray(pkg.records) || !Array.isArray(pkg.cores)) {
    throw Error("LOADOUT_PACKAGE");
  }
  return pkg;
}

function isGraceEffect(effectId: number, effectName: string | undefined): boolean {
  if (GRACE_EFFECT_IDS.has(effectId)) return true;
  if (!effectName) return false;
  return effectName.includes("恩宠") || effectName.includes("Grace") || effectName.includes("恩寵");
}

function isMinusOneEffect(effectName: string | undefined): boolean {
  if (!effectName) return false;
  return effectName.includes("组合效果的所需装备数")
    || effectName.includes("所需装备数")
    || effectName.includes("Set Bonus Requirements")
    || effectName.includes("揃え効果の必要装備品数");
}

function getRecordSetTag(
  record: RecordV1,
  effects: Map<number, string>,
): { id: string; name: string; kind: "set" | "grace"; plus: boolean } | null {
  const plus = "set_bonus_plus" in record.fields && Boolean(record.fields.set_bonus_plus);
  const fixedSetId = ITEM_SETS_MAP[String(record.item_id)];
  if (fixedSetId != null) {
    const rawName = effects.get(fixedSetId);
    const label = rawName ? localize(rawName) : `#${fixedSetId}`;
    return { id: `set:${fixedSetId}`, name: label, kind: "set", plus };
  }
  for (const ef of record.effects) {
    if (!ef) continue;
    const rawName = effects.get(ef.effect_id);
    if (isGraceEffect(ef.effect_id, rawName)) {
      return {
        id: `grace:${ef.effect_id}`,
        name: rawName ? localize(rawName) : `#${ef.effect_id}`,
        kind: "grace",
        plus: false,
      };
    }
  }
  return null;
}

function computeStyleSets(
  pkg: LoadoutV1,
  styleIdx: StyleIdx,
  effects: Map<number, string>,
): SetSummary[] {
  const styleObj = pkg.styles[styleIdx];
  if (!styleObj) return [];
  const recMap = new Map(pkg.records.map(r => [r.ref, r]));
  let hasMinusOne = false;
  const counts = new Map<string, { id: string; name: string; kind: "set" | "grace"; count: number; plus: boolean }>();

  for (const pos of styleObj.positions) {
    if (!pos.ref) continue;
    const rec = recMap.get(pos.ref);
    if (!rec) continue;
    for (const ef of rec.effects) {
      if (!ef) continue;
      if (isMinusOneEffect(effects.get(ef.effect_id))) hasMinusOne = true;
    }
    const tag = getRecordSetTag(rec, effects);
    if (!tag) continue;
    const prev = counts.get(tag.id) ?? { ...tag, count: 0 };
    prev.count += 1;
    if (tag.plus) prev.plus = true;
    counts.set(tag.id, prev);
  }

  return [...counts.values()]
    .map(item => ({
      ...item,
      // 与游戏原生对齐：携带 -1 词条时所有件数 >= 1 的套装/恩宠直接 +1
      displayCount: hasMinusOne && item.count >= 1 ? item.count + 1 : item.count,
    }))
    .sort((a, b) => b.displayCount - a.displayCount || a.name.localeCompare(b.name, "zh-CN"));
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

  // 仅包含阳魂核（阳1、阳2），不包含阴魂核
  pkg.cores.slice(0, 2).forEach((core, idx) => {
    if (!core.ref) return;
    const rec = recMap.get(core.ref);
    if (rec) items.push({ slot: `${localize(coreLabel(idx))} ${idx + 1}`, record: rec });
  });

  const map = new Map<number, AggregatedEffect>();
  for (const { slot, record } of items) {
    const fixedSetId = ITEM_SETS_MAP[String(record.item_id)];
    const rawItemName = itemCatalog[record.item_id]?.[0];
    const itemName = rawItemName ? localize(rawItemName) : (record.kind === "scroll" ? localize("绘卷") : `#${record.item_id}`);

    for (const ef of record.effects) {
      if (!ef) continue;
      if (ef.effect_id === fixedSetId) continue;
      const rawName = effects.get(ef.effect_id);
      if (isGraceEffect(ef.effect_id, rawName) || isMinusOneEffect(rawName)) continue;
      const label = rawName ? localize(rawName) : localize("不可用（缺少名称）");
      let entry = map.get(ef.effect_id);
      if (!entry) {
        entry = { effectId: ef.effect_id, name: label, sum: 0, hasValue: false, sources: [] };
        map.set(ef.effect_id, entry);
      }
      if (ef.value !== 0) {
        entry.hasValue = true;
        entry.sum += ef.value;
      }
      entry.sources.push({ slot, itemName, value: ef.value });
    }
  }

  return [...map.values()].sort((a, b) =>
    b.sources.length - a.sources.length
    || Number(b.hasValue) - Number(a.hasValue)
    || a.name.localeCompare(b.name, "zh-CN"),
  );
}

export function LoadoutPanel({ mode, save, effects }: Props) {
  const locale = useUiLocale();
  const [source, setSource] = useState<Source | null>(null);
  const [problem, setProblem] = useState("");
  const [reading, setReading] = useState(false);
  const [review, setReview] = useState<Import | null>(null);

  // 视图状态：选中配装（"active" | "preset:<idx>" | "draft:<id>"）+ 当前形态（0=武士, 1=忍者）
  const [selectedKey, setSelectedKey] = useState<string>("active");
  const [styleIdx, setStyleIdx] = useState<StyleIdx>(0);

  // 本地缓存的新建配装
  const [drafts, setDrafts] = useState<CachedDraft[]>(() => loadJsonStorage<CachedDraft[]>(DRAFTS_STORAGE_KEY, []));
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState("");

  // 属性点临时试算（key = selectedKey）
  const [attrEdits, setAttrEdits] = useState<Record<string, WorkingStats>>({});

  // 关键词条：方案 A + 3 号保存范围（单套配装独立保存 + 全局常用列表）
  const [pinnedByKey, setPinnedByKey] = useState<Record<string, number[]>>(() => loadJsonStorage(PINNED_STORAGE_KEY, {}));
  const [commonEffects, setCommonEffects] = useState<number[]>(() => loadJsonStorage(COMMON_STORAGE_KEY, []));
  const [effectsDlgOpen, setEffectsDlgOpen] = useState(false);
  const [dlgSearch, setDlgSearch] = useState("");
  const [dlgFilter, setDlgFilter] = useState<"all" | "selected" | "numeric" | "special">("all");

  // 粘贴/文件导入弹窗
  const [importDlgOpen, setImportDlgOpen] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const [importErr, setImportErr] = useState("");

  const generation = useRef(0);
  const fileInput = useRef<HTMLInputElement>(null);
  const effectsDialogRef = useRef<HTMLDialogElement>(null);
  const importDialogRef = useRef<HTMLDialogElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);

  const target = mode === "save" ? save?.inventory : null;
  const live = mode === "live";
  const blocked = !live && !!save?.uncertainOperationId;

  useEffect(() => { saveJsonStorage(DRAFTS_STORAGE_KEY, drafts); }, [drafts]);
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
    const id = ++generation.current;
    setSource(null);
    setReading(false);
    setProblem("");
    if ((!live && !target) || blocked) return;
    const read = async () => {
      const result = live
        ? await runtimeObserver!.run(() => window.operations.execute({ method: "runtime.loadout_index", params: {} }))
        : await saveObserver!.run(() => window.operations.execute({ method: "save.loadout_index", params: { save_id: target!.save_id } }));
      if (generation.current !== id) return;
      if (!result || !("loadout_index" in result)) throw Error("LOADOUT_UNSUPPORTED");
      const index = result.loadout_index;
      if (index.source_kind !== (live ? "runtime" : "save") || (!live && index.source_sha256 !== target?.source_sha256))
        throw Error("LOADOUT_STALE");
      if (!index.capabilities.includes("inspect")) throw Error("LOADOUT_UNSUPPORTED");
      const active = await readDetail(index, { kind: "active" }, target?.save_id);
      if (generation.current === id) setSource({ index, active, current: active });
    };
    setReading(true);
    void read().catch(e => { if (generation.current === id) setProblem(loadoutError(e)); })
      .finally(() => { if (generation.current === id) setReading(false); });
    return () => { generation.current++; };
  }, [live, target, blocked]);

  useEffect(() => {
    if (!review && restoreFocus.current && !reading) {
      const button = trigger.current;
      if (button && !button.disabled) {
        button.focus();
        restoreFocus.current = false;
      } else if (blocked || problem) {
        document.querySelector<HTMLButtonElement>(".uncertain-operation button, .character-sections .active")?.focus();
        restoreFocus.current = false;
      }
    }
  }, [review, reading, blocked, problem, source, save?.plan]);

  async function selectSourceItem(key: string) {
    setRenamingId(null);
    if (key.startsWith("draft:")) {
      setSelectedKey(key);
      return;
    }
    if (!source || reading) return;
    const id = ++generation.current;
    setSelectedKey(key);
    setReading(true);
    setProblem("");
    try {
      const current = key === "active"
        ? source.active
        : await readDetail(source.index, { kind: "preset", index: Number(key.slice("preset:".length)) }, target?.save_id);
      if (id === generation.current) setSource({ ...source, current });
    } catch (error) {
      if (id === generation.current) { setProblem(loadoutError(error)); setSource(null); }
    } finally {
      if (id === generation.current) setReading(false);
    }
  }

  function createNewDraft() {
    const nextIdx = drafts.length + 1;
    const draft: CachedDraft = {
      id: `d-${Date.now()}`,
      name: `${localize("新建配装")} ${nextIdx}`,
      updatedAt: Date.now(),
      rawJson: null,
      pkg: null,
    };
    setDrafts(prev => [draft, ...prev]);
    setSelectedKey(`draft:${draft.id}`);
    setRenamingId(null);
  }

  function deleteDraft(draftId: string) {
    setDrafts(prev => prev.filter(d => d.id !== draftId));
    if (selectedKey === `draft:${draftId}`) setSelectedKey("active");
  }

  function commitRename(draftId: string) {
    const trimmed = renameText.trim();
    if (trimmed) {
      setDrafts(prev => prev.map(d => d.id === draftId ? { ...d, name: trimmed, updatedAt: Date.now() } : d));
    }
    setRenamingId(null);
  }

  function importRawIntoDraft(rawText: string, fileName?: string) {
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
        id: `d-${Date.now()}`,
        name: cleanName || `${localize("导入配装")} ${drafts.length + 1}`,
        updatedAt: Date.now(),
        rawJson: rawText,
        pkg,
      };
      setDrafts(prev => [draft, ...prev]);
      setSelectedKey(`draft:${draft.id}`);
    }
    setImportDlgOpen(false);
    setImportErr("");
  }

  async function handleFileChosen(chosen: File | undefined) {
    if (!chosen) return;
    try {
      const text = await chosen.text();
      importRawIntoDraft(text, chosen.name);
    } catch (error) {
      setImportErr(loadoutError(error));
    }
  }

  const currentDraft = selectedKey.startsWith("draft:")
    ? drafts.find(d => `draft:${d.id}` === selectedKey) ?? null
    : null;
  const activeDetail = !currentDraft ? source?.current ?? null : null;
  const activePkg: LoadoutV1 | null = currentDraft ? currentDraft.pkg : activeDetail?.package ?? null;

  const baseStats: WorkingStats = useMemo(() => {
    if (!activePkg) return { level: 0, attributes: [0, 0, 0, 0, 0, 0, 0] };
    const ch = activeDetail ? activeDetail.summary.character : activePkg.character;
    return { level: ch.level, attributes: [...ch.attributes] };
  }, [activePkg, activeDetail]);

  const workingStats = attrEdits[selectedKey] ?? baseStats;

  function updateAttribute(idx: number, rawVal: string) {
    const val = Math.max(0, Math.min(200, Math.trunc(Number(rawVal) || 0)));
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
    [activePkg, styleIdx, effects],
  );

  const allEffects = useMemo(
    () => (activePkg ? aggregateStyleEffects(activePkg, styleIdx, effects) : []),
    [activePkg, styleIdx, effects],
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
    const matched = commonEffects.filter(id => avail.has(id));
    setPinnedForCurrent([...pinnedIds, ...matched]);
  }

  function saveAsCommonEffects() {
    if (pinnedIds.length > 0) setCommonEffects([...pinnedIds]);
  }

  const canReview = !live && !!target && !save?.plan && !blocked && !!source?.index.capabilities.includes("review");
  const canSupplementDraft = canReview && !!currentDraft?.rawJson && !!source && !!save?.selected;

  function openDraftSupplementReview() {
    if (!canSupplementDraft || !currentDraft?.rawJson || !target || !source || !save?.selected) return;
    if (saveSession?.getSnapshot().inventory !== target) return;
    const f = new File([currentDraft.rawJson], `${currentDraft.name || "loadout"}.json`, { type: "application/json" });
    setReview({
      file: f,
      target,
      active: source.active,
      slot: save.selected.save_slot + 1,
      allowPrepare: source.index.capabilities.includes("prepare_items"),
    });
  }

  function renderItemCard(slotTitle: string, ref: RecordV1["ref"] | null, key: React.Key) {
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
    const setTag = getRecordSetTag(record, effects);
    const starEffects = record.effects.filter((ef): ef is NonNullable<typeof ef> => Boolean(ef && ef.star));
    const rarity = Math.min(5, Math.max(0, record.fields.rarity ?? 0));
    const plusText = "plus" in record.fields && record.fields.plus > 0 ? ` +${record.fields.plus}` : "";

    return (
      <details className={`lo-item-card rarity-${rarity}`} key={key}>
        <summary className="lo-item-summary">
          <div className="lo-item-top">
            <span className="lo-slot-name">{slotTitle}</span>
            <div className="lo-item-badges">
              {binding && binding.status !== "same_source_identity" && (
                <span className="lo-tag status">{binding.drift ? localize("物品已变化") : localize(bindings[binding.status])}</span>
              )}
              {setTag && (
                <span className={`lo-tag ${setTag.kind}`}>
                  {setTag.name}{setTag.plus ? "+" : ""}
                </span>
              )}
            </div>
          </div>
          <div className="lo-item-main">
            <span className="lo-item-name" title={displayNameText}>{displayNameNode}</span>
            <span className="lo-item-lv">{record.fields.level}{plusText}</span>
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

  return (
    <section className="lo-panel" aria-label="配装">
      {live && <small className="lo-live-note">实时模式仅供查看和导出。请切换到存档模式并选择存档后再添加物品。</small>}
      {reading && <p role="status">正在读取配装…</p>}
      {problem && <p role="alert">{problem}</p>}

      <div className="lo-workspace">
        {/* 左栏：新建配装 + 当前穿戴 + 本地缓存配装 + 神社战斗准备 */}
        <aside className="lo-pane lo-sidebar" aria-label="配装列表">
          <button type="button" className="primary lo-new-btn" onClick={createNewDraft}>
            + 新建配装
          </button>

          <div className="lo-nav-group">
            <div className="lo-nav-label first">{localize("当前存档")}</div>
            <button
              type="button"
              className={`lo-nav-item ${selectedKey === "active" ? "selected" : ""}`}
              disabled={!source || reading}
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
                  className={`lo-nav-item ${selectedKey === `draft:${d.id}` ? "selected" : ""}`}
                  role="button"
                  tabIndex={0}
                  onClick={() => void selectSourceItem(`draft:${d.id}`)}
                  onKeyDown={e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); void selectSourceItem(`draft:${d.id}`); } }}
                >
                  <div className="lo-nav-row">
                    <span className="lo-nav-title" title={d.name}>{d.name}</span>
                    <span className="lo-nav-tools">
                      <button
                        type="button"
                        className="lo-mini-icon"
                        title="重命名"
                        onClick={e => {
                          e.stopPropagation();
                          setSelectedKey(`draft:${d.id}`);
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
                    <span>{d.pkg ? `Lv.${d.pkg.character.level}` : "空白草稿"}</span>
                    <span>本地缓存</span>
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="lo-nav-group">
            <div className="lo-nav-label">
              <span>{localize("神社战斗准备")}</span>
              <span>{source ? `${source.index.presets.filter(p => p.occupied).length}/20` : "0/20"}</span>
            </div>
            {source?.index.presets.filter(p => p.occupied).map(p => (
              <button
                key={p.index}
                type="button"
                className={`lo-nav-item ${selectedKey === `preset:${p.index}` ? "selected" : ""}`}
                disabled={reading}
                onClick={() => void selectSourceItem(`preset:${p.index}`)}
              >
                <span className="lo-nav-title">#{p.index + 1} {p.name || localize("未命名")}</span>
                <span className="lo-nav-meta">
                  <span>Lv.{p.level}</span>
                  <span>{loadoutDate(p.utc_seconds)}</span>
                </span>
              </button>
            ))}
          </div>
        </aside>

        {/* 中间主区：武士/忍者分离装备 + 共用阳魂核 + 共用阴魂核(阴阳术预览) */}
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
                    {label}
                  </button>
                ))}
              </div>
              <span className="lo-guardian-pill">
                守护灵 <b>{guardianName || (activePkg ? localize("不可用（缺少名称）") : "—")}</b>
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
                  {currentTitle}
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

              {currentDraft && (
                <button
                  type="button"
                  onClick={() => { setImportErr(""); setPasteText(""); setImportDlgOpen(true); }}
                >
                  导入 JSON
                </button>
              )}

              {canSupplementDraft && (
                <button ref={trigger} type="button" className="primary" onClick={openDraftSupplementReview}>
                  检查并补齐缺失物品
                </button>
              )}

              <button
                type="button"
                disabled={reading || (!currentDraft && !source?.index.capabilities.includes("export")) || !activePkg}
                onClick={() => {
                  try {
                    if (currentDraft && currentDraft.rawJson) {
                      downloadText(currentDraft.rawJson, `${currentDraft.name || "loadout"}.json`);
                    } else if (activeDetail) {
                      downloadDetail(activeDetail);
                    }
                  } catch (error) {
                    setProblem(loadoutError(error));
                  }
                }}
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
                void handleFileChosen(e.dataTransfer.files?.[0]);
              }}
            >
              <div className="lo-empty-import">
                <h3>空白配装草稿 · {currentDraft.name}</h3>
                <p>已保存在工具本地缓存中，不受游戏神社 20 个战斗准备槽位限制。你可以选择或拖入配装 JSON 文件，或直接粘贴 JSON 内容导入。</p>
                <div className="lo-empty-actions">
                  <button type="button" className="primary" onClick={() => fileInput.current?.click()}>
                    选择 JSON 文件导入
                  </button>
                  <button type="button" onClick={() => { setImportErr(""); setPasteText(""); setImportDlgOpen(true); }}>
                    粘贴 JSON 导入
                  </button>
                </div>
                {importErr && <p role="alert">{importErr}</p>}
              </div>
            </section>
          ) : activePkg ? (
            <>
              <section className="lo-pane lo-section">
                <div className="lo-section-head">
                  <h3>{styleLabels[styleIdx]}装备</h3>
                  <small>仅装备与守护灵按形态独立 · 点击任意栏位展开全部词条</small>
                </div>
                <div className="lo-equip-grid">
                  {EQUIP_GRID_SLOTS.map((slotIdx, gridIdx) => {
                    if (slotIdx === null) return <div className="lo-slot-spacer" key={`sp-${gridIdx}`} aria-hidden="true" />;
                    const pos = currentStyleObj?.positions[slotIdx];
                    return renderItemCard(localize(slotLabels[slotIdx]), pos?.ref ?? null, `slot-${slotIdx}`);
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
                    renderItemCard(`${localize(coreLabel(idx))} ${idx + 1}`, core.ref, `yang-${idx}`),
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
                    const coreNameNode = coreRawName ? nameLabel(coreRawName) : rec ? `#${rec.item_id}` : "—";
                    const coreNameText = coreRawName ? localize(coreRawName) : rec ? `#${rec.item_id}` : "";
                    const yinId = rec ? SOUL_CORE_YIN_MAP[String(rec.item_id)]?.yin_item_id : undefined;
                    const yinRawName = yinId ? itemCatalog[yinId]?.[0] : undefined;
                    const yinName = yinRawName ? nameLabel(yinRawName) : rec ? localize("待映射阴阳符") : "—";
                    return (
                      <div className="lo-onmyo-card" key={`yin-${idx}`}>
                        <div className="lo-onmyo-slot">
                          <span>{localize(coreLabel(idx + 2))} {idx + 1}</span>
                          <span>阴阳术</span>
                        </div>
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

        {/* 右栏：等级 + 2x4属性与重置 + 套装与恩宠 + 关键词条(方案A + 3号保存范围) */}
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
                    max={200}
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
              <h3>{styleLabels[styleIdx]} · 套装与恩宠</h3>
              <small>{styleSets.length ? `${styleSets.length} 项` : "暂无"}</small>
            </div>
            {styleSets.length > 0 ? (
              <ul className="lo-set-list">
                {styleSets.map(s => (
                  <li className="lo-set-row" key={s.id}>
                    <span className="lo-set-left">
                      <span className={`lo-set-dot ${s.kind}`} />
                      <span className="lo-set-name" title={`${s.name}${s.plus ? "+" : ""}`}>
                        {s.name}{s.plus ? "+" : ""}
                      </span>
                    </span>
                    <span className="lo-set-count">{s.displayCount}件</span>
                  </li>
                ))}
              </ul>
            ) : (
              <div className="lo-set-empty">当前形态暂无套装或恩宠</div>
            )}
          </section>

          <section className="lo-pane lo-panel-block">
            <div className="lo-section-head">
              <h3>{styleLabels[styleIdx]} · 关键词条</h3>
              <button
                type="button"
                className="lo-kw-manage-btn"
                disabled={!activePkg}
                onClick={() => { setDlgSearch(""); setDlgFilter("all"); setEffectsDlgOpen(true); }}
              >
                选择 / 全部 ({allEffects.length})
              </button>
            </div>

            {!activePkg ? (
              <div className="lo-kw-empty">导入或选择配装后，可自选关键词条。</div>
            ) : pinnedEntries.length > 0 ? (
              <ul className="lo-kw-list">
                {pinnedEntries.map(ef => {
                  const tip = ef.sources.map(s => `${s.itemName}${s.value ? ` (${s.value})` : ""}`).join("、");
                  return (
                    <li className="lo-kw-row" key={ef.effectId} title={tip}>
                      <div className="lo-kw-name-wrap">
                        <span className="lo-kw-name">{ef.name}</span>
                        <span className="lo-kw-src">{ef.sources.length > 1 ? `${ef.sources.length}件叠加` : ef.sources[0].slot}</span>
                      </div>
                      <div className="lo-kw-right">
                        <span className={`lo-kw-val ${ef.hasValue ? "" : "special"}`}>
                          {ef.hasValue ? ef.sum : "生效"}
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
                <span>尚未挑选关键词条，可从当前 {allEffects.length} 条汇总词条中自由勾选。</span>
                <div className="lo-kw-empty-actions">
                  <button type="button" onClick={() => setEffectsDlgOpen(true)}>挑选词条</button>
                  {commonEffects.length > 0 && (
                    <button type="button" onClick={applyCommonEffects}>应用常用词条</button>
                  )}
                </div>
              </div>
            )}
          </section>
        </aside>
      </div>

      {/* 隐藏文件选择框（新建/草稿导入） */}
      <input
        ref={fileInput}
        type="file"
        accept=".json,application/json"
        hidden
        onChange={e => {
          const chosen = e.target.files?.[0];
          e.target.value = "";
          void handleFileChosen(chosen);
        }}
      />

      {/* 全部词条汇总与关键词条选择弹窗 */}
      <dialog
        ref={effectsDialogRef}
        className="lo-dialog lo-effects-dialog"
        aria-label="全部词条汇总"
        onClose={() => setEffectsDlgOpen(false)}
        onClick={e => { if (e.target === e.currentTarget) setEffectsDlgOpen(false); }}
      >
        <header>
          <h2>全部词条汇总 · {styleLabels[styleIdx]} <small>共 {allEffects.length} 项（已选 {pinnedEntries.length} 项 · 含阳魂核）</small></h2>
          <button type="button" className="lo-mini-icon" onClick={() => setEffectsDlgOpen(false)}>✕</button>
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
                <label key={ef.effectId} className={`lo-dlg-row ${checked ? "checked" : ""}`}>
                  <input type="checkbox" checked={checked} onChange={() => togglePinned(ef.effectId)} />
                  <span className="lo-dlg-row-info">
                    <span className="lo-dlg-row-name">{ef.name}</span>
                    <span className="lo-dlg-row-src" title={srcSummary}>{ef.sources.length}件 · {srcSummary}</span>
                  </span>
                  <span className="lo-dlg-row-val">{ef.hasValue ? ef.sum : "生效"}</span>
                </label>
              );
            })
          )}
        </div>
        <footer>
          <div className="lo-dlg-foot-left">
            <button type="button" disabled={commonEffects.length === 0} onClick={applyCommonEffects}>
              应用常用词条 ({commonEffects.length})
            </button>
            <button type="button" disabled={pinnedIds.length === 0} onClick={saveAsCommonEffects}>
              存为常用
            </button>
          </div>
          <div className="lo-dlg-foot-right">
            <button type="button" disabled={pinnedIds.length === 0} onClick={() => setPinnedForCurrent([])}>
              清空已选
            </button>
            <button type="button" className="primary" onClick={() => setEffectsDlgOpen(false)}>
              完成
            </button>
          </div>
        </footer>
      </dialog>

      {/* 导入 JSON 弹窗（文件选择 + 粘贴文本） */}
      <dialog
        ref={importDialogRef}
        className="lo-dialog lo-import-dialog"
        aria-label="导入配装 JSON"
        onClose={() => setImportDlgOpen(false)}
        onClick={e => { if (e.target === e.currentTarget) setImportDlgOpen(false); }}
      >
        <header>
          <h2>导入配装 JSON</h2>
          <button type="button" className="lo-mini-icon" onClick={() => setImportDlgOpen(false)}>✕</button>
        </header>
        <div className="lo-scroll lo-import-body">
          <div className="lo-import-actions">
            <button type="button" className="primary" onClick={() => fileInput.current?.click()}>
              选择本地 .json 文件
            </button>
          </div>
          <textarea
            rows={10}
            className="lo-paste-area"
            placeholder='或直接粘贴 nioh3-loadout-v1.json 内容到此处…'
            value={pasteText}
            onChange={e => setPasteText(e.target.value)}
          />
          {importErr && <p role="alert">{importErr}</p>}
        </div>
        <footer>
          <button type="button" onClick={() => setImportDlgOpen(false)}>取消</button>
          <button
            type="button"
            className="primary"
            onClick={() => {
              try {
                importRawIntoDraft(pasteText.trim());
              } catch (error) {
                setImportErr(loadoutError(error));
              }
            }}
          >
            解析并导入
          </button>
        </footer>
      </dialog>

      {/* 保留原有 LoadoutReview 安全补齐审核弹窗 */}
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
