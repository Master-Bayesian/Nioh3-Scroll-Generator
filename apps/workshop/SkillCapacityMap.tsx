import React, {useEffect, useLayoutEffect, useRef, useState} from "react";
import type {SkillCapacityResult} from "../desktop/src/skill-capacity-api";
import {localize, localizeFormat} from "./presentation";
import {project, sourceGroup, sourceLabels} from "./skill-capacity-model";
import type {Bounds, EraIndex, Region, RegionKey, Surface, Target} from "./skill-capacity-model";
import {Reward, targetLabel} from "./skill-capacity-labels";

type Camera = {x: number; y: number; scale: number};
type MapPack =
  | {kind: "checking" | "absent" | "unavailable"}
  | {kind: "verified"; image: string};
type Marker = {x: number; z: number};

function useMapPack(folder: string) {
  const [read, setRead] = useState<{folder: string; revision: number; pack: MapPack}>();
  const [revision, setRevision] = useState(0);
  const [schematic, setSchematic] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState(false);
  const importingRef = useRef(false);
  const current = read?.folder === folder && read.revision === revision;
  const pack: MapPack = current ? read.pack : {kind: "checking"};
  const image = pack.kind === "verified" && !schematic ? pack.image : undefined;

  useEffect(() => {
    let active = true;
    void window.review.skillCapacityMap({action: "image", era: folder}).then(result => {
      const image = result && "image" in result ? result.image : null;
      if (active) setRead({folder, revision, pack: image ? {kind: "verified", image} : {kind: "absent"}});
    }).catch(() => {
      if (active) setRead({folder, revision, pack: {kind: "unavailable"}});
    });
    return () => { active = false; };
  }, [folder, revision]);

  async function importPack() {
    if (importingRef.current) return;
    importingRef.current = true;
    setImporting(true);
    try {
      const result = await window.review.skillCapacityMap({action: "import"});
      if (result && "imported" in result) {
        setImportError(false);
        setSchematic(false);
        setRevision(value => value + 1);
      }
    } catch {
      setImportError(true);
    } finally {
      importingRef.current = false;
      setImporting(false);
    }
  }

  const status = {
    checking: "正在检查地图包…",
    absent: "示意图 · 无地图包",
    unavailable: "地图包不可用 · 示意图",
    verified: schematic ? "已验证 · 正在显示示意图" : "地图包已验证",
  }[pack.kind];
  return {
    status, image, pack, schematic, importing, importError, importPack,
    toggle: () => setSchematic(value => !value),
    failDisplay: () => setRead({folder, revision, pack: {kind: "unavailable"}}),
  };
}

function useMapNavigation(entry: EraIndex, surface: Surface, scope: RegionKey | undefined, onScopeChange: (scope: RegionKey | undefined) => void) {
  const initial = entry.targets.find(target => !target.completed && target.kind === "point") ??
    entry.targets.find(target => !target.completed) ?? entry.targets[0];
  const [opened, setOpened] = useState(() => new Set<RegionKey>(initial ? [initial.region] : []));
  const [groups, setGroups] = useState(() => new Set(initial ? [sourceGroup(initial)] : []));
  const home = {x: surface.width / 2, y: surface.height / 2, scale: 1};
  const [camera, setCamera] = useState<Camera>(home);
  const toggleRegion = (key: RegionKey, open: boolean) => setOpened(previous => {
    const next = new Set(previous);
    if (open) next.add(key);
    else next.delete(key);
    return next;
  });
  const toggleGroup = (key: string, open: boolean) => setGroups(previous => {
    const next = new Set(previous);
    if (open) next.add(key);
    else next.delete(key);
    return next;
  });
  function fit(bounds: Bounds | undefined) {
    if (!bounds) {
      setCamera(home);
      return;
    }
    const from = project(surface, bounds.min_x, bounds.min_z);
    const to = project(surface, bounds.max_x, bounds.max_z);
    setCamera({
      x: (from.x + to.x) / 2, y: (from.y + to.y) / 2,
      scale: Math.min(6, surface.width / ((to.x - from.x) * 1.28), surface.height / ((to.y - from.y) * 1.28)),
    });
  }
  function chooseRegion(region: Region) {
    toggleRegion(region.key, true);
    onScopeChange(region.key);
    fit(region.bounds);
  }
  function center(target: Target) {
    if (target.kind === "exploration") {
      fit(entry.regions.find(region => region.key === target.region)?.bounds);
    } else {
      const center = project(surface, target.point.x, target.point.z);
      setCamera(previous => ({...center, scale: Math.max(1.4, previous.scale)}));
    }
  }
  return {
    opened, groups, scope, camera, setCamera, chooseRegion, toggleRegion, toggleGroup, center,
    reset: () => setCamera(home),
    allRegions: () => { onScopeChange(undefined); setCamera(home); },
  };
}

