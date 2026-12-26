/** @jsxFrag React.Fragment */
/** @jsxRuntime classic */
/** @jsx React.createElement */
// Resolve all installed enemy names and UI text exactly once.
import React, { useMemo, useState } from "react";
import { encounterEnemies, resourceEpoch, type EncounterEnemy } from "../tauri/pc30001-data";
import {
  challengeLevels, compose, enemyLabels, intervals, randomLineup, scopes, slotLimit, validLevel, waveLimit,
  type ChallengeDraft, type FormationAction,
} from "./encounter-model";
import { localize as t, localizeFormat as format, useUiLocale } from "./presentation";

type Source = EncounterEnemy["source"] | "全部";
const sources: Source[] = ["全部", "高手", "中手", "低手", "绘卷外"];
const pageSize = 24;
const intervalLabel = (ticks: number) => ticks === 0 ? t("同时出场") :
  format("约每 {seconds} 秒一名", {seconds:ticks/60});
const normalize = (value: string) => value.normalize("NFKC").toLowerCase().replace(/\s/g, "");

interface Props {
  value: ChallengeDraft;
  onChange: (draft: ChallengeDraft, focusOnly?: boolean) => void;
  disabled: boolean;
  showIds: boolean;
}

export function EncounterComposer({ value, onChange, disabled, showIds }: Props) {
  const locale = useUiLocale();
  const [query, setQuery] = useState("");
  const [source, setSource] = useState<Source>("全部");
  const [limit, setLimit] = useState(pageSize);
  const names = useMemo(() => enemyLabels(encounterEnemies, locale), [locale, resourceEpoch]);
  const catalog = useMemo(() => Array.from(encounterEnemies.values()).sort((a, b) =>
    sources.indexOf(a.source) - sources.indexOf(b.source) ||
    (names.get(a.key) ?? "").localeCompare(names.get(b.key) ?? "", locale) || a.key - b.key
  ), [names, locale]);
  const matches = useMemo(() => {
    const needle = normalize(query);
    return catalog.filter(enemy => (source === "全部" || enemy.source === source) &&
      (!needle || normalize(names.get(enemy.key) ?? "").includes(needle) ||
        String(enemy.key) === needle || "0x"+enemy.key.toString(16) === needle ||
        Object.values(enemy.names).some(name => normalize(name).includes(needle))));
  }, [catalog, names, query, source]);
  const bosses = useMemo(() => catalog.filter(e => e.source === "高手").map(e => e.key), [catalog]);
  const { formation, level, allWraith } = value;
  const { changeWaves, changeLevel, toggleWaves, toggleLevel } = scopes[value.scope];
  const waves = formation?.waves ?? [];
  const row = formation?.row ?? 0;
  const slot = formation?.slot ?? 0;
  const current = waves[row]?.[slot];
  const set = (patch: Partial<ChallengeDraft>) => onChange({ ...value, ...patch });
  const act = (action: FormationAction) => {
    const next = compose(formation, action, encounterEnemies);
    if (next !== formation) onChange({ ...value, formation: next }, action.type === "focus");
  };
  const label = (key: number) => {
    const enemy = encounterEnemies.get(key);
    return enemy ? names.get(key) + " · " + t(enemy.source) : t("未知敌人");
  };
  const tally = format("{waves} 波 · 共 {count} 名敌人", {waves: waves.length, count: waves.flat().length});
  return (
    <fieldset className="encounter" disabled={disabled} data-testid="encounter">
      <legend>{t("魔改挑战")}</legend>
      <p className="encounter-warning">{t("实验功能，建议离线使用。部分敌人可能无法出场或结算，首次尝试可先单挑。")}</p>
      <div className="encounter-toggles">
        <label>
          <input type="checkbox" checked={changeWaves} onChange={() => set({scope:toggleWaves})}/>
          {t("自定义波次")}
        </label>
        <label>
          <input type="checkbox" checked={changeLevel} onChange={() => set({scope:toggleLevel})}/>
          {t("突破推荐等级")}
        </label>
      </div>
      {changeLevel && (
        <div className="encounter-level">
          <label>{t("临时推荐等级")}
            <input type="number" step={1} min={challengeLevels.minimum} max={challengeLevels.maximum}
              value={level} aria-invalid={!validLevel(level)} onChange={e => set({level:e.target.value})}/>
          </label>
          <p>{format("范围 {min}–{max}。只改本次任务等级，部分属性仍按原上限计算。", {
            min:challengeLevels.minimum, max:challengeLevels.maximum,
          })}</p>
        </div>
      )}
      {!changeWaves ? (
        <p>{changeLevel ? t("保留游戏生成的整份敌人名单。") : t("请选择自定义波次或突破推荐等级。")}</p>
      ) : (
        <>
          <div className="encounter-heading">
            <strong aria-live="polite">{tally}</strong>
            <label>
              <input type="checkbox" checked={allWraith} onChange={e => set({allWraith:e.target.checked})}/>
              {t("全员地狱附身")}
            </label>
          </div>
          <div className="encounter-pace">
            <label>{t("同波间隔")}
              <select value={value.spawnInterval} onChange={e=>set({spawnInterval:Number(e.target.value)})}>
                {intervals.map(ticks=><option key={ticks} value={ticks}>{intervalLabel(ticks)}</option>)}
              </select>
            </label>
            <label>
              <input type="checkbox" checked={value.skipWait} onChange={e=>set({skipWait:e.target.checked})}/>
              {t("清场后立即接下一波")}
            </label>
          </div>
          {formation ? (
            <>
              <div className="encounter-board" aria-label={t("出场顺序")} role="group">
                {waves.map((wave, i) => (
                  <div className="encounter-wave" key={i}>
                    <span>{format("第 {n} 波", {n:i+1})}</span>
                    {wave.map((key, j) => (
                      <button type="button" key={j} aria-pressed={i===row && j===slot}
                        title={label(key)} onClick={() => act({type:"focus",row:i,slot:j})}
                        aria-label={format("第 {wave} 波，第 {slot} 位，{enemy}", {wave:i+1,slot:j+1,enemy:label(key)})}>
                        <span>{names.get(key)}</span>
                        <small>{t(encounterEnemies.get(key)?.source ?? "未知敌人")}</small>
                      </button>
                    ))}
                  </div>
                ))}
              </div>
              <div className="encounter-actions">
                <button type="button" disabled={waves[row].length >= slotLimit} onClick={() => act({type:"add-slot"})}>{t("加一位")}</button>
                <button type="button" disabled={waves[row].length === 1} onClick={() => act({type:"remove-slot"})}>{t("移除选中")}</button>
                <button type="button" disabled={waves.length >= waveLimit} onClick={() => act({type:"new-wave"})}>{t("新增一波")}</button>
                <button type="button" disabled={waves.length >= waveLimit} onClick={() => act({type:"duplicate"})}>{t("复制本波")}</button>
                <button type="button" disabled={waves.length === 1} onClick={() => act({type:"remove-wave"})}>{t("删除本波")}</button>
                <button type="button" disabled={row===0} onClick={() => act({type:"earlier"})}>{t("本波前移")}</button>
                <button type="button" disabled={row===waves.length-1} onClick={() => act({type:"later"})}>{t("本波后移")}</button>
              </div>
              <p className="encounter-target" aria-live="polite">
                {format("第 {wave} 波，第 {slot} 位，{enemy}", {wave:row+1,slot:slot+1,enemy:label(current)})}
              </p>
            </>
          ) : <p>{t("原阵容无法完整载入。请选一名敌人开始新挑战。")}</p>}
          <div className="encounter-search">
            <input type="search" value={query} aria-label={t("搜索挑战敌人")} placeholder={t("搜索敌人，点击替换选中位置")}
              onChange={e => {setQuery(e.target.value);setLimit(pageSize);}}
              onKeyDown={e => {
                if ((e.ctrlKey || e.metaKey) && ["z","y"].includes(e.key.toLowerCase())) e.stopPropagation();
                if (e.key==="Enter" && !e.nativeEvent.isComposing && matches.length===1) {
                  e.preventDefault();
                  act({type:"place",key:matches[0].key});
                }
              }}/>
            <select value={source} aria-label={t("筛选挑战敌人")}
              onChange={e => {setSource(e.target.value as Source);setLimit(pageSize);}}>
              {sources.map(group => <option key={group} value={group}>{t(group)}</option>)}
            </select>
            <span aria-live="polite">{format("{count} 个结果", {count:matches.length})}</span>
          </div>
          <div className="encounter-results" key={source+query} role="group" aria-label={t("可选敌人")}>
            {!matches.length && <p>{t("没有匹配的敌人")}</p>}
            {matches.slice(0,limit).map(enemy => (
              <button type="button" key={enemy.key} onClick={() => act({type:"place",key:enemy.key})}
                title={label(enemy.key)} aria-pressed={current===enemy.key}>
                <span>{names.get(enemy.key)}</span><small>{t(enemy.source)}{showIds && " · "+enemy.key}</small>
              </button>
            ))}
            {matches.length>limit && <button type="button" onClick={() => setLimit(limit+pageSize)}>{t("显示更多")}</button>}
          </div>
          <div className="encounter-actions encounter-presets">
            <button type="button" disabled={!formation} onClick={() => act({type:"duel"})}>{t("单挑选中敌人")}</button>
            <button type="button" disabled={!formation} onClick={() => act({type:"fill"})}>{t("用选中敌人填满 5 × 5")}</button>
            <button type="button" disabled={!bosses.length} onClick={() =>
              act({type:"replace",waves:randomLineup(bosses,true)})}>{t("高手车轮战 1 → 5")}</button>
            <button type="button" disabled={!matches.length} onClick={() =>
              act({type:"replace",waves:randomLineup(matches.map(e=>e.key),false)})}>{t("用筛选结果随机混战")}</button>
          </div>
          <p>{t("预设会替换整个阵容，可撤销。首波只有三个出生点，多名敌人可能重叠。")}</p>
        </>
      )}
    </fieldset>
  );
}

