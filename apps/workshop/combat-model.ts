import type {
  Attack,
  CombatItem,
  CombatLocale,
  CombatMenu,
  CombatRecipe,
  CombatReport,
  CombatScenario,
  CombatSet,
  ComparisonRequest,
  LoadCapMode,
  LockedSetSpec,
  Move,
  Objective,
  ToughnessCapMode,
  WeaponClass,
} from "../../packages/contracts/combat";
import type { ReadStatus } from "./ReadFeedback";

export const familyNames = [
  "刀",
  "忍刀",
  "双刀",
  "忍双刀",
  "枪",
  "斧",
  "锁镰",
  "大太刀",
  "旋棍",
  "手斧",
  "薙刀镰",
  "机关棍",
  "手甲",
  "手甲钩",
  "盾矛",
  "忍盾矛",
  "空手",
  "空手",
];
export function isBareHanded(family: number): boolean {
  return family >= 16;
}
export const objectives: Record<Objective, string> = {
  window: "同击数伤害",
  opening: "前六击伤害",
  duration: "整条精力总伤害",
};
const moveNames: Record<Move["kind"], string> = {
  skill: "武技",
  variant: "衍生武技",
  hell: "地狱武技",
  heavy: "强攻击",
  quick: "速攻击",
  other: "其他攻击",
};

export const DEFENSE_PRESETS: readonly { value: number; label: string }[] = [
  { value: 2636, label: "2636 · 基准目标" },
  { value: 2733, label: "2733 · Lv565 标准目标" },
  { value: 2773, label: "2773 · Lv565 重甲目标" },
  { value: 4771, label: "4771 · 终局高防目标" },
];

export const DEFAULT_SCENARIO: CombatScenario = {
  defense: 2636,
  stance: "high",
  player_hp: "full",
  target_full_hp: true,
  low_ki: false,
  ailments: {
    scorched: false,
    saturated: false,
    electrified: false,
    blustered: false,
  },
  death_dancer: 0,
  rock_solid: 0,
  arts_proficiency: false,
  arts_history: 0,
  rear_hit: false,
  extra_positive: 0,
  empowered_onmyo: false,
  empowered_summoning: false,
  summon_slot: null,
  faint_infernal_glow: false,
};

export function defaultScenario(): CombatScenario {
  return {
    ...DEFAULT_SCENARIO,
    ailments: { ...DEFAULT_SCENARIO.ailments },
  };
}

export function agilityRank(agility: number): "AA" | "A" | "B" | "C" | "D" {
  if (agility >= 100) return "AA";
  if (agility >= 80) return "A";
  if (agility >= 50) return "B";
  if (agility >= 20) return "C";
  return "D";
}

export function toughnessRank(grade: number): "AA" | "A" | "B" | "C" {
  if (grade === 0) return "AA";
  if (grade === 1) return "A";
  if (grade === 2) return "B";
  return "C";
}

export function toughnessCapSatisfied(
  cap: ToughnessCapMode,
  toughness: number,
  grade: number,
): boolean {
  switch (cap) {
    case "unlimited":
      return true;
    case "grade_b":
      return toughness >= 130 && grade <= 2;
    case "grade_a":
      return toughness >= 260 && grade <= 1;
    case "grade_aa":
      return toughness >= 320 && grade === 0;
  }
}

export function lockedSetsSatisfied(
  locks: readonly LockedSetSpec[],
  sets: readonly CombatSet[],
): boolean {
  return locks.every((lock) => {
    const s = sets.find((x) => !x.foreign && x.marker === lock.marker);
    if (!s || s.count < 1) return false;
    const count = lock.plus ? s.plus : s.count;
    return count >= 1 && count + Number(s.reduced) >= lock.pieces;
  });
}

export function loadCapSatisfied(
  cap: LoadCapMode,
  weight: number,
  capacity: number,
  agility: number,
): boolean {
  switch (cap) {
    case "unlimited":
      return true;
    case "no_overload":
      return weight <= capacity && agility >= 20;
    case "agility_b":
      return weight <= capacity && agility >= 50;
    case "agility_a":
      return weight <= capacity && agility >= 80;
  }
}

function isLocalizedMoveName(name: string, locale: CombatLocale): boolean {
  if (!name || /dummy/i.test(name)) return false;
  if (locale === "zh-CN") return /[\u3400-\u9fff]/u.test(name);
  if (locale === "ja-JP") return /[\u3040-\u30ff\u3400-\u9fff]/u.test(name);
  return name !== "None" && name !== "-" && /[A-Za-z]/.test(name);
}

