// Scripted browser verification for Player Editor & read-only PC 3.00.02 title progress.
// Runs without an installed game, native host, or save file.
import assert from "node:assert/strict";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";

const outDirArgIndex = process.argv.indexOf("--out-dir");
const outputDir =
  outDirArgIndex >= 0 && process.argv[outDirArgIndex + 1]
    ? process.argv[outDirArgIndex + 1]
    : process.env.NIOH3_UI_OUTPUT ||
      "D:\\Nioh3_v080_deliverables\\deliverables\\v0820-feedback-triage\\v4-evidence\\prestige";

const legacyCatalog = JSON.parse(
  await readFile("crates/nioh3-runtime/src/title_progress_catalog.json", "utf8"),
);
const v3Catalog = JSON.parse(
  await readFile("crates/nioh3-runtime/src/title_progress_30002.json", "utf8"),
);
const titleLocales = JSON.parse(
  await readFile("apps/workshop/title-progress-locales.json", "utf8"),
);

const CATEGORIES = [50152, 19338, 41583, 29207, 60307, 1486, 18917, 50326, 41813];
const FEATURED = {
  50326: [17846, 27644],
  41813: [45733, 52874, 4067, 18914, 8443],
};

const allDefs = [...legacyCatalog.titles, ...v3Catalog.titles];
const allRanks = [...legacyCatalog.ranks, ...v3Catalog.ranks];
assert.equal(allDefs.length, 477);
assert.equal(allRanks.length, 26);

// Construct deterministic snapshot exercising every edge state:
// - ordinary u64::MAX raw count
// - event met (1), unmet (0), unknown (null, availability=unknown)
// - defeat raw > 999,999,999 (1,500,000,000) and absent (null, availability=absent)
// - explicit acquisition: acquired, unacquired, absent, unknown (independent of count >= threshold!)
let ordSeen = 0, evSeen = 0, defSeen = 0;
const syntheticTitles = allDefs.map((def, idx) => {
  let count = "0";
  let availability = "present";
  if (def.kind === 0) {
    count = ordSeen === 0 ? "18446744073709551615" : String(Math.min(def.threshold, idx * 3 + 1));
    ordSeen++;
  } else if (def.kind === 1) {
    if (evSeen === 0) { count = "1"; availability = "present"; }
    else if (evSeen === 1) { count = "0"; availability = "present"; }
    else { count = null; availability = "unknown"; }
    evSeen++;
  } else {
    if (defSeen === 0) { count = "1500000000"; availability = "present"; }
    else if (defSeen === 1) { count = null; availability = "absent"; }
    else { count = "12"; availability = "present"; }
    defSeen++;
  }
  const acquisition =
    idx % 4 === 0 ? "acquired"
      : idx % 4 === 1 ? "unacquired"
        : idx % 4 === 2 ? "absent"
          : "unknown";
  return {
    id: def.id,
    category_id: def.category_id,
    kind: def.kind,
    key: def.key,
    count,
    availability,
    threshold: def.threshold,
    fame: def.fame,
    acquisition,
    editable: false,
  };
});

const syntheticPrestige = {
  prestige: {
    process_id: 4242,
    process_birth: "133700000000000000",
    owner_binding: "c".repeat(64),
    snapshot_id: "a".repeat(64),
    max_budget: 2000,
    experimental: true,
    categories: CATEGORIES.map((id, i) => ({
      category_id: id,
      rank: Math.min(25, 10 + i),
      fame: Math.min(1250, (10 + i) * 50),
      earned: 600,
      spent: 100,
      available: 500,
      editable: true,
    })),
  },
};

const syntheticTitleProgress = {
  title_progress: {
    snapshot_id: "b".repeat(64),
    process_id: 4242,
    process_birth: "133700000000000000",
    owner_binding: "c".repeat(64),
    ranks: allRanks,
    titles: syntheticTitles,
  },
};

