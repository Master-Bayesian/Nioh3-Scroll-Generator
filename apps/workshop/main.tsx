import { scrollJourneyLabel } from "./journey";
import { AffixForecastHub } from "./AffixForecastHub";
import {resolveDefaults,settled,shouldFollow,losesFilters,type DefaultOwner} from "./scroll-defaults";
import {saveObserver} from "./save-workspace";
import {useAffixRarityColors, useAppearance, useFontScaleControl} from "./Appearance";
import { clearArchivedOperations } from "./operation-feedback";
import { calamityScroll, deepShura, installedPool, normalShura, scrollTypeLabel, selectedTerrainGroups, standardBattleScroll, terrainGroups, type Pool } from "./installed-catalog";
import { installedTitle, pc30001, pc30001Problem } from "../tauri/pc30001-data";
import { useUiLocale, setUiLocale, currentLocale, localizeFormat, localize, localizeTerrainGroup } from "./presentation";
import { ScrollCard } from "./ScrollCard";
import { ResultDeck } from "./ResultDeck";
import { previewKey, removePreviews } from "./preview-removal";
import {
  decideUpdatePrompt,
  useDialogBackdropDismiss,
} from "./use-dialog-backdrop-dismiss";
import { collectionKey, useCollections } from "./collections";
import { useFavoritePreviews } from "./favorite-preview";
import { Updates, UpdateNotice } from "./Updates";
import { StarIcon } from "./StarIcon";
import { SectionHelp } from "./SectionHelp";
import { BrandMark } from "./BrandMark";
import { SettingsSupport } from "./SettingsSupport";
import { nexusEdition } from "./edition";
import { BetaStartupNotice, shouldShowStartupBetaNotice } from "./BetaStartupNotice";
import React, {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createRoot } from "react-dom/client";
import {
  data,
  conditionKey,
  toRecordTransferCount,
  initialQuery,
  initialSample,
  matches,
  previewEffects,
  masterpieceTarget,
  queryProblem,
  enemyCanBePossessed,
  enemyCombinationProblem,
  ANY_RULE_VALUE,
  ruleFamilyKeys,
  ruleFamilyValues,
  ruleVariantLabel,
  canBePrimary,
  primaryAllowed,
  type Query,
  type Sample,
  type SelectedEffect,
} from "./model";
import "./theme-tokens.css";
import "./style.css";
import "./arc.css";
import "./search-flow.css";
import "./page-chrome.css";
import "./review-departure.css";
import { equipmentOwners, requestDeparture, useCloseReview } from "./review-departure";
import { BackupManager } from "./BackupManager";
import { Editor } from "./Editor";
import { CharacterEditor } from "./CharacterEditor";
import { PlayerEditor } from "./PlayerEditor";
import { SkillCapacity } from "./SkillCapacity";
import { RuntimeCompatibility } from "./RuntimeCompatibility";
import { VisualAddonPanel } from "./VisualAddonPanel";
import { GameInstallation, GameVersionHint } from "./GameInstallation";
import { StartupRecovery } from "./StartupRecovery";
import { useShellMenu } from "./use-shell-menu";
import type { GameInstallationInspection, TelemetryStatus } from "../desktop/src/review-api";
import {
  loadTelemetryStatus,
  resolveTelemetryGameVersion,
  resolveUpdateChannel,
  sendStartupTelemetry,
  updateTelemetryEnabled,
} from "./telemetry";
import { DesktopCartActions, SavePicker } from "./CartActions";
import { BatchReminderBanner, BatchReviewDialog } from "./LiveBatchReview";
import { FeedbackSaved, Notice } from "./Notice";
import { startupProblems, unsupportedExecutable, errorText, publicError, type ErrorNameContext } from "./public-errors";
import {
  desktop,
  searchController,
  workerQuery,
  candidateSample,
  loadDesktopCatalog,
  retainSample,
  previewSeed,
  copyText,
  formQuery,
} from "./desktop-bridge";
import { searchNativePage } from "./native-search";
import { runtimeObserver, saveSession } from "./save-workspace";
import { terminal } from "../desktop/src/search-controller";
import { searchStartParams, searchStatusText } from "./search-policy";
import { conditionsElsewhere, droppedConditions, relaxations, type Elsewhere, type Scope } from "./search-scope";
import { Disclosure, ElsewhereRows, Figures, NoResults, ScopeNotice, scopeChange } from "./SearchFlow";
import { wheelSteps } from "./wheel-steps";
import { useTopbarLayout } from "./topbar-layout";
import { isKnownIdPreview, knownIdDeepShura, knownIdPreviewState, knownIdUseBlocked, parseKnownScrollId } from "./known-id-preview";
import { resultSourceLabel, type ResultOrigin } from "./result-source";
import { useConditionDrag } from "./condition-drag";
import "./theme";
import { ScrollEffectLabel, scrollEffectJourney, scrollEffectMetadata, scrollEffectName } from "./scroll-effect-labels";
const hex = (id: string) =>
  "0x" + Number(id).toString(16).toUpperCase().padStart(4, "0");
function score(sample: Sample, mode: string) {
  const effects = previewEffects(sample).filter(
    (e) => e.role === "主词条" || e.role === "副词条",
  );
  const selected =
    mode === "primary"
      ? effects.slice(0, 1)
      : mode === "secondary"
        ? effects.slice(1)
        : effects;
  return selected.reduce((sum, e) => sum + e.roll, 0) / (selected.length || 1);
}
function collectionSearchText(sample: Sample): string {
  const terrain = data.terrains.find(
    (candidate) => sample.terrainId ? candidate.option_id===sample.terrainId :
      !candidate.aggregate &&
      candidate.effect_keys.length === sample.terrainKeys.length &&
      candidate.effect_keys.every((key) => sample.terrainKeys.includes(key)),
  )?.name;
  const type = scrollTypeLabel(sample);
  const values = [
    type?.type || "",
    type?.tier || "",
    sample.seed,
    `R${sample.rarity}`,
    sample.level || 180,
    sample.capacity,
    installedTitle(sample.record_type) || ((sample.playthrough || 3) === 3
      ? "百境百怪绘卷 · 顿悟"
      : `${sample.playthrough} 周目战绘卷`),
    ...[sample.effects, sample.masterpieceUpgrade?.finishingEffects, sample.masterpieceUpgrade?.effects,
      sample.revisionPrediction?.effects].flatMap((view) => view?.flatMap((effect) => [effect.name, effect.role]) ?? []),
    ...(sample.enemyOccurrences?.map((enemy) => enemy.name) || sample.enemies),
    ...sample.rules.flatMap((rule) => [rule.name, rule.value]),
    terrain || "",
  ];
  return values
    .flatMap((value) => {
      const source = String(value);
      return [source, localize(source)];
    })
    .join(" ")
    .toLocaleLowerCase();
}
const colors: Record<number, string> = { 3: "紫色", 4: "绿色", 5: "橙色" };
const modeOptions = [
  ["0", "必含"],
  ...Array.from({ length: 24 }, (_, i) => [String(i + 1), "任选组 " + (i + 1)]),
];
function Select({
  label,
  value,
  onChange,
  options,
  disabled = false,
  className,
}: {
  label: string;
  value: string | number;
  onChange: (v: string) => void;
  options: (string | number | string[])[];
  disabled?: boolean;
  className?: string;
}) {
  return (
    <select
      className={className}
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value)}
    >
      {options.map((o) => (
        <option
          key={Array.isArray(o) ? o[0] : o}
          value={Array.isArray(o) ? o[0] : o}
        >
          {Array.isArray(o) ? o[1] : o}
        </option>
      ))}
    </select>
  );
}
function ToggleSwitch({
  label,
  checked,
  onChange,
  disabled = false,
  compact = false,
}: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  compact?: boolean;
}) {
  return (
    <label className={`toggle-switch${compact ? " compact" : ""}`}>
      <span>{label}</span>
      <input
        type="checkbox"
        role="switch"
        aria-label={label}
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
      <i aria-hidden="true" />
    </label>
  );
}
/** The picker shows one category, or the first rows of every category. */
type CatalogTab = "全部" | "主副词条" | "恩宠" | "敌人" | "特殊规则" | "地形影响与挑战次数";
const elsewhereTab = { effects: "主副词条", enemies: "敌人", rules: "特殊规则" } as const;
/** Rows a category shows in the overview until it is expanded in place. */
const PREVIEW_ROWS = 6;
const catalogFinder: Record<CatalogTab, string> = {
  "全部": "搜词条、恩宠、敌人、规则",
  "主副词条": "搜索词条名称或 ID",
  "恩宠": "搜索恩宠",
  "敌人": "搜索全部敌人名称或 ID",
  "特殊规则": "搜索规则、部位、符咒或恩宠",
  "地形影响与挑战次数": "搜索地形",
};
const PanelContext = createContext({
  tab: "全部" as CatalogTab,
  find: "",
  opened: [] as CatalogTab[],
  toggle: (_tab: CatalogTab) => {},
});
function Panel({
  title,
  tone,
  help,
  children,
  extra,
  matches,
  hiddenRows = 0,
}: {
  title: Exclude<CatalogTab, "全部">;
  tone: string;
  help: string;
  children: React.ReactNode;
  extra?: React.ReactNode;
  /** Rows the current search text leaves; an empty category is not shown. */
  matches: number;
  /** Rows the overview leaves out until this category is expanded. */
  hiddenRows?: number;
}) {
  const section = useRef<HTMLElement>(null);
  const { tab, find, opened, toggle } = useContext(PanelContext);
  const group = ["主副词条", "恩宠"].includes(title) ? "equipment" : "dungeon";
  const all = tab === "全部";
  const expanded = tab === title || (all && (!find || matches > 0));
  const [scrolled, setScrolled] = useState(false);
  const body = useRef<HTMLDivElement>(null);
  function returnToTop() {
    body.current?.querySelectorAll(".catalog-list,.rule-tree").forEach(e => e.scrollTo({top:0}));
    body.current?.scrollTo({top:0});
    setScrolled(false);
  }
  const inlineTop = title === "恩宠";
  const expandable = all && !find && hiddenRows > 0;
  const full = opened.includes(title);
  function collapse() {
    toggle(title);
    // The rows above the button vanish, so return to this category's heading.
    requestAnimationFrame(() => section.current?.scrollIntoView({ block: "nearest" }));
  }
  return (
    <section ref={section} className={"module " + tone + (expanded ? " is-open" : "")} hidden={!expanded} data-group={group}>
      <header>
        <h2 className="panel-title">{title}</h2>
        {extra}
        {expandable && full && <button type="button" className="subtle" onClick={collapse}>收起</button>}
        {inlineTop && expanded && scrolled && <button type="button" className="back-top"
          aria-label={title+"返回顶部"} onClick={returnToTop}>↑</button>}
        <SectionHelp key={String(expanded)} title={title + "说明"}>
          {help}
        </SectionHelp>
      </header>
      <div
        className="panel-body"
        ref={body}
        hidden={!expanded}
        onScrollCapture={(e) =>
          setScrolled((e.target as HTMLElement).scrollTop > 40)
        }
      >
        {children}
        {expandable && <button type="button" className="category-toggle" aria-expanded={full}
          onClick={() => full ? collapse() : toggle(title)}>
          {full ? "收起" : localizeFormat("展开其余 {count} 项", { count: hiddenRows })}
        </button>}
      </div>
      {!inlineTop && !all && expanded && scrolled && (
        <button
          className="back-top"
          style={{
            top:
              (body.current?.getBoundingClientRect().top || 0) -
              (body.current?.parentElement?.getBoundingClientRect().top || 0) +
              3,
          }}
          aria-label={title + "返回顶部"}
          onClick={returnToTop}
        >
          ↑
        </button>
      )}
    </section>
  );
}
function SharingAdvice({samples}: {samples: Sample[]}) {
  return <>
      {samples.some(s => s.firstClearReplacement) && (
        <p className="cart-hint" data-first-clear-advice>
          添加的是尚未揭开的原卷。首通按自动换星预测，若未触发，词条和后续添画可能不同。
        </p>
      )}
      {samples.some(s => s.rarity === 5) && (
        <p className="temporary-warning" data-coop-sharing="r5">
          有玩家反馈，联机接收 R5 时可能变为 R4，恩宠和词条也可能变化。
        </p>
      )}
      {samples.some(s => s.rarity === 4 && s.revision === 2 && s.masterpieceUpgrade) && (
        <p className="cart-hint" data-coop-sharing="r4">
          添加的是 R4 未完成的杰作。请在画龙点睛前分享，由队友自行升级。预测按初始计数且不换词条计算，接收方的恩宠加成可能影响结果。
        </p>
      )}
  </>;
}

type GraceRow = {id: string; name: string; disabledReason?: string};
const graceId = (row: GraceRow) => hex(String(masterpieceTarget(row.id) ?? row.id));
const graceMatches = (row: GraceRow, find: string) =>
  [row.name,localize(row.name),graceId(row)].join(" ").toLowerCase().includes(find.toLowerCase());
type GraceDirectoryScope = "all" | "targets";

function GraceDirectory({current, rows, selected, find, showIds, onToggle, sharing, rarity, elsewhere, onSwitch, limit}: {
  current: Scope;
  elsewhere: Elsewhere<"graces">[];
  onSwitch: (choice: Elsewhere) => void;
  rarity: number;
  rows: GraceRow[];
  selected: string[];
  find: string;
  showIds: boolean;
  onToggle: (id: string) => void;
  sharing: "local" | "r5" | "r5-with-route";
  limit?: number;
}) {
  const [scope, setScope] = useState<GraceDirectoryScope>("all");
  const target = (id: string) => masterpieceTarget(id) !== undefined;
  const hasTargets = rows.some(row => target(row.id));
  const targetsOnly = hasTargets && scope === "targets";
  const explain = hasTargets && (targetsOnly || selected.some(target));
  const matching = rows.filter(row => (!targetsOnly || target(row.id)) && graceMatches(row, find));
  // What can be picked now comes first; the rest says which setting it needs.
  const visible = [...matching.filter(row => !row.disabledReason), ...matching.filter(row => row.disabledReason)]
    .slice(0, limit);
  const firstRestricted = visible.find(row => row.disabledReason)?.id;
  return <>
    {hasTargets && limit === undefined && <label className="grace-scope">
      <input type="checkbox" checked={targetsOnly} data-upgrade-only
        onChange={event => setScope(event.target.checked ? "targets" : "all")} />
      只看升级目标
    </label>}
    <div className="catalog-list grace-list" key={targetsOnly ? "targets" : "all"}>
      {sharing !== "local" && <details className="grace-hint" data-coop-sharing="r5">
        <summary>联机接收 R5 可能变为 R4</summary>
        <p>有玩家反馈，联机接收 R5 时可能变为 R4，恩宠和词条也可能变化。</p>
        {sharing === "r5-with-route" && <p data-coop-route>想分享给队友，可选新版绘卷，在 R4 恩宠中勾选“只看升级目标”。</p>}
      </details>}
      {explain && <details className="grace-hint" data-upgrade-match>
        <summary>{selected.some(id => !target(id)) ? "混选恩宠时，匹配任一项即可"
          : rarity === 4 ? "升级目标按点睛结果筛选" : "词条和评分按首通筛选"}</summary>
        {rarity === 4
          ? <p>选择升级目标时，词条、星号和评分按画龙点睛后、添画前的结果筛选。普通恩宠仍按首通筛选。</p>
          : <p>升级目标只筛恩宠。词条、星号和评分按首通结果筛选。</p>}
        {selected.some(id => !target(id)) && <p data-grace-union>普通恩宠仍已选中。普通恩宠与升级目标满足任一项即可。</p>}
      </details>}
      {visible.map(row => {
        const id = graceId(row);
        const chosen = selected.includes(row.id);
        const route = row.disabledReason ? elsewhere.find(choice => choice.item.id === row.id) : undefined;
        return <React.Fragment key={row.id}>
        {row.id === firstRestricted && <p className="elsewhere-heading">当前周目和稀有度没有的</p>}
        <div className={"catalog-row " + (chosen ? "chosen" : "")} data-grace-choice={row.id}>
          <span>
            {row.name}
            {showIds && <small>{id}</small>}
            {row.disabledReason && <small id={"grace-restriction-"+row.id} className="option-restriction">{row.disabledReason}</small>}
          </span>
          {route ? <button type="button" className="scope-switch" aria-describedby={"grace-restriction-"+row.id}
            aria-label={scopeChange(current, route.scope) + " " + localize(row.name)}
            onClick={() => onSwitch(route)}>{scopeChange(current, route.scope)}</button> :
          <button type="button" aria-label={"选择恩宠" + localize(row.name) + " " + id}
            aria-pressed={chosen} aria-disabled={!!row.disabledReason || undefined}
            aria-describedby={row.disabledReason ? "grace-restriction-"+row.id : undefined}
            onClick={() => !row.disabledReason && onToggle(row.id)}>
            {chosen ? "已选" : "＋"}
          </button>}
        </div>
        </React.Fragment>;
      })}
      {!visible.length && <p className="empty-list">
        {rows.length ? "未找到匹配的恩宠" : "当前周目／稀有度不开放恩宠筛选"}
      </p>}
    </div>
  </>;
}

