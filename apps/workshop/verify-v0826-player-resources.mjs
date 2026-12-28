/**
 * v0.8.26 (FB-20261225-001) offline Chromium browser acceptance suite for
 * decoupled Player Resources UI across zh-CN, en-US, and ja-JP at 1280x720 and narrow 820x850.
 * Uses production Workshop bundle and stateful synthetic bridge; zero live game or save writes.
 */
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { build } from "esbuild";
import { chromium } from "playwright";

const { values } = parseArgs({ options: { "out-dir": { type: "string" } } });
const out = resolve(
  values["out-dir"]
    || join(process.env.NIOH3_BUILD_ROOT || "D:/Nioh3_v080_deliverables", "deliverables/v0827-player-resources-ui"),
);
await mkdir(out, { recursive: true });

const compiled = await build({
  stdin: {
    contents: `
      import { markUnavailable } from './apps/tauri/pc30001-data';
      import { setUiLocale } from './apps/workshop/presentation';
      window.__setLocale = setUiLocale;
      require('./apps/workshop/main');
      const { runtimeObserver } = require('./apps/workshop/save-workspace');
      window.__holdObserver = () => {
        void runtimeObserver.start(() => new Promise(resolve => { window.__releaseObserver = () => resolve(null); }));
      };
      // A controlled host can switch a section before the previous read returns.
      // The normal toolbar intentionally disables navigation during a request.
      let resourceHost;
      window.__showResource = section => {
        resourceHost ??= require("react-dom/client").createRoot(document.body.appendChild(document.createElement("div")));
        const { PlayerResourcesEditor } = require("./apps/workshop/PlayerResourcesEditor");
        resourceHost.render(require("react").createElement(PlayerResourcesEditor, { section }));
      };
      markUnavailable('');
    `,
    resolveDir: process.cwd(),
    loader: "ts",
  },
  bundle: true,
  write: false,
  outdir: out,
  platform: "browser",
  format: "iife",
  minify: true,
  jsx: "transform",
  jsxFactory: "localizedElement",
  tsconfigRaw: { compilerOptions: { jsx: "react", jsxFactory: "localizedElement" } },
  inject: ["apps/workshop/presentation-jsx.ts"],
  external: ["game-reference.png"],
  loader: { ".woff2": "dataurl" },
  define: { "process.env.NODE_ENV": '"production"' },
});

const js = compiled.outputFiles.find(f => f.path.endsWith(".js")).text;
const css = compiled.outputFiles.find(f => f.path.endsWith(".css")).text;
const html =
  '<!doctype html><html><head><meta charset="UTF-8"><style>'
  + css
  + '</style></head><body><div id="root"></div><script>'
  + js.replaceAll("</script", "<\\/script")
  + "</script></body></html>";

