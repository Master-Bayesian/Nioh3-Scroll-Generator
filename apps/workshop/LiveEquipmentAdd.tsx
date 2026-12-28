import { sha256 } from "@noble/hashes/sha2.js";
import { bytesToHex, utf8ToBytes } from "@noble/hashes/utils.js";
import {UniversalEquipmentSearch,wantedLabel,type WantedRows} from "./UniversalEquipmentSearch";
import {groups,ownsAffix,liveAllowed,validHit,matchesPreview,type Adoption,type AffixHit,type Comparison} from "../../packages/contracts/equipment-affix";
import {pc30001} from "../tauri/pc30001-data";
import {affixQueryVersion} from "./desktop-bridge";
import {DropMode, type DropMask} from "./DropMode";
import {canEditEnhancedSkill, enhancedBonusShortTag, pc3SkillText,
  type EnhancedRulesFields, type EnhancedSkillBonusKind, type EnhancedSkillEntry, type EnhancedSkillFields} from "./enhanced-skill";
import {WeaponSkillRow, deriveWeaponSkillDraft, transitionWeaponMode} from "./WeaponSkillRow";
import {localize, localizeFormat} from "./presentation";
import { PC3_LEVEL_CAP, PC3_RANGE_LABELS, PC3_RARITY_CAP, pc3PlusCap, setBonusPlusStatus,
  type Pc3EquipmentRulesFields, type Pc3SetBonusPlusField } from "./pc3-equipment-edit";
import React, {useEffect, useMemo, useRef, useState, useSyncExternalStore} from "react";
import type {EquipmentAddition} from "../../packages/contracts/protected-responses";
import {ADD_CATALOG,ADD_SETS,ADD_TYPES,FacetFilter,MAJOR_ORDER,SET_MAJOR,matchesClass,nameLabel} from "./equipment-facets";
import {data} from "./model";
import {fillTemplateSlots,plainGameText} from "./game-text";
import {Notice} from "./Notice";
import {errorText, previousEquipmentClaim, publicError, stripErrorPrefix} from "./public-errors";
import {scrollEffectRarity} from "./scroll-effect-labels";
import {runtimeObserver, saveSession} from "./save-workspace";
import {SavePicker} from "./CartActions";
import {LiveEquipmentSeedSearch, type LiveEquipmentSearchContext} from "./LiveEquipmentSeedSearch";
import {matchesWanted,type WantedEffect} from "./equipment-seed-options";
import {
  LIVE_EQUIPMENT_ADD_STORAGE,
  LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE,
  clearSettledEquipmentAddStorage,
  inspectStoredEquipmentAdd,
  isSettledEquipmentAddResult,
  notifyEquipmentAddGuardChanged,
  observeEquipmentAddResult,
  pendingEquipmentAddition,
} from "./live-equipment-add-guard";
import "../desktop/src/operations-api";
import {ItemCard} from "./ItemCard";

type BaseAddition = EquipmentAddition["equipment_add"];
type Addition = BaseAddition & {
  comparison?:Comparison;
  enhanced_skill_unverified?: boolean;
  new_item_mark?: "present" | "absent" | "unconfirmed";
  preview: (NonNullable<BaseAddition["preview"]> & EnhancedSkillFields & Pc3SetBonusPlusField & {
    enhanced_skill_bonus_kind?: EnhancedSkillBonusKind;
  }) | null;
};
type PendingAction = "prepare" | "execute" | "status" | "recover" | "cancel" | "seed_search" | null;

function hasInsertedEquipment(addition: Addition): boolean {
  return addition.state === "verified" || addition.enhanced_skill_unverified === true ||
    (addition.state === "dispatched_unverified" && addition.new_item_mark === "unconfirmed");
}

function verifiedEquipmentText(mark: Addition["new_item_mark"]): string {
  switch (mark) {
    case "present": return "装备已加入背包并回读核对。重新打开「持有物品」，在「新道具」中查看。到神社存档后即可保存。";
    case "absent": return "装备已加入背包，当前没有「新道具」标记。请在背包中按名称查找，无需重复添加。";
    case "unconfirmed": return "装备已加入背包，但未能确认「新道具」标记。请在背包中按名称查找，不要重复添加。";
    case undefined: return "装备已加入背包并回读核对。到神社存档后即可保存。";
  }
}

const PENDING_LABEL: Record<Exclude<PendingAction, null>, string> = {
  prepare: "正在请求游戏生成预览…",
  execute: "正在将装备加入背包并回读核对…",
  cancel: "正在取消预览…",
  status: "正在读取添加状态…",
  recover: "正在恢复核对结果…",
  seed_search: "正在按词条查找匹配种子，查找完成前下方表单已锁定",
};

