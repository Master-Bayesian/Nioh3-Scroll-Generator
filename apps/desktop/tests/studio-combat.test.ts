import { strict as assert } from "node:assert";
import { test } from "node:test";
import locales from "../../workshop/ui-locales.json";
import type {
  CombatItem,
  CombatMenu,
  CombatRecipe,
  CombatReport,
} from "../../../packages/contracts/combat";
import {
  checkMenu,
  checkReport,
  defaultScenario,
  delta,
  initial,
  loadCapSatisfied,
  lockedSetsSatisfied,
  metric,
  moveName,
  toughnessCapSatisfied,
  toughnessRank,
  transition,
  type PreviewState,
} from "../../workshop/combat-model";

const item = (row: number, storage = false): CombatItem => ({
  row,
  position: row,
  item: row + 1,
  level: 180,
  plus: 30,
  upgraded: false,
  marker: 0,
  reducer: false,
  storage,
});

function sample() {
  const gear: (CombatItem | null)[] = Array.from({ length: 30 }, (_, i) =>
    i === 1 ? null : item(i),
  );
  const menu: CombatMenu = {
    kind: "menu",
    held: 34,
    scrolls: 2,
    stored: 5,
    include_storage: false,
    admitted: 36,
    ambiguous: 0,
    stale_worn: 0,
    summon_sources: [25, 61, null, null, null, null],
    excluded: 0,
    tails: 3,
    other: 0,
    water: true,
    upgrade: true,
    versatile_skill: true,
    shura_attack: 150,
    shura_defense: 150,
    clan_bonuses: [2, 2],
    unarmed_level: 200,
    unarmed_upgrade: 50,
    unarmed_base: 2652,
    arts_secret: true,
    mystic_arts: 8,
    active: gear.map((x) => x?.row ?? null),
    families: Array.from({ length: 18 }, (_, family) => ({
      family,
      style: family === 17 ? 1 : 0,
      routes: [],
      weapons: family === 2 ? [item(1)] : [],
      actions: [
        {
          index: 18,
          name: "",
          kind: "quick",
          enabled: true,
          air: false,
          hits: [{ ordinal: 1, frame: 45, unarmed: false }],
        },
      ],
    })),
    sets: [
      [
        {
          marker: 26650,
          max_pieces: 6,
          max_plus: 6,
          tiers: [
            { pieces: 5, plus: false },
            { pieces: 6, plus: false },
            { pieces: 6, plus: true },
          ],
        },
      ],
      [],
    ],
  };
  gear[1] = item(1);
  const base: CombatRecipe = {
    gear,
    sets: [],
    reduction: false,
    without_reduction: null,
    hp: 2500,
    ki: 1200,
    attack: 4000,
    defense: 2000,
    agility: 50,
    toughness: 210,
    toughness_grade: 2,
    weight: 20,
    capacity: 45,
    hand: 1,
    changes: 0,
    versatile: true,
    core: 200,
    ending: 0,
    phases: [],
    first: 10,
    six: 10,
    hits: 1,
    total: 10,
    window: 10,
    split: [[9, 1, 0]],
  };
  const report: CombatReport = {
    kind: "result",
    route: null,
    family: 2,
    style: 0,
    hand: 1,
    changed_weapon: true,
    defense: 2636,
    prior: 0,
    load_cap: "no_overload",
    toughness_cap: "unlimited",
    locked_sets: [],
    base_feasible: true,
    include_storage: false,
    scenario: defaultScenario(),
    base: 0,
    action: 18,
    contact: 1,
    goals: [{ goal: "opening", best: 0, same_cores: 0, same_gear: 0, minimal: 0, same_sets: 0 }],
    recipes: [base],
    coverage: "exact",
    volume: "123456789123456789",
    proof: {
      method: "mask_dp_v1",
      scored: "96",
      equivalent: "4",
      dominated: "0",
      pruned: "123456789123456600",
      infeasible: "89",
      diagrams: 2,
      nodes: 10,
      branches: "180",
    },
    slots: Array(13).fill(25),
  };
  return { menu, report, base };
}

