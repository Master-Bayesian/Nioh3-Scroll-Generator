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
const moveGroups = ["武技", "普通攻击", "空中招式", "其他动作", "还没学会或没启用"] as const;
/** The option group of a move: what a player looks for first comes first. */
function groupOf(x: Move): (typeof moveGroups)[number] {
  if (!x.enabled) return "还没学会或没启用";
  if (x.air) return "空中招式";
  switch (x.kind) {
    case "skill":
    case "variant":
    case "hell":
      return "武技";
    case "quick":
    case "heavy":
      return "普通攻击";
    case "other":
      return "其他动作";
  }
}
/** Moves that share a name within a group get a running number, so each option reads differently. */
function moveLabels(actions: Move[], locale: CombatLocale): Map<number, string> {
  const named = actions.map((x) => ({
    x,
    key: groupOf(x) + "\t" + moveName({ ...x, air: false, enabled: true }, locale, localize),
  }));
  const total = new Map<string, number>();
  for (const { key } of named) total.set(key, (total.get(key) ?? 0) + 1);
  const used = new Map<string, number>();
  return new Map(
    named.map(({ x, key }) => {
      const n = (used.get(key) ?? 0) + 1;
      used.set(key, n);
      const name = key.slice(key.indexOf("\t") + 1);
      return [x.index, total.get(key) === 1 ? name : name + " " + n];
    }),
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
    return r ? routeName(f, r, locale) : localize("整套连招");
  }
  const a = selectedMove(f, x);
  return a
    ? moveLabels(f.actions, locale).get(a.index)! +
        " · " +
        localizeFormat("第 {n} 下", { n: x.contact + 1 })
    : localize("单独一下");
}

function loadCapLabel(cap: LoadCapMode): string {
  switch (cap) {
    case "no_overload":
      return localize("不超重就行");
    case "agility_b":
      return localize("敏捷 B 以上（负重不超过 70%）");
    case "agility_a":
      return localize("敏捷 A 以上（负重不超过 30%）");
    case "unlimited":
      return localize("不管负重");
  }
}

function toughnessCapLabel(cap: ToughnessCapMode): string {
  switch (cap) {
    case "unlimited":
      return localize("不要求");
    case "grade_b":
      return localize("B 以上（130）");
    case "grade_a":
      return localize("A 以上（260）");
    case "grade_aa":
      return localize("AA（320，需要“刚之深奥”）");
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
      return localize("满血");
    case "normal":
      return localize("没满，也没到绝境");
    case "critical":
      return localize("绝境（30% 以下）");
  }
}