type MapProps = {
  entry: EraIndex;
  surface: Surface;
  targets: Target[];
  selected?: Target;
  regionScope?: RegionKey;
  onRegionScopeChange: (scope: RegionKey | undefined) => void;
  onSelect: (target: Target) => void;
  collected?: Target;
  active: boolean;
  markers: Marker[];
  mapTools: ReturnType<typeof useMapPack>;
  empty: (missing: number, visible: number) => React.ReactNode;
};

export function CapacityMap(props: Omit<MapProps, "surface" | "mapTools"> & {calibration: SkillCapacityResult["map_calibration"]}) {
  const mapTools = useMapPack(props.entry.era.folder);
  const surface = props.calibration.eras[props.entry.era.name];
  return <MapWorkspace key={props.entry.era.folder} {...props} surface={surface} mapTools={mapTools} />;
}

type Pane = "map" | "list";

function MapWorkspace({entry, surface, targets, selected, regionScope, onRegionScopeChange, onSelect, collected, active, markers, mapTools, empty}: MapProps) {
  const nav = useMapNavigation(entry, surface, regionScope, onRegionScopeChange);
  const [pane, setPane] = useState<Pane>("map");
  const [focusRequest, setFocusRequest] = useState<{pane: Pane; key: string}>();
  const paneSwitch = useRef<HTMLDivElement>(null);
  const map = useRef<HTMLElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const returnRowKey = useRef<string>(undefined);
  const collectedFocus = useRef<string>(undefined);
  const inScope = (target: Target) => regionScope === undefined || regionScope === target.region;
  const keys = new Set(targets.map(target => target.key));
  const regionFor = (target: Target) => entry.regions.find(region => region.key === target.region)?.name ?? "";

  function showList() {
    setPane("list");
    if (selected && returnRowKey.current === selected.key) {
      setFocusRequest({pane: "list", key: selected.key});
    }
    returnRowKey.current = undefined;
  }

  function activate(target: Target, from: "map" | "list") {
    onSelect(target);
    nav.center(target);
    if (from === "map") {
      nav.toggleRegion(target.region, true);
      nav.toggleGroup(sourceGroup(target), true);
      returnRowKey.current = undefined;
      setPane("list");
      setFocusRequest({pane: "list", key: target.key});
    } else if (target.kind === "point" && paneSwitch.current?.getClientRects().length) {
      // CSS shows the pane switch only in the single-pane layout.
      returnRowKey.current = target.key;
      setPane("map");
      setFocusRequest({pane: "map", key: target.key});
    }
  }

  useLayoutEffect(() => {
    if (!focusRequest || !active) return;
    setFocusRequest(undefined);
    if (focusRequest.pane === "map") {
      map.current?.querySelector<SVGGElement>(`[data-capacity-pin="${focusRequest.key}"]`)?.focus();
      return;
    }
    const row = list.current?.querySelector<HTMLButtonElement>(`[data-capacity-target="${focusRequest.key}"]`);
    if (row && list.current) {
      const viewport = list.current.getBoundingClientRect();
      const bounds = row.getBoundingClientRect();
      if (bounds.top < viewport.top) list.current.scrollTop += bounds.top - viewport.top;
      else if (bounds.bottom > viewport.bottom) list.current.scrollTop += bounds.bottom - viewport.bottom;
      row.focus({preventScroll: true});
    }
  }, [focusRequest, active]);
  useLayoutEffect(() => {
    if (!collected) {
      collectedFocus.current = undefined;
      return;
    }
    if (!active || collectedFocus.current === collected.key || !list.current) return;
    collectedFocus.current = collected.key;
    // Avoid stealing focus from the save picker or marker strip during a read.
    const focused = document.activeElement;
    if (focused && focused !== document.body && !focused.matches("[data-capacity-refresh]") && !list.current.contains(focused)) return;
    const group = list.current.querySelector<HTMLElement>(`[data-capacity-source="${sourceGroup(collected)}"]`);
    const region = list.current.querySelector<HTMLElement>(`[data-capacity-region="${collected.region}"]`);
    (group ?? region)?.focus({preventScroll: true});
  }, [collected, active]);

  return <div className="capacity-map-workspace" data-pane={pane}>
    <div className="capacity-map-header">
      <span role="status">{mapTools.status}</span>
      <button disabled={mapTools.importing} onClick={() => void mapTools.importPack()}>导入地图文件夹</button>
      {mapTools.pack.kind === "verified" && <button onClick={mapTools.toggle}>
        {mapTools.schematic ? "显示地图包" : "显示示意图"}
      </button>}
      <div className="capacity-pane-switch" ref={paneSwitch} aria-label="地图或列表">
        <button aria-pressed={pane === "map"} onClick={() => setPane("map")}>地图</button>
        <button aria-pressed={pane === "list"} onClick={showList}>列表</button>
      </div>
    </div>
    {mapTools.importError && <details className="capacity-import-error">
      <summary role="status">{mapTools.pack.kind === "verified" ? "导入失败，原地图包仍可用。" : "地图包导入失败。"}</summary>
      无法导入地图包，请检查文件和 SHA-256 清单。
    </details>}
    <div className="capacity-map-layout">
      <section className="capacity-map-card" ref={map} aria-label="时代地图">
        <MapDrawing surface={surface} entry={entry} targets={targets} selected={selected}
          nav={nav} image={mapTools.image} onImageError={mapTools.failDisplay} markers={markers}
          onPin={target => activate(target, "map")} regionFor={regionFor} />
        <div className="capacity-map-controls">
          <div className="capacity-legend" aria-label="地图图例">
            <span><i data-glyph="missing" />未收集</span><span><i data-glyph="completed" />已收集</span>
            <span><i data-glyph="selected" />已选中</span><span><i data-glyph="marker" />游戏记号</span>
          </div>
          <div className="capacity-actions">
            <button aria-label="放大地图" onClick={() => zoom(nav, 1.4)}>+</button>
            <button aria-label="缩小地图" onClick={() => zoom(nav, 1 / 1.4)}>−</button>
            <button onClick={nav.reset}>重置地图</button>
          </div>
        </div>
      </section>
      <section className="capacity-list-card" aria-label="区域">
        <header>
          <strong>区域</strong>
          <button onClick={nav.allRegions} aria-pressed={nav.scope === undefined}>全部区域</button>
        </header>
        <div className="capacity-region-list" ref={list}>
          {empty(entry.targets.filter(target => inScope(target) && !target.completed).length, targets.length)}
          {entry.regions.filter(region => nav.scope === undefined || nav.scope === region.key).map(region => {
            const available = region.targets.filter(target => keys.has(target.key));
            const missing = region.targets.filter(target => !target.completed).length;
            return <section className="capacity-region" key={region.key}>
              <button className="capacity-region-toggle" data-capacity-region={region.key}
                aria-expanded={nav.opened.has(region.key)} onClick={() => {
                  if (nav.opened.has(region.key) && nav.scope === region.key) nav.toggleRegion(region.key, false);
                  else nav.chooseRegion(region);
                }}>
                <span>{region.name}</span>
                <small data-missing={missing > 0}>{localizeFormat("{count} 项未完成", {count: missing})}</small>
              </button>
              {nav.opened.has(region.key) && [...new Set(available.map(target => target.source))].map(source => {
                const rows = available.filter(target => target.source === source);
                const group = sourceGroup(rows[0]);
                return <section className="capacity-source" key={source}>
                  <button className="capacity-source-toggle" data-capacity-source={group} aria-expanded={nav.groups.has(group)}
                    onClick={() => nav.toggleGroup(group, !nav.groups.has(group))}>
                    <span>{sourceLabels[source]}</span><small>{rows.length}</small>
                  </button>
                  {nav.groups.has(group) && <ul>
                    {rows.map(target => <li key={target.key}>
                      <button className="capacity-target" data-capacity-target={target.key}
                        aria-label={targetLabel(target, region.name)}
                        aria-pressed={target.key === selected?.key} onClick={() => activate(target, "list")}>
                        <strong>{target.kind === "point" ? sourceLabels[source] : localizeFormat("探索等级 {level}/4 · 第 {tier} 阶", {level: target.level, tier: target.tier})}</strong>
                        <Reward reward={target.reward} />
                        <small>{target.completed ? "已领取" : "未领取"}</small>
                      </button>
                      {target.kind === "point" && target.key === selected?.key && <details className="capacity-coordinates">
                        <summary>坐标</summary>
                        {Math.round(target.point.x)}, {Math.round(target.point.z)}
                      </details>}
                    </li>)}
                  </ul>}
                </section>;
              })}
            </section>;
          })}
        </div>
      </section>
    </div>
  </div>;
}