export function moveName(
  a: Move,
  locale: CombatLocale = "zh-CN",
  translate: (text: string) => string = (x) => x,
): string {
  const name = a.name.replace(/\^[0-9a-z]+~[^~]*~/gi, "").trim();
  const base = isLocalizedMoveName(name, locale) ? name : translate(moveNames[a.kind]);
  return (
    base +
    (a.air ? " · " + translate("空中") : "") +
    (a.enabled ? "" : " · " + translate("未启用"))
  );
}

export function indexLabel(
  a: Move,
  locale: CombatLocale = "zh-CN",
  translate: (text: string) => string = (x) => x,
): string {
  return (
    moveName(a, locale, translate) +
    " · " +
    translate("动作") +
    " " +
    (a.index + 1) +
    " · " +
    a.hits.length +
    " " +
    translate("个命中点")
  );
}

export function firstAttack(f: WeaponClass): Attack {
  const a =
    f.actions.find((x) => x.enabled && !x.air && x.kind === "quick" && x.hits.some((h) => !h.unarmed)) ??
    f.actions.find((x) => x.enabled && x.hits.some((h) => !h.unarmed)) ??
    f.actions[0];
  const h = a.hits.find((x) => !x.unarmed) ?? a.hits[0];
  return { kind: "direct", action: a.index, contact: h.ordinal };
}

export function initial(menu: CombatMenu, preferredFamily?: number): ComparisonRequest | null {
  const selectable = (x: WeaponClass) => x.weapons.length > 0 || isBareHanded(x.family);
  const owned = menu.families.filter((x) => !isBareHanded(x.family) && x.weapons.length > 0);
  const preferred =
    preferredFamily !== undefined
      ? menu.families.find((x) => x.family === preferredFamily && selectable(x))
      : undefined;
  const held = [0, 11, 1, 12]
    .map((i) => menu.active[i])
    .filter((row): row is number => row !== null);
  const f =
    preferred ??
    held.map((row) => owned.find((x) => x.weapons.some((w) => w.row === row))).find(Boolean) ??
    owned[0] ??
    menu.families.find((x) => isBareHanded(x.family) && x.actions.length > 0);
  return f
    ? {
        mode: "search",
        family: f.family,
        attack: firstAttack(f),
        prior: 0,
        freeze_cores: false,
        different_cores: true,
        keep_worn: false,
        cap: null,
        weapon: null,
        include_storage: menu.include_storage,
        load_cap: "no_overload",
        toughness_cap: "unlimited",
        locked_sets: [],
        scenario: defaultScenario(),
      }
    : null;
}

function requireValue(value: unknown): asserts value {
  if (!value) throw Error("INVALID_LOADOUT_RESULT");
}

function sameScenario(a: CombatScenario, b: CombatScenario): boolean {
  return (
    a.defense === b.defense &&
    a.stance === b.stance &&
    a.player_hp === b.player_hp &&
    a.target_full_hp === b.target_full_hp &&
    a.low_ki === b.low_ki &&
    a.death_dancer === b.death_dancer &&
    a.rock_solid === b.rock_solid &&
    a.arts_proficiency === b.arts_proficiency &&
    a.arts_history === b.arts_history &&
    a.rear_hit === b.rear_hit &&
    a.extra_positive === b.extra_positive &&
    a.empowered_onmyo === b.empowered_onmyo &&
    a.empowered_summoning === b.empowered_summoning &&
    a.summon_slot === b.summon_slot &&
    a.faint_infernal_glow === b.faint_infernal_glow &&
    a.ailments.scorched === b.ailments.scorched &&
    a.ailments.saturated === b.ailments.saturated &&
    a.ailments.electrified === b.ailments.electrified &&
    a.ailments.blustered === b.ailments.blustered
  );
}

function sameLockedSets(a: readonly LockedSetSpec[], b: readonly LockedSetSpec[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (x, i) => x.marker === b[i].marker && x.pieces === b[i].pieces && x.plus === b[i].plus,
    )
  );
}

