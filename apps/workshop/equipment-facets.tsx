import React from "react";
import itemNames from "./item-names.json";
import newItemNames from "./item-names-v311.json";
import itemSets from "./item-sets.json";
import { data } from "./model";
import { plainGameText } from "./game-text";
import { localizeName } from "./presentation";

/**
 * A catalog name for display: its exact translation when the locale has one,
 * otherwise the Chinese name. React.createElement keeps it out of the JSX
 * translator, which would replace substrings inside the name.
 */
export function nameLabel(name: string) {
  const translated = localizeName(name);
  return translated != null
    ? React.createElement("span", null, translated)
    : React.createElement("span", { lang: "zh-CN" }, name);
}

/** Equipment grouping shared by the inventory, the save-file add list and the live add list. */
const classified = (itemNames as { items: Record<string, string[]> }).items;
/**
 * Every item with a known name. Items first seen in PC 3.x only have a name:
 * they show correctly where a save already has them, but stay out of ADD_CATALOG.
 */
export const itemCatalog: Record<string, string[]> = { ...classified };
for (const [id, [name]] of Object.entries((newItemNames as { items: Record<string, string[]> }).items)) {
  if (!classified[id]?.[0]) itemCatalog[id] = [name, ...(classified[id]?.slice(1) ?? ["", "", ""])];
}
/** Catalog kinds a new item may be picked from; the rules decide the rest. */
const ADDABLE_KINDS = new Set(["武器", "防具", "防具或饰品", "饰品", "魂核"]);

/** The class chip that groups set pieces across weapons, armor and accessories (#30). */
export const SET_MAJOR = "套装";
const SET_OF = (itemSets as { items: Record<string, number> }).items;
/** The set effect an item carries in the item table, or null. */
export function setOf(id: number): number | null {
  return SET_OF[String(id)] ?? null;
}
const SET_NAMES = new Map<number, string>();
for (const row of data.editorEffects as { id: string; name: string }[])
  if (!SET_NAMES.has(Number(row.id))) SET_NAMES.set(Number(row.id), plainGameText(row.name));
/** A set's name is its set effect's name. */
export function setName(set: number): string {
  return SET_NAMES.get(set) || "套装 " + set;
}
/** Coarse item group from the shipped item table's type class. */
export function kindOf(typeClass: number | null | undefined): string {
  if (typeClass == null) return "其他";
  if (typeClass <= 22) return "武器";
  if (typeClass >= 24 && typeClass <= 38) return "防具";
  if (typeClass === 39 || typeClass === 40) return "饰品";
  if (typeClass >= 54 && typeClass <= 57) return "魂核";
  return "其他";
}

/** Equipment classes in the order every filter shows them. */
export const MAJOR_ORDER = ["武器", "防具", "饰品", "魂核"];
/** Weapon types by school, then armor slots and accessory kinds, in the game's menu order. */
export const TYPE_ORDER = [
  "刀", "双刀", "枪", "大太刀", "斧", "薙刀镰", "手甲", "盾矛",
  "忍刀", "忍双刀", "锁镰", "手甲钩", "手斧", "旋棍", "机关棍", "忍盾矛",
  "弓", "火枪", "大炮",
  "头部", "身体", "手臂", "腿部", "足部",
  "武士饰品", "忍者饰品", "通用饰品",
];
export const SCHOOLS = ["武士", "忍者"];
export interface Facets {
  /** 武器 / 防具 / 饰品 / 魂核 / 其他 */
  major: string;
  /** Weapon type, armor slot or accessory kind; "" when the catalog does not say. */
  type: string;
  /** 武士 / 忍者 for armor (weapon types already imply it); "" otherwise. */
  school: string;
}
/** What the equipment filters group an item by, from the bundled catalog. */
export function facetsOf(id: number, typeClass: number | null | undefined): Facets {
  const entry = itemCatalog[String(id)];
  let major = entry?.[1] || kindOf(typeClass);
  if (major === "防具或饰品") major = kindOf(typeClass) === "防具" ? "防具" : "饰品";
  const sub = entry?.[2] ?? "", group = entry?.[3] ?? "";
  if (major === "饰品") return { major, type: sub || group, school: "" };
  if (major === "防具") return { major, type: sub, school: SCHOOLS.find(school => group.startsWith(school)) ?? "" };
  if (major === "武器") return { major, type: sub, school: "" };
  return { major, type: "", school: "" };
}
export function byOrder(order: string[]) {
  const rank = (value: string) => (order.indexOf(value) + 1 || order.length + 1);
  return (left: string, right: string) => rank(left) - rank(right) || left.localeCompare(right, "zh-CN");
}

/**
 * Unfinished items with a curated name but only the game's placeholder text
 * (0x0110475F): the game shows them as "DUMMY", one with 0 attack (in game,
 * 2026-10-04). They stay named where a save already has them.
 */
const PLACEHOLDER_ITEMS = new Set([32935, 48324, 28098, 45919, 55092, 51892]);
/** Named equipment a new item may be picked from, by class, type and name. */
export const ADD_CATALOG = Object.entries(classified)
  .filter(([id, entry]) => entry[0] && ADDABLE_KINDS.has(entry[1] ?? "") && !PLACEHOLDER_ITEMS.has(Number(id)))
  .map(([id, entry]) => ({ id: Number(id), name: entry[0], ...facetsOf(Number(id), null) }))
  .sort((left, right) =>
    byOrder(MAJOR_ORDER)(left.major, right.major) ||
    byOrder(TYPE_ORDER)(left.type, right.type) ||
    left.name.localeCompare(right.name, "zh-CN") ||
    left.id - right.id);