function Filters({
  run,
  edit,
  reloadStorage,
  submit,
  legacy,
  busy,
  ready,
}: {
  run: Run;
  edit: (q: ComparisonRequest) => void;
  reloadStorage: (next: boolean) => void;
  submit: () => void;
  legacy: () => void;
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
  const labels = useMemo(() => moveLabels(f.actions, locale), [f, locale]);
  const list = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return f.actions.filter((x) => labels.get(x.index)!.toLowerCase().includes(needle));
  }, [f, filter, labels]);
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
        <legend>{localize("1. 选武器")}</legend>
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
          {localize("用哪一把")}
          {isBareHanded(q.family) ? (
            <select value="" aria-label={localize("用哪一把")} disabled>
              <option value="">{localize("空手（这一栏不放武器）")}</option>
            </select>
          ) : (
            <select
              value={q.weapon ?? ""}
              aria-label={localize("用哪一把")}
              onChange={(e) =>
                set({ weapon: e.target.value === "" ? null : Number(e.target.value) })
              }
            >
              <option value="">
                {localizeFormat("帮我从所有{family}里挑", { family: localize(familyNames[q.family]) })}
              </option>
              {f.weapons.map((w) => (
                <option value={w.row} key={w.row}>
                  {itemName(w)}
                  {f.weapons.some((x) => x !== w && itemName(x) === itemName(w))
                    ? " · " + localizeFormat("背包记录 {n}", { n: w.position + 1 })
                    : ""}
                  {w.storage ? " · " + localize("仓库") : ""}
                </option>
              ))}
            </select>
          )}
        </label>
      </fieldset>

      <fieldset disabled={busy}>
        <legend>{localize("2. 选招式")}</legend>
        <small>{localize("选你最常用的一招，按它的伤害来挑装备。")}</small>
        {f.routes.length > 0 && (
          <div className="co-tabs co-modes">
            <button
              type="button"
              aria-pressed={!!activeRoute}
              disabled={!first}
              onClick={() => first && set({ attack: { kind: "series", start: first.start }, prior: 0 })}
            >
              {localize("整套连招")}
            </button>
            <button
              type="button"
              aria-pressed={!!a}
              onClick={() => pick(f.actions.find((x) => x.enabled && !!x.name) ?? f.actions[0])}
            >
              {localize("单独一下")}
            </button>
          </div>
        )}
        {f.routes.length > 0 && !first && <small>{localize("这种武器的连招还没学会或没启用。")}</small>}
        {activeRoute && (
          <>
            <label>
              {localize("连招")}
              <select
                aria-label={localize("连招")}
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
            <small>{localize("从头打到尾，每一下都算进去。不算“多才多艺”叠层。")}</small>
          </>
        )}
        {a && q.attack.kind === "direct" && (
          <>
            <label>
              {localize("招式")}
              {filter ? " · " + localizeFormat("找到 {n} 个", { n: list.length }) : ""}
              <select
                aria-label={localize("招式")}
                value={a.index}
                onChange={(e) => {
                  const next = f.actions.find((x) => x.index === Number(e.target.value));
                  if (next) pick(next);
                }}
              >
                {!list.includes(a) && (
                  <option value={a.index}>
                    {localize("已选")} · {labels.get(a.index)}
                  </option>
                )}
                {moveGroups.map((g) => {
                  const rows = list.filter((x) => groupOf(x) === g);
                  return rows.length ? (
                    <optgroup key={g} label={localize(g)}>
                      {rows.map((x) => (
                        <option key={x.index} value={x.index}>
                          {labels.get(x.index)}
                        </option>
                      ))}
                    </optgroup>
                  ) : null;
                })}
              </select>
            </label>
            {!a.enabled && (
              <small className="co-warn">
                {localize("这招你还没学会或没装上。可以先看伤害，但要启用后才能打出来。")}
              </small>
            )}
            {(isBareHanded(q.family) ||
              a.hits.some(
                (x) => x.unarmed && q.attack.kind === "direct" && x.ordinal === q.attack.contact,
              )) && (
              <small className="co-warn">
                {localizeFormat("空手攻击力按你的存档算（{level} 级 ＋{plus}，基础 {base}）。", {
                  level: menu.unarmed_level,
                  plus: menu.unarmed_upgrade,
                  base: formatNum(menu.unarmed_base, locale),
                })}
              </small>
            )}
          </>
        )}
        {a && q.attack.kind === "direct" && (
          <details className="co-more">
            <summary>{localize("招式细节")}</summary>
            <label>
              {localize("搜索招式")}
              <input
                type="search"
                value={filter}
                placeholder={localize("输入招式名")}
                onChange={(e) => search(e.target.value)}
              />
            </label>
            <label>
              {localize("算第几下")}
              <select
                value={q.attack.contact}
                aria-label={localize("算第几下")}
                onChange={(e) =>
                  set({ attack: { kind: "direct", action: a.index, contact: Number(e.target.value) } })
                }
              >
                {a.hits.map((h) => (
                  <option key={h.ordinal} value={h.ordinal}>
                    {localizeFormat("第 {n} 下", { n: h.ordinal + 1 })} ·{" "}
                    {localizeFormat("出手后 {n} 帧", { n: h.frame })}
                    {h.unarmed ? " · " + localize("空手") : ""}
                  </option>
                ))}
              </select>
            </label>
            <small>{localize("有的招式会打好几下，这里只算选中的这一下。同名招式可能是不同的打法。")}</small>
            <label>
              {localize("之前已用过几种武技")}
              <select
                value={q.prior}
                aria-label={localize("之前已用过几种武技")}
                onChange={(e) => set({ prior: Number(e.target.value) })}
              >
                {Array.from({ length: 10 }, (_, i) => (
                  <option key={i} value={i}>
                    {i === 0
                      ? localize("0（刚开打）")
                      : String(i)}
                  </option>
                ))}
              </select>
            </label>
            <small>
              {localize("只影响“多才多艺”这类靠换招叠层的加成。不确定就留 0。")}
            </small>
            <small>
              {menu.versatile_skill
                ? localize("你已启用“多才多艺”技能。")
                : localize("你没启用“多才多艺”技能，只有装备自带时才会叠层。")}
            </small>
          </details>
        )}
      </fieldset>

      <fieldset disabled={busy}>
        <legend>{localize("3. 有什么要求")}</legend>
        <label>
          {localize("负重")}
          <select
            value={q.load_cap}
            aria-label={localize("负重")}
            onChange={(e) => set({ load_cap: e.target.value as LoadCapMode })}
          >
            {(["no_overload", "agility_b", "agility_a", "unlimited"] as LoadCapMode[]).map((c) => (
              <option key={c} value={c}>
                {loadCapLabel(c)}
              </option>
            ))}
          </select>
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.freeze_cores}
            onChange={(e) => set({ freeze_cores: e.target.checked })}
          />
          {localize("不换魂核")}
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.keep_worn}
            onChange={(e) => set({ keep_worn: e.target.checked })}
          />
          {localize("不换现在穿的，只补空位")}
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={menu.include_storage}
            disabled={busy || menu.stored === 0}
            onChange={(e) => reloadStorage(e.target.checked)}
          />
          {localize("仓库里的也一起挑")}
          {menu.stored > 0 ? `（${formatNum(menu.stored, locale)}）` : ""}
        </label>
        <small>{localize("另一形态的装备和阴座魂核不会动。")}</small>
        <details className="co-more">
          <summary>{localize("更多要求")}</summary>
        <label>
          {localize("坚忍度")}
          <select
            value={q.toughness_cap}
            aria-label={localize("坚忍度")}
            onChange={(e) => set({ toughness_cap: e.target.value as ToughnessCapMode })}
          >
            {(["unlimited", "grade_b", "grade_a", "grade_aa"] as ToughnessCapMode[]).map((c) => (
              <option key={c} value={c}>
                {toughnessCapLabel(c)}
              </option>
            ))}
          </select>
        </label>
        <label className="co-check">
          <input
            type="checkbox"
            checked={q.different_cores}
            disabled={q.freeze_cores}
            onChange={(e) => set({ different_cores: e.target.checked })}
          />
          {localize("不装两枚同种魂核")}
        </label>
        <label>
          {localize("换上的装备最高＋几")}
          <input
            type="number"
            min={0}
            max={65535}
            step={1}
            aria-label={localize("换上的装备最高＋几")}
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
        </details>
        <details className="co-lock-sets">
          <summary>
            {localize("必须保留的套装")}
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
                      aria-label={localize("不再保留")}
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
                  {localize("套装或恩宠")}
                  <select
                    aria-label={localize("套装或恩宠")}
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
                    aria-label={localize("至少几件")}
                    value={`${selectedTier.pieces}:${selectedTier.plus ? 1 : 0}`}
                    onChange={(e) => setPickTierKey(e.target.value)}
                  >
                    {selectedSetOption.tiers.map((t) => {
                      const key = `${t.pieces}:${t.plus ? 1 : 0}`;
                      return (
                        <option key={key} value={key}>
                          {localizeFormat("{n} 件效果", { n: t.pieces })}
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
                    {localize("加上")}
                  </button>
                </div>
              </>
            ) : (
              <small>
                {q.locked_sets.length >= 4
                  ? localize("最多保留 4 种。")
                  : localize("背包里没有能凑成的套装或恩宠。")}
              </small>
            )}
            <small>
              {localize("想留着某个套装效果就加在这里，剩下的位置再挑伤害最高的。")}
            </small>
          </div>
        </details>
      </fieldset>

      <details className="co-scenario">
        <summary>{localize("战斗状态（不懂可以不改）")}</summary>
        <fieldset disabled={busy} className="co-scenario-body">
          <label>
            {localize("敌人防御")}
            <select
              value={q.scenario.defense}
              aria-label={localize("敌人防御")}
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
              {localize("架势")}
              <select
                value={q.scenario.stance}
                aria-label={localize("架势")}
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
            <small>{localize("忍者没有上中下段，不用选架势。")}</small>
          )}
          <label>
            {localize("你的血量")}
            <select
              value={q.scenario.player_hp}
              aria-label={localize("你的血量")}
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
            {localize("敌人还是满血")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.low_ki}
              onChange={(e) => setScenario({ low_ki: e.target.checked })}
            />
            {localize("你的精力很低")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.rear_hit}
              onChange={(e) => setScenario({ rear_hit: e.target.checked })}
            />
            {localize("从背后打")}
          </label>
          <label className="co-check">
            <input
              type="checkbox"
              checked={q.scenario.arts_proficiency}
              onChange={(e) => setScenario({ arts_proficiency: e.target.checked })}
            />
            {localize("算上武技熟练度加成")}
          </label>
          {f.style === 0 && (
            <label>
              {localize("武技熟练度层数")}
              {menu.arts_secret
                ? " · " + localize("上限 +100%（秘奥·武士）")
                : " · " + localize("上限 +50%")}
              <select
                value={q.scenario.arts_history}
                aria-label={localize("武技熟练度层数")}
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
          <label>{localize("敌人身上的异常")}</label>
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
            {localize("发扬阴阳术已触发（月读 7 件）")}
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
            {localize("使役发扬已触发（猿田彦 6 件）")}
          </label>
          {!firstSummon && <small>{localize("当前没有可用的阴座术。")}</small>}
          {q.scenario.empowered_summoning && (
            <label>
              {localize("用哪个阴座的术触发")}
              <select
                aria-label={localize("用哪个阴座的术触发")}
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
            {localize("身上还有几个增益（黑田套装等用）")}
            <select
              value={q.scenario.extra_positive}
              aria-label={localize("身上还有几个增益（黑田套装等用）")}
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

      <div className="co-go">
        <button type="button" className="primary co-run" onClick={submit} disabled={busy || ready}>
          {localize(busy ? "正在计算…" : ready ? "已是最新结果" : "帮我配装")}
        </button>
      </div>

      <details className="co-note">
        <summary>
          {localizeFormat("读到了 {n} 件装备", { n: formatNum(menu.admitted, locale) })}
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
            {localizeFormat("已算上修罗玉：攻击 +{atk}，防御 +{def}。", {
              atk: menu.shura_attack,
              def: menu.shura_defense,
            })}
          </div>
        )}
        {(menu.clan_bonuses[0] > 0 || menu.clan_bonuses[1] > 0) && (
          <div>
            {localizeFormat("已算上武家增益：武士 {s} 项，忍者 {n} 项。", {
              s: menu.clan_bonuses[0],
              n: menu.clan_bonuses[1],
            })}
          </div>
        )}
        <div>
          {localizeFormat("已算上空手 {level} 级 ＋{plus}（基础 {base}）和 {mystic} 项武器奥义。", {
            level: menu.unarmed_level,
            plus: menu.unarmed_upgrade,
            base: formatNum(menu.unarmed_base, locale),
            mystic: menu.mystic_arts,
          })}
        </div>
        {menu.stale_worn > 0 && (
          <div>
            {localizeFormat("有 {n} 件装备在存档里还标着“穿着”，其实没穿，也一起算进去了。", {
              n: menu.stale_worn,
            })}
          </div>
        )}
        {menu.ambiguous > 0 && (
          <div>
            {localizeFormat("有 {n} 件穿着的装备编号不清楚，按所在位置识别。", { n: menu.ambiguous })}
          </div>
        )}
        {menu.excluded > 0 && (
          <div>
            {localizeFormat("有 {n} 件数据不完整，没有参与推荐。", { n: menu.excluded })}
          </div>
        )}
        <button type="button" className="co-link" onClick={legacy} disabled={busy}>
          {localize("旧版词条对照")}
        </button>
      </details>
    </div>
  );
}