export function checkMenu(menu: CombatMenu) {
  requireValue(
    menu.kind === "menu" &&
      menu.active.length === 30 &&
      menu.families.length === 18 &&
      typeof menu.include_storage === "boolean" &&
      Number.isInteger(menu.stored) &&
      menu.stored >= 0 &&
      Number.isInteger(menu.stale_worn) &&
      menu.stale_worn >= 0 &&
      menu.stale_worn <= menu.admitted &&
      Array.isArray(menu.summon_sources) &&
      menu.summon_sources.length === 6 &&
      menu.summon_sources.every((x, i) =>
        x === null || (Number.isInteger(x) && x >= 0 && menu.active[24 + i] !== null),
      ) &&
      typeof menu.versatile_skill === "boolean" &&
      Number.isInteger(menu.shura_attack) &&
      Number.isInteger(menu.shura_defense) &&
      Array.isArray(menu.clan_bonuses) &&
      menu.clan_bonuses.length === 2 &&
      Number.isInteger(menu.unarmed_level) &&
      Number.isInteger(menu.unarmed_upgrade) &&
      Number.isInteger(menu.unarmed_base) &&
      typeof menu.arts_secret === "boolean" &&
      Number.isInteger(menu.mystic_arts) &&
      Array.isArray(menu.sets) &&
      menu.sets.length === 2,
  );
  for (const pageSets of menu.sets) {
    requireValue(Array.isArray(pageSets));
    for (const s of pageSets) {
      requireValue(
        Number.isInteger(s.marker) &&
          s.marker >= 0 &&
          Number.isInteger(s.max_pieces) &&
          s.max_pieces >= 1 &&
          s.max_pieces <= 7 &&
          Number.isInteger(s.max_plus) &&
          s.max_plus >= 0 &&
          s.max_plus <= 7 &&
          Array.isArray(s.tiers) &&
          s.tiers.length > 0 &&
          s.tiers.every(
            (t) =>
              Number.isInteger(t.pieces) &&
              t.pieces >= 2 &&
              t.pieces <= 7 &&
              typeof t.plus === "boolean",
          ),
      );
    }
  }
  const rows = new Set<number>();
  for (const [i, f] of menu.families.entries()) {
    requireValue(f.family === i && f.actions.length > 0 && f.actions.every((a) => a.hits.length));
    requireValue(new Set(f.routes.map((r) => r.start)).size === f.routes.length);
    for (const r of f.routes) {
      requireValue(
        f.actions.some((a) => a.index === r.action) && !r.paid && r.templates >= 1 && r.templates <= 6,
      );
    }
    for (const w of f.weapons) {
      requireValue(w.row < menu.admitted && typeof w.storage === "boolean" && !rows.has(w.row));
      rows.add(w.row);
    }
  }
}

export function metric(recipe: CombatRecipe, objective: Objective) {
  switch (objective) {
    case "window":
      return recipe.window;
    case "opening":
      return recipe.six;
    case "duration":
      return recipe.total;
  }
}

export function delta(value: number, base: number) {
  return base > 0 ? (value > base ? "+" : "") + ((value / base - 1) * 100).toFixed(2) + "%" : "—";
}

export function same(a: CombatItem | null, b: CombatItem | null) {
  return a?.row === b?.row;
}

export function rowSlots(page: number) {
  return [...Array.from({ length: 11 }, (_, i) => page * 11 + i), 22, 23];
}

