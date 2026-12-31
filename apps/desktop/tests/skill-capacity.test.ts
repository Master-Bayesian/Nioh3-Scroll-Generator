// @ts-expect-error The build helper is plain JavaScript.
import {arcTone, withDarkTheme} from '../../workshop/dark-theme.mjs';
import assert from "node:assert/strict";
import {test} from "node:test";
import {skillMapPoints, type SkillMarkerStatus, type SkillPoint} from "../src/skill-capacity-api";

import {createServer} from "node:http";
import {readFileSync} from "node:fs";
import {mkdir, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {build} from "esbuild";
import {chromium, type Browser, type Page} from "playwright";
import type {SkillCapacityResult} from "../src/skill-capacity-api";
import {capacityIndex, eras, firstMissingEra, isUnpurchasableBug, shopItems, shopPlaythrough, sudamaScope} from "../../workshop/skill-capacity-model";
import {shopRegionLabel, shopSharedHeading} from "../../workshop/skill-capacity-labels";
import collectionCatalog from "../../../crates/nioh3-protected/data/collections_catalog_v311.json";
import {collectionItems, unfinished} from "../../workshop/skill-capacity-collections";
import catalog from "../../../crates/nioh3-protected/data/skill_capacity_catalog_v302.json";
import calibration from "../../../crates/nioh3-protected/data/skill_capacity_map_calibration.json";
import localeData from "../../workshop/ui-locales.json";
import type {UiLocale} from "../../workshop/presentation";

test("a placed marker remains clearable after collection and report refresh", () => {
  const point: SkillPoint = {
    object_id: 44, era: "战国", kind: "pickup", x: 300.2, z: 400.3,
    category: "common", item_type: "scroll", count: 1,
    opened: false, strict_confirmed: false, flag_present: null, ng_states: null,
  };
  const era = 0x96;
  assert.deepEqual(skillMapPoints([point], point.era, era).missing, [point]);
  const live: SkillMarkerStatus = {
    eras: [era], uncertain: false, markers: [{era, icon_id: 21655, x: 300, z: 400, owned: true}],
  };
  assert.ok(skillMapPoints([point], point.era, era, live).owned.has(point.object_id));

  const collected = {...point, opened: true, strict_confirmed: true};
  const refreshed = skillMapPoints([collected], point.era, era, live);
  assert.deepEqual(refreshed.missing, []);
  assert.deepEqual([...refreshed.owned.values()], [collected]);

  live.markers = [{era, icon_id: 21655, x: 300, z: 400, owned: false}];
  assert.equal(skillMapPoints([collected], point.era, era, live).owned.size, 0);
});

const reward = {category: "common", item_type: "scroll", count: 1} as const;
const makePoint = (id: number, x: number, z: number, completed = false): SkillPoint => ({
  ...reward, object_id: id, x, z, era: eras[0].name, kind: "大地图拾取", opened: completed,
  strict_confirmed: completed, flag_present: null, ng_states: null,
});
const shimabaraEnemies = [9077457, 9082692, 9046228];

function fixture(dlc2: boolean): SkillCapacityResult {
  const shape = {era: eras[0].name, cx: 230, cz: 260, min_x: 60, max_x: 440, min_z: 100, max_z: 420};
  return {
    source_sha256: "A".repeat(64),
    collections: {
      older_save: false,
      wraiths: collectionCatalog.wraiths.slice(0, 3).map(({key}, index) => ({key, defeated: index > 0, counts: [index, 0, 0, 0]})),
      books: collectionCatalog.books.slice(0, 3).map(({key}, index) => ({key, state: (["learned", "unread", "missing"] as const)[index]})),
      texts: collectionCatalog.texts.slice(0, 2).map(({key}) => ({key, unlocked: true})),
    },
    skill_capacity: {
      dlc2, summary: [
        {category: "common", total: 12, notes_held: 5, scrolls_held: 2, gap_notes: 1},
        {category: "samurai", total: 8, notes_held: 3, scrolls_held: 0, gap_notes: 0},
        {category: "ninja", total: 9, notes_held: 1, scrolls_held: 0, gap_notes: -1},
      ].map(row => ({...row, base: 3, added: row.total - 3, explained_note_units: 4})) as SkillCapacityResult["skill_capacity"]["summary"],
      regions: [{id: 1001, name: "天龙川", era: eras[0].name, score: 200, level: 2, tier_claimed: 1,
        rewards: [{reward, tier: 1, claimed: true}, {reward: {...reward, count: 3}, tier: 2, claimed: false}]}],
      shops: [
        {id: "unknown", shop_key: 53094, ...reward, item_type: "note", group: 0, price: 4, bought: 2, remaining: null, era: "久远之隙", region: "久远之隙", unpurchasable_bug: false},
        {id: "exhausted", shop_key: 26049, ...reward, item_type: "note", group: 1, price: 3, bought: 1, remaining: 0, era: "江户", region: "本乡汤岛", unpurchasable_bug: false},
        {id: "bug-26154", shop_key: 26154, category: "ninja", item_type: "note", group: 1, price: 3, bought: 0, remaining: 1, era: "江户", region: "本乡汤岛", unpurchasable_bug: true},
      ],
      missions: [
        {id: 2, name: "一言坂撤退战", era: eras[0].name, slots: [
          {playthrough: 1, cleared: true, items: [reward]}, {playthrough: 2, cleared: false, items: [reward]},
        ]},
        {id: 3, name: "岛原的年轻武者", era: eras[4].name, slots: [{playthrough: 5, cleared: false, items: [reward]}]},
      ],
      enemies: [...shimabaraEnemies.map(id => ({id, defeated: null, in_auxiliary_table: false, items: [reward]}))],
      map_points: [
        makePoint(44, 180, 220), {...makePoint(45, 460, 520), kind: "宝箱", category: "samurai"},
        makePoint(46, 40, 680, true), {...makePoint(47, 350, 440), era: eras[4].name},
      ],
      markers: [{icon_id: 21655, x: 40, z: 680, group_value: eras[0].marker, slot_index: 1}],
    },
    map_calibration: {
      eras: Object.fromEntries(eras.map(era => [era.name, {
        width: era === eras[3] ? 500 : 1000, height: 1000, fit: {x0: 0, z0: 0, s: 1},
      }])),
      regions: [
        {...shape, id: 1001, name: "天龙川"},
        {...shape, id: 1002, name: "东海道", cx: 530, cz: 560, min_x: 380, max_x: 680, min_z: 360, max_z: 760},
        {...shape, id: 1407, name: "原城", era: eras[4].name},
        {...shape, id: 1003, name: "滨松", cx: 640, cz: 580, min_x: 450, max_x: 800, min_z: 470, max_z: 760},
      ],
    },
  };
}

test("collections join every catalog entry and never invent a source", () => {
  const all = collectionItems({
    older_save: false,
    wraiths: collectionCatalog.wraiths.map(({key}) => ({key, defeated: false, counts: [0, 0, 0, 0]})),
    books: collectionCatalog.books.map(({key}) => ({key, state: "unread" as const})),
    texts: collectionCatalog.texts.map(({key}) => ({key, unlocked: true})),
  });
  assert.deepEqual([all.wraith.length, all.book.length, all.text.length], [96, 315, 232]);
  assert.deepEqual([unfinished(all.wraith), unfinished(all.book), unfinished(all.text)], [96, 315, 0]);
  // Acrobatics and Rising Frost Moon exist in the data, but no source or owner is known.
  for (const key of [59016, 59078]) assert.ok(!all.book.some(item => item.key === key));
  for (const items of Object.values(all)) {
    assert.equal(new Set(items.map(item => item.key)).size, items.length);
    for (const item of items) for (const name of Object.values(item.name)) {
      assert.ok(name && !/[\^{}~]|DUMMY|UNUSED/.test(name), name);
    }
  }
  const regions = new Set(calibration.regions.map(region => region.era + "/" + region.name));
  for (const source of [...all.book, ...all.text].flatMap(item => item.sources)) {
    if (source.kind === "area") assert.ok(regions.has(source.era + "/" + source.region));
  }
  assert.throws(() => collectionItems({older_save: false, wraiths: [{key: 1, defeated: true, counts: []}], books: [], texts: []}),
    /COLLECTION_KEY_UNKNOWN/);
});

test("era progress counts entries once and gates Shimabara independently of map availability", () => {
  const base = fixture(false);
  const index = capacityIndex(base);
  assert.equal(index.length, 5);
  assert.equal(index[0].missing, 3);
  assert.equal(index[0].completed, 2);
  const pointRegions = index[0].targets.filter(target => target.kind === "point").map(target => [target.key, target.region]);
  assert.deepEqual(pointRegions, [["point:44", 1001], ["point:46", 1001], ["point:45", 1002]]);
  assert.equal(index[3].targets.length, 0);
  assert.equal(index[4].eligible, false);
  assert.equal(index[4].targets.length, 0);
  const dlc = fixture(true);
  const dlcIndex = capacityIndex(dlc);
  assert.equal(dlcIndex[4].eligible, true);
  assert.equal(dlcIndex[4].missing, 1);
  dlc.skill_capacity.map_points.forEach(point => { point.opened = point.era !== eras[4].name; });
  dlc.skill_capacity.regions[0].rewards.forEach(entry => { entry.claimed = true; });
  assert.equal(firstMissingEra(capacityIndex(dlc)), eras[4]);
  dlc.skill_capacity.map_points.forEach(point => { point.opened = true; });
  assert.equal(firstMissingEra(capacityIndex(dlc)), eras[0]);
});

function catalogFixture(): SkillCapacityResult {
  const report = fixture(true);
  report.map_calibration = calibration;
  report.skill_capacity.regions = catalog.regions.map(region => ({
    id: region.region_id, era: region.era, name: region.name, score: 0, level: 0, tier_claimed: 0,
    rewards: [{reward, tier: 1, claimed: false}],
  }));
  report.skill_capacity.map_points = catalog.map_points.map(point => ({
    ...makePoint(point.object_id, point.x, point.z), ...point,
    category: point.category as SkillPoint["category"], item_type: point.item_type as SkillPoint["item_type"],
  }));
  return report;
}

const stageNames = ["鞍马山", "八坂神社", "岛原游廓"] as const;
const encounterNames = ["下针金作", "夜枭", "诡计多端的伊格纳西奥"] as const;
const encounterLocations = ["原城 · 恐惧城塞", "比冥海更深的地狱 · 岛原湾遗迹", "日野江 · 西国无双的慈父之心"] as const;
const excludedLabels = /未归属区域|地区待确认|附近区域（近似）|交换组|Shop group|交換グループ/i;

test("all 66 catalog points use named stages or same-era calibrated regions", () => {
  const report = catalogFixture();
  const groups = capacityIndex(report).flatMap(entry => entry.regions);
  const points = groups.flatMap(region => region.targets.filter(target => target.kind === "point"));
  assert.equal(points.length, 66);
  assert.equal(new Set(points.map(point => point.key)).size, 66);
  const exploration = groups.flatMap(region => region.targets.filter(target => target.kind === "exploration"));
  assert.equal(exploration.length, 42);
  assert.equal(exploration.every(target => typeof target.region === "number"), true);
  assert.deepEqual(groups.filter(region => typeof region.key === "string")
    .map(region => [region.name, region.targets.map(target => target.key)]), [
    [stageNames[0], ["point:332257"]], [stageNames[1], ["point:358378"]], [stageNames[2], ["point:4052641"]],
  ]);
  assert.ok(groups.every(region => region.name && !excludedLabels.test(region.name)));
  for (const target of points) {
    if (typeof target.region !== "number") continue;
    const candidates = calibration.regions.filter(region => region.era === target.point.era);
    const {x, z} = target.point;
    const hits = candidates.filter(region => x > region.min_x && x < region.max_x && z > region.min_z && z < region.max_z);
    const distance = (region: typeof candidates[number]) => (x - region.cx) ** 2 + (z - region.cz) ** 2;
    const expected = hits.length === 1 ? hits[0] : candidates.sort((a, b) => distance(a) - distance(b))[0];
    assert.equal(target.region, expected.id, target.key);
  }
});

test("Sudama counts completion within the selected playthrough and keeps unknown stock visible", () => {
  const offer = {id: "fixture", ...reward, item_type: "note", bought: 0} as const;
  const shops = shopItems([
    {...offer, shop_key: 26049, group: 1, price: 3, remaining: 1, era: "江户", region: "本乡汤岛"},
    {...offer, shop_key: 29894, group: 0, price: 2, bought: 4, remaining: 0, era: "久远之隙", region: "久远之隙"},
    {...offer, shop_key: 53094, group: 0, price: 4, remaining: null, era: "久远之隙", region: "久远之隙"},
  ]);
  assert.deepEqual(sudamaScope(shops, "2", true), {missing: 0, total: 1, visible: []});
  assert.equal(sudamaScope(shops, "2", false).visible.length, 1);
  assert.equal(sudamaScope(shops, "3", true).visible[0].limit, null);
  assert.equal(sudamaScope(shops, "", true).missing, 1);
});

test("Sudama keeps group 0 aggregated while preserving per-region Edo/Shimabara offers and 26154 bug semantics", () => {
  const offer = {id: "fixture", ...reward, item_type: "note", bought: 0, remaining: 1} as const;
  const input: SkillCapacityResult["skill_capacity"]["shops"] = [
    {...offer, shop_key: 58275, group: 0, price: 1, bought: 1, remaining: 3, era: "久远之隙", region: "久远之隙"},
    {...offer, shop_key: 26049, group: 1, price: 3, bought: 1, remaining: 0, era: "江户", region: "本乡汤岛"},
    {...offer, shop_key: 22456, group: 1, price: 3, bought: 0, remaining: 1, era: "江户", region: "小石川"},
    {...offer, shop_key: 26154, category: "ninja", group: 1, price: 3, bought: 0, remaining: 1, era: "江户", region: "本乡汤岛", unpurchasable_bug: true},
    {...offer, shop_key: 29894, group: 0, price: 2, era: "久远之隙", region: "久远之隙"},
    {...offer, shop_key: 53094, group: 0, price: 4, era: "久远之隙", region: "久远之隙"},
    {...offer, shop_key: 61233, group: 2, price: 3, era: "岛原 (DLC2)", region: "岛原城下"},
    {...offer, shop_key: 8945, group: 2, price: 3, era: "岛原 (DLC2)", region: "德川军营 / 冲田缀"},
    {...offer, group: 0, price: 1000, item_type: "scroll"},
    {...offer, group: 2, price: 3, item_type: "scroll"},
    {...offer, group: 0, price: 1000, item_type: "scroll", bought: 1, remaining: null},
  ];
  assert.deepEqual(input.map(shopPlaythrough), [1, 1, 1, 1, 2, 3, 4, 4, 1, 4, 1]);
  const rows = shopItems(input);
  assert.deepEqual(
    rows.map(row => [row.scope, row.playthrough, row.region, row.item_type, row.bought, row.limit, row.unpurchasable_bug]),
    [
      ["shared", 1, null, "scroll", 1, null, false],
      ["shared", 1, "久远之隙", "note", 1, 4, false],
      ["shared", 2, "久远之隙", "note", 0, 1, false],
      ["shared", 3, "久远之隙", "note", 0, 1, false],
      ["regional", 1, "本乡汤岛", "note", 1, 1, false],
      ["regional", 1, "本乡汤岛", "note", 0, 1, true],
      ["regional", 1, "小石川", "note", 0, 1, false],
      ["regional", 4, "岛原城下", "note", 0, 1, false],
      ["regional", 4, "德川军营 / 冲田缀", "note", 0, 1, false],
    ],
  );
  // 26154 with bought=0 is flagged as unpurchasable bug: excluded from actionable missing count, kept visible.
  const bugRow = rows.find(row => row.shop_key === 26154)!;
  assert.equal(isUnpurchasableBug(bugRow), true);
  const ng1Scope = sudamaScope(rows, "1", true);
  assert.equal(ng1Scope.missing, 2); // shared NG1 note + 小石川 note (NOT 26154!)
  assert.ok(ng1Scope.visible.some(row => row.shop_key === 26154));

  // Legacy 2.0.0.2 save with 26154 already bought (bought=1, remaining=0) is treated as claimed, not bug.
  const legacyBought = shopItems([
    {...offer, shop_key: 26154, category: "ninja", group: 1, price: 3, bought: 1, remaining: 0, era: "江户", region: "本乡汤岛", unpurchasable_bug: true},
  ]);
  assert.equal(isUnpurchasableBug(legacyBought[0]), false);
  assert.deepEqual(sudamaScope(legacyBought, "1", true), {missing: 0, total: 1, visible: []});
  assert.equal(sudamaScope(legacyBought, "1", false).visible.length, 1);

  // PC 2.0.2.0 (33 base shops, no group 2) vs PC 3.x (45 shops including 12 DLC2 Shimabara shops).
  const baseCatalogShops = catalog.shops.filter(s => s.min_version === "2.0.2.0");
  assert.equal(baseCatalogShops.length, 33);
  assert.equal(catalog.shops.length, 45);
  const toReportShop = (s: typeof catalog.shops[number]) => ({
    id: s.source_id,
    shop_key: s.shop_key,
    group: s.group,
    price: s.price,
    category: s.category as SkillPoint["category"],
    item_type: s.item_type as SkillPoint["item_type"],
    bought: 0,
    remaining: s.limit_candidate,
    era: "era" in s ? s.era : null,
    region: "region" in s ? s.region : null,
    unpurchasable_bug: Boolean("unpurchasable_bug" in s && s.unpurchasable_bug),
  });
  const pc202Items = shopItems(baseCatalogShops.map(toReportShop));
  const pc3Items = shopItems(catalog.shops.map(toReportShop));
  assert.equal(pc202Items.filter(s => s.group === 2).length, 0);
  assert.equal(pc3Items.filter(s => s.group === 2).length, 12);
  assert.equal(sudamaScope(pc202Items, "", true).missing, pc202Items.length - 1); // excludes 26154
  assert.equal(sudamaScope(pc3Items, "", true).missing, pc3Items.length - 1); // excludes 26154

  // Region & shared headings format cleanly in default locale.
  assert.equal(shopSharedHeading(1), "久远之隙 · 一周目");
  assert.equal(shopRegionLabel("江户", "本乡汤岛"), "江户 · 本乡汤岛");
  assert.equal(shopRegionLabel("岛原 (DLC2)", "德川军营 / 冲田缀"), "岛原 (DLC2) · 德川军营 / 冲田缀");
});

const locales = ["zh-CN", "en-US", "ja-JP"] as const;
const messages = localeData.ui as Record<string, string[]>;
const translate = (key: string, locale: UiLocale) =>
  locale === "zh-CN" ? key : messages[key]?.[locale === "en-US" ? 0 : 1];

test("capacity status and parameterized labels cover the three UI locales", () => {
  const keys = [
    "仅显示未完成", "周目", "全部周目", ...stageNames, ...encounterNames, ...encounterLocations, "切换实景地图", "切换示意图",
    "剩余数量未知", "已领取选中的奖励，已从未完成列表移除。",
    "久远之隙", "久远之隙 · {playthrough}", "{era} · {region}", "德川军营 / 冲田缀",
    "江户与岛原区域魑魅的技能容量道具全周目共享限购 1 次",
    "游戏数据缺陷（3.0.2.0 / 3.1.1.0 mask=0，当前版本商店不刷新）",
    "{done}/{total} 已完成", "探索等级 {level}/4 · 第 {tier} 阶",
    "{region}，{source}，{reward} ×{count}，{status}，坐标 {x}, {z}",
  ];
  const parameters = (text: string) => text.match(/\{\w+\}/g)?.sort() ?? [];
  for (const locale of locales) {
    for (const key of keys) {
      const text = translate(key, locale);
      assert.ok(text, `${locale} ${key}`);
      assert.deepEqual(parameters(text), parameters(key));
    }
  }
});

type BrowserState = {
  report: SkillCapacityResult; readError: boolean; markerError: string;
  live: SkillMarkerStatus; markerCalls: {action: string; object_id?: number}[]; requests: string[];
  startHandshake: () => void;
};

function installFixture({locale, report, theme}: {locale: UiLocale; report: SkillCapacityResult; theme?: "light" | "dark"}) {
  localStorage.setItem("nioh3-ui-locale", locale);
  localStorage.setItem("nioh3-theme", theme ?? (locale === "zh-CN" ? "light" : "dark"));
  const browser = window;
  const era = 0x96;
  const state: BrowserState = {
    report, readError: false, markerError: "",
    live: {eras: [], uncertain: false, markers: [{era, icon_id: 21655, x: 40, z: 680, owned: false}]},
    markerCalls: [], requests: [], startHandshake: () => {},
  };
  Object.assign(browser, {capacityFixture: state, getCapacityFixture: () => state});
  const handshake = new Promise(resolve => {
    state.startHandshake = () => resolve({context: {context_digest: "fixture"}, capabilities: {}});
  });
  const save = {save_id: "fixture", account_id: "fixture-account", save_slot: 0, path: "D:/fixture/SAVEDATA.BIN"};
  const review = {
    ...(theme ? {visualAddon: async () => ({})} : {}),
    favorites: async () => [],
    update: async () => ({phase: "current", canApply: true}),
    log: async () => null,
    gameInstallation: async () => ({restart_required: false, compatibility: {status: "known", features: {}}}),
  };
  Object.assign(browser, {
    nioh: {searchCatalog: async () => ({}), handshake: () => handshake, checkFeasibility: async () => ({checked: false, feasible: true}),
      currentSearch: async () => ({job: null, submitted: null})},
    review, preferences: {setLocale: async () => null},
    support: {diagnostics: async () => ({version: "0.8.19"})},
    operations: {
      current: async () => ({job: null, busy: false}),
      execute: async ({method, params}: {method: string; params: {action: string; object_id?: number}}) => {
        state.requests.push(method);
        if (method === "save.discover") return {saves: [save]};
        if (method === "save.inventory") return {...save, snapshot_id: "fixture", source_sha256: "a".repeat(64), empty_slots: 0, entries: []};
        if (method === "save.operations") return {operations: []};
        if (method === "runtime.compatibility") return {compatibility: {present: false}};
        if (method === "save.skill_capacity") {
          if (state.readError) throw Error("Fixture capacity read failed");
          return structuredClone(state.report);
        }
        if (method === "runtime.skill_capacity_markers") {
          state.markerCalls.push(params);
          if (state.markerError) throw Error(state.markerError);
          if (params.action === "inspect") return {skill_markers: structuredClone(state.live)};
          if (params.action === "place" && params.object_id === 44) {
            state.live.markers.push({era, icon_id: 21655, x: 180, z: 220, owned: true});
            return {skill_marker_outcome: "placed"};
          }
          if (params.action === "clear" && params.object_id === 44) {
            state.live.markers = state.live.markers.filter(marker => !marker.owned);
            return {skill_marker_outcome: "cleared"};
          }
        }
        throw Error("Unexpected fixture operation " + method);
      },
    },
  });
}

async function textVisible(page: Page, text: string) {
  await page.getByText(text, {exact: true}).first().waitFor();
}

async function openCapacity(
  page: Page, url: string, locale: UiLocale, report: SkillCapacityResult, errors: string[],
  theme?: "light" | "dark",
) {
  await page.addInitScript(`(() => {
    const __name = (value) => value;
    (${installFixture.toString()})(${JSON.stringify({locale, report, theme})});
  })();`);

  await page.goto(url);
  const ready = page.locator('[data-search-ready="true"]');
  const notice = page.locator('dialog[data-beta-startup-notice="true"]');
  await notice.waitFor().catch(error => { throw Error(JSON.stringify(errors), {cause: error}); });
  assert.equal(await ready.count(), 0);
  await notice.locator('[data-action="beta-notice-confirm"]').click();
  await notice.waitFor({state: "detached"});
  await page.evaluate("window.getCapacityFixture().startHandshake()");
  await ready.waitFor();
  await page.getByRole("button", {name: translate("技能容量", locale), exact: true}).click();
  await textVisible(page, translate("切换示意图", locale));
}

const capacityOutput = process.env.NIOH3_SKILL_CAPACITY_UI_OUTPUT || process.env.NIOH3_CI_TASK_OUTPUT;

test("Workshop capacity flow exercises the desktop bridge, embedded maps and localized startup", {
  skip: !capacityOutput, timeout: 90000,
}, async () => {
  const output = capacityOutput!;
  await mkdir(output, {recursive: true});
  const bundle = await build({
    entryPoints: ["apps/workshop/main.tsx"], write: false, outdir: output, bundle: true, format: "iife",
    jsx: "transform", tsconfigRaw: {compilerOptions: {jsx: "react", jsxFactory: "localizedElement"}}, jsxFactory: "localizedElement", inject: ["apps/workshop/presentation-jsx.ts"],
    loader: {".woff2": "dataurl"}, define: {"process.env.NODE_ENV": '"production"'}, minify: true,
  });
  const js = bundle.outputFiles.find(file => file.path.endsWith(".js"))!.text;
  const css = withDarkTheme(bundle.outputFiles.find(file => file.path.endsWith(".css"))!.text, arcTone);
  const server = createServer((request, response) => {
    const map = eras.find(era => request.url === "/assets/skill-maps/" + era.folder + ".webp");
    if (map) response.writeHead(200, {"Content-Type": "image/webp"}).end(readFileSync("apps/workshop/assets/skill-maps/" + map.folder + ".webp"));
    else if (request.url === "/workshop.js") response.writeHead(200, {"Content-Type": "application/javascript"}).end(js);
    else response.writeHead(200, {"Content-Type": "text/html; charset=utf-8"}).end(
      '<!doctype html><meta charset="utf-8"><style>' + css + '</style><div id="root"></div><script src="/workshop.js"></script>');
  });
  await new Promise<void>(resolve => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  assert.ok(address && typeof address !== "string");
  const url = "http://127.0.0.1:" + address.port;
  const browser = await chromium.launch();
  const receipts = [];
  try {
    for (const [index, locale] of locales.entries()) {
      const viewport = [{width: 1280, height: 800}, {width: 1600, height: 1000}, {width: 780, height: 660}][index];
      const context = await browser.newContext({viewport, colorScheme: index === 0 ? "light" : "dark", deviceScaleFactor: index === 2 ? 1.5 : 1});
      const page = await context.newPage();
      page.setDefaultTimeout(6500);
      const errors: string[] = [];
      page.on("pageerror", error => errors.push(String(error)));
      await openCapacity(page, url, locale, fixture(index !== 0), errors);
      assert.equal(await page.locator(".nav button").count(), 7);
      assert.equal(await page.locator('.nav [aria-label="护眼模式"]').count(), 0);
      const t = (key: string) => translate(key, locale);
      const button = (key: string) => page.getByRole("button", {name: t(key), exact: true});
      const pageRoot = page.locator(".skill-capacity-page");
      assert.equal(await pageRoot.locator("#capacity-panel-map .capacity-era-tabs [role=tab]").count(), 5);
      assert.ok(await pageRoot.locator(".capacity-era-tabs").isVisible());
      const shimabara = page.locator("#capacity-era-shimabara");
      assert.equal(await shimabara.isEnabled(), index !== 0);
      assert.equal(await shimabara.locator("progress").count(), index === 0 ? 0 : 1);
      const sengoku = page.locator("#capacity-era-sengoku progress");
      assert.equal(await sengoku.getAttribute("value"), "2");
      assert.equal(await sengoku.getAttribute("max"), "5");
      assert.ok(await page.getByRole("checkbox", {name: t("仅显示未完成")}).isChecked());
      const row = page.locator('[data-capacity-target="point:44"]');
      const pin = page.locator('[data-capacity-pin="point:44"]');
      const overlappingPin = page.locator('[data-capacity-pin="point:45"]');
      const paneSwitch = page.locator(".capacity-pane-switch");
      if (index === 2) {
        assert.ok(await paneSwitch.isVisible());
        await paneSwitch.getByRole("button", {name: t("列表"), exact: true}).click();
      }
      await row.press("Enter");
      assert.equal(await pin.getAttribute("aria-pressed"), "true");
      if (index === 2) {
        assert.ok(await pin.isVisible());
        assert.ok(await pin.evaluate(node => node.matches(":focus")));
        await paneSwitch.getByRole("button", {name: t("列表"), exact: true}).click();
        assert.ok(await row.isVisible());
        assert.ok(await row.evaluate(node => node.matches(":focus")));
        await paneSwitch.getByRole("button", {name: t("地图"), exact: true}).click();
      } else {
        assert.ok(await row.evaluate(node => node.matches(":focus")));
      }
      await overlappingPin.press("Space");
      const overlappingRow = page.locator('[data-capacity-target="point:45"]');
      await overlappingRow.waitFor();
      assert.ok(await overlappingRow.evaluate(node => node.matches(":focus")));
      assert.match(await overlappingPin.getAttribute("aria-label") ?? "", new RegExp(t("东海道")));
      assert.doesNotMatch(await pageRoot.innerText(), excludedLabels);
      const layout = await pageRoot.evaluate(root => {
        const map = root.querySelector(".capacity-map-card")!.getBoundingClientRect();
        const list = root.querySelector(".capacity-list-card")!.getBoundingClientRect();
        return {width: root.clientWidth, scrollWidth: root.scrollWidth, height: root.clientHeight,
          map: map.width, list: list.width, dpr: devicePixelRatio,
          markerBottom: root.querySelector(".capacity-markers")!.getBoundingClientRect().bottom,
          saveActionRows: new Set([...root.querySelectorAll(".save-picker-compact > button")]
            .map(button => Math.round(button.getBoundingClientRect().top))).size};
      });
      assert.ok(layout.scrollWidth <= layout.width + 1);
      if (index !== 2) {
        assert.ok(layout.map >= 440 && layout.list >= 320, JSON.stringify(layout));
        assert.ok(layout.markerBottom <= viewport.height, JSON.stringify(layout));
        assert.equal(layout.saveActionRows, 1, JSON.stringify(layout));
      }
      const theme = await page.locator("html").getAttribute("data-theme");
      assert.equal(theme, "light");
      await page.screenshot({path: join(output, `${locale}-map.png`)});

      if (index === 1) {
        const read = button("读取实时记号");
        const place = button("放置游戏记号");
        const refresh = button("刷新技能容量");
        const clear = page.locator(".capacity-markers li button");
        const panel = (id: string) => page.locator("#capacity-module-" + id);
        const state = {update: async (script: string) => page.evaluate(script)};
        await row.click();
        await read.click();
        await textVisible(page, t("请先在游戏内为该时代放置一个记号。"));
        assert.equal(await place.isEnabled(), false);
        await state.update("window.getCapacityFixture().live.eras = [0x96]");
        await read.click();
        const announcement = page.locator("#capacity-panel-map .capacity-sr-only");
        const regionHeading = page.locator('[data-capacity-region="1002"]');
        const regionShape = page.locator('[data-capacity-map-region="1002"]');
        const placementCalls = () => page.evaluate<BrowserState["markerCalls"]>(
          "window.getCapacityFixture().markerCalls.filter(call => call.action === 'place')",
        );
        for (const chooseRegion of [
          () => regionHeading.click(),
          async () => {
            await button("重置地图").click();
            await regionShape.locator("rect").click({position: {x: 5, y: 5}});
          },
        ]) {
          assert.ok(await pin.isVisible());
          assert.equal(await announcement.textContent(), await pin.getAttribute("aria-label"));
          assert.ok(await place.isEnabled());
          await chooseRegion();
          assert.equal(await regionShape.getAttribute("aria-pressed"), "true");
          assert.equal(await pin.count(), 0);
          assert.equal(await place.count(), 0);
          assert.equal(await announcement.textContent(), "");
          assert.deepEqual(await placementCalls(), []);
          await button("全部区域").click();
          assert.ok(await pin.isVisible());
          assert.equal(await pin.getAttribute("aria-pressed"), "false");
          assert.equal(await place.count(), 0);
          assert.equal(await announcement.textContent(), "");
          await row.click();
          assert.ok(await place.isEnabled());
        }
        await place.click();
        await clear.waitFor();
        assert.equal(await clear.count(), 1);
        assert.deepEqual(await placementCalls(), [{action: "place", object_id: 44}]);
        await regionHeading.click();
        assert.equal(await pin.count(), 0);
        assert.ok(await clear.isEnabled());
        await button("全部区域").click();
        await state.update("window.getCapacityFixture().live.uncertain = true");
        await read.click();
        await textVisible(page, t("记号写入未能确认，请在游戏中检查地图。"));
        assert.equal(await clear.isEnabled(), false);
        await state.update("window.getCapacityFixture().live.uncertain = false; window.getCapacityFixture().markerError = 'SKILL_MARKER_SESSION_CHANGED'");
        await read.click();
        await textVisible(page, t("游戏地图已变化，请重新读取实时记号。"));
        assert.equal(await clear.count(), 1);
        assert.equal(await clear.isEnabled(), false);
        await state.update("window.getCapacityFixture().markerError = 'OPERATION_REJECTED: COMPATIBILITY_FEATURE_UNSUPPORTED: origin=runtime phase=binary_identity game_version=3.1.1.0 reference_match=false'");
        await read.click();
        await textVisible(page, t("游戏版本号受支持，但运行中的程序与已验证的同版本文件不一致。兼容模式也无法启用这项实时功能。"));
        assert.equal(await clear.isEnabled(), false);
        await state.update("window.getCapacityFixture().markerError = ''");
        await read.click();
        await clear.waitFor();

        await state.update("window.getCapacityFixture().readError = true");
        await refresh.click();
        await textVisible(page, t("刷新失败，仍显示上一次读取的技能容量。"));
        assert.ok(await row.isVisible());
        await state.update("window.getCapacityFixture().readError = false; window.getCapacityFixture().report.skill_capacity.map_points[0].opened = true");
        await refresh.click();
        await row.waitFor({state: "detached"});
        await panel("mission").click();
        assert.equal(await pageRoot.locator(".capacity-era-tabs").isVisible(), false, "Map era progress cards must be hidden on mission tab");
        const missionName = page.getByRole("searchbox", {name: t("任务名称")});
        await missionName.fill("ZZZ");
        await textVisible(page, t("无匹配项目"));
        await missionName.fill("Hitokotozaka");
        await textVisible(page, t("一言坂撤退战"));
        await missionName.fill("");
        await page.getByLabel(t("时代"), {exact: true}).selectOption("all");
        await textVisible(page, t("岛原敌人奖励"));
        await page.getByLabel(t("时代"), {exact: true}).selectOption("shimabara");
        await textVisible(page, t("岛原敌人奖励"));
        await panel("sudama").click();
        assert.equal(await pageRoot.locator(".capacity-era-tabs").isVisible(), false, "Map era progress cards must be hidden on sudama tab");
        await textVisible(page, t("剩余数量未知"));
        await textVisible(page, t("江户与岛原区域魑魅的技能容量道具全周目共享限购 1 次"));
        const bug26154 = page.locator('#capacity-panel-sudama [data-shop-key="26154"] .capacity-bug-badge[data-status="bug"]');
        assert.equal(await bug26154.count(), 1);
        assert.equal(await page.locator("#capacity-panel-sudama .capacity-empty").count(), 0);
        // Legacy 2.0.0.2 save with 26154 already bought (bought=1, remaining=0) shows as claimed, not bug.
        await state.update("window.getCapacityFixture().report.skill_capacity.shops[2].bought = 1; window.getCapacityFixture().report.skill_capacity.shops[2].remaining = 0;");
        await refresh.click();
        await page.locator('#capacity-panel-sudama [data-shop-key="26154"]').waitFor({state: "detached"});
        const missingToggle = page.locator("#capacity-panel-sudama input[type=checkbox]");
        await missingToggle.uncheck();
        const claimed26154 = page.locator('#capacity-panel-sudama [data-shop-key="26154"] [data-status="claimed"]');
        assert.equal(await claimed26154.count(), 1);
        await missingToggle.check();
        await state.update("window.getCapacityFixture().report.skill_capacity.shops[2].bought = 0; window.getCapacityFixture().report.skill_capacity.shops[2].remaining = 1;");
        await refresh.click();
        assert.ok(await clear.isEnabled());
        await clear.click();
        await clear.waitFor({state: "detached"});

        await panel("map").click();
        await page.getByLabel(t("来源类型"), {exact: true}).selectOption("exploration");
        await page.getByLabel(t("奖励类别"), {exact: true}).selectOption("ninja");
        await textVisible(page, t("无匹配项目"));
        assert.equal(await page.locator("[data-capacity-pin]").count(), 0);
        await page.getByLabel(t("来源类型"), {exact: true}).selectOption("");
        await page.getByLabel(t("奖励类别"), {exact: true}).selectOption("");

        const image = page.locator(".skill-capacity-map image");
        await button("切换示意图").click();
        await image.waitFor({state: "detached"});
        await button("切换实景地图").click();
        await image.waitFor({state: "attached"});
        await page.locator("#capacity-era-edo").click();
        assert.equal(await image.getAttribute("href"), "assets/skill-maps/edo.webp");
        assert.equal(await page.locator(".capacity-map-ground").getAttribute("width"), "500");
        assert.equal(await page.locator(".capacity-map-ground").getAttribute("height"), "1000");
        await button("显示全部").click();
        await shimabara.click();
        await refresh.click();
        assert.equal(await shimabara.getAttribute("aria-selected"), "true");
      }
      if (index !== 0) {
        await shimabara.click();
        await page.locator("#capacity-module-mission").click();
        assert.equal(await pageRoot.locator(".capacity-era-tabs").isVisible(), false);
        await page.getByLabel(t("时代"), {exact: true}).selectOption("shimabara");
        for (const name of encounterNames) {
          const row = page.locator(".capacity-mission-row").filter({hasText: t(name)});
          await row.waitFor();
          assert.equal(await row.locator("[data-status]").getAttribute("data-status"), "unknown");
        }
        await page.evaluate("window.getCapacityFixture().report.skill_capacity.missions = []");
        await button("刷新技能容量").click();
        await page.locator(".capacity-mission-row").first().waitFor();
        const missionPanel = page.locator("#capacity-panel-mission");
        await missionPanel.getByText(t("岛原的年轻武者"), {exact: true}).waitFor({state: "detached"});
        const missing = page.getByRole("checkbox", {name: t("仅显示未完成")});
        if (await missing.isChecked()) await missing.uncheck();
        assert.equal(await missionPanel.locator(".capacity-empty").count(), 0);
      }
      const rows = (kind: string) => page.locator(`#capacity-panel-${kind} [data-collection-key]`);
      const only = (kind: string) => page.locator(`#capacity-panel-${kind} input[type=checkbox]`);
      const tab = (kind: string) => page.locator("#capacity-module-" + kind);
      await tab("wraith").click();
      assert.equal(await page.locator(".capacity-markers").count(), 0);
      assert.equal(await tab("wraith").locator(".capacity-tab-count").innerText(), "1");
      if (!await only("wraith").isChecked()) await only("wraith").check();
      assert.equal(await rows("wraith").count(), 1);
      await only("wraith").uncheck();
      assert.equal(await rows("wraith").count(), 3);
      await only("wraith").check();
      await tab("book").click();
      assert.equal(await rows("book").count(), 2);
      await textVisible(page, t("有书没学"));
      await page.getByLabel(t("名称或来源"), {exact: true}).fill("zzz");
      await textVisible(page, t("无匹配项目"));
      await page.getByLabel(t("名称或来源"), {exact: true}).fill("");
      assert.ok(await pageRoot.evaluate(root => root.scrollWidth <= root.clientWidth + 1));
      await page.screenshot({path: join(output, `${locale}-collections.png`)});
      await tab("text").click();
      assert.equal(await tab("text").locator(".capacity-tab-count").count(), 0);
      await textVisible(page, t("全部收集完成。"));
      await button("显示全部").click();
      assert.equal(await rows("text").count(), 2);
      // An unreadable table is reported, never shown as an empty collection.
      await page.evaluate("window.getCapacityFixture().report.collections = null");
      await button("刷新技能容量").click();
      await textVisible(page, t("这个存档的收集记录读不出来。请先在游戏里存一次档，再点刷新。"));
      assert.equal(await rows("text").count(), 0);
      await tab("map").click();
      // A stable but different file must not replace or populate this inventory's cache.
      await page.evaluate("window.getCapacityFixture().report.source_sha256 = 'B'.repeat(64)");
      await button("刷新技能容量").click();
      await textVisible(page, t("重新读取存档后重试。"));
      assert.equal(await pageRoot.locator(".capacity-era-tabs").count(), 0);
      await page.evaluate("window.getCapacityFixture().report.source_sha256 = 'A'.repeat(64)");
      await button("刷新技能容量").click();
      await pageRoot.locator(".capacity-era-tabs").waitFor();
      assert.deepEqual(errors, []);
      const activity = await page.evaluate("({requests: window.getCapacityFixture().requests, markerCalls: window.getCapacityFixture().markerCalls})");
      receipts.push({locale, theme, viewport, layout, activity});
      await context.close();
    }
    const waveF4 = await captureWaveF4(browser, url, output);
    await writeFile(join(output, "skill-capacity-ui.json"), JSON.stringify({passed: true, receipts, waveF4}, null, 2) + "\n");
  } finally {
    await browser.close();
    server.close();
  }
});

async function captureWaveF4(browser: Browser, url: string, output: string) {
  const report = catalogFixture();
  report.skill_capacity.enemies = catalog.enemies.map((enemy, index) => ({
    id: enemy.enemy_id, defeated: [true, false, null][index], in_auxiliary_table: false,
    items: enemy.items.map(item => ({
      ...item, category: item.category as SkillPoint["category"], item_type: item.item_type as SkillPoint["item_type"],
    })),
  }));
  report.skill_capacity.shops = catalog.shops.map((offer, index) => ({
    id: offer.source_id, shop_key: offer.shop_key, group: offer.group, price: offer.price,
    category: offer.category as SkillPoint["category"], item_type: offer.item_type as SkillPoint["item_type"],
    bought: offer.shop_key === 26154 ? 0 : index === 0 ? 1 : index % 7 === 0 ? offer.limit_candidate : 0,
    remaining: offer.shop_key === 26154 ? offer.limit_candidate : index === 0 ? offer.limit_candidate - 1 : index % 7 === 0 ? 0 : offer.limit_candidate,
    era: "era" in offer ? offer.era : null,
    region: "region" in offer ? offer.region : null,
    unpurchasable_bug: Boolean("unpurchasable_bug" in offer && offer.unpurchasable_bug),
  }));
  const scenarios = [
    {name: "light", theme: "light", viewport: {width: 1280, height: 900}},
    {name: "dark", theme: "dark", viewport: {width: 1366, height: 900}},
    {name: "narrow", theme: "dark", viewport: {width: 580, height: 1180}},
  ] as const;
  const evidence = [];
  for (const {name, theme, viewport} of scenarios) {
    const context = await browser.newContext({viewport: name === "narrow" ? {width: 780, height: viewport.height} : viewport, colorScheme: theme});
    try {
      const page = await context.newPage();
      page.setDefaultTimeout(6500);
      const errors: string[] = [];
      page.on("pageerror", error => errors.push(String(error)));
      await openCapacity(page, url, "zh-CN", report, errors, theme);
      assert.equal(await page.locator(".nav button").count(), 8);
      assert.ok(await page.locator(".nav").getByText("护眼模式").isVisible());
      if (name === "narrow") {
        await page.setViewportSize(viewport);
        await page.locator(".nav button").last().hover();
        await page.waitForFunction(() => {
          const [first, last, pill] = [".nav button", ".nav button:last-child", ".nav-glider"].map(selector => document.querySelector(selector)!.getBoundingClientRect().top);
          return last > first &&
            Math.abs(pill - last) < 1;
        });
      } else {
        const bounds = await page.locator(".nav button, .toplinks button").evaluateAll(nodes =>
          nodes.map(node => {
            const {left, right, top, bottom, height} = node.getBoundingClientRect();
            return {left, right, top, bottom, center: top + height / 2, text: node.textContent, nav: !!node.closest(".nav")};
          }));
        assert.ok(bounds.some(item => item.text?.includes("加入QQ群")) && bounds.some(item => item.text?.includes("GitHub")));
        // The navigation keeps the tools' row when it fits and takes its own row otherwise.
        const nav = bounds.filter(item => item.nav), tools = bounds.filter(item => !item.nav);
        for (const row of [nav, tools])
          assert.ok(row.every((item, i) => item.left >= (row[i - 1]?.right ?? 0) && item.right <= viewport.width &&
            Math.abs(item.center - row[0].center) < 2), JSON.stringify(bounds));
        const beside = nav.at(-1)!.right <= tools[0].left && Math.abs(nav[0].center - tools[0].center) < 2;
        const stacked = Math.max(...tools.map(item => item.bottom)) <= Math.min(...nav.map(item => item.top));
        assert.ok(beside || stacked, JSON.stringify(bounds));
      }
      const root = page.locator(".skill-capacity-page");
      if (name !== "narrow") {
        for (const {folder} of eras) {
          await page.locator("#capacity-era-" + folder).click();
          const dimensions = await page.locator(".skill-capacity-map image").evaluate(async element => {
            const image = new Image();
            image.src = element.getAttribute("href")!;
            await image.decode();
            return [image.naturalWidth, image.naturalHeight];
          });
          assert.deepEqual(dimensions, [folder === "edo" ? 800 : 1600, 1600]);
          if (folder === "sengoku" || (folder === "edo" && theme === "light")) {
            await page.screenshot({path: join(output, "skill-map-" + folder + "-" + theme + ".png")});
          }
        }
      }
      assert.equal(await page.locator("html").getAttribute("data-theme"), "light");
      await page.locator("#capacity-era-shimabara").click();
      await page.locator("#capacity-module-mission").click();
      await page.getByLabel("时代", {exact: true}).selectOption("shimabara");
      await page.getByRole("checkbox", {name: "仅显示未完成"}).uncheck();

      const mission = page.locator("#capacity-panel-mission");
      for (const [index, enemy] of encounterNames.entries()) {
        const row = mission.locator(".capacity-mission-row").filter({hasText: enemy});
        await row.getByText(encounterLocations[index], {exact: true}).waitFor();
        assert.equal(await row.locator(".capacity-reward-status").getAttribute("data-status"),
          ["claimed", "unclaimed", "unknown"][index]);
        if (index > 0) assert.ok((await row.innerText()).includes(index === 1 ? "未领取" : "领取状态未知"));
      }
      const geometry = await mission.locator(".capacity-mission-row").last().evaluate(row => {
        return {width: row.getBoundingClientRect().width, label: row.querySelector(".capacity-reward-label")!.getBoundingClientRect().top,
          rewards: row.querySelector(".capacity-reward-items")!.getBoundingClientRect().top,
          status: row.querySelector(".capacity-reward-status")!.getBoundingClientRect().top};
      });
      assert.ok(geometry.width <= 528);
      assert.equal(geometry.label, geometry.status);
      assert.equal(geometry.rewards > geometry.label, name === "narrow");
      const statuses = await mission.locator(".capacity-reward-status").evaluateAll(badges => {
        const canvas = document.createElement("canvas");
        const context = canvas.getContext("2d")!;
        return badges.map(badge => {
          const style = getComputedStyle(badge);
          const [fg, bg] = [style.color, style.backgroundColor].map(color => {
            context.clearRect(0, 0, 1, 1);
            context.fillStyle = color;
            context.fillRect(0, 0, 1, 1);
            const rgb = Array.from(context.getImageData(0, 0, 1, 1).data).slice(0, 3).map(value => {
              const channel = value / 255;
              return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
            });
            return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
          });
          return {status: badge.getAttribute("data-status"), contrast: (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05)};
        });
      });
      assert.ok(statuses.every(badge => badge.contrast >= 4.5), JSON.stringify(statuses));
      const listBounds = (await mission.locator(".capacity-reward-list").boundingBox())!;
      const lastRow = (await mission.locator(".capacity-mission-row").last().boundingBox())!;
      assert.ok(lastRow.y + lastRow.height <= listBounds.y + listBounds.height, "All encounter rows must fit in the screenshot");
      await root.screenshot({path: join(output, "mission-rewards-" + name + ".png")});
      evidence.push({name, theme, viewport, dpr: await page.evaluate(() => devicePixelRatio), geometry, statuses});

      assert.deepEqual(errors, []);
      if (name === "narrow") continue;
      await page.locator("#capacity-module-sudama").click();
      const sudama = page.locator("#capacity-panel-sudama");
      await sudama.getByText("江户与岛原区域魑魅的技能容量道具全周目共享限购 1 次", {exact: true}).waitFor();
      const headings = [
        "久远之隙 · 一周目", "久远之隙 · 二周目", "久远之隙 · 三周目",
        "江户 · 本乡汤岛", "江户 · 小石川", "江户 · 上野", "江户 · 神田",
        "岛原 (DLC2) · 岛原城下", "岛原 (DLC2) · 原城", "岛原 (DLC2) · 冲田缀", "岛原 (DLC2) · 德川军营 / 冲田缀",
      ];
      assert.deepEqual(await sudama.locator("h3").allTextContents(), headings);
      const bugBadge = sudama.locator('[data-shop-key="26154"] .capacity-bug-badge[data-status="bug"]');
      assert.equal(await bugBadge.count(), 1);
      assert.ok((await bugBadge.innerText()).includes("游戏数据缺陷（3.0.2.0 / 3.1.1.0 mask=0，当前版本商店不刷新）"));
      assert.doesNotMatch(await root.innerText(), excludedLabels);
      const playthrough = sudama.getByLabel("周目", {exact: true});
      await playthrough.selectOption("4");
      assert.deepEqual(await sudama.locator("h3").allTextContents(), [
        "岛原 (DLC2) · 岛原城下", "岛原 (DLC2) · 原城", "岛原 (DLC2) · 冲田缀", "岛原 (DLC2) · 德川军营 / 冲田缀",
      ]);
      await playthrough.selectOption("");
      await page.setViewportSize({width: viewport.width, height: 1180});
      await root.screenshot({path: join(output, "sudama-" + name + ".png")});
      await page.setViewportSize(viewport);

      await page.locator("#capacity-module-map").click();
      const tree = page.locator(".capacity-list-card");
      const trees = [];
      for (const [era, names] of [["heian", stageNames.slice(0, 2)], ["bakumatsu", stageNames.slice(2)]] as const) {
        await page.locator("#capacity-era-" + era).click();
        for (const stage of names) {
          const group = tree.locator(".capacity-region-toggle").filter({hasText: stage});
          await group.waitFor();
          await group.scrollIntoViewIfNeeded();
        }
        assert.doesNotMatch(await tree.innerText(), excludedLabels);
        trees.push((await tree.screenshot()).toString("base64"));
        const stage = tree.locator(".capacity-region-toggle").filter({hasText: names[0]});
        await stage.click();
        assert.equal(await tree.locator(".capacity-region-toggle").count(), 1);
        assert.equal(await page.locator("[data-capacity-pin]").count(), 1);
        await tree.getByRole("button", {name: "全部区域", exact: true}).click();
      }
      // Show two genuine tree captures side by side because the UI displays one era at a time.
      const comparison = await context.newPage();
      await comparison.setContent('<main style="display:inline-flex;gap:8px"></main>');
      await comparison.locator("main").evaluate((root, images) => {
        for (const png of images) {
          const image = document.createElement("img");
          image.src = "data:image/png;base64," + png;
          root.append(image);
        }
      }, trees);
      await comparison.locator("main img").evaluateAll(images => Promise.all(images.map(image => (image as HTMLImageElement).decode())));
      await comparison.locator("main").screenshot({path: join(output, "map-tree-" + name + ".png")});
      assert.deepEqual(errors, []);
    } finally {
      await context.close();
    }
  }
  return evidence;
}