test("Defaults enforce no_overload and non-storage scope", () => {
  const { menu, report, base } = sample();
  checkMenu(menu);
  const q = initial(menu);
  assert.ok(q);
  assert.equal(q.load_cap, "no_overload");
  assert.equal(q.toughness_cap, "unlimited");
  assert.deepEqual(q.locked_sets, []);
  assert.equal(q.include_storage, false);
  assert.equal(q.scenario.defense, 2636);
  assert.equal(q.scenario.low_ki, false);
  assert.equal(q.scenario.empowered_onmyo, false);
  assert.equal(q.scenario.empowered_summoning, false);
  assert.equal(q.scenario.faint_infernal_glow, false);
  checkReport(menu, q, report);
  assert.equal(metric(base, "window"), 10);
  assert.equal(delta(105126, 105126), "0.00%");
  assert.equal(delta(129014, 105126), "+22.72%");
  assert.throws(() => checkReport(menu, { ...q, family: 3 }, report));
  assert.throws(() => checkReport(menu, q, { ...report, changed_weapon: false }));
  assert.throws(() => checkReport(menu, q, { ...report, hand: 0 }));
});

test("Frozen Yin, the other page, duplicate physical items, storage leakage and false totals are rejected", () => {
  for (const fault of ["yin", "foreign", "alias", "split", "threshold", "window", "core", "storage"]) {
    const { menu, report, base } = sample();
    const q = initial(menu);
    assert.ok(q);
    const p = structuredClone(base);
    report.recipes.push(p);
    if (fault === "yin") {
      p.gear[24] = item(31);
      p.changes = 1;
    }
    if (fault === "foreign") {
      p.gear[12] = item(32);
      p.changes = 1;
    }
    if (fault === "alias") {
      p.gear[9] = item(8);
      p.changes = 1;
    }
    if (fault === "split") p.split[0][0] = 12;
    if (fault === "window") p.window = 77;
    if (fault === "core") {
      p.gear[22] = item(33);
      p.changes = 1;
      q.freeze_cores = true;
    }
    if (fault === "storage") {
      p.gear[3] = item(33, true);
      p.changes = 1;
    }
    if (fault === "threshold") {
      p.sets.push({
        marker: 0,
        positions: [3, 4, 5, 6, 7],
        foreign: false,
        count: 5,
        reduced: true,
        plus: 0,
        tiers: [{ count: 7, plus: false, group: 12, without: null }],
      });
    }
    assert.throws(() => checkReport(menu, q, report), /INVALID_LOADOUT_RESULT/, fault);
  }
});

test("Agility filter labels describe grades in all three languages", () => {
  assert.deepEqual(locales.ui["敏捷 A 以上"], ["Agility A or better", "敏捷さA以上"]);
  assert.deepEqual(locales.ui["敏捷 B 以上"], ["Agility B or better", "敏捷さB以上"]);
});

test("Agility filters use the final grade and still reject overload", () => {
  // Integer load thresholds admit ratios slightly above 30% and 70%.
  assert.equal(loadCapSatisfied("agility_a", 301, 1001, 80), true);
  assert.equal(loadCapSatisfied("agility_b", 701, 1001, 50), true);

  // A grade bonus can change eligibility at the same weight.
  assert.equal(loadCapSatisfied("agility_a", 60, 100, 50), false);
  assert.equal(loadCapSatisfied("agility_a", 60, 100, 80), true);
  assert.equal(loadCapSatisfied("agility_b", 80, 100, 20), false);
  assert.equal(loadCapSatisfied("agility_b", 80, 100, 50), true);
  assert.equal(loadCapSatisfied("agility_a", 101, 100, 80), false);
  assert.equal(loadCapSatisfied("agility_b", 101, 100, 50), false);
});