const STORAGE=LIVE_EQUIPMENT_ADD_STORAGE;
const UNIVERSAL_STORAGE=LIVE_EQUIPMENT_ADD_UNIVERSAL_STORAGE;
const catalog=ADD_CATALOG;
const effectNames = new Map(data.editorEffects.map(row=>[Number(row.id),row.name]));
const effectName=(id:number)=>fillTemplateSlots(plainGameText(effectNames.get(id)||`0x${id.toString(16).toUpperCase()}`),"增益效果","异常状态").replaceAll("{}","（特定对象）");
// This catalog has Chinese item names only. Keep exact game names instead of
// translating their substrings as unrelated interface terms.
const itemName=(id:number)=>{const name=catalog.find(row=>row.id===id)?.name;return name?nameLabel(plainGameText(name)):String(id);};
type WantedReview = {kind: "known"; groups: number[][]; expected?:AffixHit; scopeIds:number[] | null} | {kind: "invalid"};
const manualReview: WantedReview = {kind: "known", groups: [], scopeIds: null};

// Display metadata only. Missing or malformed scope must never affect preview authorization.
function computeScopeDigest(ids: readonly number[]): string {
  return bytesToHex(sha256(utf8ToBytes("scope-v1:" + ids.join(","))));
}

function validScope(ids: unknown): ids is number[] {
  return Array.isArray(ids) && ids.length > 0 && ids.length <= 4096 &&
    ids.every((id, i) => Number.isInteger(id) && id >= 0 && id <= 0xffff && (!i || ids[i - 1] < id));
}

function displayScope(ids: unknown, digest: unknown, groups: number[][]): number[] | null {
  if (!validScope(ids) || typeof digest !== "string" || digest !== computeScopeDigest(ids)) return null;
  const members = new Set(ids);
  return groups.every(group => group.every(id => members.has(id))) ? ids : null;
}

function storedOperation(): {operationId: string; review: WantedReview} | null {
  const value = localStorage.getItem(STORAGE);
  const universal = localStorage.getItem(UNIVERSAL_STORAGE);
  const validId = (id: unknown): id is string => typeof id === "string" && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id);
  if (!value && !universal) return null;
  let parsed: {operation_id?: unknown; wanted?: number[][];version?:number;expected?:AffixHit;scopeIds?:unknown;scopeDigest?:unknown} | null = null;
  try { parsed = JSON.parse(value ?? "null"); } catch { /* The independent UUID still owns status and cancel. */ }
  if (validId(universal) && parsed?.operation_id !== universal)
    return {operationId:universal,review:{kind:"invalid"}};
  if (!validId(parsed?.operation_id)) throw Error("INVALID_EQUIPMENT_OPERATION");
  const groups = parsed.wanted ?? [];
  const valid = parsed.wanted !== null && Array.isArray(groups) && groups.length <= 7 &&
    groups.every(ids => Array.isArray(ids) && ids.length > 0 && ids.length <= 16 &&
      ids.every(id => Number.isInteger(id) && id >= 0 && id <= 65535));
  const legacy=universal===null&&parsed.version===undefined&&parsed.expected===undefined;
  const verified=valid && parsed.version===2 && validHit(parsed.expected) && Array.isArray(parsed.wanted) &&
    matchesWanted(parsed.expected.slots, groups);
  if (!legacy && !universal) localStorage.setItem(UNIVERSAL_STORAGE,parsed.operation_id);
  return {operationId: parsed.operation_id, review: valid&&(legacy||verified) ? {kind: "known", groups,expected:parsed.expected,scopeIds:displayScope(parsed.scopeIds, parsed.scopeDigest, groups)} : {kind: "invalid"}};
}
function integer(value:string,min:number,max:number):number|null {
  if(!/^\d+$/.test(value))return null;
  const number=Number(value);return Number.isInteger(number)&&number>=min&&number<=max?number:null;
}

export {pendingEquipmentAddition};

