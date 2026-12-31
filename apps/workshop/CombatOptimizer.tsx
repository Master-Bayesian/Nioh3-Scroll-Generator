import React, { useEffect, useMemo, useReducer, useRef, useState } from "react";
import type {
  Attack,
  CombatItem,
  CombatLocale,
  CombatPlayerHp,
  CombatRecipe,
  CombatReport,
  CombatRequest,
  CombatRoute,
  CombatSet,
  CombatStance,
  ComparisonRequest,
  Leaders,
  LoadCapMode,
  LockedSetSpec,
  Metrics,
  Move,
  Objective,
  ToughnessCapMode,
  WeaponClass,
} from "../../packages/contracts/combat";
import { saveObserver } from "./save-workspace";
import { bonusSets, rewardGroups, slotLabels } from "./loadout-model";
import { itemCatalog } from "./equipment-facets";
import { plainGameText } from "./game-text";
import { localize, localizeFormat, localizeName, useUiLocale } from "./presentation";
import { ReadFeedback, readStatus } from "./ReadFeedback";
import { WaterOptimizer } from "./WaterOptimizer";
import {
  agilityRank,
  checkMenu,
  checkReport,
  DEFENSE_PRESETS,
  delta,
  familyNames,
  firstAttack,
  indexLabel,
  isBareHanded,
  metric,
  moveName,
  rowSlots,
  same,
  toughnessRank,
  transition,
  type PreviewState,
  type Run,
} from "./combat-model";
import "./combat.css";

type Props = { saveId: string; snapshot: string; level: number; close: () => void };

function formatNum(x: number, locale: CombatLocale) {
  return x.toLocaleString(locale);
}
function formatBig(n: string, locale: CombatLocale) {
  return BigInt(n).toLocaleString(locale);
}
function itemTitle(q: CombatItem | null): string {
  if (!q) return localize("空位");
  const raw = itemCatalog[q.item]?.[0];
  return raw ? localizeName(raw) ?? raw : localize("未收录物品");
}
function itemStats(q: CombatItem): string {
  return localizeFormat("{level} 级", { level: q.level }) + (q.plus ? " ＋" + q.plus : "");
}
function itemName(q: CombatItem): string {
  return itemTitle(q) + " · " + itemStats(q);
}
function setName(k: number, locale: CombatLocale): string {
  const raw = bonusSets[k]?.[locale] || bonusSets[k]?.["zh-CN"];
  return raw ? plainGameText(raw) : localize("组合效果");
}
function slotName(i: number): string {
  if (i < 22) return localize(slotLabels[i % 11]);
  return i < 24
    ? localizeFormat("阳座 {n}", { n: i - 21 })
    : localizeFormat("阴座 {n}", { n: i - 23 });
}
function rewardText(id: number, locale: CombatLocale): string {
  const name = rewardGroups[id]?.[locale] || rewardGroups[id]?.["zh-CN"];
  return (
    name
      ?.replace(/\^09~BUFF~\{[^}]*\}\^09~~/g, localize("增益"))
      .replace(/\^09~DEBUFF~\{[^}]*\}\^09~~/g, localize("异常"))
      .replace(/\{[0-9]*\}/g, localize("指定条件"))
      .trim() || localize("组合附加效果")
  );
}
function selectedMove(f: WeaponClass, x: Attack) {
  return x.kind === "direct" ? f.actions.find((a) => a.index === x.action) : undefined;
}
function routeName(f: WeaponClass, s: CombatRoute, locale: CombatLocale) {
  const a = f.actions.find((act) => act.index === s.action)!;
  const name = moveName(a, locale, localize);
  return (
    name +
    " · " +
    localizeFormat("{n} 击", { n: s.templates }) +
    (s.enabled || !a.enabled ? "" : " · " + localize("未启用"))
  );
}
function actionTitle(f: WeaponClass, x: Attack, locale: CombatLocale) {
  if (x.kind === "series") {
    const r = f.routes.find((s) => s.start === x.start);
    return r ? routeName(f, r, locale) : localize("多段招式");
  }
  const a = selectedMove(f, x);
  return a
    ? moveName(a, locale, localize) +
        " · " +
        localizeFormat("动作 {n}", { n: a.index + 1 }) +
        " · " +
        localizeFormat("命中点 {n}", { n: x.contact + 1 })
    : localize("单次命中");
}

function loadCapLabel(cap: LoadCapMode): string {
  switch (cap) {
    case "no_overload":
      return localize("不超重（≤100%）");
    case "agility_b":
      return localize("敏捷 B 及以上（≤70%）");
    case "agility_a":
      return localize("敏捷 A 及以上（≤30%）");
    case "unlimited":
      return localize("不限负重（允许超重）");
  }
}

function toughnessCapLabel(cap: ToughnessCapMode): string {
  switch (cap) {
    case "unlimited":
      return localize("不限坚忍度");
    case "grade_b":
      return localize("坚忍度 B 及以上（≥130）");
    case "grade_a":
      return localize("坚忍度 A 及以上（≥260）");
    case "grade_aa":
      return localize("坚忍度 AA（≥320，需刚之深奥）");
  }
}

function lockedSetLabel(lock: LockedSetSpec, locale: CombatLocale): string {
  return (
    setName(lock.marker, locale) +
    " " +
    localizeFormat("{n} 件", { n: lock.pieces }) +
    (lock.plus ? "＋" : "")
  );
}

function stanceLabel(stance: CombatStance): string {
  switch (stance) {
    case "high":
      return localize("上段");
    case "mid":
      return localize("中段");
    case "low":
      return localize("下段");
  }
}

function playerHpLabel(hp: CombatPlayerHp): string {
  switch (hp) {
    case "full":
      return localize("满血（100%）");
    case "normal":
      return localize("普通（非满血/非绝境）");
    case "critical":
      return localize("绝境（≤30%）");
  }
}