test("LoadCap rejects overloaded recommendations and allows nullable alternatives when baseline is overloaded", () => {
  const { menu, report, base } = sample();
  const q = initial(menu);
  assert.ok(q);
  assert.equal(loadCapSatisfied("no_overload", 45, 45, 20), true);
  assert.equal(loadCapSatisfied("no_overload", 46, 45, 0), false);
  assert.equal(loadCapSatisfied("agility_b", 31, 45, 50), true);
  assert.equal(loadCapSatisfied("agility_b", 32, 45, 20), false);
  assert.equal(loadCapSatisfied("agility_a", 13, 45, 80), true);
  assert.equal(loadCapSatisfied("agility_a", 14, 45, 50), false);

  // Overloaded baseline, lighter feasible best recommendation -> valid with nullable same_gear!
  base.weight = 60;
  base.agility = 0;
  report.base_feasible = false;
  const light = structuredClone(base);
  light.gear[3] = null;
  light.changes = 1;
  light.weight = 30;
  light.agility = 50;
  light.first = 8;
  light.six = 8;
  light.total = 8;
  light.window = 8;
  light.split = [[7, 1, 0]];
  report.recipes.push(light);
  report.goals[0] = {
    goal: "opening",
    best: 1,
    minimal: 1,
    same_gear: null,
    same_cores: 1,
    same_sets: 1,
  };
  checkReport(menu, q, report);

  // Overloaded recommended recipe MUST be rejected!
  light.weight = 50;
  light.agility = 0;
  assert.throws(() => checkReport(menu, q, report), /INVALID_LOADOUT_RESULT/);
});

test("ToughnessCap, locked_sets, stale_worn, versatile_skill, and new scenario flags validate strictly", () => {
  assert.equal(toughnessRank(0), "AA");
  assert.equal(toughnessRank(1), "A");
  assert.equal(toughnessRank(2), "B");
  assert.equal(toughnessRank(3), "C");
  assert.equal(toughnessCapSatisfied("grade_b", 130, 2), true);
  assert.equal(toughnessCapSatisfied("grade_b", 129, 3), false);
  assert.equal(toughnessCapSatisfied("grade_a", 260, 1), true);
  assert.equal(toughnessCapSatisfied("grade_a", 259, 2), false);
  assert.equal(toughnessCapSatisfied("grade_aa", 320, 0), true);
  assert.equal(toughnessCapSatisfied("grade_aa", 320, 1), false);

  const { menu, report, base } = sample();
  menu.stale_worn = 1;
  menu.versatile_skill = false;
  checkMenu(menu);

  const q = initial(menu);
  assert.ok(q);
  q.toughness_cap = "grade_a";
  q.locked_sets = [{ marker: 26650, pieces: 6, plus: true }];
  q.scenario.empowered_onmyo = true;
  q.scenario.empowered_summoning = true;
  q.scenario.summon_slot = 1;
  q.scenario.faint_infernal_glow = true;

  // Baseline fails toughness (210 < 260) and locked set -> base_feasible = false
  const best = structuredClone(base);
  best.toughness = 280;
  best.toughness_grade = 1;
  for (const i of [3, 4, 5, 6, 7]) {
    best.gear[i]!.marker = 26650;
    best.gear[i]!.upgraded = true;
  }
  best.reduction = true;
  best.sets = [
    {
      marker: 26650,
      positions: [3, 4, 5, 6, 7],
      count: 5,
      plus: 5,
      reduced: true,
      foreign: false,
      tiers: [{ count: 6, plus: true, group: 0xf267, without: null }],
    },
  ];
  assert.equal(lockedSetsSatisfied(q.locked_sets, best.sets), true);
  assert.equal(lockedSetsSatisfied(q.locked_sets, base.sets), false);

  const constrainedReport: CombatReport = {
    ...report,
    toughness_cap: "grade_a",
    locked_sets: structuredClone(q.locked_sets),
    base_feasible: false,
    scenario: structuredClone(q.scenario),
    recipes: [base, best],
    goals: [{ goal: "opening", best: 1, minimal: 1, same_gear: null, same_cores: 1, same_sets: null }],
  };
  checkReport(menu, q, constrainedReport);

  // Recipe failing toughness_cap MUST be rejected!
  const lowTough = structuredClone(constrainedReport);
  lowTough.recipes[1].toughness = 259;
  lowTough.recipes[1].toughness_grade = 2;
  assert.throws(() => checkReport(menu, q, lowTough), /INVALID_LOADOUT_RESULT/);

  // Recipe failing locked_sets plus requirement MUST be rejected!
  const lowPlus = structuredClone(constrainedReport);
  lowPlus.recipes[1].sets[0].plus = 4;
  assert.throws(() => checkReport(menu, q, lowPlus), /INVALID_LOADOUT_RESULT/);

  const invalidCast = structuredClone(q);
  invalidCast.scenario.summon_slot = 3;
  const invalidReport = structuredClone(report);
  invalidReport.scenario.summon_slot = 3;
  assert.throws(() => checkReport(menu, invalidCast, invalidReport));
  // Mismatched empowered_onmyo / empowered_summoning / faint_infernal_glow MUST be rejected!
  for (const key of ["empowered_onmyo", "empowered_summoning", "faint_infernal_glow"] as const) {
    const badScen = structuredClone(constrainedReport);
    badScen.scenario[key] = false;
    assert.throws(() => checkReport(menu, q, badScen), /INVALID_LOADOUT_RESULT/, key);
  }
});