const bundle = await build({
  entryPoints: ["apps/workshop/verify-prestige-fixture.tsx"],
  bundle: true,
  write: false,
  outdir: outputDir,
  format: "esm",
  platform: "browser",
  jsx: "automatic",
  define: { "process.env.NODE_ENV": '"production"' },
  loader: { ".woff2": "dataurl", ".png": "dataurl", ".svg": "dataurl", ".json": "json" },
});
const js = bundle.outputFiles.find((f) => f.path.endsWith(".js")).text;
const css = bundle.outputFiles.find((f) => f.path.endsWith(".css"))?.text ?? "";

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch({ headless: true });
const errors = [];
const checks = [];

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });

  await page.addInitScript(
    ({ prestige, titleProgress }) => {
      window.__calls = [];
      window.__titleFail = false;
      window.nioh = {};
      window.review = {};
      window.operations = {
        async execute(req) {
          window.__calls.push(req);
          if (req.method === "runtime.player_status") {
            return { player_edit: { operation_id: null, state: "verified", field: null, clan_id: 0, before: null, after: null, error: null } };
          }
          if (req.method === "runtime.prestige_status") {
            return { prestige_edit: { operation_id: null, state: "verified", category_id: null, before: null, after: null, process_id: null, process_birth: null, error: null } };
          }
          if (req.method === "runtime.prestige_snapshot") return prestige;
          if (req.method === "runtime.title_progress_snapshot") {
            if (window.__titleFail) throw new Error("TITLE_PROGRESS_UNAVAILABLE: synthetic failure");
            return window.switched ? { title_progress: { ...titleProgress.title_progress, owner_binding: "b".repeat(64) } } : titleProgress;
          }
          if (req.method === "runtime.player_resources") {
            return { player_resources: { process_id: 4242, process_birth: "133700000000000000", snapshot_id: "d".repeat(64), experimental: true, ingot_owned: true, ingot: "1000", ingot_max: "9999999999999", fragments: "10", fragments_max: "999999999", glory: "5000", glory_max: "2000000000", glory_editable: true, current_clan_id: 1, clans: [] } };
          }
          if (req.method === "runtime.shura_jade_status") {
            return { shura_jade_edit: { operation_id: null, state: "verified", before: null, after: null, error: null } };
          }
          if (req.method === "runtime.shura_jade_snapshot") {
            return { process_id: 4242, process_birth: "133700000000000000", snapshot_id: "e".repeat(64), shura_jade: { owned: true, quantity: 3, count_a: 3, unlocked: false, count_b: 0, stat: "3" } };
          }
          if (req.method === "save.discover") return { saves: [] };
          throw new Error(`Unexpected IPC call: ${req.method}`);
        },
        snapshot: async () => ({}),
        cancel: async () => ({}),
        current: async () => ({ job: null, busy: false }),
      };
    },
    { prestige: syntheticPrestige, titleProgress: syntheticTitleProgress },
  );

  const html = `<!doctype html><html lang="zh-CN" data-theme="light"><head><meta charset="utf-8"><style>${css}</style></head><body><div id="root"></div></body></html>`;
  await page.route("http://127.0.0.1:1/**", (route) =>
    route.fulfill({ contentType: "text/html; charset=utf-8", body: html }),
  );
  await page.goto("http://127.0.0.1:1/");
  await page.addScriptTag({ content: js, type: "module" });
  await page.waitForSelector('[data-testid="title-progress-panel"] [data-title-id]');

  // 1. Verify ALL 477 localized titles across all 3 locales and ALL 9 categories + every page!
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    await page.evaluate((loc) => window.setLocale(loc), locale);
    await page.getByText(({ "zh-CN": "称号进度仅供查看", "en-US": "Title progress is read-only", "ja-JP": "称号の進捗は閲覧専用" })[locale]).first().waitFor();
    await page.getByText(({ "zh-CN": "查看称号进度，修改恩惠点数", "en-US": "Inspect title progress and edit", "ja-JP": "称号進捗の確認と" })[locale]).first().waitFor();
    await page.waitForTimeout(50);

    // Verify exact 9 category button order
    const catIds = await page.$$eval("[data-title-category]", (els) =>
      els.map((el) => Number(el.getAttribute("data-title-category"))),
    );
    assert.deepEqual(catIds, CATEGORIES, `${locale} category order mismatch`);

    const seenIds = [];
    for (const catId of CATEGORIES) {
      await page.click(`[data-title-category="${catId}"]`);
      const expected = syntheticTitles.filter((t) => t.category_id === catId);
      const featured = FEATURED[catId] ?? [];
      const expectedOrder = [
        ...featured.flatMap((id) => expected.filter((t) => t.id === id)),
        ...expected.filter((t) => !featured.includes(t.id)),
      ];
      const expectedPages = Math.ceil(expectedOrder.length / 6);
      const catSeen = [];

      for (let p = 0; p < expectedPages; p++) {
        const rows = await page.$$eval("[data-title-id]", (els) =>
          els.map((el) => ({
            id: Number(el.getAttribute("data-title-id")),
            name: el.querySelector(".prestige-title-info strong")?.textContent ?? "",
            condition: el.querySelector(".prestige-title-info p")?.textContent ?? "",
            progressText: el.querySelector(".prestige-progress span")?.textContent ?? "",
            hasButton: el.querySelectorAll("button").length > 0,
            progressValue: Number(el.querySelector("progress")?.getAttribute("value")),
            progressMax: Number(el.querySelector("progress")?.getAttribute("max")),
          })),
        );
        assert.ok(rows.length <= 6 && rows.length > 0, `${locale} cat ${catId} page ${p} row count`);
        for (const r of rows) {
          assert.equal(r.hasButton, false, `Title row ${r.id} must have zero edit buttons`);
          const locEntry = titleLocales.titles[String(r.id)][locale];
          assert.equal(r.name, locEntry.name, `${locale} name mismatch for ${r.id}`);
          assert.equal(r.condition, locEntry.condition, `${locale} condition mismatch for ${r.id}`);
          assert.ok(r.progressValue >= 0 && r.progressValue <= r.progressMax, `Clamped progress for ${r.id}`);
          catSeen.push(r.id);
        }
        if (p + 1 < expectedPages) {
          await page.click(".prestige-pager button:last-of-type");
        }
      }
      assert.deepEqual(catSeen, expectedOrder.map((t) => t.id), `${locale} cat ${catId} order mismatch`);
      seenIds.push(...catSeen);
    }
    assert.equal(new Set(seenIds).size, 477, `${locale} must render all 477 unique titles`);

    // Verify category 50152 first row displays raw u64::MAX (formatted) without clamping text
    await page.click('[data-title-category="50152"]');
    const firstOrdText = await page.$eval('[data-title-id="30556"] .prestige-progress span', (el) => el.textContent ?? "");
    const expectedU64Max = new Intl.NumberFormat(locale).format(18446744073709551615n);
    assert.ok(firstOrdText.includes(expectedU64Max), `${locale} must display raw u64::MAX: ${firstOrdText}`);

    // Capture Light-only screenshot for each locale
    await page.waitForTimeout(200);
    await page.screenshot({ path: join(outputDir, `prestige-${locale}-1280.png`), fullPage: true });
    checks.push(`${locale}:477-titles-verified`);
  }

  // 2. Verify responsive breakpoints (820px and 540px) in zh-CN with zero overflow
  await page.evaluate(() => window.setLocale("zh-CN"));
  await page.click('[data-title-category="41813"]');
  await page.waitForTimeout(200);
  for (const width of [820, 540]) {
    await page.setViewportSize({ width, height: 900 });
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    assert.equal(overflow, false, `Horizontal overflow at width ${width}`);
    await page.screenshot({ path: join(outputDir, `prestige-zh-CN-${width}.png`), fullPage: true });
    checks.push(`responsive-${width}`);
  }
  await page.setViewportSize({ width: 1280, height: 900 });

  // 3. Verify all 5 Player Editor tabs stay intact
  const tabIds = await page.$$eval('[role="tab"]', (els) => els.map((el) => el.id));
  assert.deepEqual(tabIds, [
    "player-prestige-tab",
    "player-ingot-tab",
    "player-glory-tab",
    "player-fragments-tab",
    "player-shura-jade-tab",
  ]);
  for (const id of tabIds.slice(1)) {
    await page.waitForSelector(`#${id}:not([disabled])`);
    await page.click(`#${id}`);
    await page.waitForTimeout(50);
  }
  await page.waitForSelector("#player-prestige-tab:not([disabled])");
  await page.click("#player-prestige-tab");
  await page.waitForSelector('[data-testid="title-progress-panel"] [data-title-id]');
  checks.push("five-tabs-verified");

  await page.evaluate(() => { window.switched = true; window.setLocale("zh-CN"); });
  await page.click('[data-testid="title-progress-panel"] button');
  await page.getByText("角色已切换，请重新读取。").waitFor();
  assert.equal(await page.locator("[data-title-id]").count(), 0);
  await page.evaluate(() => { window.switched = false; });
  await page.click('[data-testid="title-progress-panel"] button');
  await page.waitForSelector("[data-title-id]");
  checks.push("same-process-owner-switch-and-recovery");

  // 4. Verify title failure clears ONLY the title panel without disabling Prestige Points editing!
  await page.evaluate(() => { window.__titleFail = true; });
  await page.click('[data-testid="title-progress-panel"] button');
  await page.waitForTimeout(100);
  const titleRowsAfterFail = await page.$$("[data-title-id]");
  assert.equal(titleRowsAfterFail.length, 0, "Title rows must clear on failure");
  const prestigeInputDisabled = await page.$eval('[data-prestige-category="50152"] input', (el) => el.disabled);
  assert.equal(prestigeInputDisabled, false, "Prestige points editing must stay enabled when title read fails");
  checks.push("title-failure-isolates-panel");

  // 5. Verify ZERO title mutation IPC calls were ever made
  const calls = await page.evaluate(() => window.__calls.map((c) => c.method));
  const forbidden = calls.filter((m) =>
    /title_progress_(edit|status|recover)/.test(m),
  );
  assert.deepEqual(forbidden, [], "Forbidden title mutation IPC calls detected");
  checks.push("zero-title-mutations");

  assert.deepEqual(errors, [], `Console/page errors: ${errors.join("; ")}`);

  const result = {
    status: "passed",
    titles: 477,
    locales: ["zh-CN", "en-US", "ja-JP"],
    categories: CATEGORIES,
    checks,
    ipcCallsCount: calls.length,
    forbiddenCalls: forbidden.length,
    consoleErrors: errors.length,
  };
  await writeFile(join(outputDir, "result.json"), JSON.stringify(result, null, 2) + "\n", "utf8");
  console.log(JSON.stringify(result));
} catch (err) {
  console.error("Verify failed. Console/page errors:", errors);
  throw err;
} finally {
  await browser.close();
}
