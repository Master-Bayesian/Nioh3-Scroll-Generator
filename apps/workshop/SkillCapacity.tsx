import React, {useEffect, useMemo, useState, useSyncExternalStore} from "react";
import type {SkillCapacityResult} from "../desktop/src/skill-capacity-api";
import {SavePicker} from "./CartActions";
import {resourceEpoch} from "../tauri/pc30001-data";
import {sessionOwner, sessionRead, requireReportSource} from "../desktop/src/session-reads";
import {saveSession} from "./save-workspace";
import {localizeFormat, useUiLocale} from "./presentation";
import {CapacityMap} from "./SkillCapacityMap";
import {CapacityMarkers, useCapacityMarkers} from "./SkillCapacityMarkers";
import {CollectionList} from "./SkillCapacityCollections";
import {MissionRewards, SudamaRewards} from "./SkillCapacityRewards";
import {categories, shopPlaythroughLabel, targetLabel} from "./skill-capacity-labels";
import {capacityIndex, firstMissingEra, shopItems, sudamaScope, sourceLabels} from "./skill-capacity-model";
import type {Era, EraIndex, RegionKey, Report} from "./skill-capacity-model";
import {collectionItems, unfinished, type CollectionKind} from "./skill-capacity-collections";
import "./skill-capacity.css";

type ReadState = "reading" | "ready" | "failed" | "stale";

function CapacityTitle({refresh, busy}: {refresh?: () => void; busy?: boolean}) {
  return <header className="page-bar skill-capacity-toolbar">
    <div><h2>技能容量</h2></div>
    <div className="capacity-actions">
      <SavePicker compact refresh={false} />
      {refresh && <button data-capacity-refresh disabled={busy} onClick={refresh}>刷新技能容量</button>}
    </div>
  </header>;
}

export function SkillCapacity() {
  useUiLocale();
  const session = useSyncExternalStore(saveSession!.subscribe, saveSession!.getSnapshot);
  const {selected} = session;
  const owner = sessionOwner(session,resourceEpoch);
  return <main className="skill-capacity-page">
    {selected && owner ? <SaveReport key={owner} owner={owner} source={session.inventory!.source_sha256} saveId={selected.save_id} /> :
      <><CapacityTitle /><p>请选择角色存档</p></>}
  </main>;
}

const reports = sessionRead<SkillCapacityResult>();
function SaveReport({saveId, owner, source}: {saveId: string; owner:string; source:string}) {
  const [report, setReport] = useState<SkillCapacityResult>();
  const [revision, setRevision] = useState(0);
  const [state, setState] = useState<ReadState>("reading");
  useEffect(() => {
    let active = true;
    void reports.read(owner,async () => {
      const result = await window.operations.execute({method: "save.skill_capacity", params: {save_id: saveId}});
      if (!("skill_capacity" in result)) throw new Error("SKILL_CAPACITY_RESPONSE");
      return requireReportSource(result, source);
    },revision > 0).then(result => {
      if (active && sessionOwner(saveSession!.getSnapshot(),resourceEpoch) === owner) {
        React.startTransition(() => { setReport(result); setState("ready"); });
      }
    }).catch(error => {
      if (!active) return;
      if (String(error).includes("SOURCE_STALE")) { setReport(undefined); setState("stale"); }
      else setState("failed");
    });
    return () => { active = false; };
  }, [saveId, owner, source, revision]);
  return <>
    <CapacityTitle busy={state === "reading"} refresh={() => {
      if (state === "stale") {
        const current = saveSession!.getSnapshot();
        if (current.busy || current.plan || current.uncertainOperationId || sessionOwner(current,resourceEpoch) !== owner) return;
        void saveSession!.refresh().catch(() => {});
        return;
      }
      setState("reading");
      setRevision(value => value + 1);
    }} />
    {state === "reading" && <p className="capacity-status" role="status">正在读取技能容量…</p>}
    {state === "stale" && <p className="capacity-status" role="alert">重新读取存档后重试。</p>}
    {state === "failed" && <p className="capacity-status" role="alert">
      {report ? "刷新失败，仍显示上一次读取的技能容量。" : "无法读取此存档的技能容量。"}
    </p>}
    {report && <CapacityReport report={report} />}
  </>;
}