test("A non-dual family without a paid route is still available; choices cannot overlap", () => {
  const { menu } = sample();
  menu.families[2].weapons = [];
  menu.families[0].weapons.push(item(0));
  checkMenu(menu);
  const q = initial(menu);
  assert.deepEqual(q?.attack, { kind: "direct", action: 18, contact: 1 });
  menu.families[1].weapons.push(item(0));
  assert.throws(() => checkMenu(menu));
  menu.families[1].weapons = [];
  menu.families[0].weapons = [];
  // With no melee weapons owned, initial() falls back cleanly to Samurai Bare-Handed (family 16).
  assert.equal(initial(menu)?.family, 16);
  const emptyMenu = { ...menu, families: [] };
  assert.equal(initial(emptyMenu), null);
  assert.equal(
    transition({ phase: "reading", includeStorage: false }, { type: "read", menu: emptyMenu }).phase,
    "unavailable",
  );
});

test("Pure bare-handed (family 16/17) enforces null active hand and validates new scenario fields", () => {
  const { menu, report, base } = sample();
  const bareBase = structuredClone(base);
  bareBase.hand = 1;
  bareBase.gear[1] = null;
  const bareReq = initial(menu, 16);
  assert.ok(bareReq);
  assert.equal(bareReq.family, 16);
  assert.equal(bareReq.weapon, null);
  bareReq.scenario.rear_hit = true;
  bareReq.scenario.arts_proficiency = true;
  bareReq.scenario.arts_history = 5;
  bareReq.scenario.extra_positive = 6;
  const bareReport: CombatReport = {
    ...report,
    family: 16,
    style: 0,
    hand: 1,
    changed_weapon: false,
    scenario: structuredClone(bareReq.scenario),
    recipes: [bareBase],
  };
  checkReport(menu, bareReq, bareReport);
  // Equipping a weapon into the bare-handed attacking hand MUST fail closed!
  bareBase.gear[1] = item(1);
  assert.throws(() => checkReport(menu, bareReq, bareReport), /INVALID_LOADOUT_RESULT/);
  bareBase.gear[1] = null;
  // Mismatched rear_hit / arts_history / extra_positive MUST fail closed!
  assert.throws(
    () =>
      checkReport(menu, bareReq, {
        ...bareReport,
        scenario: { ...bareReq.scenario, rear_hit: false },
      }),
    /INVALID_LOADOUT_RESULT/,
  );
  assert.throws(
    () =>
      checkReport(menu, bareReq, {
        ...bareReport,
        scenario: { ...bareReq.scenario, arts_history: 4 },
      }),
    /INVALID_LOADOUT_RESULT/,
  );
  assert.throws(
    () =>
      checkReport(menu, bareReq, {
        ...bareReport,
        scenario: { ...bareReq.scenario, extra_positive: 7 },
      }),
    /INVALID_LOADOUT_RESULT/,
  );
});

