import { journeyLabel } from "./journey";
import {selectEquipment, type SelectionView} from "./equipment-reads";
import {pc30001} from "../tauri/pc30001-data";
import {DropMode, type DropMask} from "./DropMode";
import React, {useEffect, useMemo, useRef, useState} from "react";
import type {PublicOperation} from "../desktop/src/operations-api";
import type {EquipmentGraceSeeds, EquipmentSeeds} from "../../packages/contracts/protected-responses";
import {wantedLabel, type WantedRows} from "./UniversalEquipmentSearch";
import {EMPTY_EFFECT, EffectPicker, pickerLabel, pickerScope, type PickerCandidate} from "./EffectPicker";
import {excludes, seedOptions, type SeedCandidate, type WantedEffect} from "./equipment-seed-options";
import {findHigherTierHint, PickerUnlockHint, TierGuidanceStrip} from "./equipment-tier-guidance";
import {formatDisabledOptionReason, effectTierRequirement, type TierRuleSnapshot} from "./equipment-conflict-diagnostics";
import {data} from "./model";
import {Notice} from "./Notice";
import {localize, localizeFormat, useUiLocale} from "./presentation";
import {errorText, publicError, stripErrorPrefix} from "./public-errors";
import {runtimeObserver, saveObserver} from "./save-workspace";

export interface LiveEquipmentSearchContext {
  item: number | null;
  level: number | null;
  plus: number | null;
  rarity: number | null;
  saveId: string | null;
  source: string | null;
  wanted: WantedEffect[];
}