function Finder({
  label,
  value,
  set,
}: {
  label: string;
  value: string;
  set: (v: string) => void;
}) {
  return (
    <div className="finder">
      <span>⌕</span>
      <input
        aria-label={label}
        placeholder={label}
        value={value}
        onChange={(e) => set(e.target.value)}
      />
      {value && (
        <button
          type="button"
          aria-label={"清空" + label}
          onClick={() => set("")}
        >
          ×
        </button>
      )}
    </div>
  );
}
function ConditionGroups<T extends { id: string; mode?: number }>({
  kind,
  items,
  children,
}: {
  kind: "effects" | "enemies" | "rules";
  items: T[];
  children: (item: T) => React.ReactNode;
}) {
  const seen = new Set<number>();
  return (
    <>
      {items.map((item) => {
        if (!item.mode)
          return (
            <React.Fragment key={conditionKey(item)}>
              {children(item)}
            </React.Fragment>
          );
        if (seen.has(item.mode)) return null;
        seen.add(item.mode);
        return (
          <div
            className={
              "condition-group " +
              (kind === "effects"
                ? "effect-group"
                : kind === "enemies"
                  ? "enemy-group"
                  : "rule-group")
            }
            data-condition-group={kind + ":" + item.mode}
            key={"group:" + item.mode}
          >
            <small>
              {kind === "effects"
                ? "词条"
                : kind === "enemies"
                  ? "敌人"
                  : "特殊规则"}{" "}
              · 任选一个{" "}
              <span>{items.filter((v) => v.mode === item.mode).length} 项</span>
            </small>
            <div className="group-items">
              {items.filter((v) => v.mode === item.mode).map(children)}
            </div>
          </div>
        );
      })}
    </>
  );
}

// Keep mounted controls and scroll anchors while the controller owns background work.
const SearchView = React.memo(function SearchView({render}: {active:boolean; render:()=>React.ReactNode}) {
  return render();
}, (_, next) => !next.active);

function transitionContext(q:Query, ng:number, rarity:number, level:number, extra=false, revision:1|2=q.revision??2):Query|undefined{
  if(pc30001){
    const calamityExtra=ng===5 && extra;
    const next=installedPool(ng,rarity,calamityExtra,revision);
    if(!next)return;
    const updated={...q,ng,level,rarity,revision,calamityExtra,record_type:undefined,
    effects:q.effects.flatMap(e=>{
      const candidate=next.effects.find(v=>v.id===e.id);
      return candidate ? [{...e,...candidate}] : [];
    }),
    graces:q.graces.filter(id=>next.graces.some(v=>v.id===id)),
    enemies:q.enemies.filter(e=>e.keys.every(k=>next.enemies.some(v=>v.keys.includes(k)))),
    rules:q.rules.filter(r=>r.keys.every(k=>next.rules.some(v=>v.keys.includes(k)))),
    terrains:q.terrains.filter(id=>next.terrains.some(t=>t.option_id===id))};
    return primaryAllowed(updated) ? updated : {...updated,unrestricted:true};

  }
  const c = data.contexts[`${ng}-${rarity}` as keyof typeof data.contexts];
  if(!c)return;
  const kept = q.effects
    .filter((e) => c.effects.some((v) => v.id === e.id))
    .map((e) => (ng <= 3 ? e : { ...e, roll: 0 }));
  return {
    ...q,
    level,
    ng,
    rarity,
    effects: kept,
    graces: q.graces.filter((id) => c.graces.some((e) => e.id === id)),
    enemyVariant: ng === 3 ? q.enemyVariant : "solo",
    enemies:
      ng === 3
        ? q.enemies
        : q.enemies.map((enemy) => ({
            ...enemy,
            state: "any",
            availability: "any",
          })),
  } satisfies Query;

}
function elsewhereName(choice: Elsewhere): string {
  return choice.kind === "effects" ? scrollEffectName(choice.item) : localize(choice.name);
}
/** Adds a condition from another scope to a query that already uses that scope. */
function withCondition(q: Query, choice: Elsewhere): Query | undefined {
  switch (choice.kind) {
    case "effects": {
      if (q.effects.length >= 24) return undefined;
      const effect = choice.item as Pool["effects"][number];
      const next = { ...q, effects: [...q.effects, { ...effect, choiceId: crypto.randomUUID(), mode: 0, roll: 0, cross: false }] };
      return primaryAllowed(next) ? next : { ...next, unrestricted: true };
    }
    case "graces":
      return { ...q, graces: [...q.graces, choice.item.id] };
    case "enemies":
      return { ...q, enemies: [...q.enemies, { ...(choice.item as Pool["enemies"][number]), mode: 0, state: "any", availability: "any" }] };
    case "rules": {
      const rule = choice.item as Pool["rules"][number];
      return { ...q, rules: [...q.rules, { id: rule.id, name: rule.name, keys: rule.keys, variant: "任意变体" }] };
    }
  }
}
const noStore=()=>()=>{};
const emptyStore=()=>null;
function FollowSave({apply,locked}:{apply:(force:boolean)=>void;locked:boolean}){
  const state=React.useSyncExternalStore(saveSession?.subscribe??noStore,saveSession?.getSnapshot??emptyStore,emptyStore);
  const observer=React.useSyncExternalStore(saveObserver?.subscribe??noStore,saveObserver?.getSnapshot??emptyStore,emptyStore);
  useEffect(()=>{
    if(!locked && state===saveSession?.getSnapshot() && (!observer || ["idle","completed","failed"].includes(observer.phase)))apply(false);
  },[apply,locked,state,observer]);
  return null;
}
function RetainedReview({onReturn}: {onReturn: () => void}) {
  const state = React.useSyncExternalStore(saveSession?.subscribe ?? noStore, saveSession?.getSnapshot ?? emptyStore, emptyStore);
  if (state?.planOwner !== "scroll") return null;
  return <aside className="version-mismatch-banner" role="status">
    <span className="version-mismatch-text">请先完成或取消正在核对的修改。</span>
    <button type="button" onClick={onReturn}>返回绘卷编辑核对修改</button>
  </aside>;
}

