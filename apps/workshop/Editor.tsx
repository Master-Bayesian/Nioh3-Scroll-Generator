import {readValues as queuedValues} from "./equipment-reads";
import { encounterEnemies, resourceEpoch } from "../tauri/pc30001-data";
import type { TemporaryProfile } from "../desktop/src/operations-api";
import { ChallengeSummary, EncounterComposer } from "./EncounterComposer";
import { confirmedOverride, encounterRequest, initialChallenge, type ChallengeDraft } from "./encounter-model";
import {installedPool, type Pool} from "./installed-catalog";
import { installedEffects, pc30001, scrollTitle } from "../tauri/pc30001-data";
import { sameSnapshot } from "../desktop/src/save-session";
import { deletionSelection, type DeleteSelection, type ScrollReview } from "./scroll-review";
import { Notice } from "./Notice";
import { useReviewDraft } from "./review-departure";
import {CountEditor} from "./CountEditor";
import {ScrollCompletion} from "./ScrollCompletion";
import { scrollValueClassification } from "./scroll-value-classification";
import { localize, localizeFormat, useUiLocale } from "./presentation";
import { useDialogBackdropDismiss } from "./use-dialog-backdrop-dismiss";
import React, { useEffect, useState, useRef } from "react";
import { data, ruleValueLabel, type Sample, toRecordTransferCount } from "./model";
import { desktop } from "./desktop-bridge";
import {
  discoverSaves,
  saveSession,
  runtimeObserver,
  entrySample,
  enrichEntry,
} from "./save-workspace";
import { restoreHeldSlot, EMPTY_EFFECT, EffectPicker, pickerScope, hex, type PickerCandidate } from "./EffectPicker";
import { ScrollEffectLabel } from "./scroll-effect-labels";
import { LockMark, StarIcon } from "./StarIcon";
import { pinnedFirst, togglePinned, usePinned } from "./pinned";
import { SavePicker } from "./CartActions";
import { errorText } from "./public-errors";
import { UseSupportPrompt } from "./SupportPrompt";
import { recordSupportUse } from "./support-prompts";
import { RarityMark } from "./ItemCard";
import type { ProtectedParams } from "../desktop/src/protected-client";
import rawCatalog from "./editor-values.json";
import type { CountEdit } from "../../packages/contracts/protected-responses";
/** Where a reviewed scroll edit is written: the running game or the save file. */
type WriteMode = "live" | "save";
const WRITE_MODE_KEY = "nioh3-scroll-edit-mode";
function storedWriteMode(): WriteMode {
  if (pc30001) return "save";
  try {
    return localStorage.getItem(WRITE_MODE_KEY) === "save" ? "save" : "live";
  } catch {
    return "live";
  }
}
function countEditOf(result: unknown): CountEdit {
  if (!result || typeof result !== "object" || !("count_edit" in result))
    throw Error("COUNT_RESULT_EXPECTED");
  return (result as { count_edit: CountEdit }).count_edit;
}
const rawData = rawCatalog as {
  effects: Record<string, number>;
  patterns: number[][];
  sets: number[][];
};
const installedValues = new Map<string,number[]>();
async function readValues(id:number,rarity:number,level:number,current:()=>boolean) {
  const key=[resourceEpoch,id,rarity,level].join(":");
  if(installedValues.has(key) || id===EMPTY_EFFECT || !Number.isInteger(id) ||
    ![3,4,5].includes(rarity) || !Number.isInteger(level) || level<1 || level>200)return;
  const result=await queuedValues("save",{effect_id:id,rarity,level},current);
  if (!current()) return;
  if (installedValues.size >= 256) installedValues.delete(installedValues.keys().next().value!);
  if(result && "values" in result && result.effect_id===id && result.level===level && result.rarity===rarity)
    installedValues.set(key,result.values.map(v=>v.value).sort((a,b)=>a-b));
}
function nativeValues(
  id: string,
  rarity: number,
  level: number,
): number[] | undefined {
  const pattern = rawData.effects[id];
  if (
    (!pc30001 && pattern === undefined) ||
    !Number.isInteger(level) ||
    level < 0 ||
    level > (pc30001 ? 200 : 180) ||
    ![3, 4, 5].includes(rarity)
  )
    return;
  if(pc30001)return installedValues.get([resourceEpoch,id,rarity,level].join(":"));
  return rawData.sets[rawData.patterns[pattern][level * 3 + rarity - 3]];
}
/** The natural "min–max" of one effect at this rarity and level, or "". */
function nativeRange(id: string, rarity: number, level: number): string {
  const values = nativeValues(id, rarity, level);
  if (!values?.length) return "";
  const min = values[0], max = values[values.length - 1];
  return min === max ? String(min) : `${min}–${max}`;
}

/**
 * Which effects the slot picker offers. A scroll's effects depend on its
 * playthrough and rarity; offering all 3609 native effects by default made it
 * unclear which ones a scroll can actually carry.
 */
type EffectScope = "context" | "scroll" | "all";
const EFFECT_SCOPE_KEY = "nioh3-scroll-effect-scope";
function storedEffectScope(): EffectScope {
  try {
    const stored = localStorage.getItem(EFFECT_SCOPE_KEY);
    return stored === "scroll" || stored === "all" ? stored : "context";
  } catch {
    return "context";
  }
}
const effectNames = new Map(data.editorEffects.map((e) => [e.id, e.name]));
/** Growth effects (R3 slot 5) are not part of the search contexts. */
const growthIds = pc30001 ? ["1"] : [
  ...new Set(
    data.samples.flatMap((s) =>
      s.effects.filter((e) => e.role === "成长词条").map((e) => e.id),
    ),
  ),
];
type Contexts = Record<string, { effects: { id: string }[]; graces: { id: string }[] }>;
function scopeCandidates(scope: EffectScope, ng: string, rarity: string, pool?:Pool): PickerCandidate[] {
  if (scope === "all") return data.editorEffects.map((e) => ({ id: Number(e.id) }));
  const contexts = data.contexts as Contexts;
  const chosen =
    scope === "context"
      ? [pool ?? contexts[`${ng}-${rarity}`]].filter(Boolean)
      : Object.values(contexts);
  const ids = new Set<string>();
  for (const context of chosen)
    for (const effect of [...context.effects, ...context.graces]) ids.add(effect.id);
  if (scope === "scroll" || rarity === "3") growthIds.forEach((id) => ids.add(id));
  const candidates:PickerCandidate[] = [...ids].map((id) => ({ id: Number(id) }));
  if(scope === 'context' && pool) {
    for(const grace of pool.graceRoster) {
      if(grace.disabledReason && !ids.has(grace.id))
        candidates.push({id:Number(grace.id),disabledReason:grace.disabledReason});
    }
  }
  return candidates;
}
const effectLabel = (candidate: PickerCandidate) =>
  installedEffects.get(candidate.id)?.name || effectNames.get(String(candidate.id)) || "未知词条 " + hex(candidate.id);
/** A star marks one save scroll; the same seed, rarity and playthrough is the same scroll. */
const scrollKey = (s: Sample) =>
  [s.seed, s.rarity, s.saveEntry?.header.playthrough ?? s.playthrough ?? ""].join(":");

type Slot = {
  id: string;
  name: string;
  raw: string;
  prefix: string;
  metadata: string;
  tail0: string;
  tail1: string;
};
type Temporary = {
  enemies: number[];
  originalEnemies: number[];
  capacity: number;
  capacityEnabled?: boolean;
  terrain: string;
  rules: number[];
  enemyEnabled?: boolean;
  seed: number;
  ng: number;
  challenge: ChallengeDraft;
  previewMatches: boolean;
  encounterReady: boolean;
  challengeRules?: boolean;
  rulesEnabled?: boolean;
};
function temporaryFromSample(s: Sample): Temporary {
  return {
    enemies: [...s.enemySlotKeys],
    originalEnemies: [...s.enemySlotKeys],
    seed: Number(s.seed),
    ng: s.playthrough || 3,
    challenge: initialChallenge(s.enemyWaves, encounterEnemies),
    previewMatches: s.previewMatches === true,
    encounterReady: s.encounterReady === true,
    capacity: s.capacity,
    terrain:s.terrainId ||
      data.terrains.find(
        (t) =>
          !t.aggregate &&
          t.effect_keys.length === s.terrainKeys.length &&
          t.effect_keys.every((k) => s.terrainKeys.includes(k)),
      )?.option_id || "",
    rules: Array.from({ length: 3 }, (_, i) => s.rules[i]?.key || 0),
  };
}
type History = { draft: Draft; temporary: Temporary };
type Draft = {
  seed: string;
  ng: string;
  rarity: string;
  level: string;
  recommended: string;
  transfers: string;
  slots: Slot[];
  /** The game's protection (lock) and 喜好项目 (favourite) marks. */
  locked: boolean;
  favorite: boolean;
};
function fromSample(s: Sample): Draft {
  const entry = s.saveEntry;
  return {
    seed: s.seed,
    ng: String(entry?.header.playthrough || s.playthrough || 3),
    rarity: String(s.rarity),
    // A stored level of 0 is a legal value the editor accepts; `||` used to
    // turn it into 180 and rewrite an untouched header field.
    level: String(entry?.header.level ?? s.level ?? 180),
    recommended: String(entry?.derived.recommended_displayed_level ?? 350),
    transfers: entry
      ? String(
          entry.header.transfer_count === 0xffffffff
            ? -1
            : entry.header.transfer_count,
        )
      : "-1",
    locked: !!entry?.locked,
    favorite: !!entry?.favorite,
    slots: Array.from({ length: 7 }, (_, i) => {
      const slot = entry?.effects[i];
      return {
        id: String(slot?.effect_id ?? s.effects[i]?.id ?? 4294967295),
        name: slot
          ? data.editorEffects.find((e) => e.id === String(slot.effect_id))
              ?.name || (slot.effect_id === 0xffffffff ? "空槽" : "未知词条")
          : s.effects[i]?.name || "空槽",
        raw: String(slot?.value ?? s.effects[i]?.raw ?? 0),
        prefix: String(slot?.prefix || 0),
        metadata: String(slot?.metadata || 0),
        tail0: String(slot?.tail_0 || 0),
        tail1: String(slot?.tail_1 || 0),
      };
    }),
  };
}
function DeleteTargets({ selection, lockedOnly = false }: { selection: DeleteSelection; lockedOnly?: boolean }) {
  return <ul className="delete-targets" tabIndex={0}>
    {selection.targets.filter(t => !lockedOnly || t.locked).map(t => <li key={t.slot}>
      {t.locked && <strong>保护</strong>}
      {localizeFormat("栏位 {slot} · 绘卷 ID {seed}", { slot: t.slot + 1, seed: t.seed })}
    </li>)}
  </ul>;
}