/** Search is read-only and save-scoped. Only the subsequent native preview is authoritative. */
export function LiveEquipmentSeedSearch({
  context,
  adoptedRows,
  identity,
  matched,
  hydrating=false,
  onRules,
  selectedSeed,
  locked,
  dropMask: controlledDropMask,
  onDropMaskChange,
  onQuickTier,
  onWanted,
  onSelect,
  onResetSelection,
  onBusy,
  onSearching,
  effectName,
}: {
  context: LiveEquipmentSearchContext;
  adoptedRows: WantedRows;
  identity:string;
  matched?: readonly {effect_id:number}[];
  hydrating?:boolean;
  onRules: (rules: SelectionView["rules"] | null) => void;
  selectedSeed: string | null;
  locked: boolean;
  dropMask?: DropMask;
  onDropMaskChange?: (mask: DropMask) => void;
  onQuickTier?: (rarity: 5, dropMask: DropMask) => void;
  onWanted: (wanted: WantedEffect[]) => void;
  onSelect: (seed: string) => void;
  onResetSelection: () => void;
  onBusy: (busy: boolean) => void;
  onSearching?: (searching: boolean) => void;
  effectName: (id: number) => string;
}) {
  const {item, level, plus, rarity, saveId, source, wanted} = context;
  const [internalDropMask, setInternalDropMask] = useState<DropMask>(1);
  const dropMask = controlledDropMask ?? internalDropMask;
  const modeParams = pc30001 ? {mode_mask: dropMask} : {};
  const locale = useUiLocale();
  const [rulesState, setRules] = useState<({identity: string} & SelectionView) | null>(null);
  const [message, setMessage] = useState("");
  const [messageTech, setMessageTech] = useState("");
  const [searching, setSearching] = useState(false);
  const [search, setSearch] = useState<{context:string; result: EquipmentSeeds | EquipmentGraceSeeds} | null>(null);
  const running = useRef(false), mounted = useRef(false);
  const requestEpoch = useRef(0);
  const callbacks = useRef({onBusy, onSearching, onWanted}); callbacks.current = {onBusy, onSearching, onWanted};
  const rulesIdentity = JSON.stringify([item, level, rarity, dropMask]);
  // A mode switch remounts this panel with the parent's specified-item draft.
  const previousRules = useRef(rulesIdentity);
  const rules = rulesState?.identity === rulesIdentity ? rulesState.rules : null;
  const current = useRef(identity);
  if(current.current!==identity){current.current=identity;requestEpoch.current++}

  function setError(error: unknown) {
    const raw = stripErrorPrefix(errorText(error)).trim();
    const friendly = publicError(raw, "equipment");
    setMessage(friendly);
    setMessageTech(friendly !== raw ? raw : "");
  }
  function clearError() {
    setMessage("");
    setMessageTech("");
  }

  function changeDropMask(mask: DropMask) {
    requestEpoch.current++;
    if (onDropMaskChange) onDropMaskChange(mask);
    else setInternalDropMask(mask);
    setSearch(null);
    onResetSelection();
  }

  function handleQuickTier(nextRarity: 5, nextDropMask: DropMask) {
    requestEpoch.current++;
    setSearch(null);
    onResetSelection();
    if (onQuickTier) {
      onQuickTier(nextRarity, nextDropMask);
    } else if (onDropMaskChange) {
      onDropMaskChange(nextDropMask);
    } else {
      setInternalDropMask(nextDropMask);
    }
  }

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (running.current) {
        callbacks.current.onBusy(false);
        callbacks.current.onSearching?.(false);
      }
    };
  }, []);
  useEffect(() => {
    let active = true;
    setRules(null); onRules(null); clearError();
    if(!hydrating && previousRules.current!==rulesIdentity)callbacks.current.onWanted(wanted.filter(entry => entry.original));
    previousRules.current=rulesIdentity;
    if (item !== null && level !== null && rarity !== null) {
      const params = {mode_mask:dropMask,item_id:item,level,rarity,hell:false,adding:true,familiarity:0,slots:[]};
      void selectEquipment("runtime",params,()=>active).then(async view => {
        if (!active) return;
        setRules({identity:rulesIdentity,...view});
        if (!pc30001) return;
        const details = view.slots && Array.isArray(view.rules.enhanced_skills) && typeof view.rules.set_bonus_plus_eligible === "boolean"
          ? view.rules : (await selectEquipment("save",params,()=>active)).rules;
        if (active) onRules(details);
      }).catch(error => {if (active) setError(error);});
    }
    return () => {active = false;};
  }, [rulesIdentity]);
  useEffect(() => {setSearch(null); clearError();}, [identity]);
  const skillStateRequired = rules?.affix_context?.skill_state_required === true;
  const options = useMemo(() => seedOptions(rules, rarity, effectName, "all"), [rules, rarity, effectName]);
  const searchSupported = rules?.known === true;
  const maxWanted = 7;
  const canSearch = searchSupported;
  const tierSnapshots: TierRuleSnapshot[] = rulesState?.identity === rulesIdentity ? rulesState.tiers : [];
  const scope = useMemo(() => [...options.values()].map(option => option.candidate),[options]);
  const candidates = useMemo(() => () => {
    const available: (SeedCandidate & PickerCandidate)[] = [];
    const unavailable: (SeedCandidate & PickerCandidate)[] = [];
    const seenIds = new Set<number>();
    for (const [key, option] of options.entries()) {
      seenIds.add(option.candidate.id);
      if (wanted.some(entry => entry.key === key)) {
        unavailable.push({
          ...option.candidate,
          disabledReason: formatDisabledOptionReason("duplicate", { slotNumber: wanted.findIndex(entry => entry.key === key) + 1 }),
        });
        continue;
      }
      const conflictIndex = wanted.findIndex(entry => {
        const other = options.get(entry.key);
        return !!other && excludes(option.candidate, other.candidate);
      });
      if (conflictIndex >= 0) {
        const conflictEntry = wanted[conflictIndex];
        const otherName = effectName(conflictEntry.ids[0]);
        unavailable.push({
          ...option.candidate,
          disabledReason: formatDisabledOptionReason("conflict_group", { slotNumber: conflictIndex + 1, otherName }),
        });
        continue;
      }
      available.push(option.candidate);
    }
    if (pc30001 && tierSnapshots.length > 0) {
      const seenTier = new Set<number>();
      for (const snapshot of tierSnapshots) {
        for (const id of [...(snapshot.graces ?? []), ...(snapshot.random_pool ?? []).map(entry => entry.effect_id)]) {
          if (seenIds.has(id) || seenTier.has(id)) continue;
          const req = effectTierRequirement(id, effectName(id), rarity, dropMask, tierSnapshots);
          if (!req) continue;
          seenTier.add(id);
          unavailable.push({
            id,
            disabledReason: formatDisabledOptionReason("higher_tier", {
              requiredLabel: req.requiredLabel,
              currentRarity: rarity,
              currentDropMask: dropMask,
            }),
            disabledAction: req.quickAction
              ? { label: req.quickAction.label, onClick: () => handleQuickTier(req.quickAction!.rarity, req.quickAction!.dropMask) }
              : undefined,
          });
        }
      }
    }
    return [...available, ...unavailable];
  }, [options, wanted, tierSnapshots, rarity, dropMask, effectName]);
  const currentIds = () => new Set(candidates().map(candidate => candidate.id));
  const catalogEffects = useMemo(
    () => () => (data.editorEffects as {id: string; name: string}[]).map(entry => ({id: Number(entry.id), name: effectName(Number(entry.id))})),
    [data.editorEffects, effectName],
  );
  const label = (candidate: SeedCandidate) => (candidate.star ? "✦ " : "") + effectName(candidate.id);
  function pick(candidate: {id: number}) {
    if (locked || candidate.id === EMPTY_EFFECT || wanted.length >= maxWanted) return;
    for (const [key, option] of options) {
      if (option.candidate.id === candidate.id && candidates().includes(option.candidate)) {
        onWanted([...wanted, {key, ids: option.ids}]); return;
      }
    }
  }
  async function find() {
    if (locked || running.current || !saveId || !source || item === null || level === null || plus === null || rarity === null || !canSearch) return;
    const requested = identity;
    const epoch = ++requestEpoch.current;
    const isCurrent = () => mounted.current && current.current === requested && requestEpoch.current === epoch;
    running.current = true; setSearching(true); onBusy(true); onSearching?.(true); setSearch(null); clearError();
    onResetSelection();
    try {
      // Re-read the selected save on every search; do not substitute its state for the live character's.
      const read = () => window.operations.execute({method: "save.character", params: {save_id: saveId}});
      const saved = saveObserver ? await saveObserver.run(read) : await read();
      if (!isCurrent()) return;
      if (!saved || !("save_id" in saved) || saved.save_id !== saveId || !("generation" in saved) ||
          typeof saved.source_sha256 !== "string" || !/^[0-9a-f]{64}$/i.test(saved.source_sha256)) {
        throw Error("无法读取目标存档的周目和进度，请重新读取后再查找。");
      }
      if (saved.source_sha256 !== source) {
        throw Error("目标存档已变化。请在上方点“重新读取”，再查找。");
      }
      const state = saved.generation?.difficulties.find(entry => entry.difficulty === saved.generation?.difficulty);
      if (!state) throw Error("无法读取目标存档的周目和进度，请重新读取后再查找。");
      const admittedSkills = saved.generation?.admitted_skills;
      const seedParams = {...modeParams, item_id: item, rarity, difficulty: state.difficulty, progress: state.progress, limit: 40};
      const graces = new Set(rules?.graces ?? []);
      const graceOnlyId = wanted.length === 1 && wanted[0].ids.length === 1 && graces.has(wanted[0].ids[0])
        ? wanted[0].ids[0] : undefined;
      const useGraceFallback = skillStateRequired && !Array.isArray(admittedSkills);
      if (useGraceFallback && graceOnlyId === undefined) {
        throw Error("无法从目标存档读取技能状态，当前仅支持选择单个恩宠查找，或先在神社保存后再重新读取。");
      }
      const command: PublicOperation = useGraceFallback && graceOnlyId !== undefined
        ? {method: "runtime.equipment_grace_seeds", params: {...seedParams, grace_id: graceOnlyId}}
        : {method: "runtime.equipment_seeds", params: {
            ...seedParams, level, plus, want: wanted.map(entry => entry.ids) as never,
            ...(skillStateRequired && Array.isArray(admittedSkills) ? {admitted_skills: admittedSkills} : {}),
          }};
      const submit = () => window.operations.execute(command);
      const reply = runtimeObserver ? await runtimeObserver.run(submit) : await submit();
      if (!isCurrent()) return;
      if (!reply) throw Error("EQUIPMENT_SEEDS_EXPECTED");
      if (useGraceFallback && "candidate_seeds" in reply && reply.grace_id === graceOnlyId) {
        setSearch({context: requested, result: reply});
      } else if (!useGraceFallback && "outcomes" in reply && "matches" in reply) {
        setSearch({context: requested, result: reply});
      } else {
        throw Error("EQUIPMENT_SEEDS_EXPECTED");
      }
    } catch (error) {
      if (isCurrent()) setError(error);
    } finally {
      running.current = false;
      if (mounted.current) {
        setSearching(false);
        callbacks.current.onBusy(false);
        callbacks.current.onSearching?.(false);
      }
    }
  }
  const result = search?.context === identity ? search.result : null;
  const outcomes = result && ("candidate_seeds" in result ? result.candidate_seeds.map(seed => ({
    seed, effects: [{effect_id: result.grace_id, role: "grace", star: false, value: 0}],
  })) : result.outcomes);
  return <fieldset className="live-equipment-seed-search" disabled={locked}>
    <legend>按词条查找种子</legend>
    <div className="live-equipment-seed-body">
    {pc30001 && !onDropMaskChange && <DropMode value={dropMask} disabled={locked || searching} onChange={changeDropMask} />}
    <p className="equipment-notes">搜索使用目标存档的周目和进度，不包含敌人或地区掉落加成；实际词条以游戏生成的预览为准。</p>
    {!saveId && <p className="equipment-notes">请先选择当前角色的目标存档，再按词条查找。</p>}
    {rules && !searchSupported && <p className="equipment-notes">这件物品暂不支持按词条查找，可手动填写种子后生成实时预览。</p>}
    {pc30001 && item !== null && (
      <TierGuidanceStrip rarity={rarity} dropMask={dropMask} disabled={locked || searching} onQuickTier={handleQuickTier} />
    )}
    <div className="seed-want">
      <span className="seed-want-label">想要的词条（可不选，最多 7 个）</span>
      <div className="seed-want-chips">
        {wanted.map(entry => <span key={entry.key} className="seed-chip">
          {entry.original ? wantedLabel(entry.original,adoptedRows,matched ?? outcomes?.find(row=>String(row.seed)===selectedSeed)?.effects) : pickerLabel(options.get(entry.key)?.candidate ?? {id: entry.ids[0]},label,pickerScope(scope,label,locale),false).text}
          <button type="button" aria-label="移除" onClick={() => onWanted(wanted.filter(other => other.key !== entry.key))}>×</button>
        </span>)}
        {searchSupported && wanted.length < maxWanted && (
          <EffectPicker
            value=""
            candidates={scope}
            provideCandidates={candidates}
            label={label}
            onPick={pick}
            accessibleName="点这里添加想要的词条"
            placeholder="点这里添加想要的词条"
            unlockHint={pc30001 ? (query) => {
              const hint = findHigherTierHint(query, currentIds(), rarity, dropMask, catalogEffects(),tierSnapshots);
              return hint ? <PickerUnlockHint hint={hint} disabled={locked || searching} onQuickTier={handleQuickTier} /> : null;
            } : undefined}
          />
        )}
      </div>
    </div>
    <button type="button" data-action="find-equipment-seeds" onClick={() => void find()} disabled={locked || !saveId || !source || !canSearch || plus === null}>{searching ? "查找中…" : "查找"}</button>
    <Notice text={message} technical={messageTech} subject="equipment"/>
    {result && <>
      <p className="seed-summary"><span>目标存档周目</span> {localize(journeyLabel(result.difficulty))} · <span>匹配种子数</span> {result.matches} / {result.seeds}</p>
      {result.matches === 0 && <p className="equipment-notes">{"candidate_seeds" in result ? "目标存档的生成条件下没有这个恩宠。可以换个恩宠，或在神社保存进度后重新读取存档。" : "目标存档的生成条件下没有匹配结果。可减少所选词条，或到神社保存当前进度后点“重新读取”，再查找。"}</p>}
      {outcomes && outcomes.length > 0 && (
        <div className="seed-results-box">
          <div className="seed-results-header">
            <span>{localizeFormat("匹配种子数 {matches} / {seeds}（点击下方种子卡片即可选中）", {matches: result.matches, seeds: result.seeds})}</span>
          </div>
          <ul className="seed-outcomes" role="listbox" aria-label="生成结果">
            {outcomes.map(outcome => <li key={outcome.seed}>
              <button type="button" role="option" aria-selected={selectedSeed === String(outcome.seed)} className={selectedSeed === String(outcome.seed) ? "chosen" : ""} onClick={() => onSelect(String(outcome.seed))}>
                <small className="seed-id"><span>生成种子</span> {outcome.seed}</small>
                {outcome.effects.map((effect, index) => <span key={index} className={"seed-effect" + (wanted.some(entry => entry.ids.includes(effect.effect_id)) ? " wanted" : "")}>
                  {effect.star ? "✦ " : ""}{effectName(effect.effect_id)}{effect.role === "set" || effect.role === "grace" ? null : <small> {effect.value}</small>}
                </span>)}
              </button>
            </li>)}
          </ul>
        </div>
      )}
    </>}
    </div>
  </fieldset>;
}