function Filters({
  run,
  edit,
  reloadStorage,
  submit,
  busy,
  ready,
}: {
  run: Run;
  edit: (q: ComparisonRequest) => void;
  reloadStorage: (next: boolean) => void;
  submit: () => void;
  busy: boolean;
  ready: boolean;
}) {
  const locale = useUiLocale();
  const { menu, query: q } = run;
  const f = menu.families[q.family];
  const a = selectedMove(f, q.attack);
  const [filter, search] = useState("");
  const firstSummon = menu.summon_sources.findIndex((x) => x !== null) + 1;
  const styleSets = menu.sets[f.style] ?? [];
  const availableSets = useMemo(
    () => styleSets.filter((s) => !q.locked_sets.some((l) => l.marker === s.marker)),
    [styleSets, q.locked_sets],
  );
  const [pickMarker, setPickMarker] = useState<number>(availableSets[0]?.marker ?? 0);
  const selectedSetOption =
    availableSets.find((s) => s.marker === pickMarker) ?? availableSets[0] ?? null;
  const [pickTierKey, setPickTierKey] = useState<string>("");
  const selectedTier =
    selectedSetOption?.tiers.find((t) => `${t.pieces}:${t.plus ? 1 : 0}` === pickTierKey) ??
    selectedSetOption?.tiers[selectedSetOption.tiers.length - 1] ??
    null;
  const list = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return f.actions.filter((x) => indexLabel(x, locale, localize).toLowerCase().includes(needle));
  }, [f, filter, locale]);
  const attack = q.attack;
  const activeRoute =
    attack.kind === "series" ? f.routes.find((x) => x.start === attack.start) : undefined;
  const first = f.routes.find((r) => r.enabled);
  const set = (patch: Partial<ComparisonRequest>) => edit({ ...q, ...patch });
  const setScenario = (patch: Partial<ComparisonRequest["scenario"]>) =>
    set({ scenario: { ...q.scenario, ...patch } });
  const setAilment = (patch: Partial<ComparisonRequest["scenario"]["ailments"]>) =>
    setScenario({ ailments: { ...q.scenario.ailments, ...patch } });

  function pick(next: Move) {
    const h = next.hits.find((x) => !x.unarmed) ?? next.hits[0];
    set({ attack: { kind: "direct", action: next.index, contact: h.ordinal } });
  }

  return (
    <div className="co-options">
      <fieldset disabled={busy}>
        <legend>{localize("比较目标")}</legend>
        <label>
          {localize("武器种类")}
          <select
            value={q.family}
            aria-label={localize("武器种类")}
            onChange={(e) => {
              const family = Number(e.target.value);
              const nextClass = menu.families[family];
              search("");
              set({
                family,
                weapon: null,
                attack: firstAttack(nextClass),
                locked_sets: nextClass.style === f.style ? q.locked_sets : [],
              });
            }}
          >
            {menu.families.map((x) => {
              const bare = isBareHanded(x.family);
              return (
                <option key={x.family} disabled={!bare && !x.weapons.length} value={x.family}>
                  {localize(x.style === 0 ? "武士" : "忍者")} · {localize(familyNames[x.family])}
                  {bare ? "" : `（${x.weapons.length}）`}
                </option>
              );
            })}
          </select>
        </label>
        <label>
          {localize("主用武器")}
          {isBareHanded(q.family) ? (
            <select value="" aria-label={localize("主用武器")} disabled>
              <option value="">{localize("空手（主用武器栏留空，副手可配装）")}</option>
            </select>
          ) : (
            <select
              value={q.weapon ?? ""}
              aria-label={localize("主用武器")}
              onChange={(e) =>
                set({ weapon: e.target.value === "" ? null : Number(e.target.value) })
              }
            >
              <option value="">
                {localizeFormat("自动比较全部{family}", { family: localize(familyNames[q.family]) })}
              </option>
              {f.weapons.map((w) => (
                <option value={w.row} key={w.row}>
                  {itemName(w)} ·{" "}
                  {localizeFormat("第 {n} 件", { n: w.position + 1 })}
                  {w.storage ? " · " + localize("仓库") : ""}
                </option>
              ))}
            </select>
          )}
        </label>
        <small>{localize("比较单次命中或固定连招。水形剑等持续技暂不计算全程伤害。")}</small>
        {f.routes.length > 0 && (
          <div className="co-tabs co-modes">
            <button
              type="button"
              aria-pressed={!!activeRoute}
              disabled={!first}
              onClick={() => first && set({ attack: { kind: "series", start: first.start }, prior: 0 })}
            >
              {localize("多段招式")}
            </button>
            <button
              type="button"
              aria-pressed={!!a}
              onClick={() => pick(f.actions.find((x) => x.enabled && !!x.name) ?? f.actions[0])}
            >
              {localize("单次命中")}
            </button>
          </div>
        )}
        {f.routes.length > 0 && !first && <small>{localize("本类多段招式尚未启用。")}</small>}
        {activeRoute && (
          <>
            <label>
              {localize("多段招式")}
              <select
                aria-label={localize("选择多段招式")}
                value={activeRoute.start}
                onChange={(e) =>
                  set({ attack: { kind: "series", start: Number(e.target.value) }, prior: 0 })
                }
              >
                {f.routes.map((s) => (
                  <option key={s.start} value={s.start} disabled={!s.enabled}>
                    {routeName(f, s, locale)}
                  </option>
                ))}
              </select>
            </label>
            <small>{localize("按指定顺序结算全部命中点。此模式不预叠或追加多才多艺层数。")}</small>
          </>
        )}
        {a && q.attack.kind === "direct" && (
          <>
            <label>
              {localize("筛选招式")}
              <input
                type="search"
                value={filter}
                placeholder={localize("招式名或动作序号")}
                onChange={(e) => search(e.target.value)}
              />
            </label>
            <label>
              {localize("动作")}
              {filter ? " · " + localizeFormat("匹配 {n} 项", { n: list.length }) : ""}
              <select
                aria-label={localize("动作")}
                value={a.index}
                onChange={(e) => {
                  const next = f.actions.find((x) => x.index === Number(e.target.value));
                  if (next) pick(next);
                }}
              >
                {!list.includes(a) && (
                  <option value={a.index}>
                    {localize("已选")} · {indexLabel(a, locale, localize)}
                  </option>
                )}
                {list.map((x) => (
                  <option key={x.index} value={x.index}>
                    {indexLabel(x, locale, localize)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              {localize("命中点")}
              <select
                value={q.attack.contact}
                aria-label={localize("命中点")}
                onChange={(e) =>
                  set({ attack: { kind: "direct", action: a.index, contact: Number(e.target.value) } })
                }
              >
                {a.hits.map((h) => (
                  <option key={h.ordinal} value={h.ordinal}>
                    {localizeFormat("第 {n} 点", { n: h.ordinal + 1 })} ·{" "}
                    {localizeFormat("第 {n} 帧", { n: h.frame })}
                    {h.unarmed ? " · " + localize("空手") : ""}
                  </option>
                ))}
              </select>
            </label>
            <small>{localize("只结算选中的一次命中。同名招式的不同动作可能对应不同分支。")}</small>
            {!a.enabled && (
              <small className="co-warn">
                {localize("此招式未在技能配置中启用。只比较招式数值，不保证能直接使用。")}
              </small>
            )}
            {(isBareHanded(q.family) ||
              a.hits.some(
                (x) => x.unarmed && q.attack.kind === "direct" && x.ordinal === q.attack.contact,
              )) && (
              <small className="co-warn">
                {localizeFormat("空手攻击力按存档记录（{level} 级 ＋{plus}，基础 {base}）计算。", {
                  level: menu.unarmed_level,
                  plus: menu.unarmed_upgrade,
                  base: formatNum(menu.unarmed_base, locale),
                })}
              </small>
            )}
          </>
        )}
        {!activeRoute && (
          <>
            <label>
              {localize("起手前不同武技数")}
              <select
                value={q.prior}
                aria-label={localize("起手前不同武技数")}
                onChange={(e) => set({ prior: Number(e.target.value) })}
              >
                {Array.from({ length: 10 }, (_, i) => (
                  <option key={i} value={i}>
                    {i === 0
                      ? localize("0 · 从零起手")
                      : localizeFormat("{n} · 假设已触发", { n: i })}
                  </option>
                ))}
              </select>
            </label>
            <small>
              {localize("只给已具备对应效果的方案叠层。此前武技与本次不同，假设持续时间未结束。")}
            </small>
            <small>
              {menu.versatile_skill
                ? localize("存档已启用“多才多艺”技能；0 层起手时多艺真髓不产生增伤。")
                : localize("存档未启用“多才多艺”技能；仅当装备提供多才多艺时叠层生效。")}
            </small>
          </>
        )}
      </fieldset>

      <fieldset disabled={busy}>
        <legend>{localize("替换与负重限制")}</legend>
        <label>
          {localize("负重上限")}
          <select
            value={q.load_cap}
            aria-label={localize("负重上限")}
            onChange={(e) => set({ load_cap: e.target.value as LoadCapMode })}
          >
            {(["no_overload", "agility_b", "agility_a", "unlimited"] as LoadCapMode[]).map((c) => (
              <option key={c} value={c}>
                {loadCapLabel(c)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {localize("坚忍度下限")}
          <select
            value={q.toughness_cap}
            aria-label={localize("坚忍度下限")}
            onChange={(e) => set({ toughness_cap: e.target.value as ToughnessCapMode })}
          >
            {(["unlimited", "grade_b", "grade_a", "grade_aa"] as ToughnessCapMode[]).map((c) => (
              <option key={c} value={c}>
                {toughnessCapLabel(c)}
              </option>
            ))}
          </select>
        </label>
        <details className="co-lock-sets">
          <summary>
            {localize("锁定套装与恩宠")}
            {q.locked_sets.length > 0 ? ` (${q.locked_sets.length}/4)` : ""}
          </summary>
          <div className="co-scenario-body">
            {q.locked_sets.length > 0 && (
              <div className="co-lock-list">
                {q.locked_sets.map((ls) => (
                  <span className="co-pill co-lock-pill" key={ls.marker}>
                    <span>{lockedSetLabel(ls, locale)}</span>
                    <button
                      type="button"
                      className="co-lock-rm"
                      aria-label={localize("移除锁定")}
                      onClick={() =>
                        set({
                          locked_sets: q.locked_sets.filter((x) => x.marker !== ls.marker),
                        })
                      }
                    >
                      ×
                    </button>
                  </span>
                ))}
              </div>
            )}
            {selectedSetOption && selectedTier && q.locked_sets.length < 4 ? (
              <>
                <label>
                  {localize("必需套装或恩宠")}
                  <select
                    aria-label={localize("必需套装或恩宠")}
                    value={selectedSetOption.marker}
                    onChange={(e) => {
                      const nextMarker = Number(e.target.value);
                      setPickMarker(nextMarker);
                      const opt = availableSets.find((s) => s.marker === nextMarker);
                      const last = opt?.tiers[opt.tiers.length - 1];
                      setPickTierKey(last ? `${last.pieces}:${last.plus ? 1 : 0}` : "");
                    }}
                  >
                    {availableSets.map((s) => (
                      <option key={s.marker} value={s.marker}>
                        {setName(s.marker, locale)} ({localizeFormat("{n} 件", { n: s.max_pieces })})
                      </option>
                    ))}
                  </select>
                </label>
                <div className="co-lock-add">
                  <select
                    aria-label={localize("锁定档位")}
                    value={`${selectedTier.pieces}:${selectedTier.plus ? 1 : 0}`}
                    onChange={(e) => setPickTierKey(e.target.value)}
                  >
                    {selectedSetOption.tiers.map((t) => {
                      const key = `${t.pieces}:${t.plus ? 1 : 0}`;
                      return (
                        <option key={key} value={key}>
                          {localizeFormat("{n} 件档", { n: t.pieces })}
                          {t.plus ? "＋" : ""}
                        </option>
                      );
                    })}
                  </select>
                  <button
                    type="button"
                    onClick={() =>
                      set({
                        locked_sets: [
                          ...q.locked_sets,
                          {
                            marker: selectedSetOption.marker,
                            pieces: selectedTier.pieces,
                            plus: selectedTier.plus,
                          },
                        ],
                      })
                    }
                  >
                    {localize("添加锁定")}
                  </button>
                </div>
              </>
            ) : (
              <small>
                {q.locked_sets.length >= 4
                  ? localize("最多同时锁定 4 项套装或恩宠。")
                  : localize("当前形态背包中无可锁定的套装或恩宠。")}
              </small>
            )}
            <small>
              {localize("可将功能性套装（如木曾紫、牛头天王等）设为必需前提，在满足后求剩余栏位最高伤害。")}
            </small>
          </div>
        </details>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.different_cores}
            disabled={q.freeze_cores}
            onChange={(e) => set({ different_cores: e.target.checked })}
          />
          {localize("换入魂核不与其他座位同种")}
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.freeze_cores}
            onChange={(e) => set({ freeze_cores: e.target.checked })}
          />
          {localize("保留两枚阳座魂核")}
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.keep_worn}
            onChange={(e) => set({ keep_worn: e.target.checked })}
          />
          {localize("保留对照装备，只补空位")}
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={menu.include_storage}
            disabled={busy || menu.stored === 0}
            onChange={(e) => reloadStorage(e.target.checked)}
          />
          {localize("包含仓库装备")}
          {menu.stored > 0 ? `（${formatNum(menu.stored, locale)}）` : ""}
        </label>
        <label>
          {localize("换入装备和魂核的＋值上限")}
          <input
            type="number"
            min={0}
            max={65535}
            step={1}
            aria-label={localize("换入强化上限")}
            value={q.cap ?? ""}
            placeholder={localize("不限")}
            onChange={(e) =>
              set({
                cap:
                  e.target.value === ""
                    ? null
                    : Math.min(65535, Math.max(0, Math.trunc(Number(e.target.value)))),
              })
            }
          />
        </label>
        <small>
          {localize("两把近战武器都能切为主用。允许卸下未锁定的装备。另一形态和六个阴座不动。")}
        </small>
      </fieldset>

      <details className="co-scenario">
        <summary>{localize("战斗情景与目标防御")}</summary>
        <fieldset disabled={busy} className="co-scenario-body">
          <label>
            {localize("目标防御")}
            <select
              value={q.scenario.defense}
              aria-label={localize("目标防御")}
              onChange={(e) => setScenario({ defense: Number(e.target.value) })}
            >
              {DEFENSE_PRESETS.map((p) => (
                <option key={p.value} value={p.value}>
                  {localize(p.label)}
                </option>
              ))}
            </select>
          </label>
          {f.style === 0 ? (
            <label>
              {localize("武士架势")}
              <select
                value={q.scenario.stance}
                aria-label={localize("武士架势")}
                onChange={(e) => setScenario({ stance: e.target.value as CombatStance })}
              >
                {(["high", "mid", "low"] as CombatStance[]).map((st) => (
                  <option key={st} value={st}>
                    {stanceLabel(st)}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <small>{localize("忍者形态无上中下段架势，架势增伤不生效。")}</small>
          )}
          <label>
            {localize("自身体力状态")}
            <select
              value={q.scenario.player_hp}
              aria-label={localize("自身体力状态")}
              onChange={(e) => setScenario({ player_hp: e.target.value as CombatPlayerHp })}
            >
              {(["full", "normal", "critical"] as CombatPlayerHp[]).map((hp) => (
                <option key={hp} value={hp}>
                  {playerHpLabel(hp)}
                </option>
              ))}
            </select>
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.target_full_hp}
              onChange={(e) => setScenario({ target_full_hp: e.target.checked })}
            />
            {localize("敌人满血起手（无伤增伤）")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.low_ki}
              onChange={(e) => setScenario({ low_ki: e.target.checked })}
            />
            {localize("低精力状态（精力耗竭增伤）")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.rear_hit}
              onChange={(e) => setScenario({ rear_hit: e.target.checked })}
            />
            {localize("背后攻击（背击倍率与奥义）")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.arts_proficiency}
              onChange={(e) => setScenario({ arts_proficiency: e.target.checked })}
            />
            {localize("启用武技熟练度加成")}
          </label>
          {f.style === 0 && (
            <label>
              {localize("琢技累计权重")}
              {menu.arts_secret
                ? " · " + localize("上限 +100%（秘奥·武士）")
                : " · " + localize("上限 +50%")}
              <select
                value={q.scenario.arts_history}
                aria-label={localize("琢技累计权重")}
                disabled={!q.scenario.arts_proficiency}
                onChange={(e) => setScenario({ arts_history: Number(e.target.value) })}
              >
                {Array.from({ length: 11 }, (_, i) => (
                  <option key={i} value={i}>
                    {i}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label>{localize("敌人异常状态")}</label>
          <div className="co-ailments">
            <label className="co-check">
              <input
                type="checkbox"
                checked={q.scenario.ailments.scorched}
                onChange={(e) => setAilment({ scorched: e.target.checked })}
              />
              {localize("灼烧")}
            </label>
            <label className="co-check">
              <input
                type="checkbox"
                checked={q.scenario.ailments.saturated}
                onChange={(e) => setAilment({ saturated: e.target.checked })}
              />
              {localize("饱和")}
            </label>
            <label className="co-check">
              <input
                type="checkbox"
                checked={q.scenario.ailments.electrified}
                onChange={(e) => setAilment({ electrified: e.target.checked })}
              />
              {localize("感电")}
            </label>
            <label className="co-check">
              <input
                type="checkbox"
                checked={q.scenario.ailments.blustered}
                onChange={(e) => setAilment({ blustered: e.target.checked })}
              />
              {localize("风异常")}
            </label>
          </div>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.faint_infernal_glow}
              onChange={(e) => setScenario({ faint_infernal_glow: e.target.checked })}
            />
            {localize("微弱狱光（牛头天王 5 件）")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.empowered_onmyo}
              onChange={(e) => setScenario({ empowered_onmyo: e.target.checked })}
            />
            {localize("发扬阴阳术激活（月读 7 件）")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.empowered_summoning}
              disabled={!firstSummon}
              onChange={(e) =>
                setScenario({
                  empowered_summoning: e.target.checked,
                  summon_slot: e.target.checked ? firstSummon : null,
                })
              }
            />
            {localize("使役发扬激活（猿田彦 6 件）")}
          </label>
          {!firstSummon && <small>{localize("当前没有可用的阴座术。")}</small>}
          {q.scenario.empowered_summoning && (
            <label>
              {localize("使役发扬的施放来源")}
              <select
                aria-label={localize("使役发扬的施放来源")}
                value={q.scenario.summon_slot ?? ""}
                onChange={(e) => setScenario({ summon_slot: Number(e.target.value) })}
              >
                {menu.summon_sources.map((attack, i) =>
                  attack === null ? null : (
                    <option key={i} value={i + 1}>
                      {localizeFormat("阴座 {n}", { n: i + 1 })} · {localizeFormat("魂核攻击力 {n}", { n: attack })}
                    </option>
                  ),
                )}
              </select>
              <small>{localize("同一种术只列出游戏选中的魂核。评级相同时取靠前的阴座。")}</small>
            </label>
          )}
          <label>
            {localize("流连若舞层数")}
            <select
              value={q.scenario.death_dancer}
              aria-label={localize("流连若舞层数")}
              onChange={(e) => setScenario({ death_dancer: Number(e.target.value) })}
            >
              {Array.from({ length: 10 }, (_, i) => (
                <option key={i} value={i}>
                  {i}
                </option>
              ))}
            </select>
          </label>
          <label>
            {localize("坚若盘石层数")}
            <select
              value={q.scenario.rock_solid}
              aria-label={localize("坚若盘石层数")}
              onChange={(e) => setScenario({ rock_solid: Number(e.target.value) })}
            >
              {Array.from({ length: 10 }, (_, i) => (
                <option key={i} value={i}>
                  {i}
                </option>
              ))}
            </select>
          </label>
          <label>
            {localize("额外正面效果数（黑田等）")}
            <select
              value={q.scenario.extra_positive}
              aria-label={localize("额外正面效果数（黑田等）")}
              onChange={(e) => setScenario({ extra_positive: Number(e.target.value) })}
            >
              {Array.from({ length: 15 }, (_, i) => (
                <option key={i} value={i}>
                  {i}
                </option>
              ))}
            </select>
          </label>
        </fieldset>
      </details>

      <button type="button" className="primary co-run" onClick={submit} disabled={busy || ready}>
        {localize(busy ? "正在搜索…" : ready ? "已完成比较" : "开始比较")}
      </button>

      <details className="co-note">
        <summary>
          {localize("读取范围")} · {localizeFormat("已识别 {n} 件", { n: formatNum(menu.admitted, locale) })}
        </summary>
        <div>
          {localizeFormat("背包 {held} 件，绘卷 {scrolls} 张，仓库 {stored} 件。", {
            held: formatNum(menu.held, locale),
            scrolls: formatNum(menu.scrolls, locale),
            stored: formatNum(menu.stored, locale),
          })}
        </div>
        {(menu.shura_attack > 0 || menu.shura_defense > 0) && (
          <div>
            {localizeFormat("已载入修罗玉加成：攻击 +{atk} / 防御 +{def}。", {
              atk: menu.shura_attack,
              def: menu.shura_defense,
            })}
          </div>
        )}
        {(menu.clan_bonuses[0] > 0 || menu.clan_bonuses[1] > 0) && (
          <div>
            {localizeFormat("已载入武家增益：武士 {s} 项 / 忍者 {n} 项。", {
              s: menu.clan_bonuses[0],
              n: menu.clan_bonuses[1],
            })}
          </div>
        )}
        <div>
          {localizeFormat("已载入空手基础：{level} 级 ＋{plus}（基础 {base}），武器奥义 {mystic} 项。", {
            level: menu.unarmed_level,
            plus: menu.unarmed_upgrade,
            base: formatNum(menu.unarmed_base, locale),
            mystic: menu.mystic_arts,
          })}
        </div>
        {menu.stale_worn > 0 && (
          <div>
            {localizeFormat("有 {n} 件未穿戴装备存在存档残留穿戴标记，已按实际装备栏纳入只读候选。", {
              n: menu.stale_worn,
            })}
          </div>
        )}
        {menu.ambiguous > 0 && (
          <div>
            {localizeFormat("有 {n} 件仅按当前穿戴位置识别。", { n: menu.ambiguous })}
          </div>
        )}
        {menu.excluded > 0 && (
          <div>
            {localizeFormat("另有 {n} 件归属或数据不完整，未参与推荐。", { n: menu.excluded })}
          </div>
        )}
        {menu.tails > 0 && (
          <div>
            {localizeFormat("已跳过 {n} 行空白占位，保留同件装备的其他词条。", { n: menu.tails })}
          </div>
        )}
      </details>
    </div>
  );
}

type Options = Exclude<keyof Leaders, "goal">;
const optionLabels: Record<Options, string> = {
  best: "最高伤害",
  minimal: "少换装备",
  same_gear: "仅换阳座",
  same_cores: "保留阳座",
  same_sets: "保留套装档位",
};
const comparisonNotes: Record<Options, string> = {
  best: "在当前条件下，伤害最高。同伤害时优先少换装备。",
  minimal: "伤害达到最高值的 99%，换件数最少。同件数取最高伤害。",
  same_sets:
    "可更换具体物品，保留对照中本形态已激活的全部套装与恩宠档位。奖励数值可能随装备等级变化。",
  same_gear: "保持对照装备、主用位置和绘卷，最多更换两枚阳座魂核。",
  same_cores: "保持两枚阳座魂核，比较武器、防具、饰品和绘卷。",
};

function impact(
  p: Metrics,
  w: Metrics | null,
  goal: Objective,
  single: boolean,
  locale: CombatLocale,
) {
  if (!w) return localize("无法单独复算");
  if (goal === "window" && (!p.window || !w.window)) return localize("可打击数发生变化");
  const key = single ? "first" : goal === "opening" ? "six" : goal === "window" ? "window" : "total";
  const d = p[key] - w[key];
  if (!d) return localize("此项不变");
  return localizeFormat(d > 0 ? "增加 {n}" : "减少 {n}", { n: formatNum(Math.abs(d), locale) });
}

function withoutReduction(
  p: CombatRecipe,
  goal: Objective,
  single: boolean,
  locale: CombatLocale,
) {
  const w = p.without_reduction;
  if (!w) return localize("该目标无法单独复算");
  if (goal === "window" && (!p.window || !w.window)) return localize("可达到的击数改变");
  const key = single ? "first" : goal === "opening" ? "six" : goal === "window" ? "window" : "total";
  const d = p[key] - w[key];
  return d
    ? localizeFormat(d > 0 ? "伤害减少 {n} 点" : "伤害增加 {n} 点", {
        n: formatNum(Math.abs(d), locale),
      })
    : localize("该目标伤害不变");
}

function TierTable({
  piece,
  p,
  goal,
  single,
}: {
  piece: CombatSet;
  p: CombatRecipe;
  goal: Objective;
  single: boolean;
}) {
  const locale = useUiLocale();
  const order = [...piece.tiers].sort((a, b) => b.count - a.count || Number(b.plus) - Number(a.plus));
  const top = order[0];
  return (
    <details className="co-tier" data-set={piece.marker}>
      <summary>
        <b>{setName(piece.marker, locale)}</b>
        <span>
          {piece.foreign ? localize("另一形态") + " · " : ""}
          {localizeFormat("{n} 件", { n: piece.count })}
          {piece.reduced ? localize("（需求 −1）") : ""}
          {top
            ? " → " + localizeFormat("{n} 件档", { n: top.count }) + (top.plus ? "＋" : "")
            : " · " + localize("未达门槛")}
        </span>
        {top && <span className="co-tier-name">{rewardText(top.group, locale)}</span>}
      </summary>
      <div className="co-detail">
        <small>
          {piece.positions.map(slotName).join("、")}
          {piece.plus > 0 ? " · " + localizeFormat("加强版 {n} 件", { n: piece.plus }) : ""}
        </small>
        {order.map((x, i) => (
          <div className="co-factor" key={i}>
            <span>
              {localizeFormat("{n} 件", { n: x.count })}
              {x.plus ? "＋" : ""}　{rewardText(x.group, locale)}
            </span>
            <b>{impact(p, x.without, goal, single, locale)}</b>
          </div>
        ))}
        {top && (
          <small>{localize("单独撤掉该档奖励后复算当前目标。各档相互影响，差值不能直接相加。")}</small>
        )}
      </div>
    </details>
  );
}

function Sets({
  p,
  heading,
  goal,
  single,
  style,
}: {
  p: CombatRecipe;
  heading: string;
  goal: Objective;
  single: boolean;
  style: number;
}) {
  const locale = useUiLocale();
  const ordered = [...p.sets].sort(
    (a, b) => Number(a.foreign) - Number(b.foreign) || b.count - a.count || b.tiers.length - a.tiers.length,
  );
  const prominent = ordered.filter((s) => s.count > 1 || s.tiers.length > 0);
  const rest = ordered.filter((s) => !prominent.includes(s));
  const sources = p.gear.flatMap((v, i) =>
    v?.reducer && Math.floor(i / 11) === style ? [slotName(i) + " · " + itemTitle(v)] : [],
  );
  const hasScroll = p.sets.some((s) => !s.foreign && s.positions.includes(style * 11 + 10));
  return (
    <section className="co-sets">
      <h4>{heading}</h4>
      <div className="co-source">
        {p.reduction ? (
          <>
            <b>{localize("组合效果的所需装备数 −1")}</b>
            <small>
              {sources.length ? sources.join("、") : localize("已激活")}
              {sources.length > 1 ? localize("（仅生效一次）") : ""}
            </small>
            <span className="co-impact">
              {localize("单独取消减一后，")}
              {withoutReduction(p, goal, single, locale)}
            </span>
          </>
        ) : (
          <span>{localize("组合效果所需件数未减少")}</span>
        )}
      </div>
      {hasScroll && <small>{localize("已计入本形态的绘卷。")}</small>}
      {prominent.map((s, i) => (
        <TierTable key={i} piece={s} p={p} goal={goal} single={single} />
      ))}
      {!prominent.length && <small>{localize("没有已达到的组合档位。")}</small>}
      {!!rest.length && (
        <details className="co-other">
          <summary>{localizeFormat("未达门槛的单件（{n}）", { n: rest.length })}</summary>
          {rest.map((s, i) => (
            <TierTable key={i} piece={s} p={p} goal={goal} single={single} />
          ))}
        </details>
      )}
      {p.versatile || p.core > 0 ? (
        <small className="co-event">
          {p.versatile
            ? single
              ? localizeFormat("多才多艺 · 首击 {n} 层", { n: p.split[0][2] })
              : localizeFormat("多才多艺 · 首击 {first} 层，末击 {last} 层", {
                  first: p.split[0][2],
                  last: p.split[p.hits - 1][2],
                })
            : localize("多才多艺未激活")}
          {p.core > 0
            ? localize(p.versatile ? "，多艺真髓需叠层后生效。" : "，多艺真髓未计入增伤。")
            : ""}
        </small>
      ) : null}
    </section>
  );
}

function GearCell({ item }: { item: CombatItem | null }) {
  const locale = useUiLocale();
  if (!item) return <span className="co-empty">{localize("空位")}</span>;
  return (
    <>
      <span>
        {itemTitle(item)}
        {item.storage && <span className="co-tag">{localize("仓库")}</span>}
      </span>
      <small>
        {itemStats(item)} · {localizeFormat("记录 {n}", { n: item.position + 1 })}
      </small>
      {!!item.marker && (
        <small>
          {setName(item.marker, locale)}
          {item.upgraded ? " ＋" : ""}
        </small>
      )}
      {item.reducer && <small>{localize("组合效果所需件数 −1")}</small>}
    </>
  );
}

function Differences({ base, p, r }: { base: CombatRecipe; p: CombatRecipe; r: CombatReport }) {
  useUiLocale();
  const [showAll, toggle] = useState(false);
  const changed = rowSlots(r.style).filter((i) => !same(base.gear[i], p.gear[i]));
  const paired = p.gear[22] && p.gear[23] && p.gear[22].item === p.gear[23].item;
  const shared = p.gear
    .slice(22, 24)
    .some((y) => y && p.gear.slice(24).some((q) => q?.item === y.item));
  return (
    <section>
      <div className="co-row">
        <h3>
          {localize("更换清单")} <span>{localizeFormat("{n} 件", { n: changed.length })}</span>
        </h3>
        <label className="co-check">
          <input type="checkbox" checked={showAll} onChange={(e) => toggle(e.target.checked)} />
          {localize("显示未更换栏位")}
        </label>
      </div>
      {p.hand !== r.hand && (
        <p className="co-caution">
          {localizeFormat("切换至{slot}使用{weapon}。切换主用位置不计入换件数。", {
            slot: slotName(r.style * 11 + p.hand),
            weapon: isBareHanded(r.family)
              ? localize("空手")
              : itemTitle(p.gear[r.style * 11 + p.hand]),
          })}
        </p>
      )}
      {paired && (
        <p className="co-caution">
          {localize(
            shared
              ? "两个阳座使用背包中同名的两枚魂核，记录不同，阴座也有同名魂核。尚未实机确认同名魂核能否同时装备。"
              : "两个阳座使用背包中同名的两枚魂核，记录不同。尚未实机确认同名魂核能否同时装备。",
          )}
        </p>
      )}
      {shared && !paired && (
        <p className="co-caution">
          {localize("阳座与阴座有同种魂核，记录不同。可勾选“换入魂核不与其他座位同种”再比较。")}
        </p>
      )}
      {!changed.length && !showAll ? (
        <p>{localize("该目标下可以保留对照配装。")}</p>
      ) : (
        <table className="co-gear">
          <thead>
            <tr>
              <th>{localize("栏位")}</th>
              <th>{localize("对照")}</th>
              <th>{localize("推荐")}</th>
            </tr>
          </thead>
          <tbody>
            {(showAll ? rowSlots(r.style) : changed).map((i) => (
              <tr key={i} data-change={changed.includes(i)}>
                <td>
                  {slotName(i)}
                  {i === r.style * 11 + p.hand && <small>{localize("主用")}</small>}
                </td>
                <td>
                  <GearCell item={base.gear[i]} />
                </td>
                <td>
                  <GearCell item={p.gear[i]} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

function Trace({ base, p }: { base: CombatRecipe; p: CombatRecipe }) {
  const locale = useUiLocale();
  const left = base.split,
    right = p.split;
  const pair = (row: number[] | undefined) => (row ? formatNum(row[0] + row[1], locale) : "—");
  return (
    <details className="co-checks">
      <summary>{localize("逐击核对 · 物理伤害、属性伤害与多才多艺层数")}</summary>
      <table>
        <thead>
          <tr>
            <th>{localize("击次")}</th>
            <th>{localize("对照")}</th>
            <th>{localize("推荐")}</th>
            <th>{localize("物理")}</th>
            <th>{localize("属性")}</th>
            <th>{localize("层数")}</th>
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: Math.max(left.length, right.length) }, (_, i) => {
            const line = right[i];
            return (
              <tr key={i}>
                <td>{i + 1}</td>
                <td>{pair(left[i])}</td>
                <td>{pair(line)}</td>
                <td>{line ? formatNum(line[0], locale) : "—"}</td>
                <td>{line ? formatNum(line[1], locale) : "—"}</td>
                <td>{line?.[2] ?? "—"}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </details>
  );
}

function Coverage({ r }: { r: CombatReport }) {
  const locale = useUiLocale();
  const p = r.proof;
  return (
    <details className="co-checks co-proof">
      <summary>
        {localize("求解核对")} ·{" "}
        {localizeFormat("{n} 种搭配", { n: formatBig(r.volume, locale) })}
      </summary>
      <p>
        {localize(
          "套装和恩宠按实际件数、强化档位与减件效果结算。只有确定违反负重、坚忍度或锁定套装限制，或无法改进结果的搭配才会被排除。",
        )}
      </p>
      <dl>
        <dt>{localize("逐击结算的代表搭配")}</dt>
        <dd>{formatBig(p.scored, locale)}</dd>
        <dt>{localize("与代表搭配等效")}</dt>
        <dd>{formatBig(p.equivalent, locale)}</dd>
        <dt>{localize("被同条件下更优或持平的方案覆盖")}</dt>
        <dd>{formatBig(p.dominated, locale)}</dd>
        <dt>{localize("伤害上限无法改进结果")}</dt>
        <dd>{formatBig(p.pruned, locale)}</dd>
        <dt>{localize("不满足所选约束条件")}</dt>
        <dd>{formatBig(p.infeasible, locale)}</dd>
      </dl>
      <p>
        {localize(
          "同一套装备从不同主用位置出招，分开计数。五项合计与搭配总数一致。对照和最终方案另行逐击复核。只对当前目标和已建模的触发条件有效。",
        )}
      </p>
    </details>
  );
}

function LoadPill({ label, recipe }: { label: string; recipe: CombatRecipe }) {
  const ratio = recipe.capacity ? (100 * recipe.weight) / recipe.capacity : 0;
  const over = recipe.capacity > 0 && recipe.weight > recipe.capacity;
  const rank = agilityRank(recipe.agility);
  return (
    <span className="co-pill" data-over={over}>
      {label} {ratio.toFixed(1)}% · {localize("敏捷")} {rank}
    </span>
  );
}

function Report({ run, r }: { run: Run; r: CombatReport }) {
  const locale = useUiLocale();
  const single = run.query.attack.kind === "direct";
  const series = run.query.attack.kind === "series";
  const which: Objective = "opening";
  const [option, setOption] = useState<Options>("best");
  const goal = r.goals.find((g) => g.goal === which) ?? r.goals[0];
  const resolvedOption: Options = goal[option] !== null ? option : "best";
  const base = r.recipes[r.base];
  const p = r.recipes[goal[resolvedOption]!];
  const best = r.recipes[goal.best];
  const minimal = r.recipes[goal.minimal];
  const held = r.hand + r.style * 11;
  const v = metric(p, which),
    b = metric(base, which);
  const gap = metric(best, which) - metric(minimal, which);
  const titleText = localize(single ? "单次命中" : "连招总伤害");
  const panel: [string, keyof Pick<CombatRecipe, "attack" | "hp" | "ki" | "defense" | "agility">][] =
    [
      ["攻击力", "attack"],
      ["体力", "hp"],
      ["精力", "ki"],
      ["防御力", "defense"],
      ["敏捷值", "agility"],
    ];
  const profile = run.menu.families[r.family];
  const sc = r.scenario;
  const activeAilments = [
    sc.ailments.scorched && localize("灼烧"),
    sc.ailments.saturated && localize("饱和"),
    sc.ailments.electrified && localize("感电"),
    sc.ailments.blustered && localize("风异常"),
  ].filter(Boolean);

  return (
    <div className="co-results" data-goal={which} data-choice={resolvedOption}>
      <div className="co-row">
        <h3>
          {localize(familyNames[r.family])} · {actionTitle(profile, run.query.attack, locale)}
        </h3>
        <span className="co-count" data-coverage={r.coverage}>
          {localize(
            r.coverage === "restricted"
              ? "仅覆盖可识别装备"
              : resolvedOption === "best"
                ? "当前条件下全局最优"
                : resolvedOption === "minimal"
                  ? "达到 99% 伤害的最少换件方案"
                  : "所选限制下全局最优",
          )}
        </span>
      </div>
      <div className="co-sub">
        {isBareHanded(r.family)
          ? r.changed_weapon
            ? localizeFormat("对照仅将{slot}模拟卸下为空手，其余穿戴不变。", {
                slot: slotName(held),
              })
            : localizeFormat("对照使用当前{slot}空手，其余穿戴不变。", {
                slot: slotName(held),
              })
          : r.changed_weapon
            ? localizeFormat("对照仅将{slot}模拟替换为{weapon}，其余穿戴不变。", {
                slot: slotName(held),
                weapon: itemName(base.gear[held]!),
              })
            : localizeFormat("对照使用当前{weapon}，其余穿戴不变。", {
                weapon: itemName(base.gear[held]!),
              })}
      </div>
      {!r.base_feasible && (
        <p className="co-caution">
          {localize("当前对照配装不满足所选限制，推荐方案已严格满足全部约束。")}
        </p>
      )}
      {r.coverage === "restricted" && (
        <p className="co-caution">
          {localize("有物品无法确认归属或词条，结果只覆盖可识别的搭配。")}
        </p>
      )}
      <section className="co-metric">
        <div>
          <span>{titleText}</span>
          <strong>
            {formatNum(b, locale)}
            <span aria-hidden="true"> → </span>
            {formatNum(v, locale)}
          </strong>
        </div>
        <div className="co-uplift" data-up={v > b}>
          {delta(v, b)}
        </div>
      </section>
      <div className="co-load-strip">
        <LoadPill label={localize("对照负重")} recipe={base} />
        <span aria-hidden="true">→</span>
        <LoadPill label={localize("推荐负重")} recipe={p} />
        <span className="co-pill">
          {localize("坚忍度")} {formatNum(base.toughness, locale)} ({toughnessRank(base.toughness_grade)}) →{" "}
          {formatNum(p.toughness, locale)} ({toughnessRank(p.toughness_grade)})
        </span>
        <span className="co-pill">{loadCapLabel(r.load_cap)}</span>
        {r.toughness_cap !== "unlimited" && (
          <span className="co-pill">{toughnessCapLabel(r.toughness_cap)}</span>
        )}
        {r.locked_sets.map((ls) => (
          <span className="co-pill" key={ls.marker}>
            {localize("锁定")} · {lockedSetLabel(ls, locale)}
          </span>
        ))}
      </div>
      <div className="co-tabs co-choices">
        {(Object.keys(optionLabels) as Options[]).map((k) => {
          const idx = goal[k];
          const unavailable = idx === null;
          return (
            <button
              type="button"
              key={k}
              disabled={unavailable}
              aria-pressed={resolvedOption === k}
              onClick={() => !unavailable && setOption(k)}
            >
              {localize(optionLabels[k])}{" "}
              <span>
                ·{" "}
                {unavailable
                  ? localize("不满足限制")
                  : localizeFormat("{n} 件", { n: r.recipes[idx].changes })}
              </span>
            </button>
          );
        })}
      </div>
      <p className="co-sub">
        {localize(comparisonNotes[resolvedOption])}
        {resolvedOption === "best" && best.changes > minimal.changes && (
          <button type="button" className="co-link" onClick={() => setOption("minimal")}>
            {gap
              ? localizeFormat("少换 {n} 件，只少 {gap} 点", {
                  n: best.changes - minimal.changes,
                  gap: formatNum(gap, locale),
                })
              : localizeFormat("少换 {n} 件，伤害相同", {
                  n: best.changes - minimal.changes,
                })}
          </button>
        )}
      </p>
      {series && (
        <div className="co-columns co-fixed">
          {p.split.map(([x, y], i) => (
            <div key={i}>
              <small>{localizeFormat("第 {n} 击", { n: i + 1 })}</small>
              <b>{formatNum(x + y, locale)}</b>
              <small>
                {localize("对照")}{" "}
                {formatNum(base.split[i][0] + base.split[i][1], locale)}
              </small>
            </div>
          ))}
        </div>
      )}
      <div className="co-assume">
        {playerHpLabel(sc.player_hp)} · {localize(sc.low_ki ? "低精力" : "满精起手")} ·{" "}
        {r.style === 0 ? stanceLabel(sc.stance) + " · " : localize("忍者无架势") + " · "}
        {localizeFormat("目标防御 {n}", { n: formatNum(r.defense, locale) })} ·{" "}
        {localize(sc.target_full_hp ? "敌人满血起手" : "敌人非满血")}
        {activeAilments.length > 0 ? " · " + activeAilments.join("/") : ""}
        {sc.faint_infernal_glow ? " · " + localize("微弱狱光") : ""}
        {sc.empowered_onmyo ? " · " + localize("发扬阴阳术") : ""}
        {sc.summon_slot !== null ? " · " + localize("使役发扬") + " · " + localizeFormat("阴座 {n}", { n: sc.summon_slot }) : ""}
        {sc.death_dancer > 0
          ? " · " + localizeFormat("流连若舞 {n} 层", { n: sc.death_dancer })
          : ""}
        {sc.rock_solid > 0
          ? " · " + localizeFormat("坚若盘石 {n} 层", { n: sc.rock_solid })
          : ""}
        {sc.arts_proficiency
          ? " · " +
            (sc.arts_history > 0
              ? localizeFormat("武技熟练度（权重 {n}）", { n: sc.arts_history })
              : localize("武技熟练度"))
          : ""}
        {sc.rear_hit ? " · " + localize("背后攻击") : ""}
        {sc.extra_positive > 0
          ? " · " + localizeFormat("额外正面效果 {n} 个", { n: sc.extra_positive })
          : ""}
      </div>
      {series && (
        <p className="co-caution">
          {localize("多段对照按零层计算，未模拟命中后追加的临时增益。")}
        </p>
      )}
      <h3>
        {localize("套装与恩宠")} <span>{localize("展开查看来源和各档影响")}</span>
      </h3>
      <p className="co-explain">
        {localize(
          "各档按当前目标分别复算。伤害不变可能是触发条件未满足、效果未模拟，或奖励只影响其他属性。",
        )}
      </p>
      <div className="co-duo">
        <Sets p={base} heading={localize("对照")} goal={which} single={single} style={r.style} />
        <Sets p={p} heading={localize("推荐")} goal={which} single={single} style={r.style} />
      </div>
      <Differences p={p} r={r} base={base} />
      <details className="co-checks">
        <summary>{localize("角色面板与装备重量")}</summary>
        <table>
          <thead>
            <tr>
              <th>{localize("项目")}</th>
              <th>{localize("对照")}</th>
              <th>{localize("推荐")}</th>
            </tr>
          </thead>
          <tbody>
            {panel.map(([label, k]) => (
              <tr key={k}>
                <td>{localize(label)}</td>
                <td>{formatNum(base[k], locale)}</td>
                <td>{formatNum(p[k], locale)}</td>
              </tr>
            ))}
            <tr>
              <td>{localize("坚忍度")}</td>
              {[base, p].map((x, i) => (
                <td key={i}>
                  {formatNum(x.toughness, locale)} ({toughnessRank(x.toughness_grade)})
                </td>
              ))}
            </tr>
            <tr>
              <td>{localize("负重比例")}</td>
              {[base, p].map((x, i) => (
                <td key={i}>
                  {x.capacity ? ((100 * x.weight) / x.capacity).toFixed(1) + "%" : "—"}
                </td>
              ))}
            </tr>
          </tbody>
        </table>
      </details>
      <Trace base={base} p={p} />
      <Coverage r={r} />
      <div className="co-foot" role="note">
        {localize(
          "只计算当前条件能触发的已核实效果。未模拟闪避、化解、外部临时增益及实战覆盖率。物品来自存档，未验证自然掉落。",
        )}
      </div>
    </div>
  );
}

function Progress({
  state,
  onCancel,
}: {
  state: "reading" | "searching";
  onCancel?: () => void;
}) {
  useUiLocale();
  return (
    <div role="status" className="co-state">
      <div className="co-progress" aria-hidden="true" />
      <b>
        {localize(
          state === "reading" ? "正在读取穿戴、背包和本机招式…" : "正在比较背包配装…",
        )}
      </b>
      <small>
        {localize(
          state === "reading" ? "使用当前已打开的存档" : "计算套装与恩宠，逐击核对伤害",
        )}
      </small>
      {state === "searching" && onCancel && (
        <button type="button" className="co-cancel-btn" onClick={onCancel}>
          {localize("取消搜索")}
        </button>
      )}
    </div>
  );
}

function Native({ saveId, snapshot, level, close, legacy }: Props & { legacy: () => void }) {
  const locale = useUiLocale();
  const dialog = useRef<HTMLDialogElement>(null);
  const activeEpoch = useRef(0);
  const [s, dispatch] = useReducer(transition, {
    phase: "reading",
    includeStorage: false,
  } as PreviewState);
  const busy = s.phase === "reading" || s.phase === "searching";

  const cancelRunning = () => {
    activeEpoch.current += 1;
    const snap = saveObserver?.getSnapshot();
    if (snap?.job && snap.job.kind === "save.loadout_detail" && snap.job.cancellable) {
      void saveObserver?.cancel();
    }
  };

  const handleClose = () => {
    cancelRunning();
    close();
  };

  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => {
      cancelRunning();
      el.close();
    };
  }, []);

  useEffect(() => {
    if (s.phase !== "reading" && s.phase !== "searching") return;
    const epoch = ++activeEpoch.current;
    const read = async () => {
      const combat: CombatRequest =
        s.phase === "reading"
          ? { mode: "menu", locale, include_storage: s.includeStorage }
          : s.query;
      const result = await saveObserver!.run(() =>
        window.operations.execute({
          method: "save.loadout_detail",
          params: { save_id: saveId, snapshot_ref: snapshot, selection: { kind: "active" }, combat },
        }),
      );
      if (activeEpoch.current !== epoch) return;
      if (!result || !("loadout_detail" in result) || result.loadout_detail.selection?.kind !== "active")
        throw Error("INVALID_LOADOUT_RESULT");
      const reply = result.loadout_detail.combat;
      if (s.phase === "reading" && reply?.kind === "menu") {
        checkMenu(reply);
        dispatch({ type: "read", menu: reply });
        return;
      }
      if (s.phase === "searching" && reply?.kind === "result") {
        checkReport(s.menu, s.query, reply);
        dispatch({ type: "finish", result: reply });
        return;
      }
      throw Error("INVALID_LOADOUT_RESULT");
    };
    void read().catch((error) => {
      if (activeEpoch.current !== epoch) return;
      const status = readStatus(s.phase === "reading" ? "optimizer" : "search", error);
      if (status.code === "LOADOUT_OPT_CANCELLED" && s.phase === "searching") {
        dispatch({ type: "cancel" });
        return;
      }
      dispatch({ type: "error", status });
    });
    return () => {
      if (activeEpoch.current === epoch) {
        activeEpoch.current += 1;
      }
    };
  }, [s, saveId, snapshot, locale]);

  const ready = s.phase === "ready";
  return (
    <dialog
      className="wo-dialog co-dialog"
      lang={locale}
      aria-label={localize("装备优化器")}
      ref={dialog}
      onCancel={(e) => {
        e.preventDefault();
        handleClose();
      }}
      data-phase={s.phase}
    >
      <header className="co-header">
        <div>
          <h2>{localize("装备优化器")}</h2>
          <div className="co-sub">
            {localizeFormat("当前存档 · {level} 级", { level })}　{localize("只读预览")}
            {"menu" in s && (
              <>
                　
                {localizeFormat("背包 {held} 件　绘卷 {scrolls} 张", {
                  held: formatNum(s.menu.held, locale),
                  scrolls: formatNum(s.menu.scrolls, locale),
                })}
              </>
            )}
          </div>
        </div>
        <div className="co-actions">
          <button type="button" onClick={legacy} disabled={busy}>
            {localize("旧版词条对照")}
          </button>
          <button type="button" onClick={handleClose}>
            {localize("关闭")}
          </button>
        </div>
      </header>
      {s.phase === "reading" ? (
        <Progress state="reading" />
      ) : s.phase === "failed" ? (
        <div className="co-state">
          <ReadFeedback status={s.status} />
        </div>
      ) : s.phase === "unavailable" ? (
        <p className="co-state">{localize("背包中未找到可用的近战武器。")}</p>
      ) : (
        <div className="co-work">
          <Filters
            run={s}
            edit={(query) => dispatch({ type: "edit", query })}
            reloadStorage={(includeStorage) =>
              dispatch({ type: "reload", includeStorage, preferredFamily: s.query.family })
            }
            submit={() => dispatch({ type: "run" })}
            busy={busy}
            ready={ready}
          />
          <div className="co-main" key={s.phase}>
            {s.phase === "searching" ? (
              <Progress
                state="searching"
                onCancel={() => {
                  cancelRunning();
                  dispatch({ type: "cancel" });
                }}
              />
            ) : s.phase === "editing" ? (
              <div className="co-state">{localize("比较条件已更改。选择“开始比较”重新计算。")}</div>
            ) : s.phase === "rejected" ? (
              <ReadFeedback status={s.status} />
            ) : s.phase === "ready" ? (
              <Report run={s} r={s.result} />
            ) : null}
          </div>
        </div>
      )}
    </dialog>
  );
}

export function CombatOptimizer(props: Props) {
  const [legacy, show] = useState(false);
  return legacy ? (
    <WaterOptimizer {...props} close={() => show(false)} />
  ) : (
    <Native {...props} legacy={() => show(true)} />
  );
}
