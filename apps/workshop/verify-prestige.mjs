// Scripted browser verification for unified Prestige Points editor & read-only PC 3.00.02 title progress.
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
      fame: allRanks[Math.min(25, 10 + i)].fame,
      earned: 600,
      spent: 1174,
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
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });

  await page.addInitScript(
    ({ prestige, titleProgress }) => {
      window.__fixture = prestige.prestige; window.__calls = [];
      window.__titleFail = false;
      window.__prestigeOutcome = "verified";
      window.nioh = {};
      window.review = {};
      window.operations = {
        async execute(req) {
          window.__calls.push(req);
          if (req.method === "runtime.player_status") {
            return { player_edit: { operation_id: null, state: "verified", field: null, clan_id: 0, before: null, after: null, error: null } };
          }
          if (req.method === "runtime.prestige_status") {
            const opId = req.params?.operation_id ?? null;
            return { prestige_edit: { operation_id: opId, state: opId ? "uncertain" : "verified", category_id: opId ? 50152 : null, before: opId ? 500 : null, after: opId ? 520 : null, process_id: opId ? 4242 : null, process_birth: opId ? "133700000000000000" : null, error: null } };
          }
          if (req.method === "runtime.prestige_recover") {
            const opId = req.params?.operation_id ?? null;
            return { prestige_edit: { operation_id: opId, state: "verified", category_id: 50152, before: 500, after: 520, process_id: 4242, process_birth: "133700000000000000", error: null } };
          }
          if (req.method === "runtime.prestige_edit") {
            return { prestige_edit: { operation_id: req.params.operation_id, state: window.__prestigeOutcome, category_id: req.params.category_id, before: 500, after: req.params.available, process_id: req.params.process_id, process_birth: req.params.process_birth, error: null } };
          }
          if (req.method === "runtime.prestige_snapshot") return prestige;
          if (req.method === "runtime.title_progress_snapshot") {
            if (window.holdTitles) {
              await new Promise(resolve => { window.releaseTitles = resolve; });
              throw Error("obsolete");
            }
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

  // 0. Verify unified layout defaults to category 50152 (武士), 3 columns (NO 操作/修改进度 column), read-only pill.
  const defaultSelected = await page.$eval('[data-title-category][aria-pressed="true"]', (el) =>
    Number(el.getAttribute("data-title-category")),
  );
  assert.equal(defaultSelected, 50152, "Unified layout must default to category 50152 (武士)");
  assert.equal(await page.locator(".prestige-columns span").count(), 3, "Table must have exactly 3 read-only columns");
  assert.equal(await page.locator(".prestige-grid").count(), 0, "Old 9-card prestige-grid must be replaced by unified layout");
  assert.equal(await page.locator(".prestige-points-strip").count(), 1, "Compact prestige points strip must sit inside unified panel");
  assert.equal(await page.locator('[data-action="edit-prestige-points"]').count(), 1);
  assert.equal(await page.locator(".prestige-readonly-pill").count(), 1);
  checks.push("unified-layout-default-50152");

  // 1. Verify ALL 477 localized titles across all 3 locales and ALL 9 categories + overflow at 1280x720 and 1366x768.
  for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
    await page.evaluate((loc) => window.setLocale(loc), locale);
    const pillText = await page.locator(".prestige-readonly-pill").innerText();
    assert.equal(pillText, ({ "zh-CN": "仅查看", "en-US": "Read-only", "ja-JP": "閲覧専用" })[locale]);
    await page.waitForTimeout(50);

    const catIds = await page.$$eval("[data-title-category]", (els) =>
      els.map((el) => Number(el.getAttribute("data-title-category"))),
    );
    assert.deepEqual(catIds, CATEGORIES, `${locale} category order mismatch`);

    const seenIds = [];
    for (const catId of CATEGORIES) {
      await page.click(`[data-title-category="${catId}"]`);
      await page.click('[data-action="edit-prestige-points"]');
      const input = page.locator(".prestige-points-inline-editor input");
      assert.equal(await input.getAttribute("max"),"826");
      assert.equal(await page.locator("#prestige-budget-"+catId).innerText(),
        ({"zh-CN":"最多可输入 826","en-US":"Max 826","ja-JP":"上限 826"})[locale]);
      if(catId===50152){
        await page.evaluate(()=>{document.documentElement.style.fontSize="150%"});
        const bounds=await input.evaluate(el=>{
          const hint=document.getElementById(el.getAttribute("aria-describedby"));
          const box=el.closest(".prestige-points-inline-editor");
          return {hint:hint.offsetHeight>0,fit:box.scrollWidth<=box.clientWidth+2,readable:el.clientHeight>=parseFloat(getComputedStyle(el).fontSize)};
        });
        assert.deepEqual(bounds,{hint:true,fit:true,readable:true});
        await page.screenshot({path:join(outputDir,"prestige-cap-"+locale+".png"),fullPage:true});
        await page.evaluate(()=>document.documentElement.style.removeProperty("font-size"));
      }
      for (const amount of ["827","114514","-1","1.5","1e2","","500","826"]) {
        await input.fill(amount);
        const syntax = /^\d+$/.test(amount);
        const invalid = !syntax || Number(amount) > 826;
        assert.equal(await page.locator('[data-action="prepare-prestige-edit"]').isDisabled(), invalid, amount);
        if (invalid) {
          const alert = await page.locator(".prestige-points-inline-editor [role=alert]").innerText();
          assert.equal(alert.includes("826"), syntax, alert);
        }
        await page.locator('[data-action="prepare-prestige-edit"]').evaluate(b => b.click());
        assert.equal(await page.locator(".prestige-review").count(), Number(amount==="826"),amount);
      }
      await page.locator(".prestige-points-inline-editor button").last().click();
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
            progressText: el.querySelector(".prestige-progress-text")?.textContent ?? "",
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
    const firstOrdText = await page.$eval('[data-title-id="30556"] .prestige-progress-text', (el) => el.textContent ?? "");
    const expectedU64Max = new Intl.NumberFormat(locale).format(18446744073709551615n);
    assert.ok(firstOrdText.includes(expectedU64Max), `${locale} must display raw u64::MAX: ${firstOrdText}`);

    // Zero horizontal overflow at BOTH 1280x720 and 1366x768
    for (const vp of [{ width: 1280, height: 720 }, { width: 1366, height: 768 }]) {
      await page.setViewportSize(vp);
      await page.waitForTimeout(80);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
      assert.equal(overflow, false, `${locale} horizontal overflow at ${vp.width}x${vp.height}`);
    }
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.waitForTimeout(120);
    await page.screenshot({ path: join(outputDir, `prestige-${locale}-1280x720.png`), fullPage: true });
    checks.push(`${locale}:477-titles-and-overflow-verified`);
  }

  // 2. Verify responsive breakpoints (820px and 540px) in zh-CN with zero overflow
  await page.evaluate(() => window.setLocale("zh-CN"));
  await page.click('[data-title-category="41813"]');
  await page.waitForTimeout(120);
  for (const width of [820, 540]) {
    await page.setViewportSize({ width, height: 900 });
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    assert.equal(overflow, false, `Horizontal overflow at width ${width}`);
    await page.screenshot({ path: join(outputDir, `prestige-zh-CN-${width}.png`), fullPage: true });
    checks.push(`responsive-${width}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });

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

  // 4. Verify title failure clears ONLY the title panel without disabling Prestige Points editing,
  // and verify reload recovers cleanly.
  await page.evaluate(() => { window.switched = true; window.setLocale("zh-CN"); });
  await page.locator(".prestige-toolbar button").click();
  await page.getByText("角色已切换，请重新读取。").waitFor();
  assert.equal(await page.locator("[data-title-id]").count(), 0);
  assert.equal(await page.locator('[data-action="edit-prestige-points"]').isDisabled(), false, "Prestige points button must stay enabled on owner mismatch");
  await page.evaluate(() => { window.switched = false; });
  await page.click('[data-action="reload-titles"]');
  await page.waitForSelector("[data-title-id]");
  checks.push("same-process-owner-switch-and-recovery");

  await page.evaluate(() => { window.__titleFail = true; });
  await page.locator(".prestige-toolbar button").click();
  await page.waitForTimeout(100);
  assert.equal(await page.locator("[data-title-id]").count(), 0, "Title rows must clear on failure");
  assert.equal(await page.locator('[data-action="edit-prestige-points"]').isDisabled(), false, "Prestige points editing must stay enabled when title read fails");
  assert.equal(await page.locator("[data-title-category]").count(), 9, "All 9 categories remain selectable when title read fails");
  checks.push("title-failure-isolates-panel");

  await page.evaluate(() => { window.holdTitles = true; window.__titleFail = false; });
  await page.locator(".prestige-toolbar button").click();
  await page.waitForFunction(() => !!window.releaseTitles);
  await page.click('[data-action="edit-prestige-points"]');
  assert.equal(await page.locator('[role="tab"]:disabled').count(), 0);
  await page.evaluate(() => { window.holdTitles = false; });
  await page.locator(".prestige-toolbar button").click();
  await page.waitForSelector("[data-title-id]");
  await page.evaluate(() => window.releaseTitles());
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  assert.ok(await page.locator("[data-title-id]").count() > 0);
  await page.evaluate(() => { window.holdTitles = true; window.releaseTitles = null; });
  await page.locator(".prestige-toolbar button").click();
  await page.waitForFunction(() => !!window.releaseTitles);
  await page.click("#player-ingot-tab");
  await page.evaluate(() => { window.holdTitles = false; window.releaseTitles(); });
  await page.click("#player-prestige-tab");
  await page.waitForSelector("[data-title-id]");
  checks.push("pending-title-independent-tabs-and-edit");

  for(const [cap,spent,max] of [[2000,0,"2000"],[2000,2000,"0"],[750,700,"50"],[750,751,null],[null,0,null],[-1,0,null],[2000,1174,"826"]]){
    await page.evaluate(([cap,spent])=>{
      if(cap===null)delete window.__fixture.max_budget;
      else window.__fixture.max_budget=cap;
      window.__fixture.categories.forEach(row=>{row.spent=spent;});
    },[cap,spent]);
    await page.click(".prestige-toolbar button");
    await page.click('[data-action="edit-prestige-points"]');
    assert.equal(await page.locator(".prestige-points-inline-editor input").getAttribute("max"),max);
    assert.equal(await page.locator('[data-action="prepare-prestige-edit"]').isDisabled(),max===null || Number(max)<500);
  }
  await page.fill(".prestige-points-inline-editor input","826");
  await page.click('[data-action="prepare-prestige-edit"]');
  await page.click(".prestige-toolbar button");
  await page.locator(".prestige-review").waitFor({state:"detached"});
  checks.push("dynamic-cap-invalid-snapshot-refresh-no-dispatch");
  // 5. Verify inline [修改点数] -> [核对修改] -> review modal -> uncertain -> recovery contract!
  await page.evaluate(() => { window.__titleFail = false; window.__prestigeOutcome = "uncertain"; });
  await page.click('[data-action="edit-prestige-points"]');
  const inlineInput = page.locator(".prestige-points-inline-editor input");
  await inlineInput.waitFor();
  await inlineInput.fill("520");
  await page.click('[data-action="prepare-prestige-edit"]');
  await page.locator(".prestige-review").waitFor();
  assert.ok(await page.locator('[data-title-category="19338"]').isDisabled());
  assert.ok(await inlineInput.isDisabled());
  await page.keyboard.press("Escape");
  await page.locator(".prestige-review").waitFor({ state: "detached" });
  await page.click('[data-action="prepare-prestige-edit"]');
  await page.locator(".prestige-review button:not(.primary)").click();
  await page.click('[data-action="prepare-prestige-edit"]');
  await page.locator(".prestige-points-inline-editor button").last().click();
  assert.equal(await page.locator(".prestige-review").count(), 0);
  await page.click('[data-title-category="19338"]');
  await page.click('[data-title-category="50152"]');
  assert.equal(await page.evaluate(() => window.__calls.filter(c => c.method === "runtime.prestige_edit").length), 0);
  await page.click('[data-action="edit-prestige-points"]');
  await inlineInput.fill("520");
  await page.click('[data-action="prepare-prestige-edit"]');
  checks.push("review-cancel-switch-escape-no-dispatch");
  const reviewText = await page.locator(".prestige-review").innerText();
  assert.ok(reviewText.includes("500 → 520"), `Review modal must show delta: ${reviewText}`);
  await page.locator(".prestige-review button.primary").click();
  await page.locator(".prestige-recovery").waitFor();
  assert.equal(await page.locator('[data-action="edit-prestige-points"]').isDisabled(), true, "Editing must lock while uncertain");
  const pendingUuid = await page.evaluate(() => localStorage.getItem("nioh3-prestige-operation-v1"));
  assert.ok(pendingUuid && /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(pendingUuid), "Pending UUID must persist in localStorage");
  await page.locator(".prestige-recovery button").nth(1).click();
  await page.locator(".prestige-recovery").waitFor({ state: "detached" });
  const clearedUuid = await page.evaluate(() => localStorage.getItem("nioh3-prestige-operation-v1"));
  assert.equal(clearedUuid, null, "Terminal recovery must clear UUID from localStorage");
  const editCalls = await page.evaluate(() => window.__calls.filter((c) => c.method === "runtime.prestige_edit").length);
  assert.equal(editCalls, 1, "Uncertain recovery must NEVER replay runtime.prestige_edit");
  checks.push("inline-edit-review-uncertain-recovery");

  // 6. Verify ZERO title mutation IPC calls were ever made
  const calls = await page.evaluate(() => window.__calls.map((c) => c.method));
  const forbidden = calls.filter((m) => /title_progress_(edit|status|recover)/.test(m));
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