function Summary({summary}: {summary: Report["summary"]}) {
  const gaps = summary.filter(row => row.gap_notes !== 0);
  return <>
    <div className="skill-capacity-summary">
      {Object.keys(categories).map(category => {
        const row = summary.find(row => row.category === category);
        if (!row) return null;
        return <section key={row.category} data-category={row.category}>
          <header><h3>{categories[row.category]}</h3><strong>{row.total}</strong></header>
          <div className="capacity-note-label">
            <span className="capacity-note-meter" aria-hidden="true">
              {[1, 2, 3, 4].map(step => <i key={step} data-filled={row.notes_held >= step} />)}
            </span>
            <span>{localizeFormat("持有手记 {count}（每 4 本增加 1 点）", {count: row.notes_held})}</span>
          </div>
          <small>{localizeFormat("持有传书 {count}", {count: row.scrolls_held})}</small>
        </section>;
      })}
    </div>
    {gaps.length > 0 && <p className="skill-capacity-gap" role="status">
      <strong>容量记录差额（按手记计）</strong>
      {gaps.map(row => <span key={row.category}>{categories[row.category]} {row.gap_notes > 0 ? "+" : ""}{row.gap_notes}</span>)}
    </p>}
  </>;
}

const modules = [
  {id: "map", name: "地图与探索"},
  {id: "mission", name: "任务奖励"},
  {id: "sudama", name: "魑魅交换"},
  {id: "wraith", name: "地狱附身"},
  {id: "book", name: "技能书"},
  {id: "text", name: "装备制作书"},
] as const;
const collectionModules: readonly CollectionKind[] = ["wraith", "book", "text"];
type Module = (typeof modules)[number]["id"];

function tabKeys(event: React.KeyboardEvent<HTMLDivElement>) {
  const steps: Record<string, number> = {ArrowLeft: -1, ArrowRight: 1};
  if (!(event.key in steps) && event.key !== "Home" && event.key !== "End") return;
  const tabs = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('button[role="tab"]:enabled')];
  const current = tabs.indexOf(event.target as HTMLButtonElement);
  if (current < 0) return;
  event.preventDefault();
  const next = event.key === "Home" ? 0 : event.key === "End" ? tabs.length - 1 :
    (current + steps[event.key] + tabs.length) % tabs.length;
  tabs[next].focus();
  tabs[next].click();
}

function EraTabs({index, era, select}: {index: EraIndex[]; era: Era; select: (era: Era) => void}) {
  return <div className="capacity-era-section">
    <div className="capacity-era-tabs" role="tablist" aria-label="选择时代" onKeyDown={tabKeys}>
      {index.map(({era: candidate, eligible, targets, completed, missing}) => <button key={candidate.folder}
        role="tab" id={`capacity-era-${candidate.folder}`} aria-controls="capacity-map-era-panel"
        aria-selected={candidate === era} tabIndex={candidate === era ? 0 : -1}
        disabled={!eligible} onClick={() => select(candidate)}>
        <strong>{candidate.folder === "shimabara" ? "岛原 · DLC2" : candidate.name}</strong>
        {!eligible ? <small className="capacity-dlc" title="需要游戏版本 3.0.1.0 或更高版本">3.0.1.0+</small> : targets.length ? <>
          <progress aria-label="地图与探索进度" value={completed} max={targets.length} />
          <span className="capacity-era-count">
            <span>{localizeFormat("{done}/{total} 已完成", {done: completed, total: targets.length})}</span>
            <span data-missing={missing > 0}>{localizeFormat("{count} 项未完成", {count: missing})}</span>
          </span>
        </> : <small>无追踪项目</small>}
      </button>)}
    </div>
    <small className="capacity-era-scope">进度包含地图收集品和探索奖励</small>
  </div>;
}