export function LiveEquipmentAdd({onBusy,onAdded,onDraft,hasPageRefresh=false,refreshEpoch=0}:{onBusy?:(busy:boolean)=>void;onAdded?:()=>void;onDraft?:(dirty:boolean)=>void;hasPageRefresh?:boolean;refreshEpoch?:number}) {
  const [query,setQuery]=useState(""),[kind,setKind]=useState(""),[type,setType]=useState(""),[school,setSchool]=useState("");
  const [item,setItem]=useState<number|null>(null);
  const [enhancedRules, setEnhancedRules] = useState<{item: number; rarity: number; skills: EnhancedSkillEntry[]; setBonusPlusEligible?: boolean} | null>(null);
  type WeaponIntent = { kind: "seeded_auto" } | { kind: "explicit_none" } | { kind: "chosen_skill"; skill: number };
  const [weaponIntent, setWeaponIntent] = useState<WeaponIntent>({ kind: "seeded_auto" });
  const [dropMask, setDropMask] = useState<DropMask>(1);
  const [level,setLevel]=useState(pc30001 ? "200" : "180"),[plus,setPlus]=useState("20"),[rarity,setRarity]=useState("4"),[manualSeed,setManualSeed]=useState("0");
  // The checkpoint backs up the save chosen in the shared picker; with none chosen the worker picks the only save.
  const save=useSyncExternalStore(saveSession?saveSession.subscribe:()=>()=>{},saveSession?saveSession.getSnapshot:()=>null);
  const backupPath=save?.selected?.path??"";
  const [recoveryMessage,setRecoveryMessage]=useState(""),[recoveryTech,setRecoveryTech]=useState("");
  const [operation,setOperation]=useState<string|null>(null),[result,setResult]=useState<Addition|null>(null);
  const [busy,setBusy]=useState(false),[pendingAction,setPendingAction]=useState<PendingAction>(null);
  const [confirmed,setConfirmed]=useState(false),[message,setMessage]=useState(""),[messageTech,setMessageTech]=useState("");
  const [dropping,setDropping]=useState(false);
  const [adoptedRows, setAdoptedRows] = useState<WantedRows>([]);
  const [wanted, setWanted] = useState<WantedEffect[]>([]);
  const settledOperation = !!operation && isSettledEquipmentAddResult(result);
  useEffect(() => {
    onDraft?.(settledOperation ? false : (
      !!operation || !!recoveryMessage || !!item || wanted.length > 0 || manualSeed !== "0" ||
      level !== (pc30001 ? "200" : "180") || plus !== "20" || rarity !== "4"
    ));
    return () => onDraft?.(false);
  }, [onDraft,settledOperation,operation,recoveryMessage,item,wanted,manualSeed,level,plus,rarity]);
  const [wantedReview, setWantedReview] = useState<WantedReview>(manualReview);
  const reviewRows = useMemo(() => {
    if (wantedReview.kind !== "known") return [];
    return wantedReview.scopeIds?.map(id => ({id})) ?? null;
  }, [wantedReview]);
  const [selection, setSelection] = useState<{identity:string; seed:string;expected?:AffixHit}|null>(null);
  const mounted=useRef(false),running=useRef(false),current=useRef<string|null>(null);
  const statusCardRef = useRef<HTMLDivElement>(null);
  const callbacks=useRef({onBusy,onAdded});callbacks.current={onBusy,onAdded};
  const rows=useMemo(()=>catalog.filter(row=>matchesClass(row.id,row,kind,type)&&(!school||row.school===school)&&(!query||(`${row.name} ${row.id} ${row.major} ${row.type}`).toLowerCase().includes(query.toLowerCase()))),[query,kind,type,school]);
  const selectedSave = save?.selected ?? null;
  const selectedInventory = save?.inventory?.save_id === selectedSave?.save_id ? save?.inventory : null;
  const context = useMemo<LiveEquipmentSearchContext>(() => {
    const grade = integer(rarity, 0, PC3_RARITY_CAP);
    return {
      item, level: integer(level, 1, pc30001 ? PC3_LEVEL_CAP : 65535),
      plus: integer(plus, 0, pc30001 ? pc3PlusCap(grade ?? 0) : 65535), rarity: grade,
      saveId: selectedSave?.save_id ?? null, source: selectedInventory?.source_sha256 ?? null, wanted,
    };
  }, [item, level, plus, rarity, selectedSave, selectedInventory, wanted]);
  const identityFor=(c:LiveEquipmentSearchContext,mask:DropMask,intent:WeaponIntent)=>JSON.stringify([
    pc30001?3:2,c.item,c.level,c.plus,c.rarity,mask,intent,c.saveId,c.source,selectedInventory?.snapshot_id,
    (selectedInventory as {context_digest?:string}|null)?.context_digest,c.wanted.map(w=>w.ids)]);
  const identity=identityFor(context,dropMask,weaponIntent);
  const selectedSeed = selection?.identity === identity ? selection.seed : null;
  const expected=selectedSeed!==null?selection?.expected:undefined;
  useEffect(()=>{if(selection&&selection.identity!==identity)setSelection(null)},[selection,identity]);
  const seed = selectedSeed ?? manualSeed;
  function adoptAffix({query:q,hit}:Adoption, rows:WantedRows){
    const inv=saveSession?.getSnapshot().inventory;
    if(locked||!liveAllowed(q,hit)||q.target!=="live"||!catalog.some(i=>i.id===hit.item_id)||
        !ownsAffix(q,inv,affixQueryVersion()))throw Error("SOURCE_STALE");
    setAdoptedRows(rows);
    const want=groups(q).map((ids,i)=>({key:"affix-"+i,ids:[...ids],original:Object.freeze([...ids])}));
    const intent:WeaponIntent={kind:"seeded_auto"};
    const next={...context,item:hit.item_id,level:q.level,plus:q.plus,rarity:q.rarity,wanted:want};
    setWeaponIntent(intent);setDropMask(1);setItem(hit.item_id);setLevel(String(q.level));setPlus(String(q.plus));
    setRarity(String(q.rarity));setManualSeed("");setWanted(want);clearNotices();
    setSelection({identity:identityFor(next,1,intent),seed:String(hit.seed),expected:hit});
  }
  const numbers = {level: context.level, plus: context.plus, rarity: context.rarity, seed: integer(seed, 0, 65535)};
  function setNotice(rawValue: unknown, target: "main" | "recovery" = "main") {
    const raw = stripErrorPrefix(errorText(rawValue)).trim();
    const friendly = publicError(raw, "equipment");
    const tech = friendly !== raw ? raw : "";
    if (target === "main") { setMessage(friendly); setMessageTech(tech); }
    else { setRecoveryMessage(friendly); setRecoveryTech(tech); }
  }
  function clearNotices() {
    setMessage(""); setMessageTech(""); setRecoveryMessage(""); setRecoveryTech("");
  }
  function changeSeed(value: string) {
    setSelection(null);
    setManualSeed(value);
  }
  function handleQuickTier(nextRarity: 5, nextDropMask: DropMask) {
    if (rarity !== String(nextRarity)) setWeaponIntent({ kind: "seeded_auto" });
    setRarity(String(nextRarity));
    setDropMask(nextDropMask);
    setSelection(null);
  }
  const skills = enhancedRules?.item === item && enhancedRules.rarity === numbers.rarity ? enhancedRules.skills : undefined;
  const canSelectSkill = canEditEnhancedSkill({pc3: pc30001, hell: false, rarity: numbers.rarity ?? 0, enhancedSkills: skills});
  const chosenSkill = weaponIntent.kind === "chosen_skill" ? weaponIntent.skill
    : weaponIntent.kind === "explicit_none" ? 0 : undefined;
  const intentValid = chosenSkill === undefined || (canSelectSkill &&
    (chosenSkill === 0 || skills?.some(entry => entry.skill === chosenSkill)));
  const weaponDraft = deriveWeaponSkillDraft({
    hell: false,
    hellSkill: 0,
    enhancedSkill: chosenSkill ?? 0,
    pending: null,
    seededAuto: canSelectSkill && weaponIntent.kind === "seeded_auto",
    allowSeededAuto: true,
  });
  const liveHellDisabledReason = "实时添加暂不支持直接生成地狱武器，请在存档编辑器中调整或使用合法掉落";
  const liveEnhancedDisabledReason = !canSelectSkill
    ? (numbers.rarity !== 5 ? "普通近战武器达到稀有度 5 后可选择强化武技。" : "只有非地狱的稀有度 5 近战武器可携带强化武技。")
    : undefined;
  function adoptRules(rules: (EnhancedRulesFields & Pc3EquipmentRulesFields & {item_id:number; known:boolean}) | null) {
    setEnhancedRules(item !== null && rules?.item_id === item && rules.known ? {
      item, rarity: numbers.rarity ?? 4, skills: rules.enhanced_skills ?? [],
      setBonusPlusEligible: rules.set_bonus_plus_eligible === true,
    } : null);
  }
  const valid=(!expected||!!selectedInventory&&!save?.busy)&&intentValid&&item!==null&&Object.values(numbers).every(value=>value!==null);
  const locked=busy||operation!==null;
  const unverified = result?.state === "dispatched_unverified" || !!result?.enhanced_skill_unverified;
  const canDrop = unverified || result?.state === "uncertain";
  const previewMatches = wantedReview.kind === "known" && !!result?.preview && matchesWanted(result.preview.effects, wantedReview.groups) &&
    (!wantedReview.expected || (result.preview.hell!==true && result.preview.item_id===wantedReview.expected.item_id && result.preview.seed===wantedReview.expected.seed &&
      result.preview.rarity===wantedReview.expected.rarity && result.preview.level===wantedReview.expected.level && result.preview.plus===wantedReview.expected.plus &&
      matchesPreview(wantedReview.expected,result.comparison,result.operation_id,result.plan_digest)));
  const showStatusCard = !!(pendingAction || busy || operation || result || message || recoveryMessage);

  // Bring the top status & review card into view whenever a preview, error, or terminal outcome arrives.
  useEffect(() => {
    if (result || message || recoveryMessage) {
      statusCardRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  }, [result, message, recoveryMessage]);

  async function request(action:"prepare"|"execute"|"status"|"recover"|"cancel",id:string) {
    if(running.current)return;
    if(action==="execute"&&(!confirmed||result?.state!=="prepared"||!result.plan_digest||!previewMatches))return;
    running.current=true;setDropping(false);setBusy(true);setPendingAction(action);callbacks.current.onBusy?.(true);clearNotices();
    try {
      const submit=()=>action==="prepare" ? window.operations.execute({method:"runtime.equipment_add_prepare",params:{operation_id:id,item_id:item!,level:numbers.level!,plus:numbers.plus!,rarity:numbers.rarity!,seed:numbers.seed!,...(chosenSkill !== undefined ? {enhanced_skill: chosenSkill} : {}),...(backupPath.trim()?{save_path:backupPath.trim()}:{})}})
        : action==="execute" ? window.operations.execute({method:"runtime.equipment_add_execute",params:{operation_id:id,plan_digest:result!.plan_digest!,confirmed:true}})
        : window.operations.execute({method:action==="status"?"runtime.equipment_add_status":action==="recover"?"runtime.equipment_add_recover":"runtime.equipment_add_cancel",params:{operation_id:id}});
      // The shared observer handles jobs; this component owns its durable
      // equipment UUID and explicitly queries its equipment receipt on recovery.
      const reply=runtimeObserver?await runtimeObserver.run(submit):await submit();
      if(!reply||!("equipment_add" in reply)||reply.equipment_add.operation_id!==id)throw Error("EQUIPMENT_ADDITION_RESULT_EXPECTED");
      if(!mounted.current||current.current!==id)return;
      const addition: Addition = reply.equipment_add;
      observeEquipmentAddResult(addition);
      setResult(addition);setConfirmed(false);
      if(addition.error && !addition.enhanced_skill_unverified)setNotice(addition.error, "main");
      // A repeated read that changes nothing must still answer the click.
      else if((action==="status"||action==="recover")&&reply.equipment_add.state==="uncertain")setNotice("仍无法确认结果。请回到游戏菜单后再点“恢复核对”；如果游戏已重启或一直无法确认，请看背包里有没有这件装备，再点“放下此记录”。", "recovery");
      if(action==="execute"&&hasInsertedEquipment(addition))callbacks.current.onAdded?.();
    }catch(error){
      if(mounted.current&&current.current===id){
        setConfirmed(false);setResult(previous=>({...previous,operation_id:id,state:"uncertain",plan_digest:previous?.plan_digest??null,process_id:previous?.process_id??0,slot_index:previous?.slot_index??null,preview:previous?.preview??null,error:null}));
        setNotice(error, "main");
        if(action!=="status"){
          // Resolve the same UUID once by reading its receipt. Never replay a
          // prepare or execute request whose response failed.
          try{
            const inspect=()=>window.operations.execute({method:"runtime.equipment_add_status",params:{operation_id:id}});
            const checked=runtimeObserver?await runtimeObserver.run(inspect):await inspect();
            if(!checked||!("equipment_add" in checked)||checked.equipment_add.operation_id!==id)throw Error("EQUIPMENT_ADDITION_RESULT_EXPECTED");
            if(!mounted.current||current.current!==id)return;
            const addition: Addition = checked.equipment_add;
            observeEquipmentAddResult(addition);
            // The coordinator refused B because A still owns this game session.
            // Only B's matching, unregistered status can free B's input form.
            // Never recover or retire A by analogy, even when the error names it.
            if (action === "prepare" && previousEquipmentClaim(error)
                && addition.state === "rejected_before_dispatch" && isSettledEquipmentAddResult(addition)
                && addition.process_id === null && addition.plan_digest === null && addition.preview === null
                && inspectStoredEquipmentAdd().kind === "none") {
              releaseForm();
              setNotice(error);
              setRecoveryMessage("这次没有开始添加，已保留所选装备和种子。");
              return;
            }
            setResult(addition);
            if (action === "execute" && hasInsertedEquipment(addition)) {
              // The same operation's receipt supersedes the lost reply.
              // Keep its actual outcome visible without a second failure banner.
              clearNotices();
              callbacks.current.onAdded?.();
            } else if (!addition.enhanced_skill_unverified) {
              setNotice(addition.error || "已读取本次操作状态，未重新执行添加。", "recovery");
            }
          }catch(statusError){
            if(mounted.current&&current.current===id){
              const raw = stripErrorPrefix(errorText(statusError)).trim();
              setRecoveryMessage("状态核对失败：" + publicError(raw, "equipment"));
              setRecoveryTech(raw);
            }
          }
        }
      }
    }finally{
      running.current=false;if(mounted.current){setBusy(false);setPendingAction(null);}callbacks.current.onBusy?.(false);
    }
  }
  useEffect(()=>{
    mounted.current=true;
    try {const stored=storedOperation();if(stored){const id=stored.operationId;current.current=id;setOperation(id);setWantedReview(stored.review);void request("status",id);}}
    catch(error){setNotice(error, "main");}
    return ()=>{mounted.current=false;callbacks.current.onBusy?.(false);};
  },[]);
  function prepare(){
    if(!valid||locked)return;
    if(inspectStoredEquipmentAdd().kind !== "none"){
      setNotice("还有一条实时添加记录。请重新打开此页，先核对原记录。");
      return;
    }
    const id=crypto.randomUUID();
    const required=wanted.map(entry=>entry.ids);
    const ids = [...new Set([...adoptedRows.map(row => row.id), ...required.flat()])].sort((a, b) => a - b);
    const scopeIds = expected && validScope(ids) ? ids : null;
    const scopeDigest = scopeIds ? computeScopeDigest(scopeIds) : undefined;
    try {
      localStorage.setItem(STORAGE,JSON.stringify({operation_id:id,wanted:required,scopeIds,scopeDigest,...(expected?{version:2,expected}:{})}));
      if(expected) localStorage.setItem(UNIVERSAL_STORAGE,id);
      const recorded=inspectStoredEquipmentAdd();
      if(recorded.kind!=="candidate" || recorded.operationId!==id) throw Error("INVALID_EQUIPMENT_OPERATION");
      notifyEquipmentAddGuardChanged();
    }
    catch(error){
      // Nothing was submitted. Retire only our own partial marker.
      clearSettledEquipmentAddStorage(id);
      notifyEquipmentAddGuardChanged();
      setNotice(error, "main");return;
    }
    current.current=id;setOperation(id);setWantedReview({kind: "known", groups: required,expected,scopeIds});setResult(null);setConfirmed(false);void request("prepare",id);
  }
  function clear(){
    if(!operation || operation!==current.current || result?.operation_id!==operation)return;
    clearSettledEquipmentAddStorage(operation);
    notifyEquipmentAddGuardChanged();
    if(inspectStoredEquipmentAdd().kind!=="none"){
      setNotice("还有一条实时添加记录。请重新打开此页，先核对原记录。");
      return;
    }
    releaseForm();
  }
  function releaseForm(){
    current.current=null;setOperation(null);setResult(null);setWantedReview(manualReview);
    setConfirmed(false);clearNotices();setDropping(false);
  }
  function newItem(){
    if(!settledOperation||busy||running.current)return;
    clear();
  }
  /** Leave an unconfirmed record without replaying it. The worker still
   * refuses a new addition while the record owns the same game process. */
  function dropRecord(){
    if(busy||running.current||!dropping||!canDrop)return;
    clear();
  }
  const preview=result?.preview;
  const previewSkill=preview?.enhanced_skill ?? 0;
  const previewBonus=preview?.enhanced_skill_bonus_kind;
  const showPreviewSetPlus = !!preview && preview.set_bonus_plus !== undefined && (
    preview.set_bonus_plus === true
    || (preview.rarity === PC3_RARITY_CAP
      && enhancedRules?.item === preview.item_id
      && enhancedRules.rarity === preview.rarity
      && enhancedRules.setBonusPlusEligible === true)
  );
  const lockExplanation = !operation
    ? ""
    : settledOperation
      ? "当前操作已结束，下方表单已锁定。点击「准备另一件装备」即可继续选择新装备。"
      : result?.state === "prepared"
        ? "预览已生成，请在下方核对并确认加入背包，或取消本次添加。处理完成前下方表单已锁定。"
        : unverified
          ? "这件装备尚未完全核实。请核对背包，确认后再放下此记录，不要重复添加。"
          : result?.state === "uncertain"
          ? "上次操作结果尚未确认，下方表单已锁定。请先读取添加状态或恢复核对，不要重复添加。"
          : "当前有一条待处理的实时添加记录，处理完成前下方表单已锁定。";

  return <section className={"live-equipment-add" + (operation ? " has-operation" : "")}>
    <header className="live-equipment-heading">
      <h2>实时添加装备</h2>
      <p>先由游戏按种子生成预览，确认后再加入背包。难度、进度和已习得信息由当前游戏角色决定。</p>
    </header>
    <p className="equipment-notes">请先读档进入角色，关闭「持有物品」和「装备」画面，停在游戏菜单再添加。添加后到神社存档即可保存。</p>
    {showStatusCard && (
      <section className="live-equipment-status-card" ref={statusCardRef} aria-live="polite">
        {pendingAction && (
          <div className="live-equipment-progress" role="status">
            <strong>{PENDING_LABEL[pendingAction]}</strong>
            <div className="live-equipment-progress-bar" aria-hidden="true"><span /></div>
          </div>
        )}
        {operation && (
          <div className="live-equipment-lock-banner" role="status">
            <span>{lockExplanation}</span>
            {settledOperation && (
              <button type="button" data-action="new-equipment" className="primary" disabled={busy} onClick={newItem}>准备另一件装备</button>
            )}
          </div>
        )}
        <Notice text={message} technical={messageTech} subject="equipment"/>
        <Notice text={recoveryMessage} technical={recoveryTech} subject="equipment"/>
        {result&&<div className="live-equipment-state-panel" data-state={result.state}>
          {preview&&<div className="live-equipment-preview"><h3>游戏生成的装备</h3><ItemCard title={itemName(preview.item_id)} rarity={preview.rarity} facts={[["等级",preview.level],["+值",preview.plus]]}><section>{showPreviewSetPlus && preview.set_bonus_plus !== undefined &&
            <p>{setBonusPlusStatus(preview.set_bonus_plus)}</p>}{pc30001 && previewSkill > 0 && <p><span>强化武技</span> {pc3SkillText(previewSkill)} {previewBonus && enhancedBonusShortTag(previewBonus)}</p>}<h3>词条</h3><ul>{preview.effects.filter(effect=>effect.effect_id!==0xffffffff).map((effect,index)=>{const tier=scrollEffectRarity(effect.effect_id);return <li className="effect-line" key={index}><span className="affix-rarity-ink" data-affix-tier={tier?String(tier.tier):undefined}>{tier&&<span className="scroll-effect-rarity" data-color={tier.color} aria-hidden="true"/>}{effect.star?"✦ ":""}{effectName(effect.effect_id)}</span><b>{effect.value}</b></li>;})}</ul></section></ItemCard></div>}
          {result.state==="prepared"&&<>
            {wantedReview.kind==="known"&&wantedReview.groups.length>0&&<p className="equipment-notes"><span>本次要求的词条</span>：{wantedReview.groups.map(ids=>wantedLabel(ids,reviewRows,preview?.effects)).join("、")}</p>}
            {wantedReview.kind==="invalid"&&<Notice subject="equipment" text="无法核对已保存的词条条件。请取消本次添加，然后重新准备。"/>}
            {wantedReview.kind==="known"&&wantedReview.expected&&!previewMatches&&<Notice subject="equipment" text="实时预览与已选装备不一致或缺少核对信息，请取消后重新搜索。"/>}
            {wantedReview.kind==="known"&&!wantedReview.expected&&!previewMatches&&<Notice subject="equipment" text="游戏预览未包含全部所选词条，不能确认添加。请取消本次添加，核对目标存档与当前角色及进度后重新查找。"/>}
            <label className="live-equipment-confirm"><input data-action="confirm-equipment" type="checkbox" checked={confirmed} disabled={busy||!previewMatches} onChange={event=>setConfirmed(event.target.checked)}/>我已核对预览，确认添加这一件装备</label>
            <div className="live-equipment-actions">
              <button type="button" data-action="execute-equipment" className="primary" disabled={busy||!previewMatches||!confirmed||!result.plan_digest} onClick={()=>operation&&void request("execute",operation)}>{pendingAction==="execute"?"正在将装备加入背包并回读核对…":"确认加入背包"}</button>
              <button type="button" data-action="cancel-equipment" disabled={busy} onClick={()=>operation&&void request("cancel",operation)}>{pendingAction==="cancel"?"正在取消预览…":"取消本次添加"}</button>
              {operation&&<span className="live-equipment-actions-secondary">
                <button type="button" data-action="status-equipment" disabled={busy} onClick={()=>void request("status",operation)}>{pendingAction==="status"?"正在读取添加状态…":"读取添加状态"}</button>
                <button type="button" data-action="recover-equipment" disabled={busy} onClick={()=>void request("recover",operation)}>{pendingAction==="recover"?"正在恢复核对结果…":"恢复核对"}</button>
              </span>}
            </div>
          </>}
          {result.state==="uncertain"&&<p>结果尚未确认。请读取状态或恢复核对，程序不会再次执行添加。</p>}
          {result.state==="verified"&&settledOperation&&<Notice subject="equipment" tone="success" text={verifiedEquipmentText(result.new_item_mark)}/>}
          {result.enhanced_skill_unverified && <p>{localize("装备已加入背包，但强化武技未能回读确认。请在游戏中核对栏位")} {result.slot_index == null ? "—" : result.slot_index + 1}。</p>}
          {result.state==="dispatched_unverified"&&!result.enhanced_skill_unverified&&<p>
            {result.new_item_mark==="unconfirmed"
              ? localize("装备已加入背包，但未能确认「新道具」标记。请在背包中按名称查找，不要重复添加。")
              : localize("游戏已执行添加，未能逐项确认装备。请查看背包，勿重复添加。")}
          </p>}
          {result.state==="cancelled"&&<p>本次添加已取消。</p>}
          {result.state==="rejected_before_dispatch"&&<p>本次添加未执行。可重新选择装备或种子。</p>}
          {result.state==="rejected_before_insertion"&&<p>本次添加未执行写入，插入前校验未通过。已核对背包未变，可先查看本次添加状态后再重新准备。</p>}
        </div>}
        {operation&&result?.state!=="prepared"&&<div className="live-equipment-actions">
          <button type="button" data-action="status-equipment" disabled={busy} onClick={()=>void request("status",operation)}>{pendingAction==="status"?"正在读取添加状态…":"读取添加状态"}</button>
          <button type="button" data-action="recover-equipment" disabled={busy} onClick={()=>void request("recover",operation)}>{pendingAction==="recover"?"正在恢复核对结果…":"恢复核对"}</button>
          {canDrop&&!dropping&&<button type="button" data-action="drop-equipment" disabled={busy} onClick={()=>setDropping(true)}>放下此记录</button>}
        </div>}
        {operation&&dropping&&canDrop&&<div className="live-equipment-drop"><p>放下后不再核对这次添加。请先在游戏背包里确认这件装备是否已经加入（卖掉的也算加入过），不要为同一件装备重复添加。</p><div className="live-equipment-actions"><button type="button" data-action="confirm-drop-equipment" disabled={busy} onClick={dropRecord}>确认放下</button><button type="button" data-action="keep-equipment" disabled={busy} onClick={()=>setDropping(false)}>继续保留</button></div></div>}
        {operation&&<details className="equipment-notes"><summary>操作记录</summary><code>{operation}</code>
          {!!result?.process_id && <p><span>游戏进程编号</span> {result.process_id}</p>}
          {preview && <p><span>装备编号</span> {preview.item_id} · <span>种子</span> {preview.seed}</p>}
          {!settledOperation && <p>切换页面或重启工具后可继续核对此记录，无需重新添加。</p>}</details>}
      </section>
    )}
    <UniversalEquipmentSearch target="live" locked={locked} hasPageRefresh={hasPageRefresh} refreshEpoch={refreshEpoch} onAdopt={adoptAffix}>
    <div className="live-equipment-layout">
      <div className="live-equipment-picker">
        <label><span>搜索装备</span><input value={query} onChange={event=>setQuery(event.target.value)} disabled={locked}/></label>
        <fieldset className="live-equipment-filters" disabled={locked}><FacetFilter majors={[...MAJOR_ORDER,SET_MAJOR].map(value=>[value,null])} major={kind} onMajor={value=>{setKind(value);setType("");setSchool("");}} types={kind===SET_MAJOR?ADD_SETS:(ADD_TYPES.get(kind)??[]).map(value=>[value,null])} type={type} onType={setType} school={school} onSchool={kind==="防具"?setSchool:null}/></fieldset>
        <ul className="live-equipment-items">{rows.map(row=><li key={row.id}><button type="button" data-action="pick-equipment" aria-pressed={item===row.id} className={item===row.id?"active":""} disabled={locked} onClick={()=>{if(item!==row.id)setWeaponIntent({kind:"seeded_auto"});setItem(row.id);}}>{itemName(row.id)}<small>{[row.type||row.major,row.school].filter(Boolean).join(" · ")}</small></button></li>)}</ul>
      </div>
      <div className="live-equipment-form">
        <h3>{item===null?"请选择装备":itemName(item)}</h3>
        <div className="live-equipment-fields">{([["level","等级",level,setLevel],["plus","+值",plus,setPlus],["rarity","稀有度",rarity,(value: string)=>{if(value!==rarity)setWeaponIntent({kind:"seeded_auto"});setRarity(value);}],["seed","生成种子",seed,changeSeed]] as const).map(([key,label,value,setter])=><label key={key}><span>{label}</span><input data-field={key} inputMode="numeric" value={value}
          aria-invalid={pc30001 && key !== "seed" && numbers[key] === null}
          disabled={locked} onChange={event=>setter(event.target.value)}/>
          {pc30001 && key !== "seed" && <small className={numbers[key] === null ? "character-remove-note" : "equipment-notes"}>
            {PC3_RANGE_LABELS[key]}
          </small>}
        </label>)}</div>
        {pc30001 && (
          <div className="character-drop-row">
            <DropMode value={dropMask} onChange={mask=>{setDropMask(mask);setSelection(null);}} disabled={locked} />
          </div>
        )}
        {pc30001 && item !== null && (
          <WeaponSkillRow
            draft={weaponDraft}
            hellSkills={[]}
            enhancedSkills={skills ?? []}
            skillText={pc3SkillText}
            disabled={locked}
            hellDisabledReason={liveHellDisabledReason}
            enhancedDisabledReason={liveEnhancedDisabledReason}
            allowSeededAuto
            selectTestId="select-live-add-enhanced-skill"
            onModeChange={target => {
              const next = transitionWeaponMode({
                target,
                currentHell: false,
                currentHellSkill: 0,
                currentEnhancedSkill: chosenSkill ?? 0,
                hellSkills: [],
                enhancedSkills: skills ?? [],
                pc3: pc30001,
                rarity: numbers.rarity ?? 0,
                allowSeededAuto: true,
                canEnableHell: false,
              });
              if (!next) return;
              setWeaponIntent(next.mode === "normal" ? { kind: "explicit_none" } : { kind: "seeded_auto" });
            }}
            onHellSkillChange={() => {}}
            onEnhancedSkillChange={skill => setWeaponIntent(skill === null ? { kind: "seeded_auto" }
              : skill === 0 ? { kind: "explicit_none" } : { kind: "chosen_skill", skill })}
          />
        )}
        <div className="live-equipment-backup">
          {saveSession&&<fieldset className="live-equipment-save" disabled={locked}><SavePicker compact refresh={!hasPageRefresh}/></fieldset>}
          <p className="equipment-notes">添加前会备份上面选中的存档。</p>
        </div>
        <LiveEquipmentSeedSearch
          onRules={adoptRules}
          adoptedRows={adoptedRows}
          context={context}
          identity={identity}
          matched={expected?.slots}
          hydrating={!!expected}
          selectedSeed={selectedSeed}
          locked={locked||!!save?.busy}
          dropMask={dropMask}
          onDropMaskChange={mask=>{setDropMask(mask);setSelection(null);}}
          onQuickTier={handleQuickTier}
          onWanted={setWanted}
          onSelect={nextSeed=>setSelection({identity, seed:nextSeed})}
          onResetSelection={()=>setSelection(null)}
          effectName={effectName}
          onBusy={value=>{setBusy(value);callbacks.current.onBusy?.(value);}}
          onSearching={value=>setPendingAction(prev=>value?"seed_search":prev==="seed_search"?null:prev)}
        />
        <div className="live-equipment-prepare">
          <div className="live-equipment-prepare-meta">
            {selectedSeed !== null ? (
              <span className="seed-selected-badge">
                {localizeFormat("已选中种子 #{seed} — 可直接点击「生成实时预览」", {seed: selectedSeed})}
              </span>
            ) : (
              <p className="equipment-notes">种子范围为 0–65535。不同种子会得到不同词条；预览没有想要的结果时，可取消后换种子。</p>
            )}
          </div>
          <button type="button" data-action="prepare-equipment" className="primary" disabled={!valid||locked} onClick={prepare}>
            {pendingAction==="prepare" ? "正在请求游戏生成预览…" : "生成实时预览"}
          </button>
        </div>
      </div>
    </div>
    </UniversalEquipmentSearch>
  </section>;
}