export function checkReport(menu: CombatMenu, request: ComparisonRequest, r: CombatReport) {
  const cast = request.scenario.summon_slot;
  requireValue(
    request.scenario.empowered_summoning
      ? cast !== null && Number.isInteger(cast) && menu.summon_sources[cast - 1] != null
      : cast === null,
  );
  const f = menu.families[request.family],
    spec = request.attack;
  const route = spec.kind === "series" ? f.routes.find((x) => x.start === spec.start) : undefined;
  if (spec.kind === "series") {
    requireValue(route?.enabled && !route.paid && spec.start === r.route && !request.prior);
    requireValue(r.action === null && r.contact === null);
  } else {
    requireValue(
      spec.kind === "direct" &&
        r.route === null &&
        r.action === spec.action &&
        r.contact === spec.contact,
    );
    requireValue(f.actions.find((x) => x.index === r.action)?.hits.some((h) => h.ordinal === r.contact));
  }
  requireValue(
    r.kind === "result" &&
      r.family === f.family &&
      r.style === f.style &&
      r.prior === request.prior &&
      r.load_cap === request.load_cap &&
      r.toughness_cap === request.toughness_cap &&
      Array.isArray(r.locked_sets) &&
      sameLockedSets(r.locked_sets, request.locked_sets) &&
      r.include_storage === request.include_storage &&
      r.defense === request.scenario.defense &&
      typeof r.base_feasible === "boolean" &&
      r.scenario &&
      sameScenario(r.scenario, request.scenario),
  );
  requireValue(r.goals.length === 1 && r.goals[0].goal === "opening" && r.slots.length === 13);
  const exact = menu.excluded === 0 && menu.ambiguous === 0;
  requireValue(r.coverage === (exact ? "exact" : "restricted"));
  const proof = r.proof;
  const count = (v: string) => {
    requireValue(typeof v === "string" && /^(0|[1-9][0-9]{0,38})$/.test(v));
    const n = BigInt(v);
    requireValue(n < 1n << 128n);
    return n;
  };
  requireValue(proof?.method === "mask_dp_v1" && proof.diagrams > 0 && proof.nodes >= proof.diagrams);
  const volume = count(r.volume),
    branches = count(proof.branches),
    leaves = count(proof.scored),
    infeasible = count(proof.infeasible);
  const combinations = r.slots.reduce((product, n) => {
    requireValue(Number.isSafeInteger(n) && n > 0);
    return product * BigInt(n);
  }, 1n);
  requireValue(volume > 0n && volume <= 2n * combinations && branches >= BigInt(proof.diagrams));
  requireValue(
    leaves + count(proof.equivalent) + count(proof.dominated) + count(proof.pruned) + infeasible ===
      volume,
  );
  const base = r.recipes[r.base],
    held = r.hand + r.style * 11,
    bare = isBareHanded(f.family);
  requireValue(
    base &&
      base.hand === r.hand &&
      (bare ? base.gear[held] === null : base.gear[held] !== null) &&
      base.changes === 0,
  );
  const recipeFeasible = (p: CombatRecipe) =>
    loadCapSatisfied(r.load_cap, p.weight, p.capacity, p.agility) &&
    toughnessCapSatisfied(r.toughness_cap, p.toughness, p.toughness_grade) &&
    lockedSetsSatisfied(r.locked_sets, p.sets);
  requireValue(r.base_feasible === recipeFeasible(base));
  const ids = (x: CombatItem | null) => x?.row ?? null;
  const eligible = new Set(rowSlots(r.style));
  requireValue(r.changed_weapon === (ids(base.gear[held]) !== menu.active[held]));
  for (const [recipeIdx, p] of r.recipes.entries()) {
    requireValue(
      p.gear.length === 30 &&
        p.split.length === p.hits &&
        p.hits > 0 &&
        Number.isInteger(p.toughness) &&
        p.toughness >= 0 &&
        Number.isInteger(p.toughness_grade) &&
        p.toughness_grade >= 0 &&
        p.toughness_grade <= 3,
    );
    requireValue(p.phases.length === 0 && p.hits === (route?.templates ?? 1));
    if (route) requireValue(p.ending === 0 && p.split.every((h) => h[2] === 0));
    const sum = (n: number) => p.split.slice(0, n).reduce((s, [a, b]) => s + a + b, 0);
    requireValue(sum(1) === p.first && sum(6) === p.six && sum(p.hits) === p.total);
    requireValue(p.window === (p.hits < base.hits ? 0 : sum(base.hits)));
    requireValue(p.changes === p.gear.filter((item, i) => !same(item, base.gear[i])).length);
    requireValue(p.hand === 0 || p.hand === 1);
    if (recipeIdx !== r.base || r.base_feasible) {
      requireValue(recipeFeasible(p));
    }
    const used = p.hand + r.style * 11;
    if (bare) {
      requireValue(p.gear[used] === null && request.weapon === null);
    } else {
      requireValue(
        f.weapons.some((w) => same(w, p.gear[used])) &&
          (request.weapon === null || ids(p.gear[used]) === request.weapon),
      );
    }
    for (const [i, q] of p.gear.entries()) {
      if (i !== held) requireValue(ids(base.gear[i]) === menu.active[i]);
      if (
        !eligible.has(i) ||
        (request.freeze_cores && i >= 22) ||
        (request.keep_worn && i < 22 && base.gear[i])
      ) {
        requireValue(same(q, base.gear[i]));
      }
      if (q) {
        requireValue(
          q.row < menu.admitted &&
            typeof q.storage === "boolean" &&
            (request.include_storage || !q.storage) &&
            (request.cap === null || q.plus <= request.cap || same(q, base.gear[i])),
        );
      }
    }
    for (const a of [p.gear.slice(0, 11), p.gear.slice(11, 22), p.gear.slice(22)]) {
      const rows = a.flatMap((q) => (q ? [q.row] : []));
      requireValue(new Set(rows).size === rows.length);
    }
    if (request.different_cores) {
      for (const i of [22, 23]) {
        const core = p.gear[i];
        if (core && !same(core, base.gear[i])) {
          requireValue(!p.gear.some((x, j) => j >= 22 && i !== j && x?.item === core.item));
        }
      }
    }
    requireValue(p.reduction || p.without_reduction === null);
    for (const s of p.sets) {
      requireValue(s.foreign || s.reduced === p.reduction);
      requireValue(
        s.positions.length >= s.count &&
          s.plus <= s.count &&
          s.positions.every((i) => p.gear[i]?.marker === s.marker),
      );
      requireValue(s.tiers.every((t) => t.count <= (t.plus ? s.plus : s.count) + Number(s.reduced)));
    }
  }
  for (const goal of r.goals) {
    const best = r.recipes[goal.best],
      minimal = r.recipes[goal.minimal];
    const page = goal.same_gear !== null ? r.recipes[goal.same_gear] : null;
    const cores = goal.same_cores !== null ? r.recipes[goal.same_cores] : null;
    const retained = goal.same_sets !== null ? r.recipes[goal.same_sets] : null;
    requireValue(best && minimal);
    requireValue(recipeFeasible(best));
    requireValue(recipeFeasible(minimal));
    if (r.base_feasible) {
      requireValue(page && cores && retained);
      requireValue(metric(best, goal.goal) >= metric(base, goal.goal));
      requireValue(metric(retained, goal.goal) >= metric(base, goal.goal));
    }
    for (const alt of [minimal, page, cores, retained]) {
      if (alt) {
        requireValue(metric(best, goal.goal) >= metric(alt, goal.goal));
        requireValue(recipeFeasible(alt));
      }
    }
    if (retained) {
      for (const set of base.sets.filter((s) => !s.foreign && s.tiers.length)) {
        const candidate = retained.sets.find((x) => !x.foreign && x.marker === set.marker);
        requireValue(
          candidate &&
            set.tiers.every((a) =>
              candidate.tiers.some(
                (b) => a.group === b.group && a.count === b.count && a.plus === b.plus,
              ),
            ),
        );
      }
    }
    requireValue(
      metric(minimal, goal.goal) * 100 >= metric(best, goal.goal) * 99 &&
        minimal.changes <= best.changes,
    );
    if (page) {
      requireValue(
        page.hand === base.hand && page.gear.slice(0, 22).every((v, i) => same(v, base.gear[i])),
      );
    }
    if (cores) {
      requireValue(cores.gear.slice(22).every((v, i) => same(v, base.gear[i + 22])));
    }
  }
}