type Options = Exclude<keyof Leaders, "goal">;
const optionLabels: Record<Options, string> = {
  best: "伤害最高",
  minimal: "少换几件",
  same_gear: "只换魂核",
  same_cores: "不换魂核",
  same_sets: "保留现有套装",
};
const comparisonNotes: Record<Options, string> = {
  best: "伤害最高的搭配。伤害一样时，选换得最少的。",
  minimal: "伤害不低于最高的 99%，但换的件数最少。",
  same_sets:
    "你现在有的套装和恩宠效果都还在，只换具体装备。",
  same_gear: "装备都不动，最多换两枚阳座魂核。",
  same_cores: "魂核不动，只换武器、防具、饰品和绘卷。",
};

function impact(
  p: Metrics,
  w: Metrics | null,
  goal: Objective,
  single: boolean,
  locale: CombatLocale,
) {
  if (!w) return localize("没法单独算");
  if (goal === "window" && (!p.window || !w.window)) return localize("可打击数发生变化");
  const key = single ? "first" : goal === "opening" ? "six" : goal === "window" ? "window" : "total";
  const d = p[key] - w[key];
  if (!d) return localize("伤害不变");
  return localizeFormat(d > 0 ? "伤害 +{n}" : "伤害 −{n}", { n: formatNum(Math.abs(d), locale) });
}