const indexes = new WeakMap<SkillCapacityResult, ReturnType<typeof capacityIndex>>();
function CapacityReport({report}: {report: SkillCapacityResult}) {
  const progress = report.skill_capacity;
  const index = useMemo(() => {
    const previous = indexes.get(report);
    if (previous) return previous;
    const next = capacityIndex(report);
    indexes.set(report,next);
    return next;
  }, [report]);
  const [eraChoice, setEraChoice] = useState<Era>(() => firstMissingEra(index));
  const entry = index.find(entry => entry.era === eraChoice && entry.eligible) ?? index[0];
  const {era} = entry;
  const [module, setModule] = useState<Module>("map");
  const [missingOnly, setMissingOnly] = useState(true);
  const [source, setSource] = useState("");
  const [reward, setReward] = useState("");
  const [missionEra, setMissionEra] = useState<"all" | Era["folder"]>(() => firstMissingEra(index).folder);
  const [playthrough, setPlaythrough] = useState("");
  const [search, setSearch] = useState("");
  const [shopPlaythrough, setShopPlaythrough] = useState("");
  const [collectionSearch, setCollectionSearch] = useState("");
  const collections = useMemo(() => report.collections && collectionItems(report.collections), [report.collections]);
  const collection = collectionModules.find(kind => kind === module);
  const [selection, setSelection] = useState<Partial<Record<Era["folder"], string>>>({});
  const [regionView, setRegionView] = useState<{era: Era; region: RegionKey}>();
  const markerController = useCapacityMarkers();
  if (regionView && regionView.era !== era) setRegionView(undefined);
  const regionScope = regionView?.era === era ? regionView.region : undefined;
  const selectedKey = selection[era.folder];
  const regionTargets = entry.targets.filter(target => regionScope === undefined || target.region === regionScope);
  const scopedSelection = regionTargets.find(target => target.key === selectedKey);
  const visibleTargets = regionTargets.filter(target => (!source || source === target.source) &&
    (!reward || reward === target.reward.category) && (!missingOnly || !target.completed));
  const collected = missingOnly && scopedSelection?.completed ? scopedSelection : undefined;
  const visibleSelection = module === "map" ? visibleTargets.find(target => target.key === selectedKey) : undefined;
  const eligibleMissionEntry = missionEra === "all"
    ? undefined
    : index.find(item => item.eligible && item.era.folder === missionEra);
  const effectiveMissionEra = missionEra === "all" ? "all" : (eligibleMissionEntry?.era.folder ?? era.folder);
  const missionScopeEra = eligibleMissionEntry?.era ?? era;

  function changeRegionScope(region: RegionKey | undefined) {
    setRegionView(region === undefined ? undefined : {era, region});
    if (region !== undefined && entry.targets.find(target => target.key === selectedKey)?.region !== region) {
      setSelection(previous => ({...previous, [era.folder]: undefined}));
    }
  }
  const markers = markerController.live
    ? markerController.live.markers.filter(marker => marker.era === era.marker)
    : progress.markers.filter(marker => marker.group_value === era.marker);
  const sources = [...new Set(index.flatMap(entry => entry.targets.map(target => target.source)))];
  const playthroughs = [...new Set(progress.missions.flatMap(mission => mission.slots.map(slot => slot.playthrough)))].sort((a,b) => a-b);
  const shops = useMemo(() => shopItems(progress.shops), [progress.shops]);
  const shopPlaythroughs = [...new Set(shops.map(shop => shop.playthrough))].sort((a, b) => a - b);
  function empty(missing: number, visible: number, total?: number) {
    if (visible > 0) return null;
    if (missingOnly && missing === 0 && total !== 0) return <div className="capacity-empty">
      <span>此范围没有待完成项目。</span><button onClick={() => setMissingOnly(false)}>显示全部</button>
    </div>;
    return <p className="capacity-empty">无匹配项目</p>;
  }

  return <>
    <Summary summary={progress.summary} />
    <div className="capacity-era-panel">
      <div className="capacity-module-tabs" role="tablist" aria-label="技能容量分类" onKeyDown={tabKeys}>
        {modules.map(item => <button key={item.id} role="tab" id={`capacity-module-${item.id}`}
          aria-selected={module === item.id} aria-controls={`capacity-panel-${item.id}`}
          tabIndex={module === item.id ? 0 : -1} onClick={() => setModule(item.id)}>
          <span>{item.name}</span>
          {collections && item.id in collections && unfinished(collections[item.id as CollectionKind]) > 0 &&
            <span className="capacity-tab-count">{unfinished(collections[item.id as CollectionKind])}</span>}
        </button>)}
      </div>
      <section className="capacity-module-panel" id="capacity-panel-map"
        role="tabpanel" aria-labelledby="capacity-module-map" hidden={module !== "map"}>
        <EraTabs index={index} era={era} select={setEraChoice} />
        <div className="capacity-filters">
          <label className="capacity-missing-toggle">
            <input type="checkbox" checked={missingOnly} onChange={event => setMissingOnly(event.target.checked)} />
            仅显示未完成
          </label>
          <label>来源类型<select aria-label="来源类型" value={source} onChange={event => setSource(event.target.value)}>
            <option value="">全部来源</option>
            {sources.map(source => <option key={source} value={source}>{sourceLabels[source]}</option>)}
          </select></label>
          <label>奖励类别<select aria-label="奖励类别" value={reward} onChange={event => setReward(event.target.value)}>
            <option value="">全部类别</option>
            {Object.entries(categories).map(([key, name]) => <option key={key} value={key}>{name}</option>)}
          </select></label>
        </div>
        <div className="capacity-map-era-panel" role="tabpanel" id="capacity-map-era-panel" aria-labelledby={`capacity-era-${era.folder}`}>
          <p className="capacity-sr-only" role="status">{collected ? "已领取选中的奖励，已从未完成列表移除。" : visibleSelection ?
            targetLabel(visibleSelection, entry.regions.find(region => region.key === visibleSelection.region)?.name ?? "") : ""}</p>
          <CapacityMap entry={entry} calibration={report.map_calibration} targets={visibleTargets} selected={visibleSelection}
            regionScope={regionScope} onRegionScopeChange={changeRegionScope}
            onSelect={target => setSelection(previous => ({...previous, [era.folder]: target.key}))}
            collected={collected} markers={markers} active={module === "map"} empty={empty} />
        </div>
      </section>
      <section className="capacity-module-panel" id="capacity-panel-mission"
        role="tabpanel" aria-labelledby="capacity-module-mission" hidden={module !== "mission"}>
        <div className="capacity-filters">
          <label className="capacity-missing-toggle">
            <input type="checkbox" checked={missingOnly} onChange={event => setMissingOnly(event.target.checked)} />
            仅显示未完成
          </label>
          <label>时代<select aria-label="时代" value={effectiveMissionEra} onChange={event => setMissionEra(event.target.value as "all" | Era["folder"])}>
            <option value="all">全部时代</option>
            {index.filter(item => item.eligible).map(({era: candidate}) => <option key={candidate.folder} value={candidate.folder}>
              {candidate.folder === "shimabara" ? "岛原 · DLC2" : candidate.name}
            </option>)}
          </select></label>
          <label>周目<select aria-label="周目" value={playthrough} onChange={event => setPlaythrough(event.target.value)}>
            <option value="">全部周目</option>
            {playthroughs.map(count => <option key={count} value={count}>{localizeFormat("第 {count} 周目", {count})}</option>)}
          </select></label>
          <label>任务名称<input type="search" value={search} onChange={event => setSearch(event.target.value)} /></label>
        </div>
        {module === "mission" && <MissionRewards index={index} report={progress} era={missionScopeEra} allEras={effectiveMissionEra === "all"}
          playthrough={playthrough} search={search} missingOnly={missingOnly} empty={empty} />}
      </section>
      <section className="capacity-module-panel" id="capacity-panel-sudama"
        role="tabpanel" aria-labelledby="capacity-module-sudama" hidden={module !== "sudama"}>
        <div className="capacity-filters">
          <label className="capacity-missing-toggle">
            <input type="checkbox" checked={missingOnly} onChange={event => setMissingOnly(event.target.checked)} />
            仅显示未完成
          </label>
          <label>周目<select aria-label="周目" value={shopPlaythrough} onChange={event => setShopPlaythrough(event.target.value)}>
            <option value="">全部周目</option>
            {shopPlaythroughs.map(count => <option key={count} value={count}>{shopPlaythroughLabel(count)}</option>)}
          </select></label>
        </div>
        {module === "sudama" && <SudamaRewards scope={sudamaScope(shops, shopPlaythrough, missingOnly)} empty={empty} />}
      </section>
      {collectionModules.map(kind => <section key={kind} className="capacity-module-panel" id={`capacity-panel-${kind}`}
        role="tabpanel" aria-labelledby={`capacity-module-${kind}`} hidden={module !== kind}>
        {module === kind && (collections ? <>
          <div className="capacity-filters">
            <label className="capacity-missing-toggle">
              <input type="checkbox" checked={missingOnly} onChange={event => setMissingOnly(event.target.checked)} />
              仅显示未完成
            </label>
            <label>名称或来源<input type="search" value={collectionSearch} onChange={event => setCollectionSearch(event.target.value)} /></label>
          </div>
          <CollectionList kind={kind} items={collections[kind]} search={collectionSearch} missingOnly={missingOnly}
            olderSave={report.collections!.older_save} showAll={() => setMissingOnly(false)} />
        </> : <p className="capacity-empty">这个存档的收集记录读不出来。请先在游戏里存一次档，再点刷新。</p>)}
      </section>)}
    </div>
    {!collection && <CapacityMarkers controller={markerController} index={index} entry={entry} report={progress}
      visibleSelection={visibleSelection} />}
  </>;
}