function installFixture({ locale, scenario }) {
  localStorage.clear();
  localStorage.setItem("nioh3-ui-locale", locale);
  localStorage.setItem("nioh3-font-scale", "100");

  const SNAP = {
    top: "0".repeat(64),
    ingot: "1".repeat(64),
    fragments: "2".repeat(64),
    glory: "3".repeat(64),
    clans: "4".repeat(64),
  };

  const state = (window.__v0826 = {
    scenario,
    calls: [],
    edits: [],
    balances: { ingot: "5000000", fragments: "9876", glory: "123456" },
    receipts: {},
    reads: [],
    writes: 0,
    failures: {},
  });

  // Independent threshold vectors from the supported builds, including the 15,000 boundary.
  const thresholds = [0, 1000, 3000, 6000, 10000, 15000, 21000, 30000, 42500, 60000];
  const stored = { 3: 3000, 7: 15000 };
  function clan(clan_id, tenure = 0) {
    const total = stored[clan_id] + tenure;
    const rank = thresholds.findLastIndex(minimum => total >= minimum);
    return { clan_id, rank, stored: String(stored[clan_id]), tenure: String(tenure), editable: true, read_only_reason: null };
  }
  const empty = (operation_id, state) => ({
    operation_id, state, field: null, clan_id: 0, before: null, after: null, error: null,
  });
  function buildModules(requested) {
    const req = new Set(Array.isArray(requested) && requested.length ? requested : ["ingot", "fragments", "glory", "clans"]);
    const notReq = { status: "not_requested" };

    const healthyIngot = {
      status: "available",
      snapshot_id: SNAP.ingot,
      value: state.balances.ingot,
      max: "9999999999999",
      ingot_owned: true,
      ingot_ownership_state: "owned",
      ingot_ownership_reason: null,
    };
    const healthyFragments = {
      status: "available",
      snapshot_id: SNAP.fragments,
      value: state.balances.fragments,
      max: "999999999",
    };
    const healthyGlory = {
      status: "available",
      snapshot_id: SNAP.glory,
      value: state.balances.glory,
      max: "2000000000",
      editable: true,
      edit_block_reason: null,
    };
    const healthyClans = {
      status: "available",
      snapshot_id: SNAP.clans,
      current_clan_id: 7,
      current_clan_state: "synced",
      clock_reason: null,
      clans: [
        clan(7, 5000),
        clan(3),
      ],
    };

    let ingot = healthyIngot;
    let fragments = healthyFragments;
    let glory = healthyGlory;
    let clans = healthyClans;

    if (state.scenario === "missing_clan_record") {
      clans = {
        status: "available",
        snapshot_id: SNAP.clans,
        current_clan_id: 12,
        current_clan_state: "record_missing",
        clock_reason: null,
        clans: [
          clan(3),
          clan(7),
        ],
      };
    } else if (state.scenario === "clan_mirror_mismatch") {
      clans = {
        status: "unavailable",
        reason_code: "current_clan_mirror_mismatch",
      };
    } else if (state.scenario === "clock_unavailable") {
      clans = {
        status: "available",
        snapshot_id: SNAP.clans,
        current_clan_id: 7,
        current_clan_state: "tenure_clock_unavailable",
        clock_reason: "clock_pointer_invalid",
        clans: [
          { clan_id: 7, rank: null, stored: "15000", tenure: null, editable: false, read_only_reason: "tenure_clock_unavailable" },
          clan(3),
        ],
      };
    } else if (state.scenario === "glory_desync_ingot_unavailable") {
      ingot = {
        status: "unavailable",
        reason_code: "wrapper_mismatch",
      };
      glory = {
        status: "available",
        snapshot_id: SNAP.glory,
        value: state.balances.glory,
        max: "2000000000",
        editable: false,
        edit_block_reason: "mirror_mismatch",
      };
    }

    return {
      ingot: req.has("ingot") ? ingot : notReq,
      fragments: req.has("fragments") ? fragments : notReq,
      glory: req.has("glory") ? glory : notReq,
      clans: req.has("clans") ? clans : notReq,
    };
  }

  const canned = async () => ({});
  window.nioh = new Proxy({}, { get: () => canned });
  window.review = {
    update: async () => ({ phase: "current", canApply: true }),
    windowAction: canned,
    favorites: async () => [],
    log: canned,
    copyLog: canned,
    openLink: canned,
    copyText: canned,
    release: canned,
    retain: canned,
    preview: canned,
    auxiliary: canned,
    dataDirectory: canned,
    gameInstallation: async () => null,
    exportFeedback: canned,
  };
  window.preferences = {
    getLocale: async () => localStorage.getItem("nioh3-ui-locale") || locale,
    setLocale: canned,
  };
  window.support = { diagnostics: async () => ({ version: "0.8.26" }), exportDiagnostics: canned };

  const jobs = new Map();
  window.operations = {
    current: async () => ({ job: null, busy: false }),
    snapshot: async (_role, id) => structuredClone(jobs.get(id)),
    cancel: async (_role, id) => structuredClone(jobs.get(id)),
    execute: async (command) => {
      const { method, params = {} } = command;
      state.calls.push({ method, params: structuredClone(params) });
      if (state.failures[method]) {
        const error = state.failures[method];
        delete state.failures[method];
        throw Error(error);
      }
      switch (method) {
        case "save.discover":
          return { saves: [] };
        case "save.operations":
          return { operations: [] };
        case "runtime.compatibility":
          return { compatibility: { present: true, reference_match: true, warning: false, game_version: "3.1.1.0" } };
        case "runtime.menu_selection":
          return { menu_open: false };
        case "runtime.shura_jade_status":
          return { shura_jade_edit: { operation_id: null, state: "verified", before: null, after: null, error: null } };
        case "runtime.prestige_status":
          return { prestige_edit: { operation_id: null, state: "rejected", category_id: null, before: null, after: null, process_id: null, process_birth: null, error: null } };
        case "runtime.prestige_snapshot":
          return {
            prestige: {
              process_id: 4242,
              process_birth: "133800000000000000",
              owner_binding: "c".repeat(64),
              snapshot_id: "a".repeat(64),
              max_budget: 2000,
              experimental: true,
              categories: [50152, 19338, 41583, 29207, 60307, 1486, 18917, 50326, 41813].map(category_id => ({
                category_id, rank: 4, fame: 100, earned: 200, spent: 50, available: 150, editable: true,
              })),
            },
          };
        case "runtime.title_progress_status":
          if (state.holdTitle) await new Promise(resolve => { state.releaseTitle = resolve; });
          return { title_progress_edit: { state: "none", operation_id: null } };
        case "runtime.title_progress_snapshot":
          return {
            title_progress: {
              snapshot_id: "b".repeat(64),
              process_id: 4242,
              process_birth: "133800000000000000",
              owner_binding: "c".repeat(64),
              ranks: [{ level: 0, fame: 0, points: 0 }],
              titles: [],
            },
          };
        case "runtime.player_status": {
          const id = params.operation_id;
          const receipt = id ? state.receipts[id] ?? empty(id, "uncertain")
            : Object.values(state.receipts).find(r => r.state === "uncertain") ?? empty(null, "rejected");
          return { player_edit: structuredClone(receipt) };
        }
        case "runtime.player_recover": {
          const id = params.operation_id;
          const prior = state.receipts[id];
          const receipt = prior ? { ...prior, state: prior.state === "uncertain" && !state.gloryFault ? "not_applied" : prior.state }
            : empty(id, "not_applied");
          state.receipts[id] = receipt;
          return { player_edit: structuredClone(receipt) };
        }
        case "runtime.player_resources": {
          if (state.holdReads) {
            const fail = await new Promise(resolve => { state.releaseRead = resolve; });
            if (fail) throw Error("PLAYER_RESOURCE_PROCESS_ABSENT");
          }
          if (state.scenario === "character_unloaded") {
            throw new Error("PLAYER_RESOURCE_CHARACTER_UNLOADED: No character is loaded at 0x7ff700001234");
          }
          const modules = buildModules(params.modules);
          const first = params.modules?.length === 1 ? modules[params.modules[0]] : null;
          const snapshot_id = first?.status === "available" ? first.snapshot_id : SNAP.top;
          state.reads.push(structuredClone({ snapshot_id, modules }));
          return {
            player_resources: {
              process_id: 4242,
              process_birth: "133800000000000000",
              snapshot_id,
              experimental: true,
              ingot_owned: modules.ingot.status === "available" ? modules.ingot.ingot_owned : false,
              ingot_ownership_state: modules.ingot.status === "available" ? modules.ingot.ingot_ownership_state : "unavailable",
              ingot_ownership_reason: modules.ingot.status === "available" ? modules.ingot.ingot_ownership_reason : null,
              ingot: modules.ingot.status === "available" ? modules.ingot.value : "0",
              ingot_max: "9999999999999",
              fragments: modules.fragments.status === "available" ? modules.fragments.value : "0",
              fragments_max: "999999999",
              glory: modules.glory.status === "available" ? modules.glory.value : "0",
              glory_max: "2000000000",
              glory_editable: modules.glory.status === "available" ? modules.glory.editable : false,
              current_clan_id: modules.clans.status === "available" ? modules.clans.current_clan_id : 0,
              clans: modules.clans.status === "available"
                ? modules.clans.clans.filter(c => c.editable && c.rank !== null && c.tenure !== null).map(c => ({
                    clan_id: c.clan_id, rank: c.rank, stored: c.stored, tenure: c.tenure,
                  }))
                : [],
              modules,
            },
          };
        }
        case "runtime.player_edit": {
          state.edits.push(structuredClone(params));
          const { operation_id: id, field, clan_id, value } = params;
          const module = field === "clan_rank" ? "clans" : field;
          const scope = buildModules([module])[module];
          const row = scope.clans?.find(c => c.clan_id === clan_id);
          const before = row ? String(row.rank) : scope.value;
          if (state.receipts[id] || !params.confirmed || !before || value === before ||
              localStorage.getItem("nioh3-player-resource-operation-v1") !== id ||
              scope.snapshot_id !== params.snapshot_id || params.process_id !== 4242 ||
              params.process_birth !== "133800000000000000" ||
              (module === "clans" ? !row?.editable : clan_id !== 0 || scope.editable === false)) {
            throw Error("PLAYER_RESOURCE_REFUSED");
          }
          if (state.rejectEdit) {
            if (!state.legacyMissing) {
              state.receipts[id] = { ...empty(id, "not_applied"), error: state.rejectEdit };
              // Only the UUID lookup can supply the cause after losing the admission reply.
              throw Error("Synthetic admission response lost");
            }
            throw Error(state.rejectEdit);
          }
          const complete = receipt => {
            const job_id = "edit-" + state.edits.length;
            const job = { job_id, kind: method, state: "completed", sequence: 2, cancellable: false,
              error: null, progress: null, result: { player_edit: { ...receipt, ...state.patchReceipt } } };
            jobs.set(job_id, job);
            return job;
          };
          if (field === "glory" && state.gloryFault) {
            // Synthetic observations of a failed mirror patch or a short account write.
            state.gloryPatches = state.gloryFault === "failed-second"
              ? ["account-written", "mirror-failed"] : ["account-short"];
            if (state.gloryFault === "failed-second") state.balances.glory = value;
            state.writes++;
            const receipt = { operation_id: id, field, clan_id, before, after: value,
              state: "uncertain", error: "PLAYER_RESOURCE_REFUSED" };
            state.receipts[id] = receipt;
            return complete(receipt);
          }
          if (state.rejectAfterReceipt) {
            const receipt = { operation_id: id, field, clan_id, before, after: value,
              state: "rejected", error: "PLAYER_RESOURCE_OPEN_DENIED" };
            state.receipts[id] = receipt;
            return complete(receipt);
          }
          if (row) stored[clan_id] = Math.max(0, thresholds[Number(value)] - Number(row.tenure));
          else state.balances[field] = value;
          state.writes++;
          SNAP[module] = (100 + state.writes).toString(16).padStart(64, "0");
          SNAP.top = (200 + state.writes).toString(16).padStart(64, "0");
          const receipt = { operation_id: id, field, clan_id, before, after: value, error: null, state: "verified" };
          state.receipts[id] = receipt;
          if (state.loseReply) throw Error("PLAYER_RESOURCE_REFUSED: Synthetic lost reply");
          return complete(receipt);
        }
        default:
          return {};
      }
    },
  };
}