test("Editing, cancellation, and storage reload discard old previews and block late completions", () => {
  const { menu, report } = sample();
  const q = initial(menu);
  assert.ok(q);
  const begin: PreviewState = { phase: "reading", includeStorage: false };
  const search = transition(begin, { type: "read", menu });
  assert.equal(search.phase, "searching");
  assert.equal(transition(search, { type: "edit", query: q }), search);

  // Cancellation during searching moves cleanly to editing and rejects late completion!
  const cancelled = transition(search, { type: "cancel" });
  assert.equal(cancelled.phase, "editing");
  assert.equal(transition(cancelled, { type: "finish", result: report }), cancelled);

  const rerun = transition(cancelled, { type: "run" });
  assert.equal(rerun.phase, "searching");
  const shown = transition(rerun, { type: "finish", result: report });
  assert.equal(shown.phase, "ready");
  const edited = transition(shown, { type: "edit", query: { ...q, prior: 2 } });
  assert.equal(edited.phase, "editing");
  assert.ok(!("result" in edited));
  assert.equal(transition(edited, { type: "finish", result: report }), edited);

  const reloaded = transition(edited, { type: "reload", includeStorage: true, preferredFamily: 2 });
  assert.equal(reloaded.phase, "reading");
  assert.equal(reloaded.includeStorage, true);

  const run = transition(edited, { type: "run" });
  const fail = transition(run, {
    type: "error",
    status: { stage: "search", code: "LOADOUT_OPT_ACTION", reason: "Unavailable" },
  });
  assert.equal(fail.phase, "rejected");
  assert.equal(transition(fail, { type: "run" }).phase, "searching");
});

test("Move names localize across Chinese, English, and Japanese without exposing sentinels", () => {
  const x = sample().menu.families[1].actions[0];
  assert.equal(moveName({ ...x, name: "SKILL NAME DUMMY" }, "zh-CN"), "速攻击");
  assert.equal(moveName({ ...x, name: "水形剑" }, "zh-CN"), "水形剑");
  assert.equal(moveName({ ...x, name: "Water Sword" }, "en-US"), "Water Sword");
  assert.equal(moveName({ ...x, name: "None" }, "en-US", () => "Quick Attack"), "Quick Attack");
  assert.equal(moveName({ ...x, name: "水形剣" }, "ja-JP"), "水形剣");
});

test("Tier-preserving plans must keep the exact reward, side, threshold and grade", () => {
  for (const fault of ["grade", "key", "missing", "coverage", "goal", "reduction"]) {
    const { menu, report, base } = sample();
    const q = initial(menu);
    assert.ok(q);
    for (const i of [4, 5]) {
      const v = base.gear[i];
      assert.ok(v);
      v.marker = 17;
      v.upgraded = true;
    }
    base.sets = [
      {
        marker: 17,
        positions: [4, 5],
        count: 2,
        plus: 2,
        reduced: false,
        foreign: false,
        tiers: [{ count: 2, plus: true, group: 99, without: null }],
      },
    ];
    const retained = structuredClone(base);
    report.recipes.push(retained);
    report.goals[0].same_sets = 1;
    checkReport(menu, q, report);
    if (fault === "grade") retained.sets[0].tiers[0].plus = false;
    if (fault === "key") retained.sets[0].tiers[0].group = 23;
    if (fault === "missing") retained.sets = [];
    if (fault === "coverage") report.coverage = "restricted";
    if (fault === "goal") report.goals[0].goal = "duration";
    if (fault === "reduction") retained.sets[0].reduced = true;
    assert.throws(() => checkReport(menu, q, report), /INVALID_LOADOUT_RESULT/, fault);
  }
});