// Keep the inventory sidebar synchronized with completed save reads. Only a
// visible editor owns detail enrichment, draft controls and effect pickers.
const EditorView = React.memo(function EditorView({render}: {visible:boolean; snapshot?:string; render:()=>React.ReactNode}) {
  return render();
}, (prev,next) => !next.visible && !prev.visible && prev.snapshot===next.snapshot);

export function Editor({ cart, showIds = false, active: visible = true }: { cart: Sample[]; showIds?: boolean; active?: boolean }) {
  useEffect(() => {
    if (desktop) void discoverSaves().catch(() => {});
  }, []);
  const [saveState, setSaveState] = useState(() => saveSession?.getSnapshot());
  const [writeMode, setWriteModeRaw] = useState<WriteMode>(storedWriteMode);
  const [backendBusy, setBackendBusy] = useState(false);
  const [effectScope, setEffectScopeRaw] = useState<EffectScope>(storedEffectScope);
  function setEffectScope(next: EffectScope) {
    setEffectScopeRaw(next);
    try {
      localStorage.setItem(EFFECT_SCOPE_KEY, next);
    } catch {
      // Remembering the scope is a convenience only.
    }
  }
  // The desktop reads the game's own 喜好项目 marks from the save; the browser
  // preview, which has no save, keeps its stars locally.
  const localPins = usePinned("scroll");
  const isFavorite = (s: Sample) => (desktop ? !!s.saveEntry?.favorite : localPins.has(scrollKey(s)));
  const [deleteWarning, setDeleteWarning] = useState<DeleteSelection | null>(null);
  const deleteEpoch = useRef(0);
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const activeRead = useRef(0);
  const [readingEncounter,setReadingEncounter] = useState(false);
  const [deleteSlots, setDeleteSlots] = useState<number[]>([]);
  useEffect(() => {
    deleteEpoch.current++;
    setDeleteSlots([]);
  }, [saveState?.inventory]);
  useEffect(
    () =>
      saveSession?.subscribe(() => setSaveState(saveSession!.getSnapshot())),
    [],
  );
  const cartDialog = useRef<HTMLDialogElement>(null);
  const cartDialogBackdropDismiss = useDialogBackdropDismiss();
  const [inventory, setInventory] = useState<Sample[]>(() =>
    data.samples.filter((s) => s.rarity === 4).slice(0, 12),
  );
  const [current, setCurrent] = useState<Sample>(inventory[0]);
  const [saved, setSaved] = useState<Draft>(() => fromSample(inventory[0]));
  const [draft, setDraftRaw] = useState<Draft>(saved),
    [find, setFind] = useState("");
  const draftIdentity = useRef("");
  draftIdentity.current = JSON.stringify([
    draft,
    current.saveEntry?.slot_index,
    current.saveEntry?.record_hex,
    writeMode,
    saveState?.selected?.save_id,
    saveState?.inventory?.source_sha256,
    saveState?.inventory?.snapshot_id,
  ]);
  const [feedback, setFeedback] = useState<{ text: string; previousStopped?: true }>({text:""});
  const setMessage = (text: string) => setFeedback({text});
  const message = feedback.text;
  const [unreadCommit, setUnreadCommit] = useState<string | null>(null);
  const failedReadback = unreadCommit && saveState?.receipt?.operation_id === unreadCommit && !saveState.inventory;
  const editorNotice = <>
    {failedReadback && <Notice tone="warning" className="editor-reload"
      text="写入已完成，重新读取失败。请重新读取存档，不要重复写入。" />}
    {feedback.previousStopped && <Notice tone="warning" className="editor-replacement"
      text="上一次临时修改已停止。新修改尚未确认，请检查生效状态。" />}
    <Notice text={message} className="editor-notice" />
    {!failedReadback && <UseSupportPrompt result={message} />}
  </>;
  const [prepared, setReview] = useState<ScrollReview | null>(null);
  const [pending, setPending] = useState<Sample | null>(null);
  const saveReview = prepared?.kind === "edit" || prepared?.kind === "delete" ? prepared : null;
  const ownedId = saveReview?.planId, ownedSnapshot = saveReview?.snapshotId;
  const currentPlan = saveState?.pendingDiscard ? null : saveState?.plan?.plan_id;
  const review = saveReview && ownedId !== currentPlan ? null : prepared;
  useEffect(() => {
    if (ownedId && ownedId !== currentPlan) setReview(null);
  }, [ownedId, currentPlan]);
  useEffect(() => () => {
    if (ownedId && ownedSnapshot && !saveSession?.getSnapshot().busy)
      void saveSession?.discardIfOwned(ownedId, ownedSnapshot).catch(error => setMessage(errorText(error)));
  }, [ownedId, ownedSnapshot]);
  // The confirmation lives in the side panel; bring it into view whenever a
  // reviewed plan opens it, so a successful check is never invisible.
  const reviewPrompt = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (visible && review) reviewPrompt.current?.scrollIntoView?.({ block: "nearest" });
  }, [review,visible]);
  // A verified live overlay belongs to these exact file bytes and this read only.
  // It is never the baseline for editing the save file.
  const records = useRef<Record<string, Draft>>({});
  const displayedInventory = useRef<NonNullable<typeof saveState>["inventory"] | undefined>(undefined);
  const appliedOwner = useRef<string | undefined>(undefined);
  function recordKey(sample: Sample) {
    const source = displayedInventory.current;
    return desktop ? JSON.stringify([source?.save_id, source?.source_sha256, source?.snapshot_id,
      sample.saveEntry?.slot_index, sample.saveEntry?.record_hex]) : sample.seed;
  }
  function ownsCurrentRecord(latest = saveState?.inventory) {
    const shown = displayedInventory.current;
    const entry = latest?.entries.find(entry => entry.slot_index === current.saveEntry?.slot_index);
    return !!shown && !!latest && sameSnapshot(shown, latest) &&
      !!entry && entry.record_hex === current.saveEntry?.record_hex;
  }
  function requireCurrentRecord() {
    const latest = saveSession?.getSnapshot().inventory;
    if (!latest || !ownsCurrentRecord(latest)) throw Error("SAVE_VIEW_STALE");
    return latest;
  }
  function baselineFor(sample: Sample, mode = writeMode) {
    const overlay = !desktop || mode === "live" ? records.current[recordKey(sample)] : undefined;
    return overlay ?? fromSample(sample);
  }
  useEffect(() => {
    setReview(null);
    setDeleteWarning(null);
    deleteEpoch.current++;
  }, [draft, writeMode]);
  function setWriteMode(next: WriteMode) {
    if (next === writeMode) return;
    const baseline = baselineFor(current, next);
    setSaved(baseline);
    // Keep unsaved edits visible; an applied live overlay alone is not a file draft.
    if (!changed) setDraftRaw(baseline);
    setWriteModeRaw(next);
    try {
      localStorage.setItem(WRITE_MODE_KEY, next);
    } catch {
      // Remembering the mode is a convenience only.
    }
  }
  const [undoStack, setUndoStack] = useState<History[]>([]),
    [redoStack, setRedoStack] = useState<History[]>([]);
  function setDraft(next: Draft) {
    setUndoStack((stack) => [...stack, { draft, temporary }].slice(-100));
    setRedoStack([]);
    setDraftRaw(next);
  }
  function undo() {
    if (!undoStack.length) return;
    setRedoStack([...redoStack, { draft, temporary }]);
    setDraftRaw(undoStack[undoStack.length - 1].draft);
    setTemporaryRaw(undoStack[undoStack.length - 1].temporary);
    setUndoStack(undoStack.slice(0, -1));
  }
  function redo() {
    if (!redoStack.length) return;
    setUndoStack([...undoStack, { draft, temporary }]);
    setDraftRaw(redoStack[redoStack.length - 1].draft);
    setTemporaryRaw(redoStack[redoStack.length - 1].temporary);
    setRedoStack(redoStack.slice(0, -1));
  }
  const [temporary, setTemporaryRaw] = useState<Temporary>(() =>
    temporaryFromSample(current),
  );
  const visibleRef = useRef(visible);
  visibleRef.current = visible;
  const temporaryRef = useRef(temporary);
  temporaryRef.current = temporary;
  const canCustomize = desktop && pc30001 && !!current.saveEntry && !!current.revision && encounterEnemies.size > 0;
  const custom = temporary.challenge.kind === "challenge";
  const rulesEnabled = custom ? !!temporary.challengeRules : temporary.rulesEnabled !== false;
  function setTemporary(next: Temporary) {
    if (custom || next.challenge.kind === "challenge") setMessage("");
    setUndoStack((stack) => [...stack, { draft, temporary }].slice(-100));
    setRedoStack([]);
    setTemporaryRaw(next);
  }
  useEffect(() => {
    if (!desktop) return;
    if (displayedInventory.current === saveState?.inventory && appliedOwner.current === saveState?.selected?.save_id) return;
    activeRead.current++;
    // The editor stays mounted behind the other tabs. A refresh or restore
    // by another view invalidates its previous change notice as well.
    if (pc30001 && !backendBusy) setMessage("");
    records.current = {};
    displayedInventory.current = undefined;
    appliedOwner.current = undefined;
    setPending(null);
    setReview(null);
    setDeleteWarning(null);
    setUndoStack([]);
    setRedoStack([]);
    if (!visible) return;
    displayedInventory.current = saveState?.inventory;
    appliedOwner.current = saveState?.selected?.save_id;
    const entries = saveState?.inventory?.entries.map(entrySample) ?? [];
    setInventory(entries);
    if (entries.length)
      choose(
        entries.find(
          (s) => s.saveEntry?.slot_index === current.saveEntry?.slot_index,
        ) || entries[0],
      );
    else if (saveState?.inventory) setMessage("当前存档没有绘卷。");
  }, [visible, saveState?.selected?.save_id, saveState?.inventory]);
  // The preview shows the dungeon content of the drafted seed and playthrough;
  // a changed seed is read again shortly after typing stops.
  const [previewSample, setPreviewSample] = useState<Sample | null>(null);
  const [previewFailed, setPreviewFailed] = useState(false);
  useEffect(() => {
    if (!visible) return;
    setPreviewSample(null);
    setPreviewFailed(false);
    const seed = Number(draft.seed),
      ng = Number(draft.ng);
    if (
      !desktop ||
      (draft.seed === current.seed && ng === (current.playthrough || 3) && (!pc30001 || Number(draft.rarity)===current.rarity)) ||
      !Number.isInteger(seed) ||
      seed < 0 ||
      seed > 0xffffffff ||
      !Number.isInteger(ng) ||
      ng < 1 ||
      ng > 5
    )
      return;
    let live = true;
    const timer = setTimeout(() => {
      enrichEntry({ ...current, seed: String(seed), playthrough: ng, rarity:pc30001 ? Number(draft.rarity) : current.rarity })
        .then((sample) => live && setPreviewSample(sample))
        .catch(() => live && setPreviewFailed(true));
    }, 400);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [visible, draft.seed, draft.ng, draft.rarity, current]);
  const seedChanged =
    draft.seed !== current.seed || Number(draft.ng) !== (current.playthrough || 3) || (pc30001 && Number(draft.rarity)!==current.rarity);
  // Never show the old seed's content under a new seed.
  const shown =
    desktop && seedChanged
      ? (previewSample ?? { ...current, enemies: [], rules: [], terrainKeys: [] })
      : current;
  const contentPending = previewFailed
    ? "无法读取这个绘卷 ID 的副本内容。"
    : seedChanged && !previewSample
      ? "正在读取新绘卷 ID 的副本内容…"
      : "正在读取副本内容…";
  const changed = JSON.stringify(draft) !== JSON.stringify(saved);
  const keepDraft = changed || custom || (canCustomize && JSON.stringify(temporary.challenge) !==
    JSON.stringify(initialChallenge(current.enemyWaves, encounterEnemies)));
  useReviewDraft("scroll", keepDraft, React.useMemo(() => [draft, custom, temporary.challenge], [draft, custom, temporary.challenge]));
  const currentEntry = (s: Sample) => current.saveEntry
    ? current.saveEntry.slot_index === s.saveEntry?.slot_index
    : current.seed === s.seed;
  function selectEntry(s: Sample) {
    if (backendBusy || (currentEntry(s) && keepDraft)) return;
    if (keepDraft) setPending(s);
    else choose(s);
  }
  const fields: [keyof Omit<Draft, "slots" | "locked" | "favorite">, string][] = [
    ["seed", "绘卷 ID"],
    ["ng", "周目"],
    ["rarity", "稀有度"],
    ["level", "绘卷等级"],
    ["recommended", "推荐等级（敌人等级）"],
    ["transfers", "转手次数"],
  ];
  const patch = (index: number, key: keyof Slot, value: string) =>
    setDraft({
      ...draft,
      slots: draft.slots.map((s, i) =>
        i === index ? { ...s, [key]: value } : s,
      ),
    });
  function choose(s: Sample) {
    if (custom) setMessage("");
    setCurrent(s);
    const next = baselineFor(s);
    setSaved(next);
    setDraftRaw(next);
    setUndoStack([]);
    setRedoStack([]);
    setTemporaryRaw(temporaryFromSample(s));
    setPending(null);
    setReview(null);
    if (desktop) {
      const read = ++activeRead.current;
      setReadingEncounter(true);
      void enrichEntry(s)
        .then((enriched) => {
          if (activeRead.current !== read) return;
          setCurrent(enriched);
          setTemporaryRaw(temporaryFromSample(enriched));
        })
        .catch((e) => { if (activeRead.current === read) setMessage(errorText(e)); })
        .finally(() => { if (activeRead.current === read) setReadingEncounter(false); });
    }
  }
  async function validate() {
    const identity = draftIdentity.current;
    setDeleteWarning(null);
    setMessage("正在核对修改…");
    try {
      toRecordTransferCount(Number(draft.transfers));
      for (const [key] of fields) {
        if (!draft[key].trim() || !Number.isInteger(Number(draft[key])))
          throw Error("请填写有效整数");
      }
      if (Number(draft.seed) < 0 || Number(draft.seed) > 0xffffffff)
        throw Error("绘卷 ID 超出范围");
      if (
        Number(draft.ng) < 1 ||
        Number(draft.ng) > 5 ||
        Number(draft.rarity) < 3 ||
        Number(draft.rarity) > 5
      )
        throw Error("请选择有效周目与稀有度");
      const keepStoredLevel = pc30001 && Number(draft.level) === current.saveEntry?.header.level;
      if (!keepStoredLevel && (Number(draft.level) < 0 || Number(draft.level) > (pc30001 ? 200 : 180)))
        throw Error(pc30001 ? "绘卷等级应为 0–200" : "绘卷等级应为 0–180");
      if (!(draft.recommended in data.levels))
        throw Error("请填写有效的敌人等级");
      // A record stored above the current bound stays editable: when the
      // displayed level is untouched, keep its existing raw value instead of
      // rewriting it to a different canonical raw with the same display.
      const storedRaw = current.saveEntry?.derived.recommended_raw_level;
      const storedDisplay = current.saveEntry?.derived.recommended_displayed_level;
      const preservingStoredRaw =
        typeof storedRaw === "number" &&
        saved.recommended === draft.recommended &&
        String(storedDisplay ?? "") === String(draft.recommended);
      for (const slot of draft.slots)
        for (const k of [
          "id",
          "raw",
          "prefix",
          "metadata",
          "tail0",
          "tail1",
        ] as const) {
          const v = Number(slot[k]);
          if (
            !slot[k].trim() ||
            !Number.isInteger(v) ||
            v < (pc30001 && k==="raw" ? -0x80000000 : 0) ||
            v > 0xffffffff
          )
            throw Error("词条字段应为 0–4294967295 的整数");
        }
      if (desktop) {
        if (!current.saveEntry) throw Error("请先读取真实存档。");
        const source = requireCurrentRecord();
        setBackendBusy(true);
        // An untouched recommended level keeps its stored raw value, so it
        // needs no conversion; only a changed level asks the search worker.
        let recommendedRaw = storedRaw;
        if (!preservingStoredRaw) {
          setMessage("正在转换推荐等级…");
          const level = pc30001
            ? {status: "exact", selected_internal_level: (data.levels as Record<string, number | null>)[draft.recommended] ?? null}
            : await window.nioh.resolveRecommendedLevel(Number(draft.recommended));
          if (
            level.status !== "exact" ||
            level.selected_internal_level === null
          )
            throw Error("推荐等级无法转换。");
          recommendedRaw = level.selected_internal_level;
        }
        const edit = {
          slot_index: current.saveEntry.slot_index,
          header: {
            seed: Number(draft.seed),
            playthrough: Number(draft.ng),
            rarity: Number(draft.rarity),
            level: Number(draft.level),
            recommended_level: recommendedRaw!,
            transfer_count: toRecordTransferCount(Number(draft.transfers)),
          },
          effects: draft.slots.map((slot, i) => ({
            slot_index: i,
            effect_id: Number(slot.id),
            value: pc30001 ? Number(slot.raw) >>> 0 : Number(slot.raw),
            prefix: Number(slot.prefix),
            metadata: Number(slot.metadata),
            tail_0: Number(slot.tail0),
            tail_1: Number(slot.tail1),
          })),
          ...(draft.locked !== saved.locked || draft.favorite !== saved.favorite
            ? { marks: { locked: draft.locked, favorite: draft.favorite } }
            : {}),
        } as ProtectedParams<"save.prepare_edit">["edits"][number];
        if (identity !== draftIdentity.current) throw Error("SAVE_VIEW_STALE");
        requireCurrentRecord();
        if (writeMode === "live") {
          const inventory = saveState?.inventory;
          if (!inventory) throw Error("请先读取真实存档。");
          setMessage("正在核对游戏里的这张绘卷…");
          const { slot_index, ...change } = edit;
          const plan = countEditOf(
            await runtimeObserver!.run(() =>
              window.operations.prepareScrollEdit({
                save_id: inventory.save_id,
                snapshot_id: inventory.snapshot_id,
                slot_index,
                edit: change,
              }),
            ),
          );
          if (plan.state !== "prepared") throw Error(plan.error || "核对失败，请重新读取后再试。");
          if (identity !== draftIdentity.current)
            throw Error("内容已改变，请重新核对修改。");
          setReview({kind:"live", operation:{ operation_id: plan.operation_id, plan_digest: plan.plan_digest }});
        } else {
          setMessage("正在生成写入计划…");
          const plan = await saveSession!.prepareEdit([edit], source);
          if (identity !== draftIdentity.current) {
            await saveSession!.discardIfOwned(plan.plan_id, source.snapshot_id);
            throw Error("内容已改变，请重新核对修改。");
          }
          setReview({kind:"edit", planId:plan.plan_id, snapshotId:source.snapshot_id, confirmed:false});
        }
      } else setReview({kind:"preview"});
      setMessage(
        desktop
          ? writeMode === "live"
            ? `已核对 ${changes.length} 项变化，已自动备份存档，尚未写入游戏。请在右侧“确认修改”中确认后写入。`
            : `已核对 ${changes.length} 项变化，尚未写入存档。请在右侧“确认修改”中确认后写入。`
          : "",
      );
    } catch (e) {
      // Backend failures reject with plain strings; never leave the status
      // line blank, or the button looks like it did nothing.
      setReview(null);
      setMessage(errorText(e, "核对失败，也没有返回原因；请导出反馈文件发给开发者。"));
    } finally {
      setBackendBusy(false);
    }
  }
  async function previewDraft() {
    const identity = draftIdentity.current;
    setBackendBusy(true);
    try {
      const seed = Number(draft.seed),
        ng = Number(draft.ng);
      if (
        !Number.isInteger(seed) ||
        seed < 0 ||
        seed > 0xffffffff ||
        !Number.isInteger(ng) ||
        ng < 1 ||
        ng > 5
      )
        throw Error("请输入有效的绘卷 ID 和周目。");
      const sample = await enrichEntry({
        ...current,
        seed: String(seed),
        playthrough: ng,
        rarity:pc30001 ? Number(draft.rarity) : current.rarity,
      });
      requireCurrentRecord();
      if (identity !== draftIdentity.current || temporaryRef.current !== temporary) throw Error("SAVE_VIEW_STALE");
      const loaded = temporaryFromSample(sample);
      if (pc30001 && !loaded.previewMatches) throw Error("副本预览与绘卷不匹配，请核对绘卷 ID 和周目。");
      // Previewing the same target is a read. Only Reset discards the other mode's draft.
      if (pc30001 && temporary.previewMatches && temporary.seed === seed && temporary.ng === ng) {
        loaded.challenge = temporary.challenge;
        loaded.challengeRules = temporary.challengeRules;
        loaded.rulesEnabled = temporary.rulesEnabled;
        loaded.enemyEnabled = temporary.enemyEnabled;
        loaded.enemies = temporary.enemies;
        loaded.rules = temporary.rules;
        loaded.capacityEnabled = temporary.capacityEnabled;
        loaded.capacity = temporary.capacity;
      } else if (custom) {
        if (!loaded.encounterReady) throw Error("副本预览与绘卷不匹配，请核对绘卷 ID 和周目。");
        loaded.challenge = temporary.challenge;
        loaded.challengeRules = temporary.challengeRules;
        if (temporary.challengeRules) loaded.rules = temporary.rules;
        if (temporary.capacityEnabled) {
          loaded.capacityEnabled = true;
          loaded.capacity = temporary.capacity;
        }
      }
      setTemporary(loaded);
      setMessage("已预览这个绘卷 ID 的副本内容。");
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBackendBusy(false);
    }
  }
  async function inspectTemporary() {
    setBackendBusy(true);
    try {
      const result = await window.operations.execute({ method: "runtime.status", params: {} });
      if (!result || !("override_state" in result)) throw Error("状态待核对");
      // Inspection is descriptive. Only confirmedOverride can authorize a replacement.
      const labels = {stopped:"未开启", armed_no_hit:"等待触发", applied_hit:"已触发", unknown:"状态待核对"};
      const label = result.error !== null ? labels.unknown : labels[result.override_state] ?? labels.unknown;
      setMessage(localizeFormat("临时修改：{state} · 触发 {hits} 次 · 待完成调用 {pending}", {
        state: localize(label), hits: result.hit_count, pending: result.pending_remote_calls,
      }));
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBackendBusy(false);
    }
  }
  const [,refreshValues]=useState(0);
  const ids=draft.slots.map(slot=>slot.id).join(",");
  useEffect(()=>{
    if(!visible || !pc30001 || !current.saveEntry || !ownsCurrentRecord())return;
    let active=true;
    void Promise.allSettled([...new Set(ids.split(","))].map(id=>readValues(Number(id),Number(draft.rarity),Number(draft.level),()=>active)))
      .then(()=>{if(active)refreshValues(v=>v+1);});
    return ()=>{active=false;};
  },[visible,ids,draft.rarity,draft.level,current.saveEntry,saveState?.inventory]);
  const rarity = Number(draft.rarity);
  const level = Number(draft.level);
  const fallbackIds = visible && pc30001 && rarity > 3
    ? [...new Set(draft.slots.filter(({ id, raw }) => {
        const values = nativeValues(id, rarity, level);
        return values?.length && !values.includes(Number(raw));
      }).map(slot => slot.id))].join(",")
    : "";
  useEffect(() => {
    if (!fallbackIds || !current.saveEntry || !ownsCurrentRecord()) return;
    let active = true;
    const reads = fallbackIds.split(",").flatMap(id =>
      [4, 3].filter(source => source < rarity).map(source =>
        readValues(Number(id), source, level, () => active)));
    void Promise.allSettled(reads).then(() => { if (active) refreshValues(v => v + 1); });
    return () => { active = false; };
  }, [fallbackIds, rarity, level, current.saveEntry, saveState?.inventory]);
  const ng=Number(draft.ng);
  const pool=pc30001 ? installedPool(ng,Number(draft.rarity),!!(Number(draft.seed)&0x20000000),current.revision) : undefined;
  const slotNative = (slot: Slot) =>
    slot.id === String(EMPTY_EFFECT)
      ? undefined
      : nativeValues(slot.id, Number(draft.rarity), Number(draft.level));
  const slotRange = (slot: Slot) =>
    slot.id === String(EMPTY_EFFECT) ? "" : nativeRange(slot.id, Number(draft.rarity), Number(draft.level));
  const candidates = React.useMemo(
    () => visible ? scopeCandidates(effectScope, draft.ng, draft.rarity, pool) : [],
    [visible, effectScope, draft.ng, draft.rarity, pool],
  );
  const locale = useUiLocale();
  const candidateIndex = React.useMemo(() => visible ? pickerScope(candidates,effectLabel,locale,true) : undefined, [visible,candidates,locale]);
  const inScope = React.useMemo(
    () => new Set(candidates.filter(c => !c.disabledReason).map((c) => String(c.id))),
    [candidates],
  );
  const pickerContext = React.useMemo(() => ({ level:Number(draft.level) || undefined,rarity:Number(draft.rarity) }),[draft.level,draft.rarity]);
  // Restore the complete physical slot, including metadata and opaque tails.
  function replaceEffect(index: number, candidate: PickerCandidate) {
    const held = restoreHeldSlot(saved.slots, index, candidate.id, inScope);
    if (held) {
      patchSlot(index, { ...held });
      return;
    }
    if (candidate.id === EMPTY_EFFECT) {
      patchSlot(index, { id: String(EMPTY_EFFECT), name: "空槽", raw: "0" });
      return;
    }
    const effect = { id: String(candidate.id), name: effectLabel(candidate) };
    const identity = (
      data.editorIdentities as Record<
        string,
        { prefix: number; category: number; star?: boolean }
      >
    )[effect.id];
    // A new effect starts at the top of its native values, so the value the
    // row shows is one the game can roll.
    const values = nativeValues(effect.id, Number(draft.rarity), Number(draft.level));
    // The star (+0x0E bit 0x04, metadata bit 18) belongs to the effect, not
    // the slot: the game shows it on every …之深奥 and on no ordinary effect.
    const starred = (metadata: number) =>
      identity?.star === undefined ? metadata : identity.star ? metadata | 0x40000 : metadata & ~0x40000;
    setDraft({
      ...draft,
      slots: draft.slots.map((slot, i) =>
        i === index
          ? {
              ...slot,
              id: effect.id,
              name: effect.name,
              ...(values?.length && !values.includes(Number(slot.raw))
                ? { raw: String(values[values.length - 1]) }
                : {}),
              ...(identity
                ? {
                    prefix: String(identity.prefix),
                    metadata: String(
                      starred(
                        (Number(slot.metadata) & 0xffff00ff) |
                          ((((Number(slot.metadata) >>> 8) & 0xc0) |
                            identity.category) <<
                            8),
                      ) >>> 0,
                    ),
                  }
                : {}),
            }
          : slot,
      ),
    });
  }
  function patchSlot(index: number, change: Partial<Slot>) {
    setDraft({
      ...draft,
      slots: draft.slots.map((slot, i) => (i === index ? { ...slot, ...change } : slot)),
    });
  }
  const changes = !visible ? [] : [
    ...fields
      .filter(([k]) => draft[k] !== saved[k])
      .map(([k, n]) => `${n}：${saved[k]} → ${draft[k]}`),
    ...draft.slots.flatMap((s, i) =>
      JSON.stringify(s) !== JSON.stringify(saved.slots[i])
        ? [
            `第 ${i + 1} 槽：` +
              (
                [
                  "name",
                  "id",
                  "raw",
                  "prefix",
                  "metadata",
                  "tail0",
                  "tail1",
                ] as const
              )
                .filter((k) => s[k] !== saved.slots[i][k])
                .map(
                  (k) =>
                    `${{ name: "词条", id: "ID", raw: "原始数值", prefix: "prefix", metadata: "metadata", tail0: "tail0", tail1: "tail1" }[k]} ${saved.slots[i][k]} → ${s[k]}`,
                )
                .join("；"),
          ]
        : [],
    ),
    ...(draft.locked !== saved.locked ? [draft.locked ? "加上保护" : "解除保护"] : []),
    ...(draft.favorite !== saved.favorite ? [draft.favorite ? "加入喜好项目" : "移出喜好项目"] : []),
  ];
  /** Favouriting also protects, as the game does; removing it keeps protection. */
  function toggleMark(s: Sample, mark: "locked" | "favorite") {
    const isCurrent = currentEntry(s);
    if (!isCurrent && keepDraft) {
      setPending(s);
      return;
    }
    const base = isCurrent ? draft : baselineFor(s);
    const next =
      mark === "favorite"
        ? { ...base, favorite: !base.favorite, locked: base.favorite ? base.locked : true }
        : { ...base, locked: !base.locked };
    if (isCurrent) setDraft(next);
    else {
      choose(s);
      setDraftRaw(next);
    }
    setMessage("已加入草稿。点“核对修改”后写入" + (writeMode === "live" ? "游戏。" : "存档。"));
  }
  /** Select the scroll under the in-game inventory cursor. */
  async function locateSelected() {
    const identity = draftIdentity.current;
    const read = activeRead.current;
    try {
      const result = await window.operations.execute({ method: "runtime.menu_selection", params: {} });
      if (!visibleRef.current || read !== activeRead.current || identity !== draftIdentity.current ||
          temporaryRef.current !== temporary || !ownsCurrentRecord(saveSession?.getSnapshot().inventory)) return;
      if (!result || !("menu_open" in result)) throw Error("没有读到游戏里的选中物品，请确认游戏正在运行后再试。");
      if (!result.menu_open)
        return setMessage("游戏里的背包没有打开：请在游戏里打开背包，把光标停在一张绘卷上，再点“定位游戏里选中的绘卷”。");
      if (result.container !== "scroll" || result.slot_index == null)
        return setMessage("游戏里选中的不是绘卷：请把光标停在一张绘卷上，再点“定位游戏里选中的绘卷”。");
      const entry = inventory.find((s) => s.saveEntry?.slot_index === result.slot_index);
      const record = entry?.saveEntry?.record_hex;
      const recordType = record ? Number.parseInt(record.slice(2, 4) + record.slice(0, 2), 16) : null;
      if (!entry || recordType !== result.item_id)
        return setMessage("游戏里选中的这张绘卷还没有存进存档：请在游戏里存档（例如在神社休息）后点“重新读取”，再定位一次。");
      setFind("");
      setPinnedOnly(false);
      selectEntry(entry);
      setMessage("已定位到游戏里选中的绘卷（栏位 " + (result.slot_index + 1) + "）。");
      requestAnimationFrame(() =>
        document.querySelector(".inventory-item.is-located")?.scrollIntoView({ block: "nearest" }),
      );
    } catch (error) {
      setMessage(errorText(error));
    }
  }
  async function applyTemporary() {
    let previousStopped = false;
    const identity = draftIdentity.current;
    const epoch = resourceEpoch;
    const requireFresh = () => {
      requireCurrentRecord();
      if (!visibleRef.current || identity !== draftIdentity.current || temporaryRef.current !== temporary || epoch !== resourceEpoch)
        throw Error("SAVE_VIEW_STALE");
    };
    setBackendBusy(true);
    try {
      requireFresh();
      if (temporary.capacityEnabled && (!Number.isInteger(temporary.capacity) ||
          temporary.capacity < 1 || temporary.capacity > 7))
        throw Error("挑战次数上限应为 1–7。");
      if (!current.saveEntry) throw Error("请先读取存档绘卷。");
      const seed = Number(draft.seed);
      if (!draft.seed.trim() || !Number.isInteger(seed) || seed < 0 || seed > 0xffffffff)
        throw Error("请输入有效的绘卷 ID 和周目。");
      const usesPreview = custom || temporary.enemyEnabled !== false || rulesEnabled;
      if ((custom && (!canCustomize || !temporary.encounterReady)) ||
          (pc30001 && usesPreview && (readingEncounter || !temporary.previewMatches)))
        throw Error("副本预览与绘卷不匹配，请核对绘卷 ID 和周目。");
      if (pc30001 && usesPreview && (temporary.seed !== seed || temporary.ng !== ng))
        throw Error("绘卷 ID 或周目已变化，请先按这个绘卷 ID 预览副本。");
      const encounter = encounterRequest(temporary.challenge, current.revision, ng, encounterEnemies);
      const replaceEnemies = !encounter && temporary.enemyEnabled !== false;
      if (replaceEnemies && !temporary.enemies.length)
        throw Error("请先等待副本内容读取完成。");
      if (!encounter && !replaceEnemies && !rulesEnabled && !temporary.capacityEnabled)
        throw Error("请至少选择一项临时修改。");
      const profile: TemporaryProfile = {
        seed,
        ...(pc30001 && current.revision ? {revision: current.revision} : {}),
        ...(encounter ? {encounter} : {}),
        enemy_keys: (replaceEnemies ? temporary.enemies : []) as TemporaryProfile["enemy_keys"],
        special_rule_keys: rulesEnabled ? (temporary.rules as [number,number,number]) : null,
        terrain_value: null,
        challenge_capacity: temporary.capacityEnabled ? temporary.capacity : null,
      };
      // Recheck the exact record and draft at each side-effect boundary.
      const status = await window.operations.execute({method:"runtime.status", params:{}});
      requireFresh();
      const replacing = confirmedOverride(status) !== "stopped";
      if (replacing) {
        const stopped = await runtimeObserver!.run(() => {
          requireFresh();
          return window.operations.execute({method:"runtime.stop_override", params:{}});
        });
        if (confirmedOverride(stopped) !== "stopped")
          throw Error("请先停止临时修改，确认游戏状态后再试。");
        previousStopped = true;
      }
      const started = await runtimeObserver!.run(() => {
        requireFresh();
        return window.operations.execute({method:"runtime.start_override", params:{profile}});
      });
      if (confirmedOverride(started) === "stopped") throw Error("请先停止临时修改，确认游戏状态后再试。");
      if (encounter && (!visibleRef.current || identity !== draftIdentity.current ||
          temporaryRef.current !== temporary || epoch !== resourceEpoch || !ownsCurrentRecord(saveSession?.getSnapshot().inventory))) {
        setMessage(localizeFormat("已为绘卷 ID {seed} 开启临时挑战。草稿已变化，请核对或停止修改。", {seed}));
        return;
      }
      setMessage(encounter
        ? localizeFormat("绘卷 ID {seed} 的挑战已就绪。进入对应绘卷即可触发。停止后退出任务即可恢复。", {seed})
        : replacing
          ? "临时修改已更新为当前内容。停止修改后重新打开绘卷，或退出游戏即可恢复。"
          : "临时修改已开启。停止修改后重新打开绘卷，或退出游戏即可恢复。");
    } catch (error) {
      if (previousStopped) setFeedback({text:errorText(error),previousStopped:true});
      else setMessage(errorText(error));
    } finally {
      setBackendBusy(false);
    }
  }
  async function stopTemporary() {
    setBackendBusy(true);
    try {
      const stopped = await runtimeObserver!.run(() =>
        window.operations.execute({
          method: "runtime.stop_override",
          params: {},
        }),
      );
      if (confirmedOverride(stopped) !== "stopped") throw Error("请先停止临时修改，确认游戏状态后再试。");
      setMessage("临时修改已停止。已进入的挑战请退出任务后再核对。");
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBackendBusy(false);
    }
  }
  async function applyLive() {
    if (review?.kind !== "live") return;
    const livePlan = review.operation;
    const identity = draftIdentity.current;
    const key = recordKey(current);
    setBackendBusy(true);
    try {
      requireCurrentRecord();
      let result = countEditOf(
        await runtimeObserver!.run(() =>
          window.operations.execute({
            method: "runtime.count_execute",
            params: livePlan,
          }),
        ),
      );
      // A lost reply is settled by observing the game, never by writing again.
      if (result.state === "uncertain")
        result = countEditOf(
          await runtimeObserver!.run(() =>
            window.operations.execute({
              method: "runtime.count_recover",
              params: { operation_id: livePlan.operation_id },
            }),
          ),
        );
      if (identity !== draftIdentity.current) return;
      requireCurrentRecord();
      setReview(null);
      if (result.state === "verified") {
        setSaved(structuredClone(draft));
        records.current[key] = structuredClone(draft);
        setMessage(
          "已写入游戏。在游戏里重新打开绘卷菜单即可看到；到神社休息（游戏存档）后才会写进存档文件。",
        );
      } else if (result.state === "rejected")
        setMessage(errorText(result.error || "没有写入，请重新核对。"));
      else
        setMessage("写入结果尚未确认。请不要重复写入：点“重新读取”后核对这张绘卷，或导出反馈文件发给开发者。");
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBackendBusy(false);
    }
  }
  async function applyReal() {
    if ((review?.kind !== "edit" && review?.kind !== "delete") || !review.confirmed || backendBusy) return;
    setBackendBusy(true);
    try {
      const source = requireCurrentRecord();
      if (source.snapshot_id !== review.snapshotId || (review.kind === "delete" &&
          review.selection.identity !== deletionSelection(source, deleteSlots, current.saveEntry?.slot_index).identity)) {
        setReview(null);
        throw Error("SAVE_VIEW_STALE");
      }
      const receipt = await saveSession!.commit(review.planId);
      setReview(null);
      if (receipt.commit_status === "committed") recordSupportUse("修改已写入存档。");
      // A warning never means "not written": do not invite a second write.
      setMessage(
        receipt.commit_status === "committed_with_warning"
          ? `修改已写入存档，但有警告：${receipt.warning || "请核对操作回执"}。请勿重复写入。`
          : receipt.commit_status === "committed"
            ? "修改已写入存档。"
            : receipt.commit_status === "not_committed"
              ? "已确认：上次写入没有写进存档，存档保持原样，已解锁。"
              : "写入结果尚未确认，请核对操作回执。",
      );
      setUnreadCommit(null);
      if (receipt.commit_status.startsWith("committed")) {
        try { await saveSession!.refresh(); }
        catch { setUnreadCommit(receipt.operation_id); }
      }
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBackendBusy(false);
    }
  }
  async function prepareDelete(consent?: DeleteSelection) {
    if (backendBusy || saveSession?.getSnapshot().busy) return;
    const epoch = ++deleteEpoch.current;
    const identity = draftIdentity.current;
    setReview(null);
    setDeleteWarning(null);
    try {
      const source = requireCurrentRecord();
      const selection = deletionSelection(source, deleteSlots, current.saveEntry?.slot_index);
      if (selection.targets.some(t => t.locked) && consent?.identity !== selection.identity) {
        setDeleteWarning(selection);
        return;
      }
      setBackendBusy(true);
      setMessage("");
      const plan = await saveSession!.prepareDelete(selection.slots, source);
      if (epoch !== deleteEpoch.current || identity !== draftIdentity.current ||
          !ownsCurrentRecord(saveSession!.getSnapshot().inventory)) {
        await saveSession!.discardIfOwned(plan.plan_id, source.snapshot_id);
        return;
      }
      setReview({kind:"delete", selection, planId:plan.plan_id, snapshotId:source.snapshot_id, confirmed:false});
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBackendBusy(false);
    }
  }
  function inventoryList(inventory:Sample[]){
    return (
        <div className="inventory-list">
          {pinnedFirst(
            inventory
              .map((s, index) => ({ s, slot: (s.saveEntry?.slot_index ?? index) + 1 }))
              .filter(
                ({ s }) =>
                  (!pinnedOnly || isFavorite(s)) &&
                  (s.seed + s.effects.map((e) => e.name).join()).includes(find),
              ),
            ({ s }) => isFavorite(s),
          ).map(({ s, slot }) => (
              <div
                className={
                  "inventory-item item-tone rarity-" + s.rarity +
                  (isFavorite(s) ? " is-pinned" : "") +
                  (current.saveEntry && current.saveEntry.slot_index === s.saveEntry?.slot_index ? " is-located" : "")
                }
                key={s.saveEntry?.slot_index ?? s.seed}
              >
                {desktop && s.saveEntry && (
                  <input
                    type="checkbox"
                    aria-label={"选择删除栏位" + (s.saveEntry.slot_index + 1)}
                    checked={deleteSlots.includes(s.saveEntry.slot_index)}
                    onChange={(e) => {
                      deleteEpoch.current++;
                      setReview(null);
                      setDeleteWarning(null);
                      const slot = s.saveEntry!.slot_index;
                      setDeleteSlots(
                        e.target.checked
                          ? [...deleteSlots, slot]
                          : deleteSlots.filter((v) => v !== slot),
                      );
                    }}
                  />
                )}
                <button
                  className={
                    current.saveEntry
                      ? current.saveEntry.slot_index === s.saveEntry?.slot_index
                        ? "selected"
                        : ""
                      : current.seed === s.seed
                        ? "selected"
                        : ""
                  }
                  disabled={backendBusy}
                  onClick={() => selectEntry(s)}
                >
                  <small>
                    栏位 {slot} · <RarityMark rarity={s.rarity} />
                  </small>
                  <b>
                    {s.effects[0]?.name || "空词条绘卷"}
                  </b>
                  <span>绘卷 ID {s.seed}</span>
                </button>
                {/* UI-024: the lock sits left of the star, as in the game's inventory. */}
                {s.saveEntry?.locked && <LockMark />}
                <button
                  type="button"
                  className={"pin-toggle" + (isFavorite(s) ? " active" : "")}
                  aria-pressed={isFavorite(s)}
                  aria-label={(isFavorite(s) ? "移出喜好项目" : "加入喜好项目") + "绘卷 " + s.seed}
                  title={
                    desktop
                      ? isFavorite(s)
                        ? "游戏里的喜好项目。点一下移出（保护保留）"
                        : "加入游戏里的喜好项目，同时加上保护；总是排在最上面"
                      : isFavorite(s)
                        ? "取消收藏"
                        : "收藏：总是排在最上面"
                  }
                  onClick={() => (desktop ? toggleMark(s, "favorite") : togglePinned("scroll", scrollKey(s)))}
                >
                  <StarIcon filled={isFavorite(s)} />
                </button>
              </div>
            ))}
          {pinnedOnly && !inventory.some(isFavorite) && (
            <p className="inventory-empty">还没有收藏的绘卷。点绘卷右边的星标即可收藏。</p>
          )}
        </div>
    );
  }
  const confirmation = review && (
    <div className="editor-prompt" ref={reviewPrompt} role="region" aria-label="确认修改">
      <h3>确认修改</h3>
      {review.kind === "delete" ? <>
        {saveState?.selected && <strong>{localizeFormat("存档 {slot}", {slot:saveState.selected.save_slot+1})}</strong>}
        <p>{localizeFormat("删除以下 {count} 张绘卷？", {count:review.selection.targets.length})}</p>
        <DeleteTargets selection={review.selection} />
      </> : <p>{review.kind === "preview" ? `本次将应用 ${changes.length} 项变化。`
        : review.kind === "live"
          ? `已核对 ${changes.length} 项变化，已自动备份存档，尚未写入游戏。请在右侧“确认修改”中确认后写入。`
          : `已核对 ${changes.length} 项变化，尚未写入存档。请在右侧“确认修改”中确认后写入。`}</p>}
      {review.kind === "live" ? (
        <button disabled={backendBusy} onClick={() => void applyLive()}>
          确认写入游戏
        </button>
      ) : review.kind !== "preview" ? (
        <>
          <label>
            <input
              type="checkbox"
              checked={review.confirmed}
              onChange={(e) => setReview({...review, confirmed:e.target.checked})}
            />
            {"游戏已回到标题界面"}
          </label>
          <button
            disabled={!review.confirmed || backendBusy || !!saveState?.busy}
            onClick={() => void applyReal()}
          >
            确认写入存档
          </button>
          <button disabled={backendBusy || !!saveState?.busy} onClick={async () => {
            try {
              await saveSession!.discardIfOwned(review.planId, review.snapshotId);
              setReview(null);
              setMessage("");
            } catch (error) {
              setMessage(errorText(error));
            }
          }}>取消</button>
        </>
      ) : (
        <button
          onClick={() => {
            setSaved(structuredClone(draft));
            records.current[recordKey(current)] = structuredClone(draft);
            setReview(null);
            setMessage("修改已应用到本次预览。");
          }}
        >
          应用到预览
        </button>
      )}
    </div>
  );
  return <EditorView visible={visible} snapshot={saveState?.inventory?.snapshot_id} render={() => {
  if (!visible) {
    const entries = saveState?.inventory?.entries;
    return entries?.length ? <section className="inventory-pane" inert>{inventoryList(entries.map(entrySample))}</section> : null;
  }
  // Do not mount mutation controls with a previous selection during source transitions.
  if (desktop && (!saveState?.inventory?.entries.length || !ownsCurrentRecord()))
    return (
      <section className="editor-empty">
        <h2>选择存档中的绘卷</h2>
        <SavePicker />
        <p>
          {saveState?.inventory && !saveState.inventory.entries.length
            ? "当前存档没有绘卷，可以先从购物车添加。"
            : "读取后可编辑词条和修改副本内容。"}
        </p>
        <div className="temporary-recovery">
          <button type="button" disabled={backendBusy} onClick={() => void inspectTemporary()}>检查生效状态</button>
          <button type="button" disabled={backendBusy} onClick={() => void stopTemporary()}>停止临时修改</button>
        </div>
        {editorNotice}
      </section>
    );
  return (
    <div
      className="editor-page"
      onKeyDown={(e) => {
        if (e.ctrlKey && (e.key === "z" || e.key === "y")) {
          e.preventDefault();
          e.key === "y" || e.shiftKey ? redo() : undo();
        }
      }}
    >
      <section className="inventory-pane">
        <h2><span className="step" aria-hidden="true">1</span>我的绘卷</h2>
        {desktop ? (
          <SavePicker />
        ) : (
          <>
            <label>
              账户与角色
              <select aria-label="编辑账户">
                <option>示例角色 · 存档 1</option>
              </select>
            </label>
            <button
              onClick={() =>
                setMessage("此预览展示示例绘卷，暂不读取游戏存档。")
              }
            >
              读取存档
            </button>
          </>
        )}
        <div className="inventory-find">
          <input
            aria-label="查找已有绘卷"
            placeholder="查找绘卷 ID 或词条"
            value={find}
            onChange={(e) => setFind(e.target.value)}
          />
          <label className="pinned-filter">
            <input
              type="checkbox"
              checked={pinnedOnly}
              onChange={(e) => setPinnedOnly(e.target.checked)}
            />
            只看收藏{inventory.some(isFavorite) ? `（${inventory.filter(isFavorite).length}）` : ""}
          </label>
        </div>
        {inventoryList(inventory)}
        {desktop && (
          <button onClick={() => void locateSelected()} disabled={backendBusy}>
            定位游戏里选中的绘卷
          </button>
        )}
        {deleteWarning && (
          <div className="editor-prompt" role="alert">
            要删除的绘卷里有 {deleteWarning.targets.filter(t=>t.locked).length} 张在游戏里加了保护。确定仍要删除吗？
            <DeleteTargets selection={deleteWarning} lockedOnly />
            <button disabled={backendBusy || !!saveState?.busy} onClick={() => void prepareDelete(deleteWarning)}>仍然删除</button>
            <button onClick={() => setDeleteWarning(null)}>取消</button>
          </div>
        )}
        <button
          disabled={backendBusy || !!saveState?.busy || (desktop && !current.saveEntry)}
          onClick={() =>
            desktop
              ? void prepareDelete()
              : setMessage("此预览暂不删除游戏存档中的绘卷。")
          }
        >
          删除选中绘卷{deleteSlots.length ? `（${deleteSlots.length}）` : ""}
        </button>
      </section>
      <section className="editor-work">
        <div className="editor-heading">
          <h2><span className="step" aria-hidden="true">2</span>编辑绘卷</h2>
          <span>{changed ? "有未应用的修改" : "尚未修改"}</span>
          <button disabled={!undoStack.length} onClick={undo}>
            撤销
          </button>
          <button disabled={!redoStack.length} onClick={redo}>
            重做
          </button>
          <button
            disabled={!cart.length}
            onClick={() => cartDialog.current?.showModal()}
          >
            从购物车选择绘卷 ID
          </button>
        </div>
        {desktop && (
          <div className="editor-write-mode">
            <div className="character-modes" role="group" aria-label="修改方式">
              <button className={writeMode === "live" ? "active" : ""} onClick={() => setWriteMode("live")}>
                游戏内实时修改
              </button>
              <button className={writeMode === "save" ? "active" : ""} onClick={() => setWriteMode("save")}>
                修改存档文件
              </button>
            </div>
            <span>
              {writeMode === "live"
                ? "直接改正在运行的游戏，改完在游戏里存档（例如在神社休息）即可保存。"
                : "改存档文件，写入时让游戏停在标题界面。"}
            </span>
          </div>
        )}
        <p className="editor-info">
          基础信息和主副词条会保存下来；副本内容只是临时改游戏，不会存进存档。传给其他玩家后，词条会按绘卷 ID 重新生成。
        </p>
        {pending && (
          <div className="editor-prompt">
            切换绘卷会放弃当前修改。
            <button disabled={backendBusy} onClick={() => choose(pending)}>放弃并切换</button>
            <button onClick={() => setPending(null)}>继续编辑</button>
          </div>
        )}
        <details
          className="module sand editor-section editor-basics"
          name="editor-section"
        >
          <summary>基础信息</summary>
          <div className="editor-section-body">
            <div className="editor-fields">
              {fields.map(([k, n]) => (
                <label key={k}>
                  {n}
                  <input
                    aria-label={"编辑" + n}
                    value={draft[k]}
                    onChange={(e) => {
                      setDraft({ ...draft, [k]: e.target.value });
                      setReview(null);
                    }}
                  />
                </label>
              ))}
            </div>
            <div className="editor-marks">
              <label>
                <input
                  type="checkbox"
                  checked={draft.locked}
                  onChange={(e) => setDraft({ ...draft, locked: e.target.checked })}
                />
                保护（游戏里不能卖掉或丢弃）
              </label>
              <label>
                <input
                  type="checkbox"
                  checked={draft.favorite}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      favorite: e.target.checked,
                      locked: e.target.checked ? true : draft.locked,
                    })
                  }
                />
                喜好项目（加入时同时保护，和游戏一致）
              </label>
            </div>
          </div>
        </details>
        <details
          className="module sand editor-section editor-effects"
          name="editor-section"
          open
        >
          <summary>主副词条</summary>
          <div className="editor-section-body">
            <div className="effect-scope">
              <fieldset aria-label="可选词条范围">
                <legend>可选词条</legend>
                {(
                  [
                    ["context", "当前周目和稀有度的绘卷能出现的词条和恩宠"],
                    ["scroll", "任意绘卷能出现的词条"],
                    ["all", "全部词条（含绘卷上不会出现的）"],
                  ] as [EffectScope, string][]
                ).map(([value, label]) => (
                  <label key={value}>
                    <input
                      type="radio"
                      name="effect-scope"
                      checked={effectScope === value}
                      onChange={() => setEffectScope(value)}
                    />
                    <span>{label}</span>
                  </label>
                ))}
              </fieldset>
              <span>
                {effectScope === "all"
                  ? "游戏里所有词条都可选，绘卷上不会自然出现的词条也能写进去。"
                  : "范围外的词条请切换到“全部词条”。"}
              </span>
            </div>
            <table className="equipment-effects scroll-effects">
              <thead>
                <tr>
                  <th>位置</th>
                  <th>词条</th>
                  <th>数值</th>
                  <th>原生范围</th>
                </tr>
              </thead>
              <tbody>
                {draft.slots.map((s, i) => {
                  const empty = s.id === String(EMPTY_EFFECT);
                  const native = slotNative(s);
                  const status = empty ? undefined : scrollValueClassification(
                    Number(s.raw), rarity, source => nativeValues(s.id, source, level),
                  );
                  return (
                    <tr key={i} className={JSON.stringify(s) === JSON.stringify(saved.slots[i]) ? "" : "is-changed"}>
                      <td>
                        {i + 1}
                        {i === 0 && <small>主词条</small>}
                      </td>
                      <td>
                        <EffectPicker
                          value={s.id}
                          candidates={candidates}
                          indexedScope={candidateIndex}
                          heldId={Number(saved.slots[i]?.id)}
                          label={effectLabel}
                          scrollEffects
                          showIds={showIds}
                          valueContext={pickerContext}
                          accessibleName={localize("词条") + " " + (i + 1)}
                          onPick={(candidate) => replaceEffect(i, candidate)}
                          placeholder="空槽"
                        />
                        {!empty && !inScope.has(s.id) && (
                          <small className="character-unnatural">不在所选范围内（已保留原有词条）</small>
                        )}
                      </td>
                      <td>
                        {empty ? null : (
                          <span className="scroll-value">
                            <input
                              aria-label={"词条数值 " + (i + 1)}
                              inputMode="numeric"
                              value={s.raw}
                              onChange={(e) => patch(i, "raw", e.target.value)}
                            />
                            {native && native.length > 1 && (
                              <select
                                aria-label={"原生数值 " + (i + 1)}
                                value={native.includes(Number(s.raw)) ? s.raw : ""}
                                onChange={(e) => patch(i, "raw", e.target.value)}
                              >
                                <option value="" disabled>
                                  原生值
                                </option>
                                {native.map((value) => (
                                  <option key={value} value={value}>
                                    {value}
                                  </option>
                                ))}
                              </select>
                            )}
                          </span>
                        )}
                      </td>
                      <td className="character-range">
                        {empty ? null : native?.length ? (
                          <>
                            {slotRange(s)}
                            {status?.kind === "inherited" && (
                              <small> · {localizeFormat("升阶保留（R{rarity}）", { rarity: status.sourceRarity })}</small>
                            )}
                            {status?.kind === "non_native" && (
                              <small className="character-unnatural"> · {localize("非原生值")}</small>
                            )}
                          </>
                        ) : (
                          <small>无可核对的范围</small>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            <details className="advanced">
              <summary>高级原始字段</summary>
              <p>
                不检查词条冲突或组合合法性。修改这些字段前，请确认它们的含义。
              </p>
              <table className="equipment-effects scroll-raw-fields">
                <thead>
                  <tr>
                    <th>位置</th>
                    <th>prefix</th>
                    <th>metadata</th>
                    <th>tail0</th>
                    <th>tail1</th>
                  </tr>
                </thead>
                <tbody>
                  {draft.slots.map((s, i) => (
                    <tr key={i}>
                      <td>{i + 1}</td>
                      {(["prefix", "metadata", "tail0", "tail1"] as const).map((k) => (
                        <td key={k}>
                          <input
                            aria-label={k + " " + (i + 1)}
                            value={s[k]}
                            onChange={(e) => patch(i, k, e.target.value)}
                          />
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </details>
          </div>
        </details>
        {desktop && current.saveEntry && <CountEditor sample={current} />}
        {/* PC 3.x has this on the forecast page, which older versions cannot open. */}
        {desktop && !pc30001 && <ScrollCompletion
          recordHex={current.saveEntry?.record_hex}
          identity={JSON.stringify([saveState?.inventory?.save_id, saveState?.inventory?.source_sha256, current.saveEntry?.slot_index])}
          draftChanged={changed}
          pending={backendBusy || !!saveState?.busy}
        />}
        <details className="module blue editor-section" name="editor-section">
          <summary>副本内容 · 临时，不进存档</summary>
          <div className="editor-section-body">
            <p className="temporary-warning">
              {custom ? localize("绘卷 ID、绘卷版本和周目都相同的绘卷会一起受影响。不写入存档，触发次数不代表出场数量。") : localize("只修改游戏内存，不保存进绘卷。停止修改后重新打开绘卷，或退出游戏即可恢复。")}
            </p>
            <div className="temporary-fields">
              {desktop && (
                <div>
                  <button
                    disabled={backendBusy || readingEncounter}
                    onClick={() => void previewDraft()}
                  >
                    按这个绘卷 ID 预览副本
                  </button>
                  <button
                    disabled={backendBusy}
                    onClick={() => void inspectTemporary()}
                  >
                    检查生效状态
                  </button>
                </div>
              )}
              {canCustomize && (
                <div className="encounter-mode" role="group" aria-label={localize("临时修改模式")}>
                  {(["standard","challenge"] as const).map(kind => (
                    <button type="button" key={kind} disabled={backendBusy || readingEncounter || (kind==="challenge" && !temporary.encounterReady)} aria-pressed={temporary.challenge.kind===kind}
                      onClick={() => setTemporary({...temporary, challenge:{...temporary.challenge,kind}})}>
                      {localize(kind==="challenge" ? "魔改挑战" : "常规调整")}
                    </button>
                  ))}
                  {readingEncounter && <span>{contentPending}</span>}
                  {!readingEncounter && !temporary.encounterReady && <span>{localize("副本预览与绘卷不匹配，请核对绘卷 ID 和周目。")}</span>}
                </div>
              )}
              {custom && (rulesEnabled || temporary.capacityEnabled) && (
                <p className="encounter-warning">{localize("特殊规则按绘卷 ID 生效，次数上限按 ID 和绘卷版本生效，可能影响其他同 ID 绘卷。")}</p>
              )}
              {custom ? (
                <EncounterComposer value={temporary.challenge} disabled={backendBusy} showIds={showIds}
                  onChange={(challenge,focusOnly) =>
                    (focusOnly ? setTemporaryRaw : setTemporary)({...temporary,challenge})}/>
              ) : (
              <fieldset>
                <legend>
                  <label>
                    <input
                      type="checkbox"
                      checked={temporary.enemyEnabled !== false}
                      onChange={(e) =>
                        setTemporary({
                          ...temporary,
                          enemyEnabled: e.target.checked,
                        })
                      }
                    />
                    修改敌人
                  </label>
                </legend>
                <label>
                  敌人组数
                  <select
                    aria-label="临时敌人组数"
                    disabled={temporary.enemyEnabled === false}
                    value={temporary.enemies.length}
                    onChange={(e) =>
                      setTemporary({
                        ...temporary,
                        enemies: Array.from(
                          { length: Number(e.target.value) },
                          (_, i) =>
                            temporary.enemies[i] ??
                            temporary.originalEnemies[i],
                        ),
                      })
                    }
                  >
                    {temporary.originalEnemies.map((_, i) => (
                      <option key={i} value={i + 1}>
                        {i + 1}
                      </option>
                    ))}
                  </select>
                </label>
                {temporary.enemies.map((key, i) => {
                  const roles = data.enemyRoles as Record<string, number>;
                  const tier = (key: number) =>
                    Math.min(4, roles[String(key)]) === 4
                      ? roles[String(key)]
                      : 0;
                  const allowed = (pool ?? data).enemies
                    .map((e) => ({
                      ...e,
                      key: e.keys.find(
                        (k) => tier(k) === tier(temporary.originalEnemies[i]),
                      ),
                    }))
                    .filter((e) => e.key !== undefined);
                  return (
                    <label key={i}>
                      敌人组 {i + 1}
                      <select
                        disabled={temporary.enemyEnabled === false}
                        aria-label={"临时修改敌人" + (i + 1)}
                        value={key}
                        onChange={(e) =>
                          setTemporary({
                            ...temporary,
                            enemies: temporary.enemies.map((v, j) =>
                              i === j ? Number(e.target.value) : v,
                            ),
                          })
                        }
                      >
                        <option value={key}>
                          {data.enemies.find((e) => e.keys.includes(key))
                            ?.name || "当前敌人"}
                        </option>
                        {allowed
                          .filter((e) => !e.keys.includes(key))
                          .map((e) => (
                            <option key={e.id} value={e.key}>
                              {e.name}
                            </option>
                          ))}
                      </select>
                    </label>
                  );
                })}
              </fieldset>
              )}
              <div className="encounter-terrain">
                <strong>{localize("保留原地形")}</strong>
                <span>{(pool ?? data).terrains.find(t => !t.aggregate && t.option_id===temporary.terrain)?.name}</span>
                <p>{localize("更换地形可能导致神社和敌人消失。")}</p>
              </div>
              <fieldset>
                <legend>
                  <label>
                    <input
                      type="checkbox"
                      checked={rulesEnabled}
                      onChange={(e) =>
                        setTemporary({
                          ...temporary,
                          ...(custom ? {challengeRules:e.target.checked} : {rulesEnabled:e.target.checked}),
                        })
                      }
                    />
                    修改特殊规则
                  </label>
                </legend>
                {temporary.rules.map((key, i) => (
                  <label key={i}>
                    规则 {i + 1}
                    <select
                      disabled={!rulesEnabled}
                      aria-label={"临时修改特殊规则" + (i + 1)}
                      value={key}
                      onChange={(e) =>
                        setTemporary({
                          ...temporary,
                          rules: temporary.rules.map((v, j) =>
                            i === j ? Number(e.target.value) : v,
                          ),
                        })
                      }
                    >
                      <option value={0}>无</option>
                      {(pool ?? data).rules.map((r) => (
                        <optgroup key={r.id} label={r.name}>
                          {r.variants.map((v) => (
                            <option key={v.key} value={v.key}>
                              {r.name}{v.label && ` · ${ruleValueLabel(v.key,v.label)}`}
                            </option>
                          ))}
                        </optgroup>
                      ))}
                    </select>
                  </label>
                ))}
              </fieldset>
              <label>
                <span>
                  <input
                    type="checkbox"
                    aria-label="可挑战次数上限"
                    checked={!!temporary.capacityEnabled}
                    onChange={(e) =>
                      setTemporary({
                        ...temporary,
                        capacityEnabled: e.target.checked,
                      })
                    }
                  />
                  可挑战次数上限
                </span>
                <input
                  type="number"
                  min="1"
                  max="7"
                  aria-label="临时修改挑战次数上限"
                  value={temporary.capacity}
                  disabled={!temporary.capacityEnabled}
                  onChange={(e) =>
                    setTemporary({
                      ...temporary,
                      capacity: e.target.valueAsNumber,
                    })
                  }
                />
              </label>
            </div>
            <button
              disabled={backendBusy}
              onClick={() =>
                desktop
                  ? void applyTemporary()
                  : setMessage("临时修改草稿已准备好；此预览暂未连接游戏。")
              }
            >
              应用临时修改
            </button>
            {desktop && (
              <button
                disabled={backendBusy}
                onClick={() => void stopTemporary()}
              >
                停止临时修改
              </button>
            )}
            <button
              disabled={backendBusy || readingEncounter}
              onClick={() => {
                setTemporary(temporaryFromSample(current));
                setMessage("已恢复原始副本草稿。已开启的临时修改需单独停止。");
              }}
            >
              恢复原始内容
            </button>
          </div>
        </details>
        <div className="editor-bottom">
          <button
            disabled={!changed}
            onClick={() => {
              setDraft(structuredClone(saved));
              if (pc30001) setMessage("");
              setReview(null);
            }}
          >
            放弃修改
          </button>
          <button
            disabled={!changed || backendBusy || !!saveState?.busy}
            onClick={() => void validate()}
          >
            核对修改
          </button>
        </div>
        {editorNotice}
      </section>
      <aside className="editor-review">
        {review?.kind === "delete" && confirmation}
        <h2><span className="step" aria-hidden="true">3</span>修改预览</h2>
        <p>绘卷 ID {draft.seed}</p>
        {custom && <>
          <ChallengeSummary value={temporary.challenge} />
          <h3>{localize("原绘卷与常规修改")}</h3>
        </>}
        <div className={"scroll rarity-" + draft.rarity}>
          <header>
            <div>
              <h2 className="scroll-title">{scrollTitle(current.saveEntry?.record_hex) ?? "百境百怪绘卷"}</h2>
            </div>
            <RarityMark rarity={Number(draft.rarity)} />
          </header>
          <div className="scroll-hero">
            <div>
              <p>等级<strong>{draft.level}</strong></p>
              <p>敌人等级<strong>{draft.recommended}</strong></p>
            </div>
          </div>
          <section>
            <h3>主副词条</h3>
            {draft.slots.map((s, i) => (
              <div className={"effect-line" + (s.id===String(EMPTY_EFFECT) ? " empty-line" : "")} key={i}>
                <span className="slot-mark">{i + 1}</span>
                <div>{s.id===String(EMPTY_EFFECT) ? <span>{s.name}</span> : <ScrollEffectLabel effect={{ id: s.id, name: s.name }} />}</div>
                {s.id!==String(EMPTY_EFFECT) && <strong title="原始数值">
                  {s.raw}
                  {slotRange(s) && <small className="value-range">范围 {slotRange(s)}</small>}
                </strong>}
              </div>
            ))}
          </section>
          <section className="editor-review-content">
            <h3>出现敌人</h3>
            {shown.enemies.length ? (
              <div className="enemy-lines">
                {shown.enemies.map((name, i) => (
                  <span key={i}>◇ {name}</span>
                ))}
              </div>
            ) : (
              <p className="editor-review-pending">{contentPending}</p>
            )}
            <h3>特殊规则</h3>
            {shown.rules.length ? (
              shown.rules.map((r, i) => (
                <p className="scroll-rule" key={i}>
                  <span title={r.name}>{r.name}</span>
                  <strong>{ruleValueLabel(r.key,r.value)}</strong>
                </p>
              ))
            ) : (
              <p className="editor-review-pending">{shown.enemies.length ? "无" : contentPending}</p>
            )}
            <p className="scroll-rule">
              <span>地形影响</span>
              <strong>
                {shown.enemies.length
                  ? data.terrains.find(
                      (t) => shown.terrainId ? t.option_id===shown.terrainId :
                        !t.aggregate &&
                        t.effect_keys.length === shown.terrainKeys.length &&
                        t.effect_keys.every((k) => shown.terrainKeys.includes(k)),
                    )?.name || "未解析"
                  : "—"}
              </strong>
            </p>
            <p className="scroll-rule">
              <span>可挑战次数上限</span>
              <strong>{pc30001 || shown.enemies.length ? shown.capacity : "—"}</strong>
            </p>
          </section>
        </div>
        <h3>本次变化</h3>
        {changes.length ? (
          <ul>
            {changes.map((c) => (
              <li key={c}>{c}</li>
            ))}
          </ul>
        ) : (
          <p>选择词条或修改基础信息，即可在这里核对。</p>
        )}
        {review?.kind !== "delete" && confirmation}
        <p className="editor-boundary">
          {desktop
            ? writeMode === "live"
              ? "左侧列表来自存档文件；实时修改要在游戏里存档后，点“重新读取”才会显示在列表里。"
              : "当前存档绘卷"
            : "示例绘卷 · 不写入游戏存档"}
        </p>
      </aside>
      <dialog
        ref={cartDialog}
        className="seed-cart-dialog"
        {...cartDialogBackdropDismiss}
      >
        <header>
          <h2>从购物车选择绘卷 ID</h2>
          <button
            aria-label="关闭绘卷 ID 选择"
            onClick={() => cartDialog.current?.close()}
          >
            ×
          </button>
        </header>
        <div className="seed-cart-list">
          {cart.map((s) => (
            <button
              key={s.rarity + ":" + s.seed}
              onClick={() => {
                setDraft({ ...draft, seed: s.seed });
                cartDialog.current?.close();
                setMessage("已选用绘卷 ID " + s.seed);
              }}
            >
              <b>绘卷 ID {s.seed}</b>
              <span>
                R{s.rarity} · {s.effects[0]?.name}
              </span>
            </button>
          ))}
        </div>
      </dialog>
    </div>
  );
  }} />;
}