/** Sets with pieces in the add catalog, by name. */
export const ADD_SETS: [string, number][] = [...ADD_CATALOG.reduce((sets, item) => {
  const set = setOf(item.id);
  if (set != null) sets.set(String(set), (sets.get(String(set)) ?? 0) + 1);
  return sets;
}, new Map<string, number>())].sort(([left], [right]) => setName(Number(left)).localeCompare(setName(Number(right)), "zh-CN"));
export function localizedAddSets() {
  return ADD_SETS.flatMap(([id, count]) => {
    const name = SET_NAMES.get(Number(id));
    const translated = name && localizeName(name);
    return translated ? [{ id, count, name: translated }] : [];
  });
}
/** Rows of the category rail: the game's own split by school, then what no split covers. */
export const CATEGORIES = [
  "武士武器", "忍者武器", "远程武器", "武士防具", "忍者防具", "武士饰品", "忍者饰品", "通用饰品", "魂核", "其他装备",
];
const OTHER_CATEGORY = "其他装备";
/** The one rail row an item belongs to; anything without a known split stays reachable under 其他装备. */
export function categoryOf({ major, type, school }: Facets): string {
  if (major === "武器") {
    const rank = TYPE_ORDER.indexOf(type);
    return rank < 0 ? OTHER_CATEGORY : rank < 8 ? "武士武器" : rank < 16 ? "忍者武器" : "远程武器";
  }
  if (major === "防具") return school ? school + "防具" : OTHER_CATEGORY;
  if (major === "饰品") return CATEGORIES.includes(type) ? type : OTHER_CATEGORY;
  return major === "魂核" ? major : OTHER_CATEGORY;
}
/** What a list shows: a rail row ("" for everything) and, inside it, a type or a set id. */
export interface Pick {
  category: string;
  type: string;
}
export const EVERYTHING: Pick = { category: "", type: "" };
export function matchesPick(id: number, facets: Facets, { category, type }: Pick): boolean {
  if (category === SET_MAJOR) {
    const set = setOf(id);
    return set != null && (!type || String(set) === type);
  }
  return (!category || categoryOf(facets) === category) && (!type || facets.type === type);
}

export interface CategoryCounts {
  total: number;
  rows: { category: string; count: number; types: [string, number][] }[];
}
/** Rail rows with their item counts, in menu order; rows without items are left out. */
export function countCategories(items: Iterable<{ id: number; facets: Facets }>): CategoryCounts {
  const counts = new Map<string, { count: number; types: Map<string, number> }>();
  const add = (category: string, type: string) => {
    const row = counts.get(category) ?? { count: 0, types: new Map<string, number>() };
    row.count++;
    if (type) row.types.set(type, (row.types.get(type) ?? 0) + 1);
    counts.set(category, row);
  };
  let total = 0;
  for (const { id, facets } of items) {
    total++;
    add(categoryOf(facets), facets.type);
    const set = setOf(id);
    if (set != null) add(SET_MAJOR, String(set));
  }
  const bySetName = ([left]: [string, number], [right]: [string, number]) =>
    setName(Number(left)).localeCompare(setName(Number(right)), "zh-CN");
  const byType = ([left]: [string, number], [right]: [string, number]) => byOrder(TYPE_ORDER)(left, right);
  return {
    total,
    rows: [...CATEGORIES, SET_MAJOR].flatMap(category => {
      const row = counts.get(category);
      return row
        ? [{ category, count: row.count, types: [...row.types].sort(category === SET_MAJOR ? bySetName : byType) }]
        : [];
    }),
  };
}
export const ADD_COUNTS = countCategories(ADD_CATALOG.map(item => ({ id: item.id, facets: item })));

/** One row of a rail; rows with an `expanded` state show a chevron. */
export function RailRow({ id, label, count, active, expanded, sub = false, onClick }: {
  /** Locale-independent name for checks. */
  id: string;
  label: React.ReactNode;
  count: number;
  active: boolean;
  expanded?: boolean;
  sub?: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" data-rail={id} className={"rail-row" + (sub ? " sub" : "")} aria-pressed={active} aria-expanded={expanded} onClick={onClick}>
      <span>{label}</span>
      <small>{count}</small>
    </button>
  );
}
/**
 * The equipment categories beside every equipment list. Choosing a row shows
 * all of it and opens its types; choosing the open row again shows all of it.
 */
export function CategoryRail({ counts, pick, onPick, active = true, disabled = false, children }: {
  counts: CategoryCounts;
  pick: Pick;
  onPick: (pick: Pick) => void;
  /** False while the list shows something the rail's own rows do not cover. */
  active?: boolean;
  disabled?: boolean;
  /** Further rows below the equipment ones. */
  children?: React.ReactNode;
}) {
  return (
    <fieldset className="category-rail" disabled={disabled} aria-label="分类">
      <h3>装备</h3>
      <RailRow id="equipment" label="全部装备" count={counts.total} active={active && !pick.category} onClick={() => onPick(EVERYTHING)} />
      {counts.rows.map(({ category, count, types }) => {
        const splits = types.length > 1 || category === SET_MAJOR;
        const open = active && pick.category === category;
        return (
          <React.Fragment key={category}>
            <RailRow id={category} label={category} count={count} active={open && !pick.type} expanded={splits ? open : undefined}
              onClick={() => onPick({ category, type: "" })} />
            {splits && open && types.map(([type, amount]) => (
              <RailRow key={type} id={category + "/" + type} sub label={category === SET_MAJOR ? setName(Number(type)) : type} count={amount}
                active={pick.type === type} onClick={() => onPick({ category, type })} />
            ))}
          </React.Fragment>
        );
      })}
      {children}
    </fieldset>
  );
}