test("A missing branch, infeasible proof mismatch, or mismatched scenario cannot be displayed", () => {
  for (const fault of [
    "lost",
    "infeasible_sum",
    "rounded",
    "number",
    "leading",
    "overflow",
    "omitted",
    "unknown",
    "action",
    "contact",
    "method",
    "missing",
    "paid",
    "scenario_def",
  ]) {
    const { menu, report } = sample();
    const q = initial(menu);
    assert.ok(q);
    assert.deepEqual(q.attack, { kind: "direct", action: 18, contact: 1 });
    checkReport(menu, q, report);
    if (fault === "lost") report.proof.equivalent = "3";
    if (fault === "infeasible_sum") report.proof.infeasible = "90";
    if (fault === "rounded") report.volume = String(Number(report.volume));
    if (fault === "number") Object.assign(report.proof, { pruned: 1 });
    if (fault === "leading") report.proof.scored = "096";
    if (fault === "overflow") report.proof.pruned = (1n << 128n).toString();
    if (fault === "omitted") menu.excluded = 1;
    if (fault === "unknown") menu.ambiguous = 1;
    if (fault === "action") report.action = 17;
    if (fault === "contact") report.contact = 0;
    if (fault === "method") Object.assign(report.proof, { method: "local" });
    if (fault === "missing") Object.assign(report, { proof: undefined });
    if (fault === "scenario_def") report.scenario.defense = 4771;
    if (fault === "paid") {
      menu.families[2].routes = [{ start: 25238, action: 18, paid: true, templates: 20, enabled: true }];
      assert.throws(() => checkMenu(menu));
      q.attack = { kind: "series", start: 25238 };
      report.route = 25238;
      report.action = report.contact = null;
    }
    assert.throws(() => checkReport(menu, q, report), /INVALID_LOADOUT_RESULT/, fault);
    if (menu.ambiguous || menu.excluded) {
      report.coverage = "restricted";
      checkReport(menu, q, report);
    }
  }
});

test("Fixed templates use every contact with no fabricated debit", () => {
  const { menu, report, base } = sample();
  const q = initial(menu);
  assert.ok(q);
  const route = { start: 25036, action: 18, paid: false, enabled: true, templates: 2 };
  menu.families[2].routes = [route];
  q.attack = { kind: "series", start: route.start };
  report.route = route.start;
  report.action = report.contact = null;
  report.goals = report.goals.filter((x) => x.goal === "opening");
  Object.assign(base, {
    ending: 0,
    hits: 2,
    total: 20,
    six: 20,
    window: 20,
    phases: [],
    split: [
      [9, 1, 0],
      [10, 0, 0],
    ],
  });
  checkMenu(menu);
  checkReport(menu, q, report);
  route.templates = 3;
  assert.throws(() => checkReport(menu, q, report));
  menu.families[2].routes.push({ ...route });
  assert.throws(() => checkMenu(menu));
});

test("Two Yang cores may share a name, but an incoming one never repeats a Yin core", () => {
  for (const [target, allowed] of [[22, true], [25, false]] as const) {
    const { menu, report, base } = sample();
    const q = initial(menu);
    assert.ok(q);
    const r = structuredClone(base);
    r.gear[23] = { ...item(34), item: target + 1 };
    r.changes = 1;
    report.recipes.push(r);
    if (allowed) checkReport(menu, q, report);
    else assert.throws(() => checkReport(menu, q, report));
    r.gear[23].item = 339;
    checkReport(menu, q, report);
  }
});

test("A hand switch needs no physical changes and a Yang-only result keeps the original hand", () => {
  const { menu, report, base } = sample();
  const q = initial(menu);
  assert.ok(q);
  const left = structuredClone(base);
  left.hand = 0;
  report.recipes.push(left);
  report.goals[0].best = 1;
  assert.throws(() => checkReport(menu, q, report));
  menu.families[2].weapons.push(item(0));
  checkReport(menu, q, report);
  assert.throws(() => checkReport(menu, { ...q, weapon: 1 }, report));
  report.goals[0].same_gear = 1;
  assert.throws(() => checkReport(menu, q, report));
});

test("Removal changes one position, is subject to locks, and cannot remove the attacking hand", () => {
  const { menu, report, base } = sample();
  const q = initial(menu);
  assert.ok(q);
  const lighter = structuredClone(base);
  lighter.gear[3] = null;
  lighter.changes = 1;
  report.recipes.push(lighter);
  report.goals[0].same_cores = 1;
  checkReport(menu, q, report);
  assert.throws(() => checkReport(menu, { ...q, keep_worn: true }, report));
  lighter.gear[3] = base.gear[3];
  lighter.gear[1] = null;
  assert.throws(() => checkReport(menu, q, report));
});