type Navigation = ReturnType<typeof useMapNavigation>;
function zoom(nav: Navigation, ratio: number) {
  nav.setCamera(previous => ({...previous, scale: Math.min(12, Math.max(0.6, previous.scale * ratio))}));
}

type DrawingProps = {
  surface: Surface; entry: EraIndex; targets: Target[]; selected?: Target; nav: Navigation;
  image?: string; onImageError: () => void; markers: Marker[];
  onPin: (target: Target) => void; regionFor: (target: Target) => string;
};

function MapDrawing({surface, entry, targets, selected, nav, image, onImageError, markers, onPin, regionFor}: DrawingProps) {
  const ref = useRef<SVGSVGElement>(null);
  const drag = useRef<{id: number; x: number; y: number; factor: number; camera: Camera}>(undefined);
  const [size, setSize] = useState({width: 440, height: 320});
  useEffect(() => {
    if (!ref.current) return;
    const observer = new ResizeObserver(([entry]) => {
      const {width, height} = entry.contentRect;
      if (width > 0 && height > 0) setSize({width, height});
    });
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, []);
  const {camera} = nav;
  const width = surface.width / camera.scale, height = surface.height / camera.scale;
  const factor = Math.max(width / size.width, height / size.height);
  const fullWidth = size.width * factor, fullHeight = size.height * factor;
  const viewBox = [camera.x - fullWidth / 2, camera.y - fullHeight / 2, fullWidth, fullHeight].join(" ");
  function activateKey(event: React.KeyboardEvent, action: () => void) {
    if (event.key !== " " && event.key !== "Enter") return;
    event.preventDefault();
    action();
  }
  return <svg ref={ref} className="skill-capacity-map" role="group" aria-label="时代地图" viewBox={viewBox}
    onPointerDown={event => {
      if (event.button !== 0 || (event.target as Element).closest("[role=button]")) return;
      drag.current = {id: event.pointerId, x: event.clientX, y: event.clientY, factor, camera};
      event.currentTarget.setPointerCapture(event.pointerId);
    }}
    onPointerMove={event => {
      const start = drag.current;
      if (start?.id !== event.pointerId) return;
      nav.setCamera({...start.camera, x: start.camera.x - (event.clientX - start.x) * start.factor,
        y: start.camera.y - (event.clientY - start.y) * start.factor});
    }}
    onLostPointerCapture={() => { drag.current = undefined; }}>
    <rect className="capacity-map-ground" width={surface.width} height={surface.height} />
    {image && <image href={image} width={surface.width} height={surface.height} preserveAspectRatio="none" onError={onImageError} />}
    {entry.regions.map(region => {
      if (!region.bounds) return null;
      const bounds = region.bounds;
      const from = project(surface, bounds.min_x, bounds.min_z);
      const to = project(surface, bounds.max_x, bounds.max_z);
      const center = project(surface, bounds.cx, bounds.cz);
      return <g key={region.key} role="button" tabIndex={0} aria-label={region.name}
        aria-pressed={nav.scope === region.key} className="capacity-map-region" data-capacity-map-region={region.key}
        onClick={() => nav.chooseRegion(region)} onKeyDown={event => activateKey(event, () => nav.chooseRegion(region))}>
        <rect x={from.x} y={from.y} width={to.x - from.x} height={to.y - from.y} />
        <text transform={`translate(${center.x} ${center.y}) scale(${factor})`} textAnchor="middle">{region.name}</text>
      </g>;
    })}
    {markers.map((marker, index) => {
      const {x, y} = project(surface, marker.x, marker.z);
      return <g aria-hidden="true" className="capacity-map-marker" key={`${marker.x}:${marker.z}:${index}`}
        transform={`translate(${x} ${y}) scale(${factor})`}>
        <path d="M0 -9V9M-9 0H9" />
      </g>;
    })}
    {targets.map(target => {
      if (target.kind !== "point") return null;
      const {x,y} = project(surface, target.point.x, target.point.z);
      const isSelected = selected?.key === target.key;
      const label = targetLabel(target, regionFor(target));
      return <g key={target.key} className="capacity-pin" role="button" tabIndex={0}
        data-capacity-pin={target.key} data-completed={target.completed} aria-pressed={isSelected} aria-label={label}
        transform={`translate(${x} ${y}) scale(${factor})`}
        onClick={() => onPin(target)} onKeyDown={event => activateKey(event, () => onPin(target))}>
        <title>{label}</title>
        <circle className="capacity-pin-hit" r="11" />
        <circle className="capacity-pin-ring" r="10" />
        {target.completed ? <circle className="capacity-pin-shape" r="5" /> :
          <path className="capacity-pin-shape" d="M0 -7L7 0L0 7L-7 0Z" />}
      </g>;
    })}
    {selected?.kind === "point" && <SelectedLabel target={selected} surface={surface} factor={factor} />}
  </svg>;
}

function SelectedLabel({target, surface, factor}: {target: Extract<Target, {kind: "point"}>; surface: Surface; factor: number}) {
  const {x,y} = project(surface, target.point.x, target.point.z);
  return <text className="capacity-map-selection" aria-hidden="true" textAnchor="middle"
    transform={`translate(${x} ${y}) scale(${factor})`} y="-16">{localize(sourceLabels[target.source])}</text>;
}