function App() {
  useCloseReview();
  const owner=useRef<DefaultOwner>({kind:"waiting"});
  const explicitDestination=useRef(false);
  const [offerFollow,setOfferFollow]=useState(false);
  function manual(){owner.current={kind:"manual"};setOfferFollow(false)}
  const [jadeStartMode, setJadeStartMode] = useState<"live" | "save">("save");
  const [playerStart, setPlayerStart] = useState<"prestige" | "shura_jade">("prestige");
  const [playerBusy, setPlayerBusy] = useState(false);
  const locale = useUiLocale();
  useEffect(()=>{document.documentElement.lang=locale;document.title=localize('独脚踏鞴工作室');if(desktop)void window.preferences.setLocale(locale).catch(error=>window.review.log(String(error)))},[locale]);
  const [feedbackState, setFeedbackState] = useState<"" | "busy" | "saved">("");
  const [resetState, setResetState] = useState<"" | "confirm" | "busy">("");
  const [resetError, setResetError] = useState("");
  const [q, setQ] = useState<Query>(initialQuery),
    [submitted, setSubmitted] = useState<Query>(initialQuery),
    [results, setResults] = useState<Sample[]>(
      desktop ? [] : data.samples.filter((s) => s.rarity === 4).slice(0, 3),
    ),
    [index, setIndex] = useState(0);
  const [find, setFind] = useState(""),
    [catalogTab, setCatalogTab] = useState<CatalogTab>("全部"),
    [openedCategories, setOpenedCategories] = useState<CatalogTab[]>([]),
    [tier, setTier] = useState("全部"),
    [favoriteFind, setFavoriteFind] = useState("");
  const accentChoices = useAppearance("accent");
  const styleChoices = useAppearance("style");
  const fontScaleControl = useFontScaleControl();
  const [affixRarityColors, setAffixRarityColors] = useAffixRarityColors();
  const [auxiliaryBusy, setAuxiliaryBusy] = useState(false);
  const [showIds, setShowIds] = useState(false),
    [modal, setModal] = useState(""),
    [status, setStatus] = useState("请选择筛选条件。"),
    [busy, setBusy] = useState(false),
    [scanned, setScanned] = useState(0),
    [direct, setDirect] = useState(""),
    [comparison, setComparison] = useState<string[]>([]),
    [expandedRule, setExpandedRule] = useState("");
  const [offset, setOffset] = useState(0);
  const [previewPicked, setPreviewPicked] = useState<string[]>([]);
  const archiveBusy = useRef(false);
  const [history, setHistory] = useState<
    { id: string; time: string; query: Query; samples: Sample[] }[]
  >([]);
  const historyRef = useRef(history);
  historyRef.current = history;
  async function archiveResults() {
    if (!results.length) return;
    const id = results
      .map((s) => s.backend?.candidateId || s.seed + ":" + s.rarity)
      .join(",");
    if (historyRef.current.some((p) => p.id === id)) return;
    const samples: Sample[] = [];
    for (const sample of results)
      samples.push(desktop ? await retainSample(sample) : sample);
    const next = [
      {
        id,
        time: new Date().toLocaleTimeString(),
        query: structuredClone(submitted),
        samples,
      },
      ...historyRef.current,
    ].slice(0, 3);

    historyRef.current = next;
    setHistory(next);
  }

  const [connected, setConnected] = useState(!desktop),
    [allowCpu, setAllowCpu] = useState(false),
    [resumeAvailable, setResumeAvailable] = useState(false);
  const [starFilterSupported, setStarFilterSupported] = useState(false);
  const pendingQuery = useRef<Query | null>(null);
  const [cache, setCache] = useState<{ id: string; key: string } | null>(null);
  const cacheKey = () =>
    JSON.stringify([
      q.ng,
      q.rarity,
      saveSession?.getSnapshot().inventory?.snapshot_id,
    ]);
  async function useMeasuredCache(capture = false) {
    const inventory = saveSession?.getSnapshot().inventory;
    if (!inventory) {
      setStatus("请先选择并读取存档。");
      return;
    }
    if (capture && !nativeConfirmed) {
      setStatus("请先确认游戏已停在标题界面。");
      return;
    }
    setAuxiliaryBusy(true);
    setBusy(true);
    nativeBusy.current = true;
    try {
      const params = {
        save_id: inventory.save_id,
        snapshot_id: inventory.snapshot_id,
        playthrough: q.ng,
        rarity: q.rarity as 4 | 5,
      };
      if (capture) {
        const level = await window.nioh.resolveRecommendedLevel(q.recommended);
        await runtimeObserver!.run(() =>
          window.operations.captureGrace({
            ...params,
            level: q.level,
            recommended_level: level.selected_internal_level!,
            title_screen_confirmed: true,
          }),
        );
      }
      const bound = await window.operations.bindCachedSearch(params);
      setCache({ id: bound.cache_id, key: cacheKey() });
      setStatus("已载入当前存档的读取结果，可离线搜索。");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setAuxiliaryBusy(false);
      setBusy(false);
      nativeBusy.current = false;
    }
  }
  const nativeBusy = useRef(false),
    nativeCursor = useRef(0),
    nativeTrial = useRef(0);
  const [nativeConfirmed, setNativeConfirmed] = useState(false);
  useEffect(() => setNativeConfirmed(false), [q.ng]);
  const observedJob = useRef("");
  // Every update of a running search lists all its cards again; removed ones stay out.
  const removedPreviews = useRef(new Set<string>());
  const sorting = useRef("primary");
  const searchVisible = useRef(true);
  const resumeResults = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (!searchController || pc30001Problem) return;
    const controller = searchController;
    let disposed = false;
    const update = () => {
      const state = controller.getSnapshot();
      if (disposed) return;
      if (nativeBusy.current) return;
      setConnected(!!state.handshake);
      setStarFilterSupported(pc30001 && state.handshake?.capabilities.star_effect_filter === true);
      setBusy(state.busy || !!(state.job && !terminal(state.job)));
      if (state.error) {
        setStatus(state.error);
        return;
      }
      if (!state.job) {
        setStatus(
          state.busy ? "正在准备搜索…" : state.handshake ? "请选择筛选条件。" : "正在启动…",
        );
        return;
      }
      const job = state.job;
      const submittedForm =
        pendingQuery.current ||
        (state.submitted ? formQuery(state.submitted) : initialQuery());
      if (observedJob.current !== job.job_id) {
        observedJob.current = job.job_id;
        removedPreviews.current.clear();
        setSubmitted(submittedForm);
        setIndex(0);
        if (!pendingQuery.current) { owner.current={kind:"restored"};setOfferFollow(false);setQ(submittedForm); }
      }
      setResumeAvailable(!!job.resume_token);
      setStatus(searchStatusText(job));
      if (!searchVisible.current) { resumeResults.current = update; return; }
      const next = job.candidates
        .map((c) =>
          candidateSample(
            c,
            state.submitted?.query.level || 180,
            job.job_id,
            undefined,
            submittedForm.enemyVariant,
          ),
        )
        .filter((s) => !removedPreviews.current.has(previewKey(s)))
        .sort(
          (a, b) => score(b, sorting.current) - score(a, sorting.current),
        );
      setResults(next);
      setResultOrigin(next.length || !job.candidates.length ? "search" : "none");
      const viewed = next.findIndex(
        (s) => previewKey(s) === viewedSeed.current,
      );
      if (viewed >= 0) setIndex(viewed);
    };
    let frame = 0;
    const unsubscribe = controller.subscribe(() => {
      const {job,error} = controller.getSnapshot();
      if (!job || terminal(job) || error) {
        cancelAnimationFrame(frame); frame = 0; update();
      } else if (!frame) frame = requestAnimationFrame(() => { frame = 0; update(); });
    });
    void Promise.all([3, 4, 5].map(rarity=>loadDesktopCatalog(rarity)))
      .then(() => controller.connect())
      .catch((e) => setStatus(String(e)));
    return () => {
      disposed = true;
      cancelAnimationFrame(frame);
      unsubscribe();
      controller.dispose();
    };
  }, []);
  const [expandedCart, setExpandedCart] = useState(false),
    [installMode, setInstallMode] = useState("live");
  const selectionLeave = useRef<ReturnType<typeof setTimeout> | null>(null);
  const { cart, favorites, cartPending, addCart, removeCart, toggleFavorite } =
    useCollections(setStatus);
  const [directAdd, setDirectAdd] = useState<{
    sample: Sample;
    mode: string;
    query: Query;
  } | null>(null);
  const [retainingCurrent, setRetainingCurrent] = useState(false);
  const ownedReferences = useRef(new Set<string>());
  useEffect(() => {
    const next = new Set(
      [
        ...cart,
        ...favorites,
        ...results,
        ...(directAdd ? [directAdd.sample] : []),
        ...history.flatMap((p) => p.samples),
      ].flatMap((s) => (s.backend?.referenceId ? [s.backend.referenceId] : [])),
    );
    if (desktop)
      for (const ref of ownedReferences.current)
        if (!next.has(ref))
          void window.review.release(ref).catch((e) => setStatus(String(e)));
    ownedReferences.current = next;
  }, [cart, favorites, results, history, directAdd]);
  const favoriteButton = (sample: Sample) => (
    <button
      className="favorite-button"
      aria-label={
        favorites.some((s) => collectionKey(s) === collectionKey(sample))
          ? "取消收藏"
          : "收藏绘卷"
      }
      aria-pressed={favorites.some(
        (s) => collectionKey(s) === collectionKey(sample),
      )}
      onClick={() => void toggleFavorite(sample)}
    >
      <StarIcon filled={favorites.some((s) => collectionKey(s) === collectionKey(sample))} />
    </button>
  );
  const conditionDrag = useConditionDrag(q, setQ);
  const [cartSelected, setCartSelected] = useState<string[]>([]);
  const [addedKeys, setAddedKeys] = useState<string[]>([]);
  function recordAdded(keys: string[]) {
    setAddedKeys((old) => [...new Set([...old, ...keys])]);
    setCartSelected((old) => old.filter((key) => !keys.includes(key)));
  }
  const cartKey = collectionKey;
  const [reviewedKeys,setReviewedKeys] = useState<string[]>([]);
  function recordReviewed(keys:string[]) {
    setReviewedKeys(old=>[...new Set([...old,...keys])]);
    setCartSelected(old=>old.filter(key=>!keys.includes(key)));
  }
  function remaining(keys:string[]) {
    setCartSelected(cart.map(cartKey).filter(key=>keys.includes(key)));
    open("购物车");
  }

  const [matchedCount, setMatchedCount] = useState(0);
  const shellMenu = useShellMenu(resetState === "busy");
  const { popup } = shellMenu;
  const resultBrowser = useRef<HTMLDivElement>(null);
  const resultDetail = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const area = resultBrowser.current;
    if (!area) return;
    const stepsOf = wheelSteps();
    const wheel = (e: Event) => {
      const event = e as WheelEvent;
      // The wheel turns the cards. Only a card taller than its frame is read first.
      const detail = (event.target as HTMLElement).closest(".result-detail");
      const sideways = Math.abs(event.deltaX) > Math.abs(event.deltaY);
      if (!results.length || (!sideways && detail && detail.scrollHeight > detail.clientHeight + 1)) return;
      event.preventDefault();
      const steps = stepsOf(sideways ? event.deltaX : event.deltaY, event.timeStamp);
      if (steps) setIndex((i) => Math.max(0, Math.min(results.length - 1, i + steps)));
    };
    area.addEventListener("wheel", wheel, { passive: false });
    return () => area.removeEventListener("wheel", wheel);
  }, [results.length]);
  useEffect(() => {
    resultDetail.current?.scrollTo({ top: 0 });
  }, [index, results.length]);

  function removeResults(samples: Sample[]) {
    const removed = new Set(samples.map(previewKey));
    removed.forEach((key) => removedPreviews.current.add(key));
    const next = removePreviews(results, index, removed);
    setResults(next.results);
    setIndex(next.index);
    // Cards the player removed are not a search without results.
    if (!next.results.length) setResultOrigin("none");
  }
  function stepResult(delta: number) {
    setIndex((i) => Math.max(0, Math.min(results.length - 1, i + delta)));
  }
  const [legacyProfileHint, setLegacyProfileHint] = useState(false);
  const [page, showPage] = useState(pc30001Problem ? "editor" : "search"),
    [sortMode, setSortMode] = useState("primary");
  const searching = page === "search";
  useLayoutEffect(() => {
    searchVisible.current = searching;
    if (searching && resumeResults.current) {
      const resume = resumeResults.current;
      resumeResults.current = null;
      resume();
    }
  },[searching]);
  useEffect(() => {
    setFeedbackState("");
    if (!popup) {
      setResetState(state => state === "busy" ? state : "");
      setResetError("");
    }
  }, [popup]);
  const [appVersion, setAppVersion] = useState("");
  const [betaNoticeOpen, setBetaNoticeOpen] = useState(false);
  const betaNoticeShown = useRef(false);
  const betaNoticeOpenRef = useRef(false);
  const pendingBetaNotice = useRef(false);
  const pendingFlushFrame = useRef<number | null>(null);
  const modalObserver = useRef<MutationObserver | null>(null);
  const modalCloseListener = useRef<((event: Event) => void) | null>(null);
  function setBetaNoticeVisibility(next: boolean) {
    betaNoticeOpenRef.current = next;
    setBetaNoticeOpen(next);
  }
  const [installInfo, setInstallInfo] = useState<GameInstallationInspection | null>(null);
  const startup = startupProblems(pc30001Problem, installInfo?.compatibility.version_mismatch ??
    installInfo?.compatibility.status === "mismatch", localizeFormat);
  const [telemetryStatus, setTelemetryStatus] = useState<TelemetryStatus | null>(null);
  const telemetrySent = useRef(false);
  useEffect(() => {
    if (!desktop) return;
    let live = true;
    void window.support
      .diagnostics()
      .then((report) => {
        if (live) setAppVersion(report.version);
      })
      .catch(() => {});
    if (window.review?.telemetry) {
      void loadTelemetryStatus(window.review.telemetry).then((status) => {
        if (live && status) setTelemetryStatus(status);
      });
    }
    void window.review
      .gameInstallation("inspect")
      .then((info) => {
        if (!live) return;
        if (info) {
          setInstallInfo(info);
          if (info.compatibility.status === "mismatch") setInstallMode("save");
        }
        if (!telemetrySent.current && window.review?.telemetry) {
          telemetrySent.current = true;
          void sendStartupTelemetry(window.review.telemetry, {
            channel: resolveUpdateChannel(),
            locale: currentLocale(),
            game_version: resolveTelemetryGameVersion(info),
          });
        }
      })
      .catch(() => {
        if (!live || telemetrySent.current || !window.review?.telemetry) return;
        telemetrySent.current = true;
        void sendStartupTelemetry(window.review.telemetry, {
          channel: resolveUpdateChannel(),
          locale: currentLocale(),
          game_version: "unknown",
        });
      });
    return () => {
      live = false;
    };
  }, []);
  const logs = useRef<string[]>([]);
  useEffect(() => {
    logs.current = [
      ...logs.current,
      new Date().toISOString() + " " + status.slice(0, 2000),
    ].slice(-500);
  }, [status]);
  function sortResults(mode: string) {
    sorting.current = mode;
    const seed = results[index]?.seed;
    const ordered = [...results].sort(
      (a, b) => score(b, mode) - score(a, mode),
    );
    setSortMode(mode);
    setResults(ordered);
    setIndex(
      Math.max(
        0,
        ordered.findIndex((s) => s.seed === seed),
      ),
    );
  }
  const [ruleDrafts, setRuleDrafts] = useState<Record<string, string>>({});
  const qqUrl = nexusEdition ? "" :
    "https://qm.qq.com/cgi-bin/qm/qr?k=0qS7eJtELBBcN8_ne4B7qG-c63Ze6pIo&jump_from=webapi&authKey=OMNXRYe8Ns3exbv9xiDr6HOQca3C/F+f5dVguJS7d2NFCf5URf308buzPfPXaf2G";
  const [toast, setToast] = useState("");
  function openBackupFolder() {
    setToast("");
    void window.review.openBackupFolder().catch(() =>
      setToast(localize("无法打开备份目录，请检查数据目录是否可用。")));
  }
  const [optimizerRequest, setOptimizerRequest] = useState(0);
  function openOptimizer() {
    if (page === "equipment") setOptimizerRequest(n => n + 1);
    else setPage("equipment", () => setOptimizerRequest(n => n + 1));
  }
  function setPage(next: string, arrive: () => void = () => setOptimizerRequest(0)) {
    if (next === page) return;
    // The scroll editor stays mounted. Its review can be resumed in place.
    const leave = () => { showPage(next); arrive(); };
    if (page === "equipment") requestDeparture(equipmentOwners, leave, setToast);
    else if (page === "backups") requestDeparture(["backups"], leave, setToast);
    else if (page === "player") requestDeparture(["jade"], leave, setToast);
    else leave();
  }
  // One shared highlight glides between the navigation buttons: it follows
  // the pointer and settles back on the current page.
  const navRef = useRef<HTMLElement>(null);
  const [glide, setGlide] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  function placeGlide(target?: Element | null) {
    const button = (target ??
      navRef.current?.querySelector("button.active")) as HTMLElement | null;
    const next = button ? { x: button.offsetLeft, y: button.offsetTop, w: button.offsetWidth, h: button.offsetHeight } : null;
    setGlide(old => old?.x === next?.x && old?.y === next?.y && old?.w === next?.w && old?.h === next?.h ? old : next);
  }
  useLayoutEffect(() => {
    placeGlide();
    const settle = () => placeGlide(navRef.current?.querySelector("button:hover:not(:disabled)"));
    const observer = new ResizeObserver(settle);
    if (navRef.current) observer.observe(navRef.current);
    navRef.current?.querySelectorAll("button").forEach(button => observer.observe(button));
    window.addEventListener("resize", settle);
    void document.fonts?.ready.then(settle);
    return () => { observer.disconnect(); window.removeEventListener("resize", settle); };
  }, [page, locale, favorites.length]);
  async function joinGroup() {
    try {
      await copyText(data.qq);
      setToast("群号已复制，若未自动跳转，可在 QQ 中手动加群。");
    } catch {
      setToast("请在 QQ 中搜索群号 " + data.qq + " 加入。");
    }
  }
  const [resultOrigin, setResultOrigin] = useState<ResultOrigin>(desktop ? "none" : "sample");
  const resultSource = resultSourceLabel(resultOrigin);
  const selected = results[index];
  const draftDepth = knownIdDeepShura(q.ng, q.calamityExtra, parseKnownScrollId(direct));
  const draftType = pc30001 ? scrollTypeLabel({ ng: q.ng, calamityExtra: draftDepth }) : undefined;
  // Keep the editable search settings separate from the depth resolved by the worker.
  const submittedDepth = isKnownIdPreview(resultOrigin)
    ? selected?.calamity_extra ?? submitted.calamityExtra : submitted.calamityExtra;
  const submittedType = pc30001 ? scrollTypeLabel({ ng: submitted.ng, calamityExtra: submittedDepth }) : undefined;
  const dialog = useRef<HTMLDialogElement>(null),
    pendingUpdatePrompt = useRef(false),
    cancel = useRef(false),
    generation = useRef(0);
  const dialogBackdropDismiss = useDialogBackdropDismiss();
  const pool = pc30001 && installedPool(q.ng,q.rarity,q.calamityExtra,q.revision);
  const showSharingAdvice = !!pc30001 && installInfo?.file_version === "3.1.1.0" &&
    !installInfo.restart_required && installInfo.compatibility.status === "known" &&
    !installInfo.compatibility.version_mismatch;
  const r4Targets = showSharingAdvice && q.rarity === 5 &&
    installedPool(q.ng,4,q.calamityExtra,2)?.graceRoster.some(row => masterpieceTarget(row.id) !== undefined);
  const catalog = pool || data;
  const exactTerrainGroups = useMemo(() => searching && pool ? terrainGroups(pool.terrains) : [], [searching,pool,locale]);
  const terrainChips = pool
    ? selectedTerrainGroups(exactTerrainGroups, q.terrains)
    : q.terrains.map(id => ({
        name: catalog.terrains.find(terrain => terrain.option_id === id)?.name ?? id,
        ids: [id],
        partial: false,
      }));
  const familyValueLabel=(category:string,value:string)=>{
    const [key]=ruleFamilyKeys(category,value,catalog.rules);
    return ruleVariantLabel(key,value);
  };
  const context = pool ||
    data.contexts[`${q.ng}-${q.rarity}` as keyof typeof data.contexts];
  const errorNameContext = useMemo<ErrorNameContext>(
    () => ({
      effectName: (num) => {
        const id = String(num);
        return (
          context.effects.find((effect) => effect.id === id)?.name ??
          context.graces.find((grace) => grace.id === id)?.name
        );
      },
      ruleName: (key) => {
        for (const family of catalog.rules) {
          if (family.variants.some((v) => String(v.key) === String(key))) {
            return family.name;
          }
        }
        return undefined;
      },
    }),
    [context, catalog],
  );
  const effectMetadata = useMemo(() => searching ? scrollEffectMetadata(context.effects, showIds) : new Map<number,string>(), [searching,context.effects,showIds,locale]);
  const submittedContext = (pc30001 && installedPool(submitted.ng,submitted.rarity,submittedDepth,submitted.revision)) ||
    data.contexts[`${submitted.ng}-${submitted.rarity}` as keyof typeof data.contexts];
  const resultMetadata = useMemo(() => searching && submittedContext && submittedContext !== context
    ? scrollEffectMetadata(submittedContext.effects,showIds) : effectMetadata,[searching,submittedContext,context,effectMetadata,showIds,locale]);
  const change = <K extends keyof Query>(key: K, value: Query[K]) => {
    if(["ng","rarity","level","revision","calamityExtra"].includes(key))manual();
    if(!primaryAllowed({...q,[key]:value})) {
      setStatus('该词条只能在第 2 槽自然生成');
      return;
    }
    setQ(prev => ({...prev,[key]:value}));
  };
  function removeEffects(match: (effect:SelectedEffect)=>boolean) {
    const effects=q.effects.filter(effect=>!match(effect));
    const remaining={...q,effects};
    if(!primaryAllowed(remaining)) {
      const firstRestricted=effects.findIndex(effect=>!canBePrimary(effect));
      if(firstRestricted===0)remaining.unrestricted=true;
      else remaining.primaryCount=firstRestricted;
    }
    setQ(remaining);
  }
  const wanted = useMemo(() => new Set([
    ...submitted.effects.map((effect) => String(effect.id)),
    ...submitted.graces.map((id) => String(masterpieceTarget(id) ?? id)),
  ]), [submitted]);
  const dirty = JSON.stringify(q) !== JSON.stringify(submitted);
  const knownPreview = knownIdPreviewState({ origin: resultOrigin, input: direct,
    candidateSeed: selected?.seed, displayed: submitted, current: q, pending: busy });
  const knownPreviewBlocked = knownIdUseBlocked(knownPreview);
  // Results arrive while a search runs and are re-sorted each time; the scroll
  // being viewed keeps its place instead of being swapped out underneath.
  const viewedSeed = useRef<string | null>(null);
  viewedSeed.current = selected ? previewKey(selected) : null;
  const patchEffect = (i: number, p: Partial<SelectedEffect>) =>
    change(
      "effects",
      q.effects.map((e, j) => (i === j ? { ...e, ...p } : e)),
    );
  function hasBlockingDialog(): boolean {
    if (dialog.current?.open || betaNoticeOpenRef.current) return true;
    return Boolean(document.querySelector("dialog[open]"));
  }
  function stopModalWatch() {
    if (modalObserver.current) {
      modalObserver.current.disconnect();
      modalObserver.current = null;
    }
    if (modalCloseListener.current) {
      document.removeEventListener("close", modalCloseListener.current, true);
      modalCloseListener.current = null;
    }
  }
  function cancelScheduledFlush() {
    if (pendingFlushFrame.current !== null) {
      cancelAnimationFrame(pendingFlushFrame.current);
      pendingFlushFrame.current = null;
    }
  }
  function ensureModalWatch() {
    if (!pendingBetaNotice.current && !pendingUpdatePrompt.current) {
      stopModalWatch();
      return;
    }
    if (!modalCloseListener.current) {
      const onAnyDialogClose = (event: Event) => {
        if (event.target instanceof HTMLDialogElement) {
          scheduleFlushPendingDialogs();
        }
      };
      modalCloseListener.current = onAnyDialogClose;
      document.addEventListener("close", onAnyDialogClose, true);
    }
    if (
      !modalObserver.current &&
      typeof MutationObserver !== "undefined" &&
      document.body
    ) {
      const observer = new MutationObserver((records) => {
        const relevant = records.some((record) =>
          record.type === "attributes"
            ? record.target instanceof HTMLDialogElement
            : record.removedNodes.length > 0,
        );
        if (relevant) scheduleFlushPendingDialogs();
      });
      observer.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["open"],
      });
      modalObserver.current = observer;
    }
  }
  function flushPendingDialogs() {
    pendingFlushFrame.current = null;
    if (hasBlockingDialog()) {
      ensureModalWatch();
      return;
    }
    if (pendingBetaNotice.current && !betaNoticeShown.current) {
      pendingBetaNotice.current = false;
      betaNoticeShown.current = true;
      setBetaNoticeVisibility(true);
      if (!pendingUpdatePrompt.current) stopModalWatch();
      return;
    }
    if (pendingUpdatePrompt.current) {
      const decision = decideUpdatePrompt(false, true);
      pendingUpdatePrompt.current = false;
      if (decision.action === "reopen") {
        open("检查更新");
      }
    }
    if (!pendingBetaNotice.current && !pendingUpdatePrompt.current) {
      stopModalWatch();
    }
  }
  function scheduleFlushPendingDialogs() {
    if (!pendingBetaNotice.current && !pendingUpdatePrompt.current) {
      stopModalWatch();
      return;
    }
    if (hasBlockingDialog()) {
      ensureModalWatch();
      return;
    }
    if (pendingFlushFrame.current !== null) return;
    pendingFlushFrame.current = requestAnimationFrame(flushPendingDialogs);
  }
  function open(name: string) {
    setModal(name);
    if (!dialog.current?.open) dialog.current?.showModal();
  }
  function openUpdatePrompt() {
    const decision = decideUpdatePrompt(
      hasBlockingDialog(),
      pendingUpdatePrompt.current,
    );
    if (decision.action === "defer") {
      pendingUpdatePrompt.current = true;
      ensureModalWatch();
      return;
    }
    pendingUpdatePrompt.current = false;
    open("检查更新");
  }
  function handleBetaNoticeClose() {
    setBetaNoticeVisibility(false);
    scheduleFlushPendingDialogs();
  }
  function handleDialogClose() {
    setModal("");
    setDirectAdd(null);
    scheduleFlushPendingDialogs();
  }
  useEffect(() => {
    if (
      !appVersion ||
      betaNoticeShown.current ||
      !shouldShowStartupBetaNotice(appVersion)
    ) {
      return;
    }
    if (hasBlockingDialog()) {
      pendingBetaNotice.current = true;
      ensureModalWatch();
      return;
    }
    pendingBetaNotice.current = false;
    betaNoticeShown.current = true;
    setBetaNoticeVisibility(true);
    if (!pendingUpdatePrompt.current) stopModalWatch();
  }, [appVersion]);
  useEffect(() => {
    return () => {
      cancelScheduledFlush();
      stopModalWatch();
    };
  }, []);
  async function addCurrent() {
    if (!selected || retainingCurrent || busy || knownPreviewBlocked) return;
    const sample = selected;
    const mode = installMode;
    const query = { ...q };
    setRetainingCurrent(true);
    try {
      // Pin the selected candidate independently of the cart and search page.
      const retained = desktop ? await retainSample(sample) : sample;
      setDirectAdd({ sample: retained, mode, query });
      open("添加当前绘卷");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setRetainingCurrent(false);
    }
  }
  // A scope change can drop conditions. Name them and allow one step back.
  const [scopeNotice, setScopeNotice] = useState<{ before: Query; after: Query; dropped: string[] } | null>(null);
  const graceName = (id: string) =>
    (pool ? pool.graceRoster : context.graces).find((grace) => grace.id === id)?.name;
  function adoptScope(next: Query, scoped = next) {
    const dropped = droppedConditions(q, scoped, graceName);
    setScopeNotice(dropped.length ? { before: q, after: next, dropped } : null);
    setQ(next);
  }
  const scope: Scope = { ng: q.ng, rarity: q.rarity, calamityExtra: q.ng === 5 && !!q.calamityExtra };
  const elsewhere = useMemo(() => {
    const lookup = (s: Scope) => pc30001 ? installedPool(s.ng, s.rarity, s.calamityExtra, q.revision) : undefined;
    const here: Scope = { ng: q.ng, rarity: q.rarity, calamityExtra: q.ng === 5 && !!q.calamityExtra };
    return !searching ? { effects: [], graces: [], enemies: [], rules: [] } : {
      effects: conditionsElsewhere("effects", here, lookup),
      graces: conditionsElsewhere("graces", here, lookup),
      enemies: conditionsElsewhere("enemies", here, lookup),
      rules: conditionsElsewhere("rules", here, lookup),
    };
  }, [searching, pool, q.ng, q.rarity, q.calamityExtra, q.revision]);
  function switchScope(choice: Elsewhere) {
    const scoped = transitionContext(q, choice.scope.ng, choice.scope.rarity, q.level, choice.scope.calamityExtra);
    if (!scoped) return;
    const next = withCondition(scoped, choice);
    if (!next) {
      setStatus("词条最多选 24 个，请先移除一个。");
      return;
    }
    manual();
    adoptScope(next, scoped);
    setStatus("周目／稀有度已切换，目录已更新。");
  }
  function swapContext(ng: number, rarity: number, extra = !!q.calamityExtra, revision = q.revision ?? 2) {
    manual();
    const next=transitionContext(q,ng,rarity,q.level,extra,revision);
    if(!next)return;
    if(!pc30001 && ng!==3)setInstallMode("save");
    adoptScope(next);
    setStatus(!pc30001 && ng>3 ? "当前周目使用原生生成，支持词条组合筛选；抽取评分暂不可用，数值已设为不限。"
      : "周目／稀有度已切换，目录已更新。");
  }
  const followLocked=!desktop || !connected || busy || !!modal || !!directAdd || !!pc30001Problem;
  function follow(force:boolean) {
    const current=settled(saveSession?.getSnapshot()??null);
    if(!current || followLocked || (current.unreadable && owner.current.kind !== "following") || (!force && !shouldFollow(owner.current,current.epoch,desktop)))return;
    const target=resolveDefaults(pc30001?3:2,current.evidence,p=>pc30001?
      !!installedPool(p.ng,p.rarity,false,q.revision):!!data.contexts[`${p.ng}-${p.rarity}` as keyof typeof data.contexts]);
    if(!target)return;
    const next=transitionContext(q,target.ng,target.rarity,target.level,target.calamityExtra);
    if(!next)return;
    const needsSave=!pc30001 && target.ng!==3 && installMode!=="save";
    if(!force && (losesFilters(q,next) || (needsSave && explicitDestination.current))){
      setOfferFollow(true);return;
    }
    if(needsSave)setInstallMode("save");
    owner.current={kind:"following",selectionEpoch:current.epoch};
    setOfferFollow(false);
    setQ(next);
  }
  function move(i: number, delta: number) {
    const effects = [...q.effects];
    [effects[i], effects[i + delta]] = [effects[i + delta], effects[i]];
    change("effects", effects);
  }
  async function nativeSearch(next = false, knownSeed = false) {
    if (!nativeConfirmed) {
      setStatus("请先确认游戏已停在标题界面。");
      return;
    }
    nativeBusy.current = true;
    cancel.current = false;
    setBusy(true);
    setResumeAvailable(false);
    setResultOrigin(knownSeed ? "known_id" : "native_search");
    setSubmitted(structuredClone(q));
    const found: Sample[] = [];
    removedPreviews.current.clear();
    setResults([]);
    setIndex(0);
    try {
      const result = await searchNativePage(
        q,
        knownSeed ? Number(direct) : next ? nativeCursor.current : 0,
        () => cancel.current,
        (sample) => {
          found.push(sample);
          setResults(
            found.filter((s) => !removedPreviews.current.has(previewKey(s))).sort(
              (a, b) => score(b, sorting.current) - score(a, sorting.current),
            ),
          );
        },
        setStatus,
        knownSeed,
        next ? nativeTrial.current : 0,
      );
      nativeCursor.current = result.cursor;
      nativeTrial.current = result.trial;
      setResumeAvailable(!knownSeed && !result.exhausted);
      setStatus(
        cancel.current
          ? `已取消，保留 ${found.length} 张绘卷。`
          : `本批找到 ${found.length} 张绘卷。`,
      );
    } catch (error) {
      setStatus(String(error));
    } finally {
      nativeBusy.current = false;
      setBusy(false);
    }
  }
  // The worker's own structural preflight, asked as the conditions change, so
  // an impossible combination is explained while the player is still picking
  // instead of after a search. The worker stays the only judge.
  const [preflight, setPreflight] = useState<{ draft: Query; problem: string } | null>(null);
  const starFilterUnsupported = !!q.requireStarEffect && !starFilterSupported;
  const conditionProblem = starFilterUnsupported
    ? "当前搜索服务不支持星号词条筛选。"
    : connected && preflight?.draft === q ? preflight.problem : "";
  // UI-016: the worker's reason names the clashing effects as 0xNNNN ids
  // (and conflicting special rules by numeric key); mark matching chips.
  const [conflictIds, setConflictIds] = useState<string[]>([]);
  const [conflictRuleKeys, setConflictRuleKeys] = useState<number[]>([]);
  useEffect(() => {
    if (!searching) return;
    if (!desktop || (!pc30001 && q.ng >= 4) || !connected || starFilterUnsupported) {
      setPreflight(null);
      setConflictIds([]);
      setConflictRuleKeys([]);
      return;
    }
    let query: ReturnType<typeof workerQuery>;
    try {
      query = workerQuery(q);
    } catch {
      setPreflight(null);
      setConflictIds([]);
      setConflictRuleKeys([]);
      return;
    }
    setConflictIds([]);
    setConflictRuleKeys([]);
    let stale = false;
    const timer = setTimeout(() => {
      void window.nioh
        .checkFeasibility(query)
        .then((result) => {
          if (stale) return;
          const reason =
            result.checked && !result.feasible && result.reason ? result.reason : "";
          setPreflight({
            draft: q,
            problem: reason ? publicError(reason, "scroll", errorNameContext) : "",
          });
          setConflictIds(
            (reason.match(/0x[0-9a-f]{4,8}\b/gi) || []).map((id) =>
              String(Number.parseInt(id, 16)),
            ),
          );
          const ruleMatch = reason.match(
            /special rules (\d+) and (\d+) belong to native rule conflict groups/,
          );
          const singleRuleMatch = reason.match(
            /special rule (\d+) cannot appear for this scroll type and revision/,
          );
          setConflictRuleKeys(
            ruleMatch
              ? [Number(ruleMatch[1]), Number(ruleMatch[2])]
              : singleRuleMatch
                ? [Number(singleRuleMatch[1])]
                : [],
          );
        })
        .catch(() => {
          // A preflight that cannot answer must not block searching.
          if (!stale) {
            setPreflight(null);
            setConflictIds([]);
            setConflictRuleKeys([]);
          }
        });
    }, 200);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [searching,q, connected, starFilterUnsupported, errorNameContext]);
  async function search(next = false, draft = q) {
    const problem = (next || draft !== q ? "" : conditionProblem) || queryProblem(draft, desktop);
    if (problem) {
      setStatus(problem);
      return;
    }
    if (archiveBusy.current) return;
    archiveBusy.current = true;
    cancel.current = false;
    setBusy(true);
    setStatus("正在准备搜索…");
    try {
      await archiveResults();
      if (cancel.current) { setBusy(false); setStatus("已取消，保留上一批结果。"); return; }
    } catch (error) {
      setStatus(String(error));
      setBusy(false);
      return;
    } finally {
      archiveBusy.current = false;
    }
    // NG1-NG3 search offline (their generation matches the native generator);
    // NG4/NG5 stay native unless a measured rarity-5 map is cached.
    if (
      desktop &&
      (!pc30001 && q.ng >= 4) &&
      !(q.rarity === 5 && cache?.key === cacheKey())
    ) {
      await nativeSearch(next);
      setBusy(false);
      return;
    }
    if (searchController) {
      try {
        if (next) {
          await searchController.resume();
          return;
        }
        const query = workerQuery(draft);
        pendingQuery.current = structuredClone(draft);
        await searchController.start(searchStartParams({
          query,
          contextDigest:
            searchController.getSnapshot().handshake!.context.context_digest,
          cacheId: (!pc30001 && q.ng >= 4) && cache ? cache.id : null,
          resultCount: draft.count,
          allowCpuFallback: allowCpu,
        }));
      } catch (error) {
        setStatus(String(error));
        setBusy(false);
      }
      return;
    }
    const id = ++generation.current;
    cancel.current = false;
    setBusy(true);
    setScanned(0);
    const snapshot = structuredClone(draft);
    const pool = data.samples.filter((s) => s.rarity === draft.rarity);
    const matched: Sample[] = [];
    setStatus("正在搜索…");
    for (let i = 0; i < pool.length; i++) {
      if (cancel.current || generation.current !== id) {
        setStatus("已取消，保留上一批结果。");
        setBusy(false);
        return;
      }
      if (matches(pool[i], snapshot)) matched.push(pool[i]);
      setScanned(i + 1);
      if (i % 8 === 0) await new Promise((r) => setTimeout(r, 35));
    }
    matched.sort((a, b) => score(b, sortMode) - score(a, sortMode));
    const start = next ? offset + q.count : 0;
    setResultOrigin("demo_search");
    setMatchedCount(matched.length);
    setResults(matched.slice(start, start + q.count));
    setIndex(0);
    setOffset(start);
    setSubmitted(snapshot);
    setComparison([]);
    setBusy(false);
    setStatus(
      `搜索完成，找到 ${matched.length} 张绘卷。${start >= matched.length && start ? "没有下一批。" : ""}`,
    );
  }
  function reset() {
    setExpandedCart(false);
    cancel.current = true;
    owner.current={kind:"waiting"};
    setOfferFollow(false);
    setQ({ ...initialQuery(), recommended:q.recommended, effects: [] });
    setStatus("已清空全部条件；搜索设置恢复默认。");
  }
  async function copy(text: string) {
    try {
      await copyText(text);
      setStatus("已复制。");
    } catch {
      setStatus("剪贴板不可用，请手动复制：" + text);
    }
  }
  const renderEffect = (e: SelectedEffect) => {
    const i = q.effects.indexOf(e);
    const primary = !q.unrestricted && i < q.primaryCount;
    return (
      <div
        className={
          "selected-row " +
          (primary ? "is-primary" : "") +
          (conflictIds.includes(e.id) ? " is-conflict" : "")
        }
        title={conflictIds.includes(e.id) ? "这一项与其他已选词条冲突" : undefined}
        key={conditionKey(e)}
        data-effect-id={e.id}
        {...conditionDrag.item("effects", conditionKey(e))}
      >
        <span className="drag-grip" title="拖到前后换序，拖到中央分组">
          ⠿
        </span>
        <span className="selected-name" title={showIds ? hex(e.id) : undefined}>
          <ScrollEffectLabel effect={e} metadata={effectMetadata.get(Number(e.id))} />
        </span>
        {primary ? (
          q.primaryCount > 1 && (
            <label className="cross" title="未当选主词条时，副词条必须包含此项">
              <input
                type="checkbox"
                checked={e.cross}
                onChange={(ev) => patchEffect(i, { cross: ev.target.checked })}
              />
              未选为主时，副词条也要有
            </label>
          )
        ) : (
          <Select
            label={e.name + "组合方式"}
            value={e.mode}
            options={modeOptions}
            onChange={(v) => patchEffect(i, { mode: Number(v) })}
          />
        )}
        <Select
          label={e.name + "数值门槛"}
          disabled={(!pc30001 && q.ng >= 4)}
          value={e.roll}
          options={[
            ["0", "数值不限"],
            ["80", "抽取 ≥80%"],
            ["90", "抽取 ≥90%"],
            ["100", "抽取 100%"],
          ]}
          onChange={(v) => patchEffect(i, { roll: Number(v) })}
        />
        <div className="row-actions">
          <button
            aria-label={"移除" + scrollEffectName(e) + (showIds ? " " + hex(e.id) : "")}
            onClick={() => removeEffects(x=>conditionKey(x)===conditionKey(e))}
          >
            ×
          </button>
        </div>
      </div>
    );
  };
  const count =
    Number(!!q.requireStarEffect) +
    q.effects.length +
    q.enemies.length +
    q.rules.length +
    terrainChips.length +
    q.capacities.length +
    q.graces.length;
  // Picking a row must not move it: the review column lists what is chosen and removes it.
  const effectChosen = (id: string) => q.effects.some((x) => x.id === id);
  const enemyChosen = (id: string) => q.enemies.some((x) => x.id === id);
  const effectRows = useMemo(() => !searching ? [] : context.effects.filter((e) =>
      `${e.name} ${scrollEffectName(e)} ${hex(e.id)}`
        .toLowerCase()
        .includes(find.trim().toLowerCase()),
  ),[searching,context.effects,locale,find]);
  const enemyRows = useMemo(() => !searching ? [] : catalog.enemies.filter(
      (e) =>
        (catalogTab === "全部" || tier === "全部" || e.tier.includes(tier.replace("手", ""))) &&
        `${e.name} ${localize(e.name)} ${hex(e.id)}`
          .toLowerCase()
          .includes(find.trim().toLowerCase()),
  ),[searching,catalog.enemies,locale,tier,catalogTab,find]);
  const ruleRows = useMemo(() => !searching ? [] : catalog.rules.filter((r) =>
    `${r.name} ${localize(`${r.name} ${r.variants.map((v) => v.label).join(" ")}`)}`
      .toLowerCase()
      .includes(find.trim().toLowerCase()),
  ),[searching,catalog.rules,locale,find]);
  const categories = [...new Set(ruleRows.map((r) => r.category))];
  const graceRoster: GraceRow[] = pool ? pool.graceRoster : context.graces;
  const selectableGraces = graceRoster.filter((row) => !row.disabledReason).length;
  const terrainMatches = (pool ? exactTerrainGroups : catalog.terrains.map((t) => ({ name: t.name, ids: [t.option_id] })))
    .filter(({ name }) => `${name} ${localizeTerrainGroup(name)}`.toLowerCase().includes(find.trim().toLowerCase()));
  const elsewhereMatches = (kind: "effects" | "enemies" | "rules"): Elsewhere[] =>
    (elsewhere[kind] as Elsewhere[]).filter((choice) =>
      `${choice.name} ${elsewhereName(choice)} ${choice.kind === "rules" ? "" : hex(choice.item.id)}`
        .toLowerCase().includes(find.trim().toLowerCase()));
  const previewOf = (tab: CatalogTab) =>
    catalogTab === "全部" && !find.trim() && !openedCategories.includes(tab) ? PREVIEW_ROWS : undefined;
  const elsewhereRows = (kind: "effects" | "enemies" | "rules") =>
    previewOf(elsewhereTab[kind]) === undefined && <ElsewhereRows current={scope} rows={elsewhereMatches(kind)} nameOf={elsewhereName} onSwitch={switchScope} />;
  const foundAnywhere = !!(effectRows.length + enemyRows.length + ruleRows.length + terrainMatches.length +
    elsewhereMatches("effects").length + elsewhereMatches("enemies").length + elsewhereMatches("rules").length) ||
    graceRoster.some((row) => graceMatches(row, find.trim()));
  const topbar = useTopbarLayout();
  const navigation = useMemo(() => (
        <nav
          className="nav"
          ref={navRef}
          onMouseOver={(e) =>
            placeGlide((e.target as Element).closest("button:not(:disabled)"))
          }
          onMouseLeave={() => placeGlide()}
        >
          <span
            className="nav-glider"
            aria-hidden="true"
            style={
              glide
                ? { transform: `translate(${glide.x}px, ${glide.y}px)`, width: glide.w, height: glide.h }
                : { opacity: 0 }
            }
          />
          <button
            className={page === "search" ? "active" : ""}
            onClick={() => setPage("search")}
            aria-label="绘卷搜索"
            disabled={playerBusy || !!pc30001Problem}
            title="绘卷搜索"
          >
            <span>绘卷搜索</span>
          </button>
          <button
            className={page === "editor" ? "active" : ""}
            onClick={() => setPage("editor")}
            disabled={playerBusy}
            aria-label="绘卷编辑"
            title="绘卷编辑"
          >
            <span>绘卷编辑</span>
          </button>
          <button
            className={page === "backups" ? "active" : ""}
            disabled={playerBusy || !!pc30001Problem}
            onClick={() => setPage("backups")}
            aria-label="存档管理"
          >
            <span>存档管理</span>
          </button>
          <button
            className={page === "favorites" ? "active" : ""}
            onClick={() => setPage("favorites")}
            aria-label="收藏夹" disabled={playerBusy || !!pc30001Problem}
          >
            <span>收藏夹</span>
            <small className="nav-count">{favorites.length}</small>
          </button>
          <button
            className={page === "equipment" ? "active" : ""}
            disabled={playerBusy || !!pc30001Problem}
            onClick={() => setPage("equipment")}
            aria-label="装备与道具"
            title="装备与道具"
          >
            <span>装备与道具</span>
          </button>
          {desktop && pc30001 && <button
            data-page="optimizer"
            disabled={playerBusy || !!pc30001Problem}
            onClick={openOptimizer}
            aria-label="装备优化器"
            title="从你已有的装备里挑出伤害最高的搭配，不会改存档。"
          >
            <span>装备优化器 <small className="co-beta">Beta</small></span>
          </button>}
          {desktop && <button
            className={page === "player" ? "active" : ""}
            data-page="player"
            onClick={() => { setPlayerStart("prestige"); setPage("player"); }}
            disabled={playerBusy}
            aria-label="人物编辑"
            title="人物编辑"
          >
            <span>人物编辑</span>
          </button>}
          {desktop ? <button
            className={page === "skill-capacity" ? "active" : ""}
            disabled={playerBusy || !!pc30001Problem}
            onClick={() => setPage("skill-capacity")}
            aria-label="技能容量"
          >
            <span>技能容量</span>
          </button> : <button className="coming-soon" disabled>
            <span>敬请期待</span>
          </button>}
          {desktop && pc30001 && !pc30001Problem && <button
            className={page === "forecast" ? "active" : ""}
            onClick={() => setPage("forecast")} data-page="forecast"
            aria-label="词条预测" title="词条预测" disabled={playerBusy}>
            <span>词条预测</span>
          </button>}
          {!nexusEdition && desktop && typeof window.review.visualAddon === "function" && (
            <button className={page === "visual" ? "active" : ""} disabled={playerBusy || !!pc30001Problem}
              onClick={() => setPage("visual")} aria-label="护眼模式"><span>护眼模式</span></button>
          )}
        </nav>
  ), [page,locale,glide,playerBusy,favorites.length]);
  const favoriteContext = pc30001 && connected
    ? searchController?.getSnapshot().handshake?.context.context_digest : undefined;
  const { views: favoriteViews, retry: retryFavorite } = useFavoritePreviews(
    favorites, desktop && page === "favorites", favoriteContext,
  );
  const favoriteQuery = favoriteFind.trim().toLocaleLowerCase();
  const visibleFavorites = favoriteQuery
    ? favoriteViews.filter(({ sample, kind }) => kind === "current" || kind === "refreshed"
      ? collectionSearchText(sample).includes(favoriteQuery)
      : sample.seed.includes(favoriteQuery))
    : favoriteViews;
  return (
    <div className="shell">
      <FollowSave apply={follow} locked={followLocked}/>
      <header className="topbar" ref={topbar}>
        <div className="brand">
          <BrandMark />
          <div className="brand-text">
            <b>独脚踏鞴工作室</b>
            <small className="brand-metadata">
              <span className="credits" title={localize("作者：MasterBayesian · Saber_Li")}>作者：MasterBayesian · Saber_Li</span>
              {appVersion && <span className="app-version" title={"v" + appVersion}>v{appVersion}{nexusEdition && " · Nexus Mods"}</span>}
            </small>
          </div>
        </div>
        <h1 className="visually-hidden">
          {page === "search"
            ? "绘卷搜索"
            : page === "forecast" ? "词条预测"
            : page === "favorites"
              ? "收藏夹"
              : page === "backups"
              ? "存档管理"
              : page === "equipment"
                ? "装备与道具"
                : page === "player"
                  ? "人物编辑"
                  : page === "visual" ? "护眼模式"
                  : page === "skill-capacity"
                    ? "技能容量"
                    : "绘卷编辑"}
        </h1>
        {navigation}
        <div className="toplinks">
          {desktop && <UpdateNotice onOpen={openUpdatePrompt} onProfileHint={setLegacyProfileHint} />}
          <button
            className="icon-button language-button"
            aria-label="切换语言"
            title="切换语言"
            aria-expanded={shellMenu.root === "language"}
            onClick={e => shellMenu.toggle("language", e.currentTarget)}
          >
            <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.7">
              <circle cx="12" cy="12" r="8.5" />
              <path d="M3.5 12h17M12 3.5c2.5 2.6 2.5 14.4 0 17M12 3.5c-2.5 2.6-2.5 14.4 0 17" />
            </svg>
          </button>
          <button
            className="icon-button settings"
            aria-label="设置"
            title="设置"
            aria-expanded={shellMenu.root === "settings"}
            onClick={e => shellMenu.toggle("settings", e.currentTarget)}
          >
            <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinejoin="round">
              <path d="M10.3 3.5h3.4l.5 2.6a7.4 7.4 0 0 1 1.9 1.1l2.5-.9 1.7 2.9-2 1.7a7.6 7.6 0 0 1 0 2.2l2 1.7-1.7 2.9-2.5-.9a7.4 7.4 0 0 1-1.9 1.1l-.5 2.6h-3.4l-.5-2.6a7.4 7.4 0 0 1-1.9-1.1l-2.5.9-1.7-2.9 2-1.7a7.6 7.6 0 0 1 0-2.2l-2-1.7 1.7-2.9 2.5.9a7.4 7.4 0 0 1 1.9-1.1Z" />
              <circle cx="12" cy="12" r="3" />
            </svg>
          </button>
          {!nexusEdition && <>
            <button
              onClick={() => {
                void joinGroup();
                if (desktop) void window.review.openLink("qq");
                else window.open(qqUrl, "_blank", "noopener");
              }}
            >
              加入QQ群
            </button>
            <button
              className="github-link"
              onClick={() => {
                if (desktop) void window.review.openLink("github");
                else window.open(data.github, "_blank", "noopener");
              }}
            >
              GitHub
            </button>
          </>}
        </div>
        {desktop && (
          <div className="title-controls">
            <button
              aria-label="最小化"
              onClick={() => void window.review.windowAction("minimize")}
            >
              −
            </button>
            <button
              aria-label="最大化或还原"
              onClick={() => void window.review.windowAction("maximize")}
            >
              □
            </button>
            <button
              className="window-close"
              aria-label="关闭应用"
              onClick={() => requestDeparture("exit", () => void window.review.windowAction("close").catch(error => setToast(errorText(error))), setToast)}
            >
              ×
            </button>
          </div>
        )}
      </header>
      <div className="shell-banners">
        {desktop && <BatchReminderBanner open={()=>open("实时添加记录")}/>}
        {desktop && page !== "editor" && !pc30001Problem && <RetainedReview onReturn={() => setPage("editor")} />}
        {legacyProfileHint && <Notice tone="warning" text={localize("本次更新以独立配置启动，未加载设置中的数据目录。若要使用原来的数据，请退出后按平时的方式打开工作室。")} />}
        {startup.resource && <Notice tone="error" text={startup.resource} />}
        {startup.unsupported && (
          <aside className="version-mismatch-banner" role="status" data-version-mismatch={installInfo?.file_version || "mismatch"}>
            <span className="version-mismatch-text">{localize(unsupportedExecutable)}</span>
            <div className="version-mismatch-actions">
              <button type="button" onClick={e => shellMenu.toggle("installation", e.currentTarget)}>查看版本详情</button>
              <button type="button" onClick={openBackupFolder}>打开备份目录</button>
            </div>
          </aside>
        )}
        {desktop&&!pc30001Problem&&<RuntimeCompatibility hideMismatchBanner={installInfo?.compatibility.status === "mismatch"}/>}
      </div>
      <div className="search-page" hidden={page !== "search"} data-search-ready={connected ? "true" : undefined}>
        <SearchView active={searching} render={() => <>
          <section className="search-scope" aria-label="绘卷范围">
            <h2><span className="step" aria-hidden="true">1</span>绘卷范围</h2>
            <div className="search-fields">
              <label className={pc30001 ? "installed-journey" : undefined}>
                周目
                <Select
                  label="周目"
                  value={q.ng}
                  options={[
                    ["1", "一周目"],
                    ["2", "二周目"],
                    ["3", "三周目"],
                    ["4", pc30001 ? standardBattleScroll : "四周目（研究）"],
                    ["5", pc30001 ? calamityScroll : "战界绘卷（研究）"],
                  ]}
                  onChange={(v) => swapContext(Number(v), q.rarity)}
                />
              </label>
              {pc30001 && q.ng===5 && <label>战界层级<Select label="战界层级" value={q.calamityExtra?1:0}
                options={[["0",normalShura],["1",deepShura]]}
                onChange={v=>swapContext(q.ng,q.rarity,v==="1")} /></label>}
              <label>
                稀有度
                <Select
                  label="稀有度"
                  value={q.rarity}
                  options={[
                    ["3", "R3 · 紫色"],
                    ["4", "R4 · 绿色"],
                    ["5", "R5 · 橙色"],
                  ]}
                  onChange={(v) => swapContext(q.ng, Number(v))}
                />
              </label>
            </div>
            <div className="scope-summary">
              <p><Figures text={localizeFormat(selectableGraces ? "这个范围有 {effects} 种词条、{graces} 个恩宠可选" : "这个范围有 {effects} 种词条可选，没有恩宠", {
                effects: new Set(context.effects.map((e) => e.name)).size, graces: selectableGraces,
              })} /></p>
              {pc30001 && q.ng===4 && <p className="scroll-type-help">四周目还有战界绘卷，在“周目”里选。</p>}
              {pc30001 && q.ng===5 && <p className="scroll-type-help">战界绘卷也属于四周目。修罗 20 层及以下属于普通修罗，第 21 层起属于深层修罗。</p>}
            </div>
            <Disclosure className="search-more" label="更多设置"
              summary={<Figures text={localizeFormat("更多设置：绘卷 {level} 级 · 敌人 {enemy} 级 · 找 {count} 张", {
                level: q.level || "—", enemy: q.recommended || "—", count: q.count || "—",
              })} />}>
              <div className="search-fields">
              <label>
                绘卷等级
                <input
                  aria-label="绘卷等级"
                  type="number"
                  min={pc30001 ? "1" : "0"}
                  max={pc30001 ? "200" : "180"}
                  value={q.level}
                  onChange={(e) => change("level", e.target.valueAsNumber)}
                />
              </label>
              <label>
                推荐等级（敌人等级）
                <input
                  aria-label="推荐等级"
                  type="number"
                  min="142"
                  max={pc30001 ? Math.max(...Object.keys(data.levels).map(Number)) : 356}
                  value={q.recommended}
                  onChange={(e) =>
                    change("recommended", e.target.valueAsNumber)
                  }
                />
              </label>
              <label title="设置绘卷的转手次数">
                转手次数
                <input
                  aria-label="转手次数"
                  type="number"
                  min="-1"
                  max="4294967295"
                  value={q.transfers}
                  onChange={(e) => change("transfers", e.target.valueAsNumber)}
                />
              </label>
              <label>
                找多少张
                <input
                  aria-label="找多少张"
                  type="number"
                  min="1"
                  max="25"
                  value={q.count}
                  onChange={(e) => change("count", e.target.valueAsNumber)}
                />
              </label>
              {pc30001 && <label>绘卷版本<Select label="绘卷版本" value={q.revision ?? 2}
                options={[["2","新版（当前）"],["1","旧版"]]}
                onChange={v=>swapContext(q.ng,q.rarity,q.calamityExtra,v==="1"?1:2)} /></label>}
              </div>
            </Disclosure>
          </section>
          <PanelContext.Provider value={{ tab: catalogTab, find: find.trim(), opened: openedCategories,
            toggle: (tab) => setOpenedCategories((now) => now.includes(tab) ? now.filter((x) => x !== tab) : [...now, tab]) }}>
            <aside className="catalog" aria-label="条件目录">
              <header className="catalog-head">
                <h2><span className="step" aria-hidden="true">2</span>想要什么</h2>
                <Finder label={catalogFinder[catalogTab]} value={find} set={setFind} />
                <div className="catalog-tabs" role="tablist" aria-label="条件类型">
                  {(
                    [
                      ["全部", "全部", "", 0],
                      ["主副词条", "词条", "sand", q.effects.length],
                      ["恩宠", "恩宠", "purple", q.graces.length],
                      ["敌人", "敌人", "blue", q.enemies.length],
                      ["特殊规则", "特殊规则", "rose", q.rules.length],
                      ["地形影响与挑战次数", "地形 · 次数", "teal", terrainChips.length + q.capacities.length],
                    ] as [CatalogTab, string, string, number][]
                  ).map(([tab, label, tone, picked]) => (
                    <button
                      key={tab}
                      role="tab"
                      aria-selected={catalogTab === tab}
                      className={"catalog-tab " + tone}
                      onClick={() => setCatalogTab(tab)}
                    >
                      <span>{label}</span>
                      {picked > 0 && <b>{picked}</b>}
                    </button>
                  ))}
                </div>
              </header>
              <div className={"catalog-scroll" + (catalogTab === "全部" ? " is-all" : "")}>
              <div
                className="catalog-column"
                aria-label="装备加成筛选"
                tabIndex={0}
              >
                <Panel
                  title="主副词条"
                  matches={effectRows.length + elsewhereMatches("effects").length}
                  hiddenRows={effectRows.length + elsewhereMatches("effects").length - PREVIEW_ROWS}
                  tone="sand"
                  help="支持主词条不限或前 1–3 项主词条备选择一。上下移动已选项可改变主副角色。未当选时副词条必含可表达 A主+B副 或 B主+A副。"
                  extra={
                    <span className="count">{context.effects.length} 项</span>
                  }
                >
                  <div className="catalog-list effects-list">
                    {effectRows.slice(0, previewOf("主副词条")).map((e) => {
                      const detail = effectMetadata.get(Number(e.id));
                      const journey = scrollEffectJourney(Number(e.id));
                      const guidanceBlocked = !effectChosen(e.id) && !q.unrestricted && q.effects.length < q.primaryCount && !canBePrimary(e);
                      return (
                        <div
                          className={"catalog-row scroll-picker-row " + (effectChosen(e.id) ? "chosen" : "")}
                          key={e.id}
                          data-effect-id={e.id}
                        >
                          <span>
                            <ScrollEffectLabel effect={e} metadata={detail ?? (showIds ? hex(e.id) : undefined)} />
                            {guidanceBlocked && <small className="option-restriction">该词条只能在第 2 槽自然生成</small>}
                          </span>
                          <button
                            aria-label={
                              (effectChosen(e.id) ? "取消选择词条" : "添加词条") +
                              scrollEffectName(e) +
                              (detail ? " " + detail : "") +
                              (journey && !detail?.includes(localize(journey)) ? " " + localize(journey) : "") +
                              (showIds && !detail ? " " + hex(e.id) : "")
                            }
                            title={effectChosen(e.id) ? "再点一次取消选择" : undefined}
                            aria-disabled={guidanceBlocked || undefined}
                            disabled={q.effects.length >= 24 && !effectChosen(e.id)}
                            onClick={() => {
                              if(guidanceBlocked)return;
                              if(effectChosen(e.id)) {
                                removeEffects(effect=>effect.id===e.id);
                                return;
                              }
                              change("effects", [
                                ...q.effects,
                                {
                                  ...e,
                                  choiceId: crypto.randomUUID(),
                                  mode: 0,
                                  roll: 0,
                                  cross: false,
                                },
                              ]);
                            }}
                          >
                            {q.effects.some((x) => x.id === e.id) ? "已选" : "＋"}
                          </button>
                        </div>
                      );
                    })}
                    {!effectRows.length && !elsewhereMatches("effects").length && (
                      <p className="empty-list">没有匹配词条</p>
                    )}
                    {elsewhereRows("effects")}
                  </div>
                </Panel>
                <Panel
                  key={JSON.stringify([q.ng,q.rarity,q.calamityExtra,q.revision])}
                  title="恩宠"
                  matches={graceRoster.filter(row => graceMatches(row, find.trim())).length}
                  hiddenRows={graceRoster.length - PREVIEW_ROWS}
                  tone="purple"
                  help="可以添加多个恩宠，结果有其中一个即可。不添加时不限制恩宠。"
                >
                  <GraceDirectory
                    rarity={q.rarity}
                    rows={graceRoster}
                    current={scope} elsewhere={elsewhere.graces} onSwitch={switchScope} limit={previewOf("恩宠")}
                    selected={q.graces} find={find.trim()} showIds={showIds}
                    sharing={showSharingAdvice && q.rarity === 5 ? (r4Targets ? "r5-with-route" : "r5") : "local"}
                    onToggle={id => change("graces", q.graces.includes(id)
                      ? q.graces.filter(value => value !== id) : [...q.graces,id])}
                  />
                </Panel>
              </div>
              <div
                className="catalog-column"
                aria-label="副本刷取筛选"
                tabIndex={0}
              >
                <Panel
                  title="敌人"
                  matches={enemyRows.length + elsewhereMatches("enemies").length}
                  hiddenRows={enemyRows.length + elsewhereMatches("enemies").length - PREVIEW_ROWS}
                  tone="blue"
                  help={pc30001 ? "敌人分组来自当前绘卷目录。只有游戏规则允许的敌人才可选择地狱附身。" : "低／中／高是游戏给敌人分的组，不代表强弱。添加敌人表示结果中至少包含它；游戏仍可能生成其他敌人。只有原生规则允许的低手敌人才提供地狱附身开关。"}
                  extra={
                    <button className="subtle" onClick={() => open("敌人组合")}>
                      组合说明
                    </button>
                  }
                >
                  <div className="tier-tabs" hidden={catalogTab === "全部"}>
                    {["全部", "低手", "中手", "高手"].map((t) => (
                      <button
                        className={tier === t ? "selected" : ""}
                        onClick={() => setTier(t)}
                        key={t}
                      >
                        {t}
                      </button>
                    ))}
                  </div>
                  <div className="enemy-list-frame">
                    <div className="catalog-list enemy-list">
                      {enemyRows.slice(0, previewOf("敌人")).map((e) => (
                        <div
                          className={"catalog-row " + (enemyChosen(e.id) ? "chosen" : "")}
                          key={e.id}
                        >
                          <span>
                            {e.name}
                            {showIds && (
                              <small>
                                {hex(e.id)} · {e.keys.length} 个变体
                              </small>
                            )}
                          </span>
                          <em>
                            {e.tier}
                            {!!e.possessedKeys.length && <b>可附身</b>}
                          </em>
                          <button
                            aria-label={(enemyChosen(e.id) ? "取消选择敌人" : "添加敌人") + e.name}
                            title={enemyChosen(e.id) ? "再点一次取消选择" : undefined}
                            onClick={() =>
                              enemyChosen(e.id)
                                ? change("enemies", q.enemies.filter((x) => x.id !== e.id))
                                : change("enemies", [
                                ...q.enemies,
                                {
                                  ...e,
                                  mode: 0,
                                  state: "any",
                                  availability: "any",
                                },
                              ])
                            }
                          >
                            {q.enemies.some((x) => x.id === e.id) ? "已选" : "＋"}
                          </button>
                        </div>
                      ))}
                      {!enemyRows.length && !elsewhereMatches("enemies").length && (
                        <p className="empty-list">没有匹配的敌人</p>
                      )}
                      {elsewhereRows("enemies")}
                    </div>
                  </div>
                </Panel>
                <Panel
                  title="特殊规则"
                  matches={ruleRows.length + elsewhereMatches("rules").length}
                  hiddenRows={categories.length + elsewhereMatches("rules").length - PREVIEW_ROWS}
                  tone="rose"
                  help="按类型查找，再选择具体对象与数值。任意变体覆盖该项全部数值；选择精确变体会替换该项旧选择。最多组合三项特殊规则。"
                  extra={<span className="count">{catalog.rules.length} 组</span>}
                >
                  <div className="rule-tree">
                    {categories.slice(0, previewOf("特殊规则")).map((category) => (
                      <div key={category}>
                        <button
                          className="rule-category"
                          aria-expanded={
                            expandedRule === category || !!find
                          }
                          onClick={() =>
                            setExpandedRule(
                              expandedRule === category ? "" : category,
                            )
                          }
                        >
                          <span>
                            {expandedRule === category || find ? "▾" : "▸"}{" "}
                            {category}
                          </span>
                          <small>
                            {
                              ruleRows.filter((r) => r.category === category)
                                .length
                            }
                          </small>
                        </button>
                        {(expandedRule === category || !!find) && (
                          <div className="rule-picker">
                            <span>任意对象</span>
                            <Select
                              label={category + "统一数值"}
                              value={
                                ruleDrafts["category:" + category] ??
                                q.rules.find(
                                  (item) => item.id === "category:" + category,
                                )?.variant ??
                                ANY_RULE_VALUE
                              }
                              options={[
                                [ANY_RULE_VALUE, "任意数值"],
                                ...ruleFamilyValues(category,catalog.rules).map((value) => [
                                  value,
                                  familyValueLabel(category,value),
                                ]),
                              ]}
                              onChange={(value) =>
                                setRuleDrafts((previous) => ({
                                  ...previous,
                                  ["category:" + category]: value,
                                }))
                              }
                            />
                            <button
                              onClick={() => {
                                const families = catalog.rules.filter(
                                  (r) => r.category === category,
                                );
                                const variant =
                                  ruleDrafts["category:" + category] ??
                                  q.rules.find(
                                    (item) => item.id === "category:" + category,
                                  )?.variant ??
                                  ANY_RULE_VALUE;
                                const rest = q.rules.filter(
                                  (r) =>
                                    !families.some((f) => f.id === r.id) &&
                                    r.id !== "category:" + category,
                                );
                                change("rules", [
                                  ...rest,
                                  {
                                    id: "category:" + category,
                                    name: category,
                                    keys: ruleFamilyKeys(category, variant,catalog.rules),
                                    variant,
                                  },
                                ]);
                              }}
                            >
                              {q.rules.some(
                                (item) => item.id === "category:" + category,
                              )
                                ? "更新"
                                : "添加整类"}
                            </button>
                          </div>
                        )}
                        {(expandedRule === category || !!find) &&
                          ruleRows
                            .filter((r) => r.category === category)
                            .map((r) => (
                              <div className="rule-picker" key={r.id}>
                                <span title={r.name}>
                                  {r.name === category
                                    ? "全部对象"
                                    : r.name.replace(category, "")}
                                </span>
                                <Select
                                  label={"规则变体" + r.name}
                                  value={
                                    ruleDrafts[r.id] ||
                                    q.rules.find((x) => x.id === r.id)
                                      ?.variant ||
                                    "任意变体"
                                  }
                                  options={[
                                    ["任意变体", "全部接受"],
                                    ...[...r.variants]
                                      .sort(
                                        (a, b) =>
                                          (parseFloat(a.label) || 0) -
                                          (parseFloat(b.label) || 0),
                                      )
                                      .map((v) => [String(v.key), ruleVariantLabel(v.key,v.label)]),
                                  ]}
                                  onChange={(v) =>
                                    setRuleDrafts((prev) => ({
                                      ...prev,
                                      [r.id]: v,
                                    }))
                                  }
                                />
                                <button
                                  aria-label={"添加规则" + r.name}
                                  onClick={() => {
                                    const v =
                                      ruleDrafts[r.id] ||
                                      q.rules.find((x) => x.id === r.id)
                                        ?.variant ||
                                      "任意变体";
                                    const rest = q.rules.filter(
                                      (x) =>
                                        x.id !== r.id &&
                                        x.id !== "category:" + category,
                                    );
                                    change("rules", [
                                      ...rest,
                                      {
                                        id: r.id,
                                        name: r.name,
                                        keys:
                                          v === "任意变体"
                                            ? r.keys
                                            : [Number(v)],
                                        variant: v,
                                      },
                                    ]);
                                  }}
                                >
                                  {q.rules.some((x) => x.id === r.id)
                                    ? "更新"
                                    : "＋"}
                                </button>
                              </div>
                            ))}
                      </div>
                    ))}
                    {!categories.length && !elsewhereMatches("rules").length && (
                      <p className="empty-list">没有匹配的规则</p>
                    )}
                    {elsewhereRows("rules")}
                  </div>
                </Panel>
                <Panel
                  title="地形影响与挑战次数"
                  matches={terrainMatches.length}
                  tone="teal"
                  help="地形条件之间取任一；精确项代表完整结果，不是地图场景。挑战次数筛选的是绘卷一开始的上限，不是剩余次数。"
                >
                  <div className="terrain-options">
                    {(pool ? terrainMatches : []).map(({name,ids}) => {
                      const selected=ids.every(id=>q.terrains.includes(id));
                      return <button key={ids[0]} aria-pressed={selected} className={selected ? 'selected' : ''}
                        onClick={()=>change('terrains',selected ? q.terrains.filter(id=>!ids.includes(id)) : [...new Set([...q.terrains,...ids])])}><>{localizeTerrainGroup(name)}</></button>;
                    })}
                    {!pool && catalog.terrains
                      .filter((t) => t.aggregate)
                      .map((t) => (
                        <button
                          className={
                            "terrain-all " +
                            (catalog.terrains
                              .filter(
                                (v) =>
                                  !v.aggregate &&
                                  t.effect_keys.every((k) =>
                                    v.effect_keys.includes(k),
                                  ),
                              )
                              .every((v) => q.terrains.includes(v.option_id))
                              ? "selected"
                              : "")
                          }
                          key={t.option_id}
                          onClick={() => {
                            const ids = catalog.terrains
                              .filter(
                                (v) =>
                                  !v.aggregate &&
                                  t.effect_keys.every((k) =>
                                    v.effect_keys.includes(k),
                                  ),
                              )
                              .map((v) => v.option_id);
                            change(
                              "terrains",
                              ids.every((id) => q.terrains.includes(id))
                                ? q.terrains.filter((id) => !ids.includes(id))
                                : [...new Set([...q.terrains, ...ids])],
                            );
                          }}
                        >
                          {t.name} · 全选
                        </button>
                      ))}
                    {!pool && catalog.terrains
                      .filter((t) => !t.aggregate)
                      .map((t) => (
                        <button
                          className={
                            q.terrains.includes(t.option_id) ? "selected" : ""
                          }
                          onClick={() =>
                            change(
                              "terrains",
                              q.terrains.includes(t.option_id)
                                ? q.terrains.filter((x) => x !== t.option_id)
                                : [...q.terrains, t.option_id],
                            )
                          }
                          key={t.option_id}
                        >
                          {t.name}
                        </button>
                      ))}
                  </div>
                  <div className="capacity">
                    <span>挑战次数</span>
                    {[0, 4, 5, 6, 7].map((n) => (
                      <button
                        aria-pressed={
                          n ? q.capacities.includes(n) : !q.capacities.length
                        }
                        key={n}
                        onClick={() =>
                          change(
                            "capacities",
                            n
                              ? q.capacities.includes(n)
                                ? q.capacities.filter((x) => x !== n)
                                : [...q.capacities, n]
                              : [],
                          )
                        }
                      >
                        {n || "不限"}
                      </button>
                    ))}
                  </div>
                </Panel>
              </div>
                {catalogTab === "全部" && find.trim() && !foundAnywhere && (
                  <p className="empty-list">没有叫这个名字的条件。换个词试试。</p>
                )}
              </div>
            </aside>
          </PanelContext.Provider>
        <main>
          <section className="selection">
            <header>
              <h2>
                <b className="step" aria-hidden="true">3</b>我要的绘卷 <span>{count}</span>
              </h2>
              <button onClick={() => open("使用说明")}>使用说明</button>
              {offerFollow && <button disabled={followLocked} onClick={()=>follow(true)}>{localize("应用存档周目并移除不兼容条件")}</button>}
              <button onClick={reset} disabled={busy}>
                清空全部
              </button>
            </header>
            <div className="primary-controls">
              <label>
                <input
                  type="checkbox"
                  checked={q.unrestricted}
                  onChange={(e) => change("unrestricted", e.target.checked)}
                />
                不限定第一条词条
              </label>
              {!q.unrestricted && <label className="primary-count">
                <span>第一条词条</span>
                <Select
                  label="主词条可选数量"
                  value={q.primaryCount}
                  options={[["1","选中的第 1 个"],["2","前 2 个任一"],["3","前 3 个任一"]]}
                  onChange={(v) => change("primaryCount", Number(v))}
                />
              </label>}
            </div>
            <div className="selected-body">
              {scopeNotice?.after === q && (
                <ScopeNotice dropped={scopeNotice.dropped} onUndo={() => {
                  setQ(scopeNotice.before);
                  setScopeNotice(null);
                  setStatus("已撤销，条件恢复原样。");
                }} />
              )}
              {conditionProblem && (
                <Notice
                  text={conditionProblem}
                  tone="warning"
                  className="condition-problem"
                  names={errorNameContext}
                />
              )}
              <div className="selected-effects">
                {q.effects.length ? (
                  <>
                    {!q.unrestricted && (
                      <div className="primary-group" data-condition-group="effects:primary">
                        <small>{q.primaryCount > 1 ? "第一条词条（主词条）是其中一个" : "第一条词条（主词条）是"}</small>
                        {q.effects.slice(0, q.primaryCount).map(renderEffect)}
                      </div>
                    )}
                    {(q.unrestricted || q.effects.length > q.primaryCount) && (
                      <small className="condition-heading">{q.unrestricted ? "要带有" : "并且带有"}</small>
                    )}
                    <ConditionGroups
                      kind="effects"
                      items={
                        q.unrestricted
                          ? q.effects
                          : q.effects.slice(q.primaryCount)
                      }
                    >
                      {renderEffect}
                    </ConditionGroups>
                  </>
                ) : count === 0 ? (
                  <p className="empty-selection">
                    在左边点＋，把想要的加进来。
                  </p>
                ) : null}
              </div>
              <div className="other-conditions">
                {q.requireStarEffect && (
                  <button className="chip" aria-label="移除星号词条筛选"
                    onClick={() => change("requireStarEffect", undefined)}>
                    <span>至少一个星号词条</span> <span aria-hidden="true">×</span>
                  </button>
                )}
                {q.graces.length > 0 && (
                  <div className="grace-group">
                    <small>{q.graces.length > 1 ? "恩宠是其中一个" : "恩宠是"}</small>
                    {q.graces.map((id) => (
                      <button
                        className={"chip grace-chip" + (conflictIds.includes(id) ? " is-conflict" : "")}
                        key={id}
                        onClick={() =>
                          change(
                            "graces",
                            q.graces.filter((v) => v !== id),
                          )
                        }
                      >
                        {context.graces.find((e) => e.id === id)?.name} ×
                      </button>
                    ))}
                  </div>
                )}
                <ConditionGroups kind="enemies" items={q.enemies}>
                  {(e) => (
                    <div
                      {...conditionDrag.item("enemies", e.id)}
                      className="enemy-chip"
                      key={e.id}
                    >
                      <span className="drag-grip">⠿</span>
                      <span className="chip-name" title={e.name}>敌人 · {e.name}</span>
                      <button
                        className="chip-remove"
                        aria-label={"移除敌人" + e.name}
                        onClick={() =>
                          change(
                            "enemies",
                            q.enemies.filter((x) => x.id !== e.id),
                          )
                        }
                      >
                        ×
                      </button>
                      <div className="chip-controls">
                      <Select
                        label={e.name + "敌人组合"}
                        value={e.mode}
                        options={modeOptions}
                        onChange={(v) =>
                          change(
                            "enemies",
                            q.enemies.map((x) =>
                              x.id === e.id ? { ...x, mode: Number(v) } : x,
                            ),
                          )
                        }
                      />
                      {(pc30001 || q.ng === 3) && enemyCanBePossessed(e) && (
                        <ToggleSwitch
                          compact
                          label="地狱附身"
                          checked={e.state === "possessed"}
                          onChange={(checked) =>
                          change(
                            "enemies",
                            q.enemies.map((item) =>
                              item.id === e.id
                                ? {
                                    ...item,
                                    state: checked ? "possessed" : "any",
                                  }
                                : item,
                            ),
                          )
                          }
                        />
                      )}
                      </div>
                    </div>
                  )}
                </ConditionGroups>
                {enemyCombinationProblem(q) && (
                  <p className="enemy-combination-problem" role="alert">
                    这组必含敌人不可能同时出现：{enemyCombinationProblem(q)}
                    <button className="subtle" onClick={() => open("敌人组合")}>
                      组合说明
                    </button>
                  </p>
                )}
                <ConditionGroups kind="rules" items={q.rules}>
                  {(r) => {
                    const ruleConflict = r.keys.some((k) => conflictRuleKeys.includes(k));
                    return (
                    <div
                      {...conditionDrag.item("rules", r.id)}
                      className={"chip rule-chip" + (ruleConflict ? " is-conflict" : "")}
                      title={ruleConflict ? "这一项与其他已选特殊规则冲突" : undefined}
                      key={r.id}
                    >
                      <span className="drag-grip">⠿</span>
                      <span className="chip-name">
                        规则 · {r.name}
                        {!r.id.startsWith("category:") && (
                          <>
                            {" · "}
                            {(catalog.rules
                              .find((f) => f.id === r.id)
                              ?.variants.filter(v=>String(v.key)===r.variant)
                              .map(v=>ruleVariantLabel(v.key,v.label))[0]) ||
                              (r.variant === ANY_RULE_VALUE ||
                              r.variant === "任意变体" ||
                              r.variant === "任意对象／数值"
                                ? "全部接受"
                                : r.variant)}
                          </>
                        )}
                      </span>
                      <button
                        className="chip-remove"
                        aria-label={"移除规则" + r.name}
                        onClick={() =>
                          change(
                            "rules",
                            q.rules.filter((x) => x.id !== r.id),
                          )
                        }
                      >
                        ×
                      </button>
                      <div className="chip-controls">
                      {r.id.startsWith("category:") && (
                        <Select
                          className="rule-value"
                          label={r.name + "统一数值"}
                          value={r.variant}
                          options={[
                            [ANY_RULE_VALUE, "任意数值"],
                            ...ruleFamilyValues(r.name,catalog.rules).map((value) => [
                              value,
                              familyValueLabel(r.name,value),
                            ]),
                          ]}
                          onChange={(variant) =>
                            change(
                              "rules",
                              q.rules.map((item) =>
                                item.id === r.id
                                  ? {
                                      ...item,
                                      keys: ruleFamilyKeys(r.name, variant,catalog.rules),
                                      variant,
                                    }
                                  : item,
                              ),
                            )
                          }
                        />
                      )}
                      <Select
                        className="rule-match"
                        label={r.name + "规则组合"}
                        value={r.mode || 0}
                        options={modeOptions}
                        onChange={(v) =>
                          change(
                            "rules",
                            q.rules.map((x) =>
                              x.id === r.id ? { ...x, mode: Number(v) } : x,
                            ),
                          )
                        }
                      />
                      </div>
                    </div>
                    );
                  }}
                </ConditionGroups>
                {terrainChips.map(({ name, ids, partial }) => (
                  <button
                    className="chip"
                    key={ids[0]}
                    onClick={() =>
                      change(
                        "terrains",
                        q.terrains.filter(id => !ids.includes(id)),
                      )
                    }
                  >
                    地形任一 · {pool ? <>{localizeTerrainGroup(name)}</> : name}
                    {partial && localize("（部分：{}）").replace(
                      "{}",
                      ids.map(id => id.slice("terrain:".length).toUpperCase()).join(localize("、")),
                    )} ×
                  </button>
                ))}
                {q.capacities.map((n) => (
                  <button
                    className="chip"
                    key={n}
                    onClick={() =>
                      change(
                        "capacities",
                        q.capacities.filter((x) => x !== n),
                      )
                    }
                  >
                    挑战 {n} 次 ×
                  </button>
                ))}
              </div>
              <div className="result-filters">
            {starFilterSupported && (
              <div className="star-filter-control">
                <label>
                  <input type="checkbox" checked={!!q.requireStarEffect}
                    aria-describedby="star-filter-help"
                    onChange={(e) => change("requireStarEffect", e.target.checked || undefined)} />
                  至少一个星号词条
                </label>
                <small id="star-filter-help">匹配预览中至少有一个带星号的主词条或副词条的绘卷。</small>
              </div>
            )}
            {pc30001 && q.rarity === 5 && (
              <div className="star-filter-control revision-filter-control">
                <label>
                  <input type="checkbox" checked={q.includeRevisionPrediction !== false}
                    aria-describedby="revision-filter-help"
                    onChange={(e) => change("includeRevisionPrediction", e.target.checked)} />
                  包含添画预测词条
                </label>
                <small id="revision-filter-help">按首通结果筛选。开启后还会匹配首次添画预计新增的词条，不手动换词条。</small>
              </div>
            )}
              </div>
            </div>
          </section>
          {desktop && (!pc30001 && q.ng >= 4) && (
            <div className="native-search-source">
              <SavePicker />
              {(!pc30001 && q.ng >= 4) && q.rarity === 5 && (
                <div>
                  <button
                    disabled={busy}
                    onClick={() => void useMeasuredCache(false)}
                  >
                    使用上次的读取结果
                  </button>
                  <button
                    disabled={busy || !nativeConfirmed}
                    onClick={() => void useMeasuredCache(true)}
                  >
                    重新从游戏读取
                  </button>
                </div>
              )}
              <label>
                <input
                  type="checkbox"
                  checked={nativeConfirmed}
                  onChange={(e) => setNativeConfirmed(e.target.checked)}
                />
                游戏已停在标题界面（当前周目使用游戏原生生成）
              </label>
            </div>
          )}
          <section className="search-dock">
            <div className="search-actions">
              {!busy || auxiliaryBusy ? <>
              <button
                className="primary-button"
                disabled={busy || !connected || !!conditionProblem}
                title={conditionProblem ? "当前条件组合不可能出现，请先按上方提示调整" : undefined}
                onClick={() => void search()}
              >
                ⌕ 开始搜索
              </button>
              <button
                className={
                  !busy &&
                  !dirty &&
                  results.length === q.count &&
                  (desktop
                    ? resumeAvailable
                    : offset + results.length < matchedCount)
                    ? "next-batch ready"
                    : "next-batch"
                }
                disabled={
                  busy ||
                  dirty ||
                  starFilterUnsupported ||
                  (desktop
                    ? !resumeAvailable
                    : offset + results.length >= matchedCount ||
                      resultOrigin !== "demo_search")
                }
                onClick={() => void search(true)}
              >
                下一批 →
              </button>
              </> : <>
              <div className="search-progress" role="status"><progress aria-label="搜索进度" /><span>{status}</span></div>
              <button className="stop-search"
                onClick={() => {
                  cancel.current = true;
                  if (archiveBusy.current) return;
                  if (nativeBusy.current) void runtimeObserver!.cancel();
                  else if (searchController) void searchController.cancel();
                }}
              >
                停止搜索
              </button>
              </>}
            </div>
            <div className="status">
              {(!busy || auxiliaryBusy) && <Notice text={status} names={errorNameContext} />}
            </div>
            <Disclosure className="known-id" label="按 ID 查看绘卷" summary="已经有绘卷 ID？按 ID 查看">
            <div className="known-id-context" aria-label="已知 ID 使用的设置">
              <strong>{pc30001 && draftDepth && !q.calamityExtra
                  ? "层级由 ID 指定，其他设置沿用上方选择" : "按 ID 查看沿用上方设置"}</strong>
              <div className="known-id-values">
                <span>生成：</span>{draftType ? <span>{draftType.type}</span> : <span><b>周目</b> {q.ng}</span>}
                {pc30001 && <span>{q.revision===1 ? "旧版" : "新版（当前）"}</span>}
                {draftType?.tier && <span>{draftType.tier}</span>}<span><b>稀有度</b> R{q.rarity}</span><span><b>绘卷等级</b> {q.level}</span>
              </div>
              <div className="known-id-values">
                <span>显示与添加：</span><span><b>推荐等级</b> {q.recommended}</span>
                <span><b>转手次数</b> {q.transfers}</span>
              </div>
              <small>张数和条件只影响搜索，不影响按 ID 查看。</small>
            </div>
            <div className="direct-seed" data-preview-state={knownPreview.kind}>
              <label>
                已知绘卷 ID
                <input
                  aria-label="已知绘卷ID"
                  value={direct}
                  onChange={(e) => setDirect(e.target.value)}
                  placeholder="输入绘卷 ID"
                />
              </label>
              <button
                disabled={busy}
                onClick={() => {
                  const seed = parseKnownScrollId(direct);
                  if (seed === null) {
                    setStatus("请输入 0–4294967295 范围内的绘卷 ID。");
                    return;
                  }
                  // Bind the result to the values used for this request even
                  // when the form changes before its response arrives.
                  const requested = structuredClone(q);
                  if (desktop) {
                    if (!pc30001 && requested.ng >= 4) {
                      void nativeSearch(false, true);
                      return;
                    }
                    setAuxiliaryBusy(true);
                    setBusy(true);
                    void previewSeed(
                      seed,
                      requested.rarity,
                      requested.level,
                      false,
                      requested.enemyVariant,
                      requested.ng,
                      {revision:requested.revision,calamity_extra:requested.calamityExtra,record_type:requested.record_type},
                    )
                      .then((sample) => {
                        resultDetail.current?.scrollTo({ top: 0 });
                        setResults([sample]);
                        setSubmitted(requested);
                        setResultOrigin("known_id");
                        setIndex(0);
                        setResumeAvailable(false);
                        setStatus("已找到该绘卷。");
                      })
                      .catch((e) => setStatus(String(e)))
                      .finally(() => { setAuxiliaryBusy(false); setBusy(false); });
                    return;
                  }
                  const sample = data.samples.find(
                    (s) => Number(s.seed) === seed && s.rarity === requested.rarity,
                  );
                  if (sample) {
                    setResultOrigin("demo_known_id");
                    setResults([sample]);
                    setIndex(0);
                    setSubmitted(requested);
                    setStatus("已找到该绘卷。");
                  } else setStatus("此预览暂不支持该绘卷 ID。");
                }}
              >
                查看
              </button>
              {knownPreview.kind === "stale" && (
                <p className="known-id-stale" role="status">ID 或生成设置已变化，请重新查看；当前预览仍使用先前设置。</p>
              )}
            </div>
            </Disclosure>
          </section>
        </main>
        <aside
          className="result-pane"
          tabIndex={0}
          aria-label="绘卷结果浏览"
          onKeyDown={(e) => {
            if ((e.target as HTMLElement).matches("input,select,textarea"))
              return;
            const next = e.key === "ArrowRight" || e.key === "ArrowDown";
            if (next || e.key === "ArrowLeft" || e.key === "ArrowUp") {
              e.preventDefault();
              stepResult(next ? 1 : -1);
            }
          }}
        >
          <header>
            <h2>
              <span className="step" aria-hidden="true">4</span>选一张 <small>{results.length} 张</small>
            </h2>
            <button
              disabled={!history.length || busy}
              onClick={() => open("最近三批")}
            >
              历史
            </button>
            <Select
              label="结果排序"
              disabled={!pc30001 && submitted.ng >= 4}
              value={sortMode}
              options={[
                ["primary", "主词条评分 ↓"],
                ["secondary", "副词条平均分 ↓"],
                ["all", "全部词条平均分 ↓"],
              ]}
              onChange={sortResults}
            />
          </header>
          <div className="result-choice" ref={resultBrowser}>
          <div className="result-heading">
          <div className="result-context">
            {!resultSource
              ? ""
              : knownPreview.kind === "pending"
                ? "正在生成 ID 预览…"
                : knownPreview.kind === "stale"
                  ? "生成设置已修改，请重新查看该 ID"
                : dirty && !isKnownIdPreview(resultOrigin)
                  ? "条件已修改，请重新搜索"
                : submittedType ? <>
                    <span>{resultSource}</span> · <span>{submittedType.type}</span>
                    {submittedType.tier && <> · <span>{submittedType.tier}</span></>}
                    {" · R" + submitted.rarity} <span>{colors[submitted.rarity]}</span>
                  </> : `${resultSource} · ${scrollJourneyLabel(submitted.ng)} · R${submitted.rarity} ${colors[submitted.rarity]}`}
          </div>
          {results.length > 0 && (
            <div className="result-paging">
              <button
                aria-label="上一张绘卷"
                disabled={!index}
                onClick={() => setIndex(index - 1)}
              >
                ‹
              </button>
              <label>
                第{" "}
                <input
                  aria-label="跳转到第几张"
                  type="number"
                  min="1"
                  max={results.length || 1}
                  value={index + 1}
                  onChange={(e) => {
                    const n = e.target.valueAsNumber;
                    if (Number.isInteger(n) && n >= 1 && n <= results.length)
                      setIndex(n - 1);
                  }}
                />{" "}
                / {results.length} 张
              </label>
              <button
                aria-label="下一张绘卷"
                disabled={index >= results.length - 1}
                onClick={() => setIndex(index + 1)}
              >
                ›
              </button>
            </div>
          )}
          </div>
          <div className="result-browser">
          <div className="result-scroll">
            {selected ? (
              <>
                <ResultDeck results={results} index={index} onIndex={setIndex} front={resultDetail}>
                  {(sample, current) => <ScrollCard
                    sample={sample}
                    metadata={current ? resultMetadata : undefined}
                    wanted={isKnownIdPreview(resultOrigin) ? undefined : wanted}
                    level={submitted.recommended}
                    showIds={showIds}
                  />}
                </ResultDeck>
                <div className="result-footer">
                <div className="result-tools">
                  <button
                    onClick={() => removeResults([selected])}
                  >
                    移除预览
                  </button>
                  <button
                    onClick={() => removeResults(results)}
                  >
                    清空预览
                  </button>
                  <button
                    onClick={() => {
                      setPreviewPicked([]);
                      open("管理预览");
                    }}
                  >
                    多选移除
                  </button>
                  {favoriteButton(selected)}
                </div>
                <div className="result-cart-actions">
                  <button
                    className="cart-toggle"
                    aria-label="加入购物车"
                    aria-pressed={cart.some(
                      (sample) => cartKey(sample) === cartKey(selected),
                    )}
                    disabled={busy || knownPreviewBlocked || cartPending.includes(cartKey(selected))}
                    onClick={() => {
                      if (
                        cart.some(
                          (sample) => cartKey(sample) === cartKey(selected),
                        )
                      )
                        removeCart(selected);
                      else void addCart(selected);
                    }}
                  >
                    加入购物车
                  </button>
                <button
                  className="compare-button"
                  disabled={!cart.length}
                  onClick={() => {
                    setCartSelected(cart.filter(s=>!addedKeys.includes(cartKey(s)) && !reviewedKeys.includes(cartKey(s))).map(cartKey));
                    open("购物车");
                  }}
                >
                  查看购物车（{cart.length}）
                </button>
                </div>
                </div>
              </>
            ) : resultSource && !busy ? (
              <NoResults
                steps={dirty ? [] : relaxations(q, graceName)}
                onRelax={(query) => { setQ(query); void search(false, query); }}
                onContinue={desktop && resumeAvailable && !dirty ? () => void search(true) : undefined}
                onReset={reset}
              />
            ) : !busy ? (
              <p className="results-empty">选好条件后点“开始搜索”，找到的绘卷会显示在这里。</p>
            ) : null}
          </div>
          </div>
          </div>
          <section className={"install-mode" + (desktop && installMode === "save" ? " install-save" : "")}>
            <div className="install-choice">
            <h3><span className="step" aria-hidden="true">5</span>加进游戏</h3>
            <div className="install-options">
            <label>
              <input
                type="radio"
                name="install-mode"
                aria-describedby="install-help"
                checked={installMode === "live"}
                onChange={() => {explicitDestination.current=true;setInstallMode("live")}}
              />
              直接加进正在运行的游戏
            </label>
            <label>
              <input
                type="radio"
                name="install-mode"
                aria-describedby="install-help"
                checked={installMode === "save"}
                onChange={() => {explicitDestination.current=true;setInstallMode("save")}}
              />
              写进存档文件
            </label>
            </div>
            <small id="install-help">{installMode === "live"
              ? "先读档进入游戏。加完到神社存档，才会保留。"
              : "先让游戏回到标题界面。写入前会自动备份。"}</small>
            </div>
            {desktop && installMode === "save" && <SavePicker compact />}
            <button
              className="install-current"
              disabled={!selected || retainingCurrent || busy || knownPreviewBlocked}
              onClick={() => void addCurrent()}
            >
              {selected ? "添加这张绘卷" : "先搜索并选一张绘卷"}
            </button>
          </section>
        </aside>
        </>} />
      </div>
      <div className="editor-host" hidden={page !== "editor"}>
        {pc30001Problem
          ? <StartupRecovery backup={openBackupFolder} inspect={e => shellMenu.toggle("installation", e.currentTarget)} />
          : <Editor active={page === "editor"} cart={cart} showIds={showIds} />}
      </div>
      {popup && (
        <>
          <button
            className="popup-dismiss"
            aria-label="关闭侧边菜单"
            tabIndex={-1}
            onClick={shellMenu.dismiss}
          />
          <section
            className={"side-popup" + (popup === "game" || popup === "about" ? " side-popup-wide" : popup === "settings" ? " settings-menu" : "")}
            ref={shellMenu.panel}
            tabIndex={-1}
            aria-label={popup === "settings" ? "设置菜单" : popup === "game" ? "游戏版本" : popup === "about" ? "关于与安全" : "语言菜单"}
          >
            {popup === "game" ? (
              <>
                <button className="menu-back" onClick={shellMenu.back}>
                  {shellMenu.root === "installation" ? "关闭" : "‹ 设置"}
                </button>
                <h2>游戏版本</h2>
                <GameInstallation />
              </>
            ) : popup === "about" ? (
              <>
                <button className="menu-back" onClick={shellMenu.back}>‹ 设置</button>
                <h2>关于与安全</h2>
                <div className="about-safety">
                  <h3>完全免费</h3>
                  <p>本工具免费提供，作者没有授权任何人收费售卖。如果你是付费买到的，请申请退款并举报卖家。</p>
                  <h3>只从官方渠道下载</h3>
                  {nexusEdition ? <p>这是 Nexus Mods 版，只在 Nexus Mods 的本工具页面发布。其他地方转发的文件可能被改动过：如果杀毒软件对这类文件报毒，请直接删除，再从本工具页面重新下载。</p> : <><p>官方渠道只有 GitHub 发布页和作者的 QQ 群。其他地方转发的文件可能被改动过：如果杀毒软件对这类文件报毒，请直接删除，再从官方渠道重新下载。</p>
                  <p>
                    <button className="about-link" onClick={() => { if (desktop) void window.review.openLink("updates"); else window.open(data.github + "/releases/latest", "_blank", "noopener"); }}>打开 GitHub 发布页</button>
                  </p></>}
                  <h3>它会读写什么</h3>
                  <ul>
                    <li>仁王3 的存档文件夹：修改存档前会自动备份，可以在“存档管理”里恢复。</li>
                    <li>游戏进程内存：只在你使用“游戏内实时修改”或实时添加时读写。</li>
                    <li>本工具自己的数据目录：设置、收藏、备份和日志。</li>
                  </ul>
                  {nexusEdition ? <p>这个版本不联网：没有自动更新，也不收集统计。新版本请到 Nexus Mods 的本工具页面下载。“反馈问题”生成的文件保存在你自己的电脑上，由你决定是否发送。</p> : <p>联网仅用于检查和下载更新（连接 GitHub），以及默认开启的每日匿名活跃统计（仅发送随机匿名哈希、软件版本、更新通道、界面语言和游戏版本，可在设置中随时关闭），不会上传 Steam ID、IP、存档或个人信息。“反馈问题”生成的文件保存在你自己的电脑上，由你决定是否发送。</p>}
                  <h3>关于报毒</h3>
                  {nexusEdition ? <p>修改游戏存档和内存的工具，常被杀毒软件按“行为可疑”拦截，被拦截不一定代表文件有害。Nexus Mods 的文件页会显示这个文件的扫描结果。</p> : <p>修改游戏存档和内存的工具，常被杀毒软件按“行为可疑”拦截，被拦截不一定代表文件有害。官方下载的文件可以在 GitHub 发布页核对 SHA-256；如果仍不放心，可以把文件提交到 VirusTotal 等多引擎扫描网站自行检查。</p>}
                  {nexusEdition ? <>
                    <h3>源码与完整版</h3>
                    <p className="about-source">源码公开在 GitHub 的 Master-Bayesian/Nioh3-Scroll-Generator。完整版也在那里，多了自动更新和护眼模式。</p>
                  </> : <p className="about-source">源码公开在 GitHub 上，欢迎查看。</p>}
                </div>
              </>
            ) : popup === "settings" ? (
              <div className="settings-controls">
                {accentChoices}
                {styleChoices}
                {fontScaleControl}
                <ToggleSwitch
                  label="词条原生稀有度配色"
                  checked={affixRarityColors}
                  onChange={setAffixRarityColors}
                />
                <ToggleSwitch
                  label="显示词条与敌人 ID"
                  checked={showIds}
                  onChange={setShowIds}
                />
                {desktop && (
                  <ToggleSwitch
                    label="允许使用 CPU 搜索"
                    checked={allowCpu}
                    onChange={setAllowCpu}
                  />
                )}
                {desktop && window.review?.telemetry && (
                  <div className="telemetry-setting">
                    <ToggleSwitch
                      label="匿名使用统计"
                      checked={telemetryStatus?.enabled ?? true}
                      disabled={!telemetryStatus || telemetryStatus.disabledByEnv}
                      onChange={(checked) => {
                        void updateTelemetryEnabled(window.review?.telemetry, checked).then((next) => {
                          if (next) setTelemetryStatus(next);
                        });
                      }}
                    />
                    <p className="menu-note">
                      {telemetryStatus?.disabledByEnv
                        ? "已通过环境变量禁用匿名使用统计。"
                        : "默认开启，每天仅发送一次随机匿名哈希、软件版本、更新通道、界面语言和已检测的游戏版本，绝不收集 Steam ID、IP 或存档文件，可随时关闭。"}
                    </p>
                  </div>
                )}
                <hr />
                {desktop && (
                  <button className="menu-item" data-action="open-game-installation" onClick={() => shellMenu.inspect("game")}>
                    <span>游戏版本</span>
                    <GameVersionHint />
                    <i aria-hidden="true">›</i>
                  </button>
                )}
                {desktop ? (
                  <button
                    className="menu-item"
                    disabled={feedbackState === "busy"}
                    title="生成一个反馈文件（包含版本信息和最近的操作记录，不含存档内容）"
                    onClick={() => {
                      setFeedbackState("busy");
                      void window.review
                        .exportFeedback()
                        .then(() => setFeedbackState("saved"))
                        .catch((e) => {
                          setFeedbackState("");
                          setStatus(String(e));
                        });
                    }}
                  >
                    <span>反馈问题</span>
                  </button>
                ) : (
                  <button className="menu-item" onClick={() => void copy(logs.current.join("\n"))}>
                    <span>复制日志</span>
                  </button>
                )}
                {feedbackState === "saved" && <FeedbackSaved onDismiss={() => setFeedbackState("")} />}
                {desktop && window.support?.resetTool && (
                  <button className="menu-item" data-action="reset-tool" disabled={resetState === "busy"}
                    onClick={() => { setResetError(""); setResetState(resetState ? "" : "confirm"); }}>
                    <span>重置工具</span>
                  </button>
                )}
                {resetState !== "" && (
                  <div className="reset-tool">
                    <p>工具卡住、按钮没反应或一直提示先处理上一次操作时使用。请先关闭游戏。重置会把以前留下的操作记录移到数据目录的 reset-archive 文件夹，然后重新打开界面；存档备份、收藏和设置都会保留。</p>
                    <div>
                      <button className="primary" data-action="confirm-reset-tool" disabled={resetState === "busy"}
                        onClick={() => requestDeparture("reload", () => {
                          setResetState("busy");
                          setResetError("");
                          void window.support.resetTool!()
                            .then(() => {
                              try {
                                clearArchivedOperations(localStorage);
                              } catch {
                                // The records are archived; the page reload still starts clean.
                              }
                              location.reload();
                            })
                            .catch((error) => { setResetState("confirm"); setResetError(errorText(error)); });
                        }, setResetError)}>确认重置</button>
                      <button disabled={resetState === "busy"} onClick={() => setResetState("")}>取消</button>
                    </div>
                    <Notice text={resetError} />
                  </div>
                )}
                {!nexusEdition && <button
                  className="menu-item" data-action="open-update-check"
                  onClick={() => {
                    if (desktop) {
                      shellMenu.dismiss();
                      open("检查更新");
                    } else
                      window.open(
                        data.github + "/releases/latest",
                        "_blank",
                        "noopener",
                      );
                  }}
                >
                  <span>检查更新</span>
                </button>}
                <button className="menu-item" data-action="open-about" onClick={() => shellMenu.inspect("about")}>
                  <span>关于与安全</span>
                  <i aria-hidden="true">›</i>
                </button>
              </div>
            ) : (
              <>
                <h2>界面语言</h2>
                {(
                  [
                    ["zh-CN", "简体中文"],
                    ["en-US", "English"],
                    ["ja-JP", "日本語"],
                  ] as const
                ).map(([value, label]) => (
                  <button
                    key={value}
                    className={locale === value ? "current-language" : ""}
                    onClick={() => {
                      setUiLocale(value);
                      shellMenu.dismiss();
                    }}
                  >
                    {label}
                    {locale === value ? " ✓" : ""}
                  </button>
                ))}
              </>
            )}
            {popup === "settings" && !nexusEdition && <SettingsSupport onClose={shellMenu.dismiss} />}
          </section>
        </>
      )}
      {page === "forecast" && !pc30001Problem && <AffixForecastHub />}
      {page === "favorites" && (
        <main className="favorites-page">
          <div className="favorites-review">
            <div className="page-bar favorites-toolbar">
              <h2>收藏夹</h2>
              <p>{favorites.length} / 50 张绘卷</p>
              {favorites.length > 0 && (
                <Finder
                  label="搜索收藏夹中的绘卷 ID、词条、恩宠或敌人"
                  value={favoriteFind}
                  set={setFavoriteFind}
                />
              )}
            </div>
            {!favorites.length && <p className="empty-state">点击绘卷旁的 ☆ 即可收藏。</p>}
            {favorites.length > 0 && !visibleFavorites.length && (
              <p className="empty-list empty-state">收藏夹中没有匹配的绘卷。</p>
            )}
            <div className="compare-grid">
              {visibleFavorites.map(({ sample: s, kind }) => (
                <div className="collection-card-item favorite-card" key={cartKey(s)} data-favorite-preview={kind}>
                  {kind === "current" || kind === "refreshed" ? <>
                    {kind === "refreshed" && <p className="favorite-preview-note">
                      已按当前版本重新预览，原收藏未改动。
                    </p>}
                    <ScrollCard sample={s} level={submitted.recommended} />
                  </> : <div className="favorite-preview-note" role="status">
                    <strong>R{s.rarity} · ID {s.seed}</strong>
                    <p>{kind === "refreshing" ? "正在重新预览旧版收藏…" : "暂时无法重新预览，原收藏已保留。"}</p>
                  </div>}
                  <div className="collection-actions">
                    {favoriteButton(s)}
                    {kind === "unavailable" ? <button onClick={retryFavorite}>重试</button> : (
                      <button
                        disabled={kind === "refreshing" || cart.some((c) => cartKey(c) === cartKey(s))}
                        onClick={() => void addCart(s)}
                      >
                        加入购物车
                      </button>
                    )}
                    <button onClick={() => void copyText(s.seed)}>
                      复制 ID
                    </button>
                    <button onClick={() => void copyText("R" + s.rarity)}>
                      复制稀有度
                    </button>
                    <button
                      onClick={() => void copyText(s.seed + " · R" + s.rarity)}
                    >
                      复制 ID 和稀有度
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </main>
      )}
      {page === "backups" && <BackupManager />}
      {page === "equipment" && <CharacterEditor showIds={showIds} optimizerRequest={optimizerRequest}
        onOpenShuraJade={desktop ? mode => { setJadeStartMode(mode); setPlayerStart("shura_jade"); setPage("player"); } : undefined} />}
      {page === "player" && desktop && <PlayerEditor initialSection={playerStart} jadeMode={playerStart === "shura_jade" ? jadeStartMode : "save"} onBusy={setPlayerBusy} />}
      {page === "visual" && desktop && <section className="visual-page"><h2>护眼模式</h2><VisualAddonPanel /></section>}
      {page === "skill-capacity" && desktop && <SkillCapacity />}
      <div className="toast" role="status" hidden={!toast}>
        {toast}
        <button aria-label="关闭提示" onClick={() => setToast("")}>
          ×
        </button>
      </div>
      <BetaStartupNotice
        open={betaNoticeOpen}
        version={appVersion}
        onClose={handleBetaNoticeClose}
        onOpenBackups={() => {
          if (!pc30001Problem) setPage("backups");
        }}
        onOpenGithub={() => {
          if (desktop) void window.review.openLink("github");
          else window.open(data.github, "_blank", "noopener");
        }}
        onJoinGroup={() => {
          void joinGroup();
          if (desktop) void window.review.openLink("qq");
          else window.open(qqUrl, "_blank", "noopener");
        }}
      />
      <dialog
        ref={dialog}
        {...dialogBackdropDismiss}
        onClose={handleDialogClose}
      >
        <header>
          <h2>{modal}</h2>
          <button aria-label="关闭窗口" onClick={() => dialog.current?.close()}>
            ×
          </button>
        </header>
        {modal === "管理预览" ? (
          <section className="preview-management">
            {results.map((sample) => (
              <label key={sample.seed}>
                <input
                  type="checkbox"
                  checked={previewPicked.includes(sample.seed)}
                  onChange={(e) =>
                    setPreviewPicked(
                      e.target.checked
                        ? [...previewPicked, sample.seed]
                        : previewPicked.filter((s) => s !== sample.seed),
                    )
                  }
                />
                绘卷 ID {sample.seed} · {sample.effects[0]?.name}
              </label>
            ))}
            <button
              disabled={!previewPicked.length}
              onClick={() => {
                removeResults(results.filter((s) => previewPicked.includes(s.seed)));
                dialog.current?.close();
              }}
            >
              移除所选 {previewPicked.length} 张预览
            </button>
          </section>
        ) : modal === "检查更新" ? (
          <Updates onClose={() => dialog.current?.close()}
            beforeApply={apply => requestDeparture("exit", apply, setToast)} />
        ) : modal === "最近三批" ? (
          <div className="history-pages">
            {history.map((page) => (
              <section key={page.id}>
                <h3>
                  {page.time} · {localize(scrollJourneyLabel(page.query.ng))} · {page.samples.length} 张
                </h3>
                <div className="compare-grid">
                  {page.samples.map((sample) => (
                    <div className="collection-card-item" key={sample.seed}>
                      <ScrollCard
                        sample={sample}
                        level={page.query.recommended}
                      />
                      <div className="collection-actions">
                        <button
                          disabled={cart.some(
                            (s) =>
                              s.seed === sample.seed &&
                              s.rarity === sample.rarity,
                          )}
                          onClick={() => void addCart(sample)}
                        >
                          加入购物车
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            ))}
          </div>
        ) : modal === "实时添加记录" ? (
          <BatchReviewDialog onAdded={recordAdded} onReviewed={recordReviewed}
            available={cart.map(cartKey)} onSelectRemaining={remaining}/>
        ) : modal === "添加当前绘卷" && directAdd ? (
          <div className="current-add-review">
            <p className="current-add-summary">
              绘卷 ID <strong>{directAdd.sample.seed}</strong> · R{directAdd.sample.rarity}
              {" · "}{directAdd.mode === "live" ? "游戏内实时添加" : "添加到存档"}
            </p>
            {showSharingAdvice && <SharingAdvice samples={[directAdd.sample]} />}
            {desktop ? (
              <DesktopCartActions
                samples={[directAdd.sample]}
                mode={directAdd.mode}
                query={directAdd.query}
                onAdded={recordAdded}
                onReviewed={recordReviewed}
                autoPrepare
              />
            ) : <p>此界面预览暂不执行游戏或存档写入。</p>}
          </div>
        ) : modal === "购物车" ? (
          <div className="cart-review">
            <p>
              {cart.length} 张绘卷，已勾选{" "}
              {cart.filter((s) => cartSelected.includes(cartKey(s))).length} 张
              · {installMode === "live" ? "游戏内实时添加" : "添加到存档"}
            </p>
            {showSharingAdvice && <SharingAdvice samples={cart.filter(s => cartSelected.includes(cartKey(s)))} />}
            <div className="compare-grid">
              {cart.map((s) => (
                <div className="collection-card-item" key={cartKey(s)}>
                  <label className="cart-check">
                    {addedKeys.includes(cartKey(s)) && (
                      <strong>已添加 · </strong>
                    )}
                    <input
                      type="checkbox"
                      aria-label={"勾选绘卷" + s.seed}
                      checked={cartSelected.includes(cartKey(s))}
                      onChange={(e) =>
                        setCartSelected(
                          e.target.checked
                            ? [...cartSelected, cartKey(s)]
                            : cartSelected.filter((k) => k !== cartKey(s)),
                        )
                      }
                    />
                    选择此绘卷
                  </label>
                  <ScrollCard sample={s} level={submitted.recommended} />
                  <div className="collection-actions">
                    {favoriteButton(s)}
                    <button onClick={() => removeCart(s)}>移出购物车</button>
                  </div>
                </div>
              ))}
            </div>
            {desktop ? (
              <DesktopCartActions
                samples={cart.filter((s) => cartSelected.includes(cartKey(s)))}
                mode={installMode}
                query={q}
                onAdded={recordAdded}
                onReviewed={recordReviewed}
                available={cart.map(cartKey)}
                onSelectRemaining={remaining}
              />
            ) : (
              <button
                disabled={!cart.some((s) => cartSelected.includes(cartKey(s)))}
                onClick={() =>
                  setToast(
                    "已选择 " +
                      cart.filter((s) => cartSelected.includes(cartKey(s)))
                        .length +
                      " 张绘卷；此界面预览暂不执行游戏或存档写入。",
                  )
                }
              >
                添加所选（
                {cart.filter((s) => cartSelected.includes(cartKey(s))).length}）
              </button>
            )}
          </div>
        ) : modal === "绘卷比较" ? (
          <div className="compare-grid">
            {results
              .filter((s) => comparison.includes(s.seed))
              .map((s) => (
                <div className="collection-card-item" key={s.seed}>
                  <ScrollCard
                    sample={s}
                    level={submitted.recommended}
                  />
                </div>
              ))}
          </div>
        ) : modal === "敌人组合" ? (
          <div className="modal-body enemy-combination-help">
            <h3>必含</h3>
            <p>
              每个设为“必含”的敌人都必须出现在结果中。例如同时选择古笼火和肉瘤怪，结果必须同时包含两者。
            </p>
            <h3>任选组</h3>
            <p>
              同一任选组只需出现其中一个敌人。例如把古笼火和肉瘤怪放入“任选组 1”，出现任意一个就符合。
            </p>
            <h3>多个条件怎样计算？</h3>
            <p>
              每个必含条件和每个任选组都要分别满足；绘卷中可以同时出现没有选择的其他敌人。
            </p>
            <h3>游戏里有哪些敌人组合？</h3>
            <p>每张绘卷的敌人只会是下面三种结构之一：</p>
            <table className="enemy-structure-table">
              <thead>
                <tr><th>结构</th><th>约占</th><th>敌人构成</th></tr>
              </thead>
              <tbody>
                <tr><td>中高手</td><td>40%</td><td>只有中手和高手，共 2～3 个，其中至少 1 个高手</td></tr>
                <tr><td>低手 + 高手</td><td>40%</td><td>若干低手，外加最多 1 个高手，没有中手</td></tr>
                <tr><td>纯低手</td><td>20%</td><td>只有低手</td></tr>
              </tbody>
            </table>
            <p>所以：</p>
            <ul>
              <li>低手和中手不会出现在同一张绘卷里；</li>
              <li>有低手的绘卷最多只有 1 个高手；</li>
              <li>中手和高手合计最多 3 个（例如三个高手可以，四个不行），中手最多 2 个。</li>
            </ul>
            <p className="muted">
              低／中／高是游戏给敌人分的组，不代表强弱。必含敌人违反这些规则时会直接提示，不必等搜索跑完；符合规则也只代表“有可能”，是否真有这样的绘卷仍以搜索结果为准。任选组和常世同行追加的敌人不参与这项检查。
            </p>
          </div>
        ) : (
          <div className="modal-body">
            <p>
              在左边搜索，或按类型挑选，点“＋”加进“我要的绘卷”。当前周目和稀有度没有的条件也会列出来，点右边的按钮就能切换并添加。
            </p>
            <h3>怎样组合词条？</h3>
            <p>
              “必含”：每个选中的词条都要有。例如同时添加体力和幸运，结果必须同时有这两项。
            </p>
            <p>
              “任选组”：同组中有一项就可以。例如把体力和幸运放进“任选组
              1”，有体力或有幸运都可以。
            </p>
            <p>把一个词条拖到另一个的中央，也能分到同一组；拖出来就取消。</p>
            <h3>想指定第一条词条？</h3>
            <p>
              不勾选“不限定第一条词条”时，列表最前面的 1～3 项是第一条词条的备选，符合其中一项即可。拖动词条可以调整顺序。
            </p>
            <p>
              如果选了两个备选，并勾选“未选为主时，副词条也要有”，就会寻找这样的绘卷：一项在第一条，另一项在副词条。
            </p>
            <h3>规则数值怎么选？</h3>
            <p>
              选择“全部接受”，表示这条规则的任何数值都可以；也可以指定某个数值。选好后点“＋”加入条件，不需要时在上方移除。
            </p>
          </div>
        )}
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