const report = {
  wave: "wave2b-v0826-player-resources",
  boundary: "Headless Chromium, production Workshop bundle, synthetic PC 3.1.1.0 bridge; zero live game or save writes",
  checks: [],
  screenshots: [],
  errors: [],
  passed: false,
};

function record(name, details = null) {
  report.checks.push({ name, pass: true, details });
}

const browser = await chromium.launch({ headless: true });

async function openPlayerEditor(locale, scenario, viewport = { width: 1280, height: 720 }) {
  const page = await browser.newPage({ viewport, deviceScaleFactor: 1 });
  page.setDefaultTimeout(7000);
  page.on("pageerror", e => report.errors.push(`${locale}/${scenario}: pageerror: ${e.message}`));
  page.on("console", m => { if (m.type() === "error") report.errors.push(`${locale}/${scenario}: console: ${m.text()}`); });
  await page.route("http://127.0.0.1:1/**", route => route.fulfill({ contentType: "text/html; charset=utf-8", body: html }));
  await page.addInitScript(installFixture, { locale, scenario });
  await page.goto("http://127.0.0.1:1/");
  await page.locator(".shell").waitFor();
  await page.locator("nav.nav > button").nth(5).click();
  await page.locator("#player-ingot-tab").waitFor();
  return page;
}