function withoutReduction(
  p: CombatRecipe,
  goal: Objective,
  single: boolean,
  locale: CombatLocale,
) {
  const w = p.without_reduction;
  if (!w) return localize("没法单独算");
  if (goal === "window" && (!p.window || !w.window)) return localize("可达到的击数改变");
  const key = single ? "first" : goal === "opening" ? "six" : goal === "window" ? "window" : "total";
  const d = p[key] - w[key];
  return d
    ? localizeFormat(d > 0 ? "伤害减少 {n} 点" : "伤害增加 {n} 点", {
        n: formatNum(Math.abs(d), locale),
      })
    : localize("伤害不变");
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
          {piece.reduced ? localize("（少凑 1 件）") : ""}
          {top
            ? " → " + localizeFormat("{n} 件效果", { n: top.count }) + (top.plus ? "＋" : "")
            : " · " + localize("还没凑够")}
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
          <small>{localize("每个数字是这个效果单独带来的伤害。效果会互相影响，不能直接加起来。")}</small>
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
            <b>{localize("套装少凑 1 件也能生效")}</b>
            <small>
              {sources.length ? sources.join("、") : localize("已激活")}
              {sources.length > 1 ? localize("（仅生效一次）") : ""}
            </small>
            <span className="co-impact">
              {localize("去掉它的话，")}
              {withoutReduction(p, goal, single, locale)}
            </span>
          </>
        ) : (
          <span>{localize("没有“少凑 1 件”的效果")}</span>
        )}
      </div>
      {hasScroll && <small>{localize("已计入本形态的绘卷。")}</small>}
      {prominent.map((s, i) => (
        <TierTable key={i} piece={s} p={p} goal={goal} single={single} />
      ))}
      {!prominent.length && <small>{localize("没有凑成的套装。")}</small>}
      {!!rest.length && (
        <details className="co-other">
          <summary>{localizeFormat("还没凑够的（{n}）", { n: rest.length })}</summary>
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
        {itemStats(item)} · {localizeFormat("背包记录 {n}", { n: item.position + 1 })}
      </small>
      {!!item.marker && (
        <small>
          {setName(item.marker, locale)}
          {item.upgraded ? " ＋" : ""}
        </small>
      )}
      {item.reducer && <small>{localize("套装少凑 1 件")}</small>}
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
          {localize("要换的装备")} <span>{localizeFormat("{n} 件", { n: changed.length })}</span>
        </h3>
        <label className="co-check">
          <input type="checkbox" checked={showAll} onChange={(e) => toggle(e.target.checked)} />
          {localize("也显示不用换的")}
        </label>
      </div>
      {p.hand !== r.hand && (
        <p className="co-caution">
          {localizeFormat("出招时要切到{slot}的{weapon}。", {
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
              ? "这里用了同名的魂核，阴座也有一枚。我们还没在游戏里确认能不能同时装。装不上的话，请勾选“不装两枚同种魂核”再算一次。"
              : "这里用了两枚同名的魂核。我们还没在游戏里确认能不能同时装。装不上的话，请勾选“不装两枚同种魂核”再算一次。",
          )}
        </p>
      )}
      {shared && !paired && (
        <p className="co-caution">
          {localize("阳座和阴座有同种魂核。装不上的话，请勾选“不装两枚同种魂核”再算一次。")}
        </p>
      )}
      {!changed.length && !showAll ? (
        <p>{localize("不用换，你现在穿的就是这个条件下的最佳搭配。")}</p>
      ) : (
        <table className="co-gear">
          <thead>
            <tr>
              <th>{localize("栏位")}</th>
              <th>{localize("现在")}</th>
              <th>{localize("换成")}</th>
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
      {!!changed.length && (
        <p className="co-howto">
          {localize("照着上面的清单，在游戏里换上就行。同名的有好几件时，看等级、＋值和恩宠来认。")}
        </p>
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
      <summary>{localize("每一下的伤害明细")}</summary>
      <table>
        <thead>
          <tr>
            <th>{localize("第几下")}</th>
            <th>{localize("现在")}</th>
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
        {localizeFormat("一共比较了 {n} 种搭配", { n: formatBig(r.volume, locale) })}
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

function loadShare(recipe: CombatRecipe): string {
  return recipe.capacity ? ((100 * recipe.weight) / recipe.capacity).toFixed(1) + "%" : "—";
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
  const titleText = localize(single ? "这一下的伤害" : "整套连招的伤害");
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
              ? "有些装备读不出来，没算进去"
              : "所有搭配都比过了",
          )}
        </span>
      </div>
      <div className="co-sub">
        {isBareHanded(r.family)
          ? r.changed_weapon
            ? localizeFormat("“现在”是按你当前穿的算，只把{slot}换成空手。", {
                slot: slotName(held),
              })
            : localizeFormat("“现在”就是你当前穿的，{slot}空手。", {
                slot: slotName(held),
              })
          : r.changed_weapon
            ? localizeFormat("你没装备这种武器，所以“现在”是把{slot}换成{weapon}后算的，其他不变。", {
                slot: slotName(held),
                weapon: itemName(base.gear[held]!),
              })
            : localizeFormat("“现在”就是你当前穿的，用{weapon}。", {
                weapon: itemName(base.gear[held]!),
              })}
      </div>
      {!r.base_feasible && (
        <p className="co-caution">
          {localize("你现在的装备达不到所选要求，推荐的搭配都达到了。")}
        </p>
      )}
      {r.coverage === "restricted" && (
        <p className="co-caution">
          {localize("有几件装备读不出来，没有参与比较。可能还有更好的搭配。")}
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
                  ? localize("没有")
                  : localizeFormat("换 {n} 件", { n: r.recipes[idx].changes })}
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
              ? localizeFormat("少换 {n} 件，伤害只低 {gap}", {
                  n: best.changes - minimal.changes,
                  gap: formatNum(gap, locale),
                })
              : localizeFormat("少换 {n} 件，伤害一样", {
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
                {localize("现在")}{" "}
                {formatNum(base.split[i][0] + base.split[i][1], locale)}
              </small>
            </div>
          ))}
        </div>
      )}
      <Differences p={p} r={r} base={base} />
      <div className="co-load-strip">
        <span className="co-pill" data-over={p.capacity > 0 && p.weight > p.capacity}>
          {localize("负重")} {loadShare(base)} → {loadShare(p)} · {localize("敏捷")}{" "}
          {agilityRank(base.agility)} → {agilityRank(p.agility)}
        </span>
        <span className="co-pill">
          {localize("坚忍度")} {formatNum(base.toughness, locale)} ({toughnessRank(base.toughness_grade)}) →{" "}
          {formatNum(p.toughness, locale)} ({toughnessRank(p.toughness_grade)})
        </span>
        {r.locked_sets.map((ls) => (
          <span className="co-pill" key={ls.marker}>
            {localize("已保留")} · {lockedSetLabel(ls, locale)}
          </span>
        ))}
      </div>
      <div className="co-assume">
        {localize("按这个情况算：")}
        {playerHpLabel(sc.player_hp)} · {localize(sc.low_ki ? "精力很低" : "精力全满")} ·{" "}
        {r.style === 0 ? stanceLabel(sc.stance) + " · " : ""}
        {localizeFormat("敌人防御 {n}", { n: formatNum(r.defense, locale) })} ·{" "}
        {localize(sc.target_full_hp ? "敌人满血" : "敌人不是满血")}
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
              ? localizeFormat("武技熟练度 {n} 层", { n: sc.arts_history })
              : localize("武技熟练度"))
          : ""}
        {sc.rear_hit ? " · " + localize("从背后打") : ""}
        {sc.extra_positive > 0
          ? " · " + localizeFormat("另有 {n} 个增益", { n: sc.extra_positive })
          : ""}
      </div>
      {series && (
        <p className="co-caution">
          {localize("连招从零层开始算，打中之后才触发的临时增益没算进去。")}
        </p>
      )}
      <details className="co-checks co-why">
        <summary>{localize("为什么推荐这套？看套装和恩宠的变化")}</summary>
      <p className="co-explain">
        {localize(
          "点开套装名，能看到去掉这个效果后伤害差多少。显示“不变”，说明它不影响这一招的伤害，或者现在没触发。",
        )}
      </p>
      <div className="co-duo">
        <Sets p={base} heading={localize("现在")} goal={which} single={single} style={r.style} />
        <Sets p={p} heading={localize("推荐")} goal={which} single={single} style={r.style} />
      </div>
      </details>
      <details className="co-checks">
        <summary>{localize("攻击、防御等属性的变化")}</summary>
        <table>
          <thead>
            <tr>
              <th>{localize("项目")}</th>
              <th>{localize("现在")}</th>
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
          "伤害是照游戏公式算出来的，用来比较哪套更好。实战还会受敌人、走位和临时增益影响，数字会有出入。",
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
          state === "reading" ? "正在读取你的装备和招式…" : "正在帮你配装…",
        )}
      </b>
      <small>
        {localize(
          state === "reading" ? "用的是你现在打开的存档" : "一般几秒就好",
        )}
      </small>
      {state === "searching" && onCancel && (
        <button type="button" className="co-cancel-btn" onClick={onCancel}>
          {localize("取消")}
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
            {localize("从你已有的装备里，挑出让这一招伤害最高的搭配。只给建议，不会动存档。")}{" "}
            {localizeFormat("当前存档 · {level} 级", { level })}
          </div>
        </div>
        <div className="co-actions">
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
        <p className="co-state">{localize("背包里没有能用的近战武器。先在游戏里拿到一把，存档后再来。")}</p>
      ) : (
        <div className="co-work">
          <Filters
            run={s}
            edit={(query) => dispatch({ type: "edit", query })}
            reloadStorage={(includeStorage) =>
              dispatch({ type: "reload", includeStorage, preferredFamily: s.query.family })
            }
            submit={() => dispatch({ type: "run" })}
            legacy={legacy}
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
              <div className="co-state">{localize("条件改了。点左边的“帮我配装”重新计算。")}</div>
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