export function ChallengeSummary({ value }: { value: ChallengeDraft }) {
  const locale = useUiLocale();
  const names = useMemo(() => enemyLabels(encounterEnemies, locale), [locale, resourceEpoch]);
  const {changeWaves,changeLevel} = scopes[value.scope];
  const waves = changeWaves ? value.formation?.waves ?? [] : [];
  const counts = new Map<number, number>();
  for (const key of waves.flat()) counts.set(key, (counts.get(key) ?? 0) + 1);
  return (
    <section className="encounter-summary" aria-label={t("临时挑战草稿")}>
      <h3>{t("临时挑战草稿")}</h3>
      {changeLevel && <p>{t("临时推荐等级")} <strong>{validLevel(value.level) ? value.level : "—"}</strong></p>}
      {changeWaves && <p>
        {format("{waves} 波 · 共 {count} 名敌人", {waves:waves.length, count:waves.flat().length})}
        {value.allWraith && <strong> · {t("全员地狱附身")}</strong>}
      </p>}
      {changeWaves && (value.spawnInterval > 0 || value.skipWait) &&
        <p>{intervalLabel(value.spawnInterval)}{value.skipWait && " · " + t("清场后立即接下一波")}</p>}
      {counts.size > 0 && <ul>
        {Array.from(counts, ([key,count]) => (
          <li key={key}>
            <span>{names.get(key)} · {t(encounterEnemies.get(key)?.source ?? "未知敌人")}</span>
            <strong>× {count}</strong>
          </li>
        ))}
      </ul>}
      {!changeWaves && <p>{changeLevel ? t("保留游戏生成的整份敌人名单。") : t("请选择自定义波次或突破推荐等级。")}</p>}
    </section>
  );
}