async function assertCleanLayout(page, locale, tag) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  assert.ok(overflow <= 1, `${tag} (${locale}) horizontal overflow: ${overflow}px`);
  if (locale === "en-US") {
    const text = await page.locator(".player-resources").innerText();
    assert.doesNotMatch(text, /[\u4e00-\u9fff]/, `${tag} (en-US) has untranslated CJK: ${text}`);
  }
}

async function shot(page, name) {
  const filePath = join(out, name + ".png");
  await page.screenshot({ path: filePath, animations: "disabled" });
  report.screenshots.push(filePath);
  return filePath;
}

try {
  const locales = ["zh-CN", "en-US", "ja-JP"];

  // Scenario 1: Normal character — scoped module requests & module-scoped snapshot_id on edit
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "normal");
    await page.locator("#player-ingot-tab").click();
    await page.locator('[data-resource-field="ingot"][data-module-status="available"]').waitFor();
    await assertCleanLayout(page, locale, "normal-ingot");

    await page.locator("#player-glory-tab").click();
    await page.locator('[data-resource-field="glory"][data-module-status="available"]').waitFor();
    await page.locator('[data-resource-field="clan_rank"][data-module-status="available"]').waitFor();
    await assertCleanLayout(page, locale, "normal-glory");

    // Submit a glory edit and verify module-scoped snapshot_id ("3".repeat(64))
    const gloryInput = page.locator('[data-resource-field="glory"] input');
    await gloryInput.fill("200000");
    await page.locator('[data-resource-field="glory"] button').click();
    assert.match(await page.locator(".player-review").innerText(), /123456\s*→\s*200000/);
    await page.locator(".player-review button.primary").click();
    await page.waitForFunction(() => window.__v0826.edits.length === 1);
    const edit = await page.evaluate(() => window.__v0826.edits[0]);
    await page.locator('[data-resource-field="glory"] dd').filter({ hasText: /^200000$/ }).waitFor();
    assert.equal(await gloryInput.inputValue(), "200000");
    const settled = await page.evaluate(() => {
      const { receipts, reads, writes, edits } = window.__v0826;
      return { receipt: receipts[edits[0].operation_id], reads, writes, attempts: edits.length };
    });
    assert.equal(settled.attempts, 1);
    assert.equal(settled.writes, 1);
    assert.deepEqual(settled.receipt, { operation_id: edit.operation_id, field: "glory", clan_id: 0,
      before: "123456", after: "200000", state: "verified", error: null });
    assert.equal(settled.reads[0].snapshot_id, settled.reads[0].modules.ingot.snapshot_id);
    assert.notEqual(settled.reads.at(-1).modules.glory.snapshot_id, edit.snapshot_id);
    assert.equal(settled.reads.at(-1).modules.clans.clans[0].rank, 5);
    assert.equal(await page.locator('[data-resource-field="clan_rank"] select').last().inputValue(), "5");
    assert.equal(edit.field, "glory");
    assert.equal(edit.snapshot_id, "3".repeat(64), "Expected glory module snapshot_id");

    await page.locator("#player-fragments-tab").click();
    await page.locator('[data-resource-field="fragments"][data-module-status="available"]').waitFor();
    await assertCleanLayout(page, locale, "normal-fragments");

    const resourceCalls = await page.evaluate(() =>
      window.__v0826.calls.filter(c => c.method === "runtime.player_resources").map(c => c.params.modules),
    );
    assert.deepEqual(resourceCalls[0], ["ingot"]);
    assert.deepEqual(resourceCalls[1], ["glory", "clans"]);
    assert.deepEqual(resourceCalls, [["ingot"], ["glory", "clans"], ["glory", "clans"], ["fragments"]]);
    if (locale === "zh-CN") await shot(page, "s1-normal-fragments-zh-CN");
    record(`S1-${locale}: scoped module reads + module-scoped snapshot_id edit`);
    await page.close();
  }

  // Scenario 2: Missing current_clan record (with other clans) — 3 locales + narrow 820x850
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "missing_clan_record");
    await page.locator("#player-glory-tab").click();
    const missingNotice = page.locator('[data-clan-state="record_missing"]');
    await missingNotice.waitFor();
    assert.equal(await page.locator('[data-resource-field="glory"] input').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="clan_rank"] button').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="clan_rank"] select').first().inputValue(), "3");
    await assertCleanLayout(page, locale, "missing-clan-record");
    await shot(page, `s2-missing-clan-record-${locale}-1280x720`);

    await page.setViewportSize({ width: 820, height: 850 });
    await page.waitForTimeout(40);
    await assertCleanLayout(page, locale, "missing-clan-record-narrow");
    if (locale === "en-US") await shot(page, "s2-missing-clan-record-en-US-820x850");
    record(`S2-${locale}: missing current_clan record shows non-blocking Rank-0 notice and keeps Glory & other clans editable`);
    await page.close();
  }

  // Scenario 3: Account/player clan mirror mismatch — 3 locales + narrow 820x850
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "clan_mirror_mismatch");
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-resource-field="glory"][data-module-status="available"]').waitFor();
    const clanCard = page.locator('[data-resource-field="clan_rank"][data-module-status="unavailable"][data-module-reason="current_clan_mirror_mismatch"]');
    await clanCard.waitFor();
    assert.equal(await page.locator('[data-resource-field="glory"] input').isDisabled(), false);
    assert.equal(await page.locator('[data-resource-field="glory"] button').isDisabled(), false);
    assert.equal(await clanCard.locator("button").isDisabled(), true);
    const clanNote = await clanCard.locator('[role="status"]').innerText();
    assert.doesNotMatch(clanNote, /current_clan_mirror_mismatch|0x[0-9a-f]+/i);
    await assertCleanLayout(page, locale, "clan-mirror-mismatch");
    await shot(page, `s3-clan-mirror-mismatch-${locale}-1280x720`);

    await page.setViewportSize({ width: 820, height: 850 });
    await page.waitForTimeout(40);
    await assertCleanLayout(page, locale, "clan-mirror-mismatch-narrow");
    if (locale === "ja-JP") await shot(page, "s3-clan-mirror-mismatch-ja-JP-820x850");
    record(`S3-${locale}: clan mirror mismatch keeps Glory editable while isolating Clans card`);
    await page.close();
  }

  // Scenario 4: Clock unavailable — current clan disabled, non-current clan editable
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "clock_unavailable");
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-clan-state="tenure_clock_unavailable"][data-clock-reason="clock_pointer_invalid"]').waitFor();
    assert.equal(await page.locator('[data-resource-field="glory"] button').isDisabled(), false);
    // Current clan (7) is selected initially and disabled
    assert.equal(await page.locator('[data-resource-field="clan_rank"] select').first().inputValue(), "7");
    assert.equal(await page.locator('[data-resource-field="clan_rank"] button').isDisabled(), true);
    // Switch to non-current clan (3) -> becomes editable!
    await page.locator('[data-resource-field="clan_rank"] select').first().selectOption("3");
    assert.equal(await page.locator('[data-resource-field="clan_rank"] button').isDisabled(), false);
    await assertCleanLayout(page, locale, "clock-unavailable");
    if (locale === "zh-CN") await shot(page, "s4-clock-unavailable-zh-CN-1280x720");
    record(`S4-${locale}: clock unavailable disables current clan only while keeping non-current clan and Glory editable`);
    await page.close();
  }

  // Scenario 5: Glory desync + Ingot unavailable — Clan & Fragments stay editable
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "glory_desync_ingot_unavailable");
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-glory-block-reason="mirror_mismatch"]').waitFor();
    assert.equal(await page.locator('[data-resource-field="glory"] button').isDisabled(), true);
    assert.equal(await page.locator('[data-resource-field="clan_rank"] button').isDisabled(), false);
    await assertCleanLayout(page, locale, "glory-desync");

    await page.locator("#player-ingot-tab").click();
    await page.locator('[data-resource-field="ingot"][data-module-status="unavailable"][data-module-reason="wrapper_mismatch"]').waitFor();
    assert.equal(await page.locator('[data-resource-field="ingot"] button').isDisabled(), true);
    await assertCleanLayout(page, locale, "ingot-unavailable");
    if (locale === "en-US") await shot(page, "s5-ingot-unavailable-en-US-1280x720");

    await page.locator("#player-fragments-tab").click();
    await page.locator('[data-resource-field="fragments"][data-module-status="available"]').waitFor();
    assert.equal(await page.locator('[data-resource-field="fragments"] button').isDisabled(), false);
    await assertCleanLayout(page, locale, "fragments-healthy");
    record(`S5-${locale}: Glory desync and Ingot unavailable leave Clans and Fragments editable`);
    await page.close();
  }

  // Scenario 6: Top-level character unloaded — localized guidance, zero raw code/pointer leak
  for (const locale of locales) {
    const page = await openPlayerEditor(locale, "character_unloaded");
    await page.locator("#player-glory-tab").click();
    const notices = page.locator(".player-resources .notice");
    await page.waitForFunction(() => {
      const texts = [...document.querySelectorAll(".player-resources .notice")].map(el => el.textContent || "");
      return texts.some(t => t.includes("已载入角色") || t.includes("No character is loaded") || t.includes("まだキャラクターが読み込まれていません"));
    });
    const allText = await page.locator(".player-resources").innerText();
    assert.doesNotMatch(allText, /PLAYER_RESOURCE_CHARACTER_UNLOADED|0x7ff700001234/);
    await assertCleanLayout(page, locale, "character-unloaded");
    if (locale === "ja-JP") await shot(page, "s6-character-unloaded-ja-JP-1280x720");
    assert.equal(await notices.count() >= 2, true);
    record(`S6-${locale}: top-level character unloaded shows clean localized guidance with zero raw code or pointer leak`);
    await page.close();
  }

  const operationKey = "nioh3-player-resource-operation-v1";
  const toolbar = ".player-resources .character-toolbar button";
  const reviewIngot = async page => {
    await page.locator('[data-resource-field="ingot"] input').fill("5000001");
    await page.locator('[data-resource-field="ingot"] button').click();
    await page.locator(".player-review").waitFor();
  };
  const confirm = async page => page.locator(".player-review button.primary").click();
  const counts = async page => page.evaluate(() => [window.__v0826.edits.length, window.__v0826.writes]);
  const retained = async page => page.evaluate(key => localStorage.getItem(key), operationKey);
  const start = async () => {
    const page = await openPlayerEditor("zh-CN", "normal");
    await page.waitForFunction(() => window.__v0826.calls.some(c => c.method === "runtime.prestige_snapshot"));
    await page.locator("#player-ingot-tab:enabled").waitFor();
    return page;
  };

  for (const [locale, identity, verification] of [
    ["zh-CN","运行中的程序与已验证","称号恩惠的数据结构校验失败"],
    ["en-US","running executable differs","could not verify the title prestige data layout"],
    ["ja-JP","検証済みファイルと異なります","称号の恩恵のデータ構造"],
  ]) {
    const page = await openPlayerEditor(locale,"normal");
    await page.locator(".prestige-toolbar button:enabled").waitFor();
    const refuse = async (method, code, phase, matched) => {
      await page.evaluate(({method, message}) => { window.__v0826.failures[method] = message; },
        { method, message: `${code}: origin=runtime phase=${phase} game_version=3.1.1.0 reference_match=${matched}` });
    };
    for (const [phase, matched, expected] of [["binary_identity",false,identity],["verify",true,verification]]) {
      await refuse("runtime.prestige_snapshot", "PRESTIGE_UNSUPPORTED", phase, matched);
      await page.locator(".prestige-toolbar button").click();
      await page.locator(".prestige-editor .notice").filter({hasText:expected}).waitFor();
    }
    await refuse("runtime.player_resources","PLAYER_RESOURCE_UNSUPPORTED","binary_identity",false);
    await page.locator("#player-ingot-tab").click();
    await page.locator(".player-read-result").filter({hasText:identity}).waitFor();
    await page.locator(toolbar).click();
    await page.locator('[data-resource-field="ingot"]').waitFor();
    assert.equal(await page.locator(".player-read-result").count(), 0);
    assert.deepEqual(await counts(page), [0,0]);
    record(locale + " separates running identity from structure and retries an independent read");
    await page.close();
  }

  for (const method of ["runtime.player_status", "runtime.prestige_status"]) {
    const page = await start();
    await page.evaluate(m => { window.__v0826.failures[m] = "PLAYER_RESOURCE_PROCESS_ABSENT"; }, method);
    await page.locator("#player-ingot-tab").click();
    await page.locator('[data-discovery="failed"]').waitFor();
    assert.equal(await page.locator(".player-resource-card").count(), 0);
    await page.locator(toolbar).click();
    await page.locator('[data-resource-field="ingot"]').waitFor();
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-resource-field="glory"]').waitFor();
    assert.equal(await page.locator(".player-read-result").count(), 0);
    assert.deepEqual(await counts(page), [0, 0]);
    record("Bootstrap retries " + method + " and restores section reads");
    await page.close();
  }

  {
    const page = await start();
    await page.locator("#player-ingot-tab").click();
    await reviewIngot(page);
    const failRead = () => page.evaluate(() => {
      window.__v0826.failures["runtime.player_resources"] = "PLAYER_RESOURCE_PROCESS_ABSENT";
    });
    await failRead();
    await page.locator(toolbar).click();
    await page.locator(".player-read-result").waitFor();
    assert.equal(await page.locator(".player-review, .player-resource-card").count(), 0);
    await page.locator(toolbar).click();
    await reviewIngot(page);
    assert.equal(await page.locator(".player-read-result").count(), 0);
    await failRead();
    await confirm(page);
    await page.locator(".player-read-result").waitFor();
    assert.match(await page.locator(".player-write-result").innerText(), /已写入，并已核对/);
    assert.equal(await retained(page), null);
    await page.locator(toolbar).click();
    await page.locator('[data-resource-field="ingot"] dd').filter({ hasText: /^5000001$/ }).waitFor();
    assert.deepEqual(await counts(page), [1, 1]);
    record("Failed reload invalidates review, verified write survives its failed refresh");
    await page.close();
  }

  for (const fail of [false, true]) {
    const page = await start();
    await page.evaluate(() => { window.__v0826.holdReads = true; window.__showResource("ingot"); });
    await page.waitForFunction(() => !!window.__v0826.releaseRead);
    await page.evaluate(() => window.__showResource("glory"));
    await page.locator('[data-resource-section="glory"]').waitFor();
    await page.evaluate(fail => {
      window.__v0826.releaseRead(fail);
      window.__v0826.releaseRead = null;
    }, fail);
    await page.waitForFunction(() => !!window.__v0826.releaseRead);
    assert.equal(await page.locator(".player-read-result, .player-resource-card").count(), 0);
    await page.evaluate(() => window.__v0826.releaseRead(false));
    await page.locator('[data-resource-field="glory"] button:enabled').waitFor();
    assert.deepEqual(await page.evaluate(() => window.__v0826.calls.filter(c =>
      c.method === "runtime.player_resources").map(c => c.params.modules)), [["ingot"], ["glory", "clans"]]);
    assert.equal(await page.locator('.player-read-result, [data-resource-field="ingot"]').count(), 0);
    assert.deepEqual(await counts(page), [0, 0]);
    record("Superseded " + (fail ? "failure" : "success") + " cannot populate the new section");
    await page.close();
  }

  const pendingCopy = {
    "zh-CN": "操作结果尚未确认，请先核对上次操作，不要重复写入。",
    "en-US": "The result is uncertain. Check the previous operation before another write.",
    "ja-JP": "結果を確認できていません。再度書き込む前に前回の操作を確認してください。",
  };
  for (const locale of locales) {
    for (const fault of ["failed-second", "short-first", "lost"]) {
      const page = await openPlayerEditor(locale, "normal");
      await page.locator("#player-glory-tab").click();
      const card = page.locator('[data-resource-field="glory"]');
      await card.locator("input").fill("200000");
      await card.locator("button").click();
      await page.evaluate(fault => {
        if (fault === "lost") window.__v0826.loseReply = true;
        else window.__v0826.gloryFault = fault;
      }, fault);
      await confirm(page);
      const pending = page.locator(".player-recovery");
      await pending.locator("button:enabled").first().waitFor();
      const id = await retained(page);
      assert.ok(id);
      assert.equal(id, await page.evaluate(() => window.__v0826.edits[0].operation_id));
      const assertPending = async () => {
        assert.equal(await pending.locator("[role=status]").innerText(), pendingCopy[locale]);
        assert.equal(await page.locator(".player-write-result").count(), 0);
        assert.doesNotMatch(await page.locator(".player-resources").innerText(),
          /PLAYER_RESOURCE_|本次未执行新的写入|本次没有写入|No (?:new )?write was performed|新たな書込は行っていません|書き込みは行われていません/);
        assert.equal(await retained(page), id);
        assert.deepEqual(await counts(page), [1, 1]);
      };
      await assertPending();
      await assertCleanLayout(page, locale, fault);
      await pending.locator("button").first().click();
      if (fault === "lost") {
        await page.locator('[data-discovery="ready"] [data-resource-field="glory"]').waitFor();
        assert.equal(await retained(page), null);
      } else {
        await pending.locator("button:enabled").first().waitFor();
        await assertPending();
        await pending.locator("button").last().click();
        await pending.locator("button:enabled").first().waitFor();
        await assertPending();
        assert.deepEqual(await page.evaluate(() => window.__v0826.gloryPatches),
          fault === "failed-second" ? ["account-written", "mirror-failed"] : ["account-short"]);
      }
      assert.deepEqual(await counts(page), [1, 1]);
      record(`${locale} Glory ${fault} keeps the UUID and neutral copy until settled, without replay`);
      await page.close();
    }
  }

  const admission = {
    PLAYER_RESOURCE_SNAPSHOT_STALE: /角色状态已变化/,
    PLAYER_RESOURCE_VALUE_OUT_OF_RANGE: /超过游戏支持的上限/,
    PLAYER_RESOURCE_OPEN_DENIED: /系统拒绝访问游戏进程/,
    PLAYER_RESOURCE_PROCESS_ABSENT: /未检测到正在运行/,
    PLAYER_RESOURCE_LAYOUT_UNAVAILABLE: /人物数据布局未能通过校验/,
    PLAYER_RESOURCE_REFUSED: /本次未执行新的写入/,
  };
  for (const mode of ["lost", "mismatch", "empty-edit", "legacy-missing", ...Object.keys(admission)]) {
    const preflight = Object.hasOwn(admission, mode) || mode === "legacy-missing";
    const page = await start();
    await page.locator("#player-ingot-tab").click();
    await reviewIngot(page);
    await page.evaluate(mode => {
      const state = window.__v0826;
      if (mode === "lost") state.loseReply = true;
      if (mode === "mismatch") state.patchReceipt = { after: "123" };
      if (mode === "empty-edit") state.patchReceipt = { state: "not_applied", field: null, clan_id: 0,
        before: null, after: null, error: null };
      if (mode.startsWith("PLAYER_RESOURCE_")) state.rejectEdit = mode;
      if (mode === "legacy-missing") {
        state.legacyMissing = true;
        state.rejectEdit = "PLAYER_RESOURCE_OPEN_DENIED";
      }
    }, mode);
    await confirm(page);
    await page.locator(".player-recovery button:enabled").first().waitFor();
    const id = await retained(page);
    assert.ok(id);
    assert.equal(await page.locator(".player-write-result").count(), 0);
    await page.locator(".player-recovery button").first().click();
    if (mode === "legacy-missing") {
      await page.locator(".player-recovery").filter({ hasText: "尚未找到操作记录" }).waitFor();
      assert.equal(await page.locator(".player-write-result").count(), 0);
      assert.equal(await retained(page), id);
      await page.locator(".player-recovery button").last().click();
    }
    await page.locator('[data-discovery="ready"] [data-resource-field="ingot"]').waitFor();
    assert.equal(await retained(page), null);
    assert.deepEqual(await counts(page), [1, preflight ? 0 : 1]);
    const result = await page.evaluate(id => window.__v0826.receipts[id], id);
    assert.equal(result.state, preflight ? "not_applied" : "verified");
    if (preflight) {
      const expected = mode === "legacy-missing" ? admission.PLAYER_RESOURCE_OPEN_DENIED : admission[mode];
      assert.match(await page.locator(".player-write-result").innerText(), expected);
      assert.equal(result.error, mode === "legacy-missing" ? null : mode);
    }
    assert.equal(result.operation_id, id);
    record(mode + " keeps the original ID until an authoritative result, with no retry");
    await page.close();
  }

  {
    const page = await start();
    await page.locator("#player-ingot-tab").click();
    await reviewIngot(page);
    await page.evaluate(() => { window.__v0826.rejectAfterReceipt = true; });
    await confirm(page);
    await page.locator(".player-write-result").filter({ hasText: admission.PLAYER_RESOURCE_OPEN_DENIED }).waitFor();
    await page.locator('[data-resource-field="ingot"] button:enabled').waitFor();
    assert.equal(await retained(page), null);
    assert.deepEqual(await counts(page), [1, 0]);
    record("Matched durable rejection clears only its own UUID and preserves the actionable cause");
    await page.close();
  }

  {
    const page = await start();
    const [first, second] = await page.evaluate(key => {
      const first = crypto.randomUUID(), second = crypto.randomUUID();
      localStorage.setItem(key, first);
      window.__v0826.receipts[first] = { operation_id: first, state: "not_applied", field: null,
        clan_id: 0, before: null, after: null, error: null };
      window.__v0826.receipts[second] = { operation_id: second, state: "uncertain", field: "glory",
        clan_id: 0, before: "123456", after: "200000", error: null };
      return [first, second];
    }, operationKey);
    await page.locator("#player-ingot-tab").click();
    await page.locator(".player-recovery button:enabled").first().waitFor();
    assert.equal(await retained(page), second);
    assert.deepEqual(await page.evaluate(() => window.__v0826.calls.filter(c =>
      c.method === "runtime.player_status").slice(-2).map(c => c.params)), [{ operation_id: first }, {}]);
    assert.equal(await page.locator(".player-resource-card").count(), 0);
    await page.locator(".player-recovery button").last().click();
    await page.locator('[data-resource-field="ingot"]').waitFor();
    assert.equal(await retained(page), null);
    assert.deepEqual(await counts(page), [0, 0]);
    record("Terminal retained X discovers uncertain Y before reading any resource");
    await page.close();
  }

  {
    const page = await start();
    await page.locator("#player-glory-tab").click();
    await page.locator('[data-resource-field="glory"] button:enabled').waitFor();
    await page.evaluate(() => { window.__v0826.holdTitle = true; });
    await page.locator("#player-ingot-tab").click();
    await page.locator('[data-resource-field="ingot"] button:disabled').waitFor();
    await page.waitForFunction(() => !!window.__v0826.releaseTitle);
    await page.evaluate(() => { window.__v0826.holdTitle = false; window.__v0826.releaseTitle(); });
    await reviewIngot(page);
    await page.evaluate(() => window.__holdObserver());
    await confirm(page);
    await page.evaluate(() => {
      const key = "nioh3-title-progress-operation-v1";
      localStorage.setItem(key, crypto.randomUUID());
      window.dispatchEvent(new StorageEvent("storage", { key }));
    });
    await page.locator(".player-editor > p[role=status]").waitFor();
    await page.evaluate(() => window.__releaseObserver());
    await page.locator(".player-write-result").filter({ hasText: "本次没有写入" }).waitFor();
    assert.equal(await retained(page), null);
    assert.deepEqual(await counts(page), [0, 0]);
    record("New section waits for its own title check, lost clearance cancels queued dispatch");
    await page.close();
  }

  assert.deepEqual(report.errors, [], `Console/page errors: ${report.errors.join("; ")}`);
  report.passed = true;
} finally {
  await browser.close();
  await writeFile(join(out, "verify-v0826-player-resources-report.json"), JSON.stringify(report, null, 2) + "\n", "utf8");
}

console.log(JSON.stringify({
  passed: report.passed,
  checks: report.checks.length,
  screenshots: report.screenshots.length,
  errors: report.errors.length,
}));