export type Run = { menu: CombatMenu; query: ComparisonRequest };
export type PreviewState =
  | { phase: "reading"; includeStorage: boolean; preferredFamily?: number }
  | { phase: "unavailable"; menu: CombatMenu }
  | { phase: "failed"; status: ReadStatus }
  | ({ phase: "searching" | "editing" } & Run)
  | ({ phase: "rejected"; status: ReadStatus } & Run)
  | ({ phase: "ready"; result: CombatReport } & Run);

export type Event =
  | { type: "read"; menu: CombatMenu }
  | { type: "reload"; includeStorage: boolean; preferredFamily?: number }
  | { type: "error"; status: ReadStatus }
  | { type: "edit"; query: ComparisonRequest }
  | { type: "run" }
  | { type: "cancel" }
  | { type: "finish"; result: CombatReport };

export function transition(s: PreviewState, e: Event): PreviewState {
  switch (e.type) {
    case "read": {
      if (s.phase !== "reading") return s;
      const query = initial(e.menu, s.preferredFamily);
      return query
        ? { phase: "searching", menu: e.menu, query }
        : { phase: "unavailable", menu: e.menu };
    }
    case "reload":
      if (s.phase === "searching" || s.phase === "reading") return s;
      return {
        phase: "reading",
        includeStorage: e.includeStorage,
        preferredFamily: e.preferredFamily,
      };
    case "error":
      if (s.phase === "reading") return { phase: "failed", status: e.status };
      if (s.phase === "searching")
        return { phase: "rejected", status: e.status, menu: s.menu, query: s.query };
      return s;
    case "edit":
      return "query" in s && s.phase !== "searching"
        ? { phase: "editing", menu: s.menu, query: e.query }
        : s;
    case "run":
      return s.phase === "editing" || s.phase === "rejected"
        ? { phase: "searching", menu: s.menu, query: s.query }
        : s;
    case "cancel":
      return s.phase === "searching"
        ? { phase: "editing", menu: s.menu, query: s.query }
        : s;
    case "finish":
      return s.phase === "searching"
        ? { phase: "ready", menu: s.menu, query: s.query, result: e.result }
        : s;
  }
}
