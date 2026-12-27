// Scripted browser verification for unified Prestige Points editor & legacy and current dual-build title progress.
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
      join(process.env.NIOH3_BUILD_ROOT || "D:/Nioh3_v080_deliverables",
        "deliverables/v0822-title-progress-acceptance/wave-t2/browser");

const legacyCatalog = JSON.parse(
  await readFile("crates/nioh3-runtime/src/title_progress_catalog.json", "utf8"),
);
const v3Catalog = JSON.parse(
  await readFile("crates/nioh3-runtime/src/title_progress_30002.json", "utf8"),
);
const currentCatalogs = {
  "3.0.2.0": v3Catalog,
  "3.1.1.0": JSON.parse(await readFile("crates/nioh3-runtime/src/title_progress_30101.json", "utf8")),
};
const translations = JSON.parse(await readFile("apps/workshop/ui-locales.json", "utf8")).ui;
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
      earned: 1674,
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
  jsx: "transform", jsxFactory: "localizedElement", inject:["apps/workshop/presentation-jsx.ts"],
  tsconfigRaw:{compilerOptions:{jsx:"react",jsxFactory:"localizedElement"}},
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
    ({ prestige, titleProgress, currentCatalogs, legacyCatalog }) => {
      const query = new URLSearchParams(location.search);
      const build = query.get("build");
      const current = currentCatalogs[build];
      const snapshot = titleProgress.title_progress;
      if (current) {
        localStorage.setItem("nioh3-ui-locale", query.get("locale"));
        const fame = Number(query.get("fame"));
        snapshot.ranks = [...legacyCatalog.ranks, ...current.ranks];
        const band = snapshot.ranks.findLast(r => r.fame <= fame);
        for (const category of prestige.prestige.categories) {
          Object.assign(category, { fame, rank: band.level, earned: band.points, spent: 50, available: band.points - 50 });
        }
        for (const owner of [prestige.prestige, snapshot]) {
          owner.process_id = build === "3.0.2.0" ? 30002 : 30101;
          owner.owner_binding = String(owner.process_id).padStart(64, "c");
          owner.snapshot_id = String(owner.process_id).padStart(64, owner === snapshot ? "b" : "a");
        }
        snapshot.titles = [...legacyCatalog.titles, ...current.titles].map(({ id, category_id, kind, key, threshold, fame }) => ({
          id, category_id, kind, key, threshold, fame, count: id === 927 ? null : "0",
          availability: id === 927 ? "absent" : "present", acquisition: "unacquired", editable: false,
        }));
      }
      window.__fixture = prestige.prestige; window.__calls = [];
      window.__mode = current ? "current" : "legacy";
      window.__titleFail = false;
      window.__prestigeOutcome = "verified";
      window.nioh = {};
      window.review = {};
      window.operations = {
        async execute(req) {
          window.__calls.push(req);
          if (req.method === "runtime.player_status") {
            return { player_edit: { operation_id: null, state: "rejected", field: null, clan_id: 0, before: null, after: null, error: null } };
          }
          if (req.method === "runtime.prestige_status") {
            const opId = req.params?.operation_id ?? null;
            return { prestige_edit: { operation_id: opId, state: opId ? "uncertain" : "rejected", category_id: opId ? 50152 : null, before: opId ? 500 : null, after: opId ? 520 : null, process_id: opId ? 4242 : null, process_birth: opId ? "133700000000000000" : null, error: null } };
          }
          if (req.method === "runtime.prestige_recover") {
            const opId = req.params?.operation_id ?? null;
            return { prestige_edit: { operation_id: opId, state: "verified", category_id: 50152, before: 500, after: 520, process_id: 4242, process_birth: "133700000000000000", error: null } };
          }
          if (req.method === "runtime.prestige_edit") {
            return { prestige_edit: { operation_id: req.params.operation_id, state: window.__prestigeOutcome, category_id: req.params.category_id, before: 500, after: req.params.available, process_id: req.params.process_id, process_birth: req.params.process_birth, error: null } };
          }
          if (req.method === "runtime.prestige_snapshot") return prestige;
          if (req.method === "runtime.title_progress_status") {
            if (window.__mode === "legacy") throw Error("UNKNOWN_METHOD");
            return {title_progress_edit:window.receipt ?? {state:"none",operation_id:req.params.operation_id ?? null}};
          }
          if (req.method === "runtime.title_progress_edit") {
            const p = req.params;
            if (window.receipt || p.process_id !== snapshot.process_id || p.process_birth !== snapshot.process_birth ||
                !p.confirmed || p.operation_id !== localStorage.getItem("nioh3-title-progress-operation-v1") ||
                p.review_id !== window.plan.review_id || p.target !== window.plan.target ||
                p.owner_binding !== prestige.prestige.owner_binding || p.prestige_snapshot_id !== prestige.prestige.snapshot_id ||
                p.snapshot_id !== titleProgress.title_progress.snapshot_id || p.key !== window.plan.key || p.kind !== window.plan.kind)
              throw Error("TITLE_PROGRESS_STALE");
            window.receipt = {operation_id:p.operation_id,plan:window.plan,process_id:p.process_id,process_birth:p.process_birth,
              owner_binding:p.owner_binding,snapshot_id:p.snapshot_id,prestige_snapshot_id:p.prestige_snapshot_id,
              state:"uncertain",outcome:null,error:"TITLE_PROGRESS_DISPATCH_UNCERTAIN"};
            throw Error("Lost fixture response");
          }
          if (req.method === "runtime.title_progress_recover") {
            if (window.sealRefusal && !window.receipt) {
              return {job_id:"fixture-refusal",kind:req.method,state:"completed",sequence:1,cancellable:false,
                progress:null,error:null,result:{title_progress_edit:{state:"not_admitted",outcome:"not_applied",operation_id:req.params.operation_id}}};
            }
            if (req.params.operation_id !== window.receipt.operation_id) throw Error("TITLE_PROGRESS_ID_CONFLICT");
            const result = {title_progress_edit:{...window.receipt,state:"recovered",outcome:"applied",error:null}};
            window.recoveredReceipt = structuredClone(result.title_progress_edit);
            window.receipt = null;
            window.settled = true;
            prestige.prestige.snapshot_id = "e".repeat(64);
            titleProgress.title_progress.snapshot_id = "f".repeat(64);
            Object.assign(prestige.prestige.categories.find(c => c.category_id === window.plan.category_id),window.plan.expected);
            return {job_id:"fixture-recovery",kind:req.method,state:"completed",sequence:1,cancellable:false,
              progress:null,result,error:null};
          }
          if (req.method === "runtime.title_progress_snapshot") {
            if (req.params.edit_version && window.__mode === "fallback") throw Error("TITLE_PROGRESS_UNAVAILABLE");
            if (req.params.edit_version && window.__mode === "legacy") throw Error("INVALID_REQUEST");
            if (window.holdTitles) {
              await new Promise(resolve => { window.releaseTitles = resolve; });
              throw Error("obsolete");
            }
            if (window.__titleFail) throw new Error("TITLE_PROGRESS_UNAVAILABLE: synthetic failure");
            if (window.switched) return {title_progress:{...titleProgress.title_progress,owner_binding:"b".repeat(64)}};
            if (!req.params.edit_version) return titleProgress;
            if (req.params.prestige_snapshot_id !== prestige.prestige.snapshot_id) throw Error("TITLE_PROGRESS_STALE");
            const titles = titleProgress.title_progress.titles.map(t => {
              const locked = {...t,read_only_reason:"writer_unavailable",max_target:null,max_delta:null};
              if (current) {
                if (t.id === 927) return { ...locked, read_only_reason: "absent_defeat_entry_unverified" };
                const event = t.kind === 1 && t.key === 101;
                const defeat = t.kind === 2 && [57764, 38347].includes(t.key);
                if (!event && !defeat) return { ...locked, read_only_reason: "eligibility_unverified" };
                const changed = window.settled && window.plan.kind === t.kind && window.plan.key === t.key;
                if (!changed && t.id === 52438 && query.has("insert")) {
                  return { ...t, availability: "absent", count: null, editable: true,
                    read_only_reason: null, max_target: "3", max_delta: "3" };
                }
                const count = changed ? window.plan.target : "0";
                if (Number(count) >= t.threshold) return { ...locked, count, acquisition: "acquired", read_only_reason: "already_at_cap" };
                const max = Math.min(t.threshold, Number(count) + (event ? 1 : 3));
                return { ...t, count, editable: true, read_only_reason: null, max_target: String(max), max_delta: String(max - Number(count)) };
              }
              if (window.__mode === "disabled") return locked;
              if (t.kind === 1) return {...locked,read_only_reason:"event_kind_unsupported"};
              if (t.id === 927) return {...locked,read_only_reason:"absent_defeat_entry_unverified"};
              if (t.id === 11953) return {...locked,count:"0",read_only_reason:"zero_defeat_entry_unverified"};
              if (t.id === 2829) return {...t,count:"12",acquisition:"unacquired",editable:true,
                read_only_reason:null,max_target:"15",max_delta:"3"};
              if (t.kind !== 0 || ![207,195].includes(t.key)) return {...locked,read_only_reason:"eligibility_unverified"};
              if (window.settled && t.key === window.plan.key) return {...locked,count:window.plan.target,
                acquisition:"acquired",read_only_reason:"already_at_cap"};
              const count = t.key === 207 ? 50000 : 10, max = t.key === 207 ? 3000000 : 1000;
              return {...t,count:String(count),editable:true,acquisition:"unacquired",read_only_reason:null,
                max_target:String(max), max_delta:String(max-count)};
            });
            const enhanced = {...titleProgress.title_progress,titles,edit_version:1,
              prestige_snapshot_id:prestige.prestige.snapshot_id,preview:null};
            const selected = req.params.review;
            if (selected) {
              if (window.holdPreview) await new Promise(resolve => { window.releasePreview = resolve; });
              const rows = titles.filter(t => t.kind === selected.kind && t.key === selected.key);
              const inserting = selected.kind === 2 && rows[0]?.editable && rows[0].availability === "absent" && rows[0].count === null;
              if (current && (selected.snapshot_id !== snapshot.snapshot_id || rows.length !== 1 ||
                  !rows[0].editable || (!inserting && (rows[0].count !== "0" || rows[0].availability !== "present")) ||
                  (selected.kind === 1 && rows[0].threshold !== 1) || selected.target !== rows[0].max_target)) {
                throw Error("TITLE_PROGRESS_STALE");
              }
              const category = prestige.prestige.categories.find(c => c.category_id === rows[0].category_id);
              const {fame,rank,earned,spent,available} = category;
              const before = {fame,rank,earned,spent,available};
              let score = fame;
              const siblings = rows.map(t => {
                const gained = Number(selected.target) >= t.threshold;
                const credit = gained ? Math.min(t.fame,1250-score) : 0;
                score += credit;
                return {id:t.id,threshold:t.threshold,before:t.acquisition,after:gained?"acquired":t.acquisition,
                  nominal_fame:t.fame,credited_fame:credit};
              });
              const band = snapshot.ranks.findLast(r => r.fame <= score);
              const added = band.points - snapshot.ranks[rank].points;
              enhanced.preview = {kind:selected.kind,key:selected.key,category_id:category.category_id,current:inserting ? "0" : rows[0].count,
                target:selected.target,review_id:current ? [snapshot.process_id, selected.key, fame].join("").padStart(64, "d") : "d".repeat(64),siblings,before,
                expected:{fame:score,rank:band.level,earned:earned+added,spent,available:available+added},
                fame_delta:score-fame,earned_delta:added};
              window.plan = enhanced.preview;
            }
            return {title_progress_review:enhanced};
          }
          if (req.method === "runtime.player_resources") {
            return { player_resources: { process_id: 4242, process_birth: "133700000000000000", snapshot_id: "d".repeat(64), experimental: true, ingot_owned: true, ingot_ownership_state: "owned", ingot_ownership_reason: null, ingot: "1000", ingot_max: "9999999999999", fragments: "10", fragments_max: "999999999", glory: "5000", glory_max: "2000000000", glory_editable: true, current_clan_id: 1, clans: [] } };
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
    { prestige: syntheticPrestige, titleProgress: syntheticTitleProgress, currentCatalogs, legacyCatalog },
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
  const forbidden = calls.filter((m) => /title_progress_(edit|recover)/.test(m));
  assert.deepEqual(forbidden, [], "Forbidden title mutation IPC calls detected");
  checks.push("zero-title-mutations");
  // Legacy workers reject both opt-in methods. Fallback reads stay passive.
  assert.ok(calls.includes("runtime.title_progress_status"));
  await page.evaluate(() => {
    window.__mode = "disabled";
    for (const category of window.__fixture.categories) {
      Object.assign(category, {rank:24,fame:1220,earned:1400,spent:1174,available:226});
    }
  });
  await page.click(".prestige-toolbar button");
  await page.getByText("当前版本暂未开放称号进度修改。").first().waitFor();
  const edit = page.locator('[data-action="edit-title"]').first();
  assert.equal(await edit.count(),0);
  await page.evaluate(() => { window.__mode = "fallback"; });
  await page.click(".prestige-toolbar button");
  await page.waitForSelector("[data-title-id]");
  assert.equal(await edit.count(),0);
  assert.deepEqual(await page.evaluate(()=>window.__calls.slice(-2).map(c=>c.params.edit_version ?? 0)),[1,0]);
  checks.push("legacy-fallback-and-writer-unavailable");
  await page.evaluate(() => { window.__mode = "enhanced"; });
  await page.click(".prestige-toolbar button");
  await edit.waitFor();
  const target = page.locator('.title-editor input[type="text"]');
  const shortcut = page.locator('[data-action="title-shortcut"]');
  const review = page.locator('[data-action="review-title"]');
  const confirm = page.locator('[data-action="confirm-title"]');
  const consent = page.locator(".title-consent input");
  const points = page.locator('[data-action="edit-prestige-points"]');
  const previews = () => page.evaluate(() => window.__calls.filter(c=>c.params.review).length);
  const screenshot = async name => page.screenshot({path:join(outputDir,name+".png"),fullPage:true});
  await points.click();
  assert.ok(await edit.isDisabled());
  await page.locator(".prestige-points-inline-editor button").last().click();
  await edit.click();
  assert.ok(await points.isDisabled());
  assert.equal(await target.evaluate(el => el === document.activeElement),true);
  for (const value of [" 50001","050001","+50001","50001.0","５０００１","50000","3000001"]) {
    await target.fill(value);
    assert.ok(await review.isDisabled());
    assert.ok((await page.locator("#title-validation").innerText()).length > 0);
  }
  await target.dispatchEvent("compositionstart");
  await target.fill("600000");
  await page.waitForTimeout(350);
  assert.equal(await previews(),0);
  await page.evaluate(()=>{ window.holdPreview = true; });
  await target.dispatchEvent("compositionend");
  await page.waitForFunction(()=>!!window.releasePreview);
  await page.evaluate(()=>{ window.holdPreview = false; });
  await target.fill("600001");
  await page.locator(".title-projection").waitFor();
  await page.evaluate(()=>window.releasePreview());
  await target.press("Enter");
  await page.locator(".prestige-list-heading h4").click();
  assert.ok((await page.locator(".title-projection").innerText()).includes("600001"));
  await page.keyboard.press("Escape");
  await page.waitForFunction(()=>document.activeElement?.getAttribute("data-action")==="edit-title");
  await edit.click();
  await shortcut.click();
  assert.equal(await target.inputValue(),"600000");
  await page.click(".prestige-pager button:last-of-type");
  assert.equal(await target.count(),0);
  await page.click('[data-title-category="29207"]');
  await edit.click();
  await shortcut.click();
  assert.equal(await target.inputValue(),"15");
  await page.getByText("按此增加后还差 35，不会自动继续。").waitFor();
  await page.getByText("本次不会取得新称号。").waitFor();
  await review.click();
  assert.equal(await consent.count(),0);
  assert.ok(await confirm.isEnabled());
  await page.keyboard.press("Escape");
  await page.getByText("尚无讨伐记录，请先在游戏中讨伐。").waitFor();
  await page.getByText("讨伐次数为零，请先在游戏中讨伐。").waitFor();
  checks.push("exclusive-editing-ime-stale-preview-shortcuts-focus-zero-award");
  await page.click('[data-title-category="1486"]');
  await edit.click();
  await target.fill("1000");
  await page.locator(".title-projection").waitFor();
  await page.click("#player-ingot-tab");
  await page.click("#player-prestige-tab");
  await edit.waitFor();
  assert.equal(await target.count(),0);
  await page.click('[data-title-category="1486"]');
  const geometry = [];
  async function measure(stage) {
    for (const locale of ["zh-CN","en-US","ja-JP"]) {
      for (const [width,height] of [[1280,720],[1366,768],[1920,1080]]) {
        await page.setViewportSize({width,height});
        for (const scale of [80,100,125,150]) {
          const cell = await page.evaluate(async ({locale,scale}) => {
            window.setLocale(locale);
            document.documentElement.style.setProperty("--ui-font-scale",String(scale/100));
            document.documentElement.dataset.fontScale=String(scale);
            await new Promise(resolve => requestAnimationFrame(()=>requestAnimationFrame(resolve)));
            const controls = [...document.querySelectorAll(".player-editor :is(button,input)")];
            const clipped = controls.filter(el => {
              const box = el.getBoundingClientRect();
              return box.width <= 0 || box.height <= 0 || box.left < -1 || box.right > innerWidth+1 ||
                el.scrollWidth > el.clientWidth+1 || el.scrollHeight > el.clientHeight+1;
            }).map(el=>el.outerHTML.slice(0,160));
            const overflow = [...document.querySelectorAll("html,body,.player-editor,.prestige-editor,.prestige-unified-panel,.prestige-title-row,.title-editor,.title-projection")].
              filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>el.className || el.tagName);
            return {width:innerWidth,height:innerHeight,dpr:devicePixelRatio,font:parseFloat(getComputedStyle(document.documentElement).fontSize),
              controls:controls.length,clipped,overflow,inputs:document.querySelectorAll('.title-editor input[type="text"]').length};
          },{locale,scale});
          const label = [stage,locale,width,height,scale].join("/");
          assert.deepEqual([cell.width,cell.height],[width,height],label);
          assert.ok(Math.abs(cell.font - 16*scale/100) < .1,label);
          assert.ok(cell.controls > 0);
          assert.deepEqual(cell.overflow,[],label);
          assert.deepEqual(cell.clipped,[],label);
          assert.equal(cell.inputs,stage==="preview"?1:0,label);
          geometry.push({stage,locale,scale,...cell});
          if (width===1280 && scale===100 && (locale==="zh-CN" || stage==="review")) {
            await screenshot("title-"+locale+"-"+stage+"-1280x720");
          }
        }
      }
    }
    await page.setViewportSize({width:1280,height:720});
    await page.evaluate(()=>{
      window.setLocale("zh-CN");
      document.documentElement.style.setProperty("--ui-font-scale","1");
      document.documentElement.dataset.fontScale="100";
    });
  }
  await measure("browse");
  await edit.click();
  await target.fill("1000");
  await page.locator(".title-projection").waitFor();
  assert.equal(await page.locator(".title-projection li").count(),4);
  const projectionText = await page.locator(".title-projection").innerText();
  for (const expected of ["24 → 25","1220 → 1250","1400 → 1500","226 → 326","1174","已达名声上限"])
    assert.ok(projectionText.includes(expected),expected);
  await measure("preview");
  await review.click();
  assert.ok(await confirm.isDisabled());
  assert.equal(await consent.isChecked(),false);
  assert.ok(await page.locator("#title-editor-heading").evaluate(el=>el===document.activeElement));
  await consent.check();
  await page.getByText("返回修改").click();
  await review.click();
  assert.ok(await confirm.isDisabled());
  await consent.check();
  await measure("review");
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>/title_progress_(edit|recover)$/.test(c.method)).length),0);
  checks.push("36-cells-browse-preview-review-four-siblings-rank-and-cap");
  await page.evaluate(()=>{
    const original = Storage.prototype.setItem;
    Storage.prototype.setItem = function(key,value) {
      if (key==="nioh3-title-progress-operation-v1") throw Error("storage full");
      original.call(this,key,value);
    };
    window.restoreStorage = () => {Storage.prototype.setItem=original;};
  });
  await confirm.click();
  await page.getByText(/无法保存或读取修改记录/).first().waitFor();
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c.method==="runtime.title_progress_edit").length),0);
  await page.evaluate(()=>window.restoreStorage());
  await edit.click();
  await target.fill("1000");
  await review.click();
  await consent.check();
  await confirm.evaluate(el=>{el.click();el.click();});
  const recovery = page.locator(".title-recovery");
  await recovery.waitFor();
  await page.locator(".title-recovery button:enabled").waitFor();
  assert.ok(await points.isDisabled());
  assert.ok(await edit.isDisabled());
  await measure("recovery");
  const titleKey = "nioh3-title-progress-operation-v1";
  const uuid = await page.evaluate(key=>localStorage.getItem(key),titleKey);
  assert.ok(uuid && uuid !== pendingUuid);
  assert.equal(await page.evaluate(()=>localStorage.getItem("nioh3-prestige-operation-v1")),null);
  await page.evaluate(key=>localStorage.setItem(key,"broken-title-marker"),titleKey);
  await page.click("#player-ingot-tab");
  await page.locator(".player-resource-card input").first().waitFor();
  assert.ok(await page.locator(".player-resource-card input").first().isDisabled());
  await page.click("#player-prestige-tab");
  await recovery.waitFor();
  assert.deepEqual(await page.evaluate(key=>[localStorage.getItem(key),localStorage.getItem(key+"-invalid")],titleKey),
    [uuid,"broken-title-marker"]);
  await recovery.locator("button").click();
  await recovery.waitFor({state:"detached"});
  await page.locator('[data-title-id="24085"][data-title-acquisition="acquired"]').waitFor();
  await page.waitForFunction(()=>document.activeElement?.getAttribute("data-title-id")==="24085");
  assert.equal(await page.evaluate(key=>localStorage.getItem(key),titleKey),null);
  assert.equal(await page.locator('[data-testid="prestige-available"]').innerText(),"326");
  const records = await page.evaluate(()=>window.__calls);
  const mutations = records.filter(c=>/title_progress_(edit|recover)$/.test(c.method));
  assert.deepEqual(mutations.map(c=>[c.method,c.params.operation_id]),[
    ["runtime.title_progress_edit",uuid],["runtime.title_progress_recover",uuid]]);
  assert.deepEqual(records.slice(-2).map(c=>c.method),["runtime.prestige_snapshot","runtime.title_progress_snapshot"]);
  assert.ok(records.some(c=>c.method==="runtime.title_progress_status" && c.params.operation_id===uuid));
  checks.push("storage-failure-lost-reply-double-click-cross-tab-retained-recovery-reload");
  await page.click("#player-ingot-tab");
  await page.evaluate(key=>localStorage.setItem(key,"broken-no-pending"),titleKey);
  await page.click("#player-prestige-tab");
  await page.waitForFunction(key=>!localStorage.getItem(key) && localStorage.getItem(key+"-invalid")==="broken-no-pending",titleKey);
  await page.locator("#player-ingot-tab:enabled").waitFor();
  assert.equal(await recovery.count(),0);
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c.method.endsWith("title_progress_recover")).length),1);
  checks.push("malformed-title-hint-global-pending-and-clear-without-replay");
  await page.click("#player-ingot-tab");
  await page.evaluate(key=>{window.sealRefusal=true;localStorage.setItem(key,crypto.randomUUID());},titleKey);
  await page.click("#player-prestige-tab");
  await recovery.waitFor();
  const refusedId=await page.evaluate(key=>localStorage.getItem(key),titleKey);
  assert.ok(refusedId);
  await recovery.locator("button").click();
  await recovery.waitFor({state:"detached"});
  assert.equal(await page.evaluate(key=>localStorage.getItem(key),titleKey),null);
  assert.deepEqual(await page.evaluate(id=>window.__calls.filter(c=>c.params.operation_id===id && c.method.endsWith("_recover")).length,refusedId),1);
  const afterSeal = await page.evaluate(()=>window.__calls);
  assert.equal(afterSeal.filter(c=>c.method==="runtime.title_progress_edit").length,1);
  checks.push("empty-status-after-remount-requires-serialized-no-write-proof");
  const currentChecks = [];
  async function revealTitle(category, id) {
    await page.locator('[data-title-category="' + category + '"]').click();
    const row = page.locator('[data-title-id="' + id + '"]');
    const next = page.locator(".prestige-pager button:last-of-type");
    while (!(await row.count())) {
      assert.ok(await next.isEnabled(), "Missing title " + id);
      const first = await page.locator("[data-title-id]").first().getAttribute("data-title-id");
      await next.click();
      await page.waitForFunction(previous =>
        document.querySelector("[data-title-id]")?.getAttribute("data-title-id") !== previous, first);
    }
    return row;
  }
  const vectors = [
    { id:27265, kind:1, key:101, category:60307, threshold:1, nominal:20, fame:100, target:"1", credit:20, rank:5 },
    { id:27265, kind:1, key:101, category:60307, threshold:1, nominal:20, fame:1250, target:"1", credit:0, rank:25 },
    { id:19133, kind:2, key:57764, category:60307, threshold:1, nominal:8, fame:100, target:"1", credit:8, rank:5 },
    { id:52438, kind:2, key:38347, category:29207, threshold:20, nominal:24, fame:100, target:"3", credit:0, rank:4 },
  ];
  vectors.push({ ...vectors[3], insert: true });
  for (const build of Object.keys(currentCatalogs)) {
    for (const locale of ["zh-CN", "en-US", "ja-JP"]) {
      const copy = key => locale === "zh-CN" ? key : translations[key][locale === "en-US" ? 0 : 1];
      for (const v of vectors) {
        const params = new URLSearchParams({ build, locale, fame: String(v.fame) });
        if (v.insert) params.set("insert", "1");
        await page.goto("http://127.0.0.1:1/?" + params);
        await page.addScriptTag({ content: js, type: "module" });
        await page.locator("[data-title-id]").first().waitFor();
        if (v.key === 38347) {
          const missing = await revealTitle(29207, 927);
          assert.equal(await missing.getAttribute("data-title-availability"), "absent");
          assert.equal(await missing.locator(".prestige-progress-text").innerText(), copy("缺失"));
          assert.equal(await missing.locator(".title-reason").innerText(), copy("尚无讨伐记录，请先在游戏中讨伐。"));
          assert.equal(await missing.locator('[data-action="edit-title"]').count(), 0);
        }
        const row = await revealTitle(v.category, v.id);
        assert.equal(await row.getAttribute("data-title-kind"), String(v.kind));
        assert.equal(await row.getAttribute("data-title-availability"), v.insert ? "absent" : "present");
        assert.equal(await row.getAttribute("data-title-acquisition"), "unacquired");
        const name = titleLocales.titles[String(v.id)][locale].name;
        assert.equal(await row.locator(".prestige-title-info strong").textContent(), name);
        const progress = row.locator(".prestige-progress-text");
        assert.equal(await progress.textContent(), v.insert ? copy("缺失") : v.kind === 1 ? copy("条件未达成") : "0 / " + v.threshold);
        if (v.kind === 1) assert.equal(await row.locator(".prestige-event-tag").innerText(), copy("事件条件"));
        const increase = row.locator('[data-action="edit-title"]');
        assert.equal(await increase.innerText(), copy("提高进度"));
        await increase.click();
        const notice = row.locator("#title-insertion");
        const creation = copy("首次提高进度时，将创建该敌人的讨伐记录，次数从 0 开始计算。");
        if (v.insert) {
          assert.equal(await notice.innerText(), creation);
          assert.equal(await row.locator("#title-range").innerText(),
            copy("当前 {current} · 目标值 {threshold} · 可输入 {min}–{max} · 关联 {count} 个称号")
              .replace("{current}", "0").replace("{threshold}", "20").replace("{min}", "1").replace("{max}", "3").replace("{count}", "1"));
        } else assert.equal(await notice.count(), 0);
        await shortcut.click();
        assert.equal(await target.inputValue(), v.target);
        await page.locator(".title-projection").waitFor();
        const plan = await page.evaluate(() => window.plan);
        const gained = v.threshold === 1;
        const added = v.rank === 5 ? 50 : 0;
        const startRank = v.fame === 1250 ? 25 : 4;
        const earned = startRank === 25 ? 1500 : 200;
        assert.deepEqual(plan, {
          kind: v.kind, key: v.key, category_id: v.category, current: "0", target: v.target,
          review_id: plan.review_id,
          siblings: [{ id: v.id, threshold: v.threshold, before: "unacquired",
            after: gained ? "acquired" : "unacquired", nominal_fame: v.nominal, credited_fame: v.credit }],
          before: { fame: v.fame, rank: startRank, earned, spent: 50, available: earned - 50 },
          expected: { fame: v.fame + v.credit, rank: v.rank, earned: earned + added, spent: 50, available: earned - 50 + added },
          fame_delta: v.credit, earned_delta: added,
        });
        assert.match(plan.review_id, /^[0-9a-f]{64}$/);
        const projection = await page.locator(".title-projection").innerText();
        assert.ok(projection.includes(startRank + " → " + v.rank));
        assert.ok(projection.includes(copy("名声 {nominal} · 实得 +{credit}")
          .replace("{nominal}", String(v.nominal)).replace("{credit}", String(v.credit))));
        if (!gained) {
          assert.ok(projection.includes(copy("本次不会取得新称号。")));
          assert.ok((await page.locator(".title-editor").innerText()).includes(
            copy("按此增加后还差 {gap}，不会自动继续。").replace("{gap}", "17")));
        }
        if (v.fame === 1250) assert.ok(projection.includes(copy("已达名声上限")));
        await review.click();
        assert.equal(await confirm.innerText(), copy("确认提高进度"));
        if (v.insert) assert.equal(await notice.innerText(), creation);
        assert.equal(await consent.count(), gained ? 1 : 0);
        if (gained) {
          assert.ok(await confirm.isDisabled());
          assert.equal(await consent.isChecked(), false);
          assert.equal((await page.locator(".title-consent").innerText()).trim(), copy("我了解取得的称号和奖励无法撤销。"));
          await consent.check();
        }
        assert.ok(await confirm.isEnabled());
        if (v.fame === 1250) await screenshot("current-" + build + "-" + locale + "-capped-event");
        await confirm.click();
        await recovery.locator("button:enabled").waitFor();
        const original = await page.evaluate(key => ({
          id: localStorage.getItem(key), receipt: window.receipt,
          preview: window.__calls.filter(c => c.params?.review).at(-1).params,
          edits: window.__calls.filter(c => c.method === "runtime.title_progress_edit"),
        }), titleKey);
        assert.ok(original.id);
        assert.equal(original.edits.length, 1);
        const { process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id } = original.receipt;
        assert.equal(process_id, build === "3.0.2.0" ? 30002 : 30101);
        const identity = { process_id, process_birth, owner_binding, snapshot_id, prestige_snapshot_id };
        assert.deepEqual(original.preview, { edit_version: 1, prestige_snapshot_id,
          review: { snapshot_id, kind: v.kind, key: v.key, target: v.target } });
        assert.deepEqual(original.edits[0].params, { ...identity, kind: v.kind, key: v.key,
          target: v.target, operation_id: original.id, review_id: plan.review_id, confirmed: true });
        assert.deepEqual(original.receipt, { ...identity, operation_id: original.id, plan,
          state: "uncertain", outcome: null, error: "TITLE_PROGRESS_DISPATCH_UNCERTAIN" });

        await page.click("#player-ingot-tab");
        await page.locator('.player-resource-card input:disabled').first().waitFor();
        await page.click("#player-prestige-tab");
        await recovery.locator("button:enabled").waitFor();
        assert.equal(await page.evaluate(key => localStorage.getItem(key), titleKey), original.id);
        await recovery.locator("button").click();
        await recovery.waitFor({ state: "detached" });
        await page.waitForFunction(({ key, id }) => window.recoveredReceipt && !localStorage.getItem(key) &&
          document.activeElement?.getAttribute("data-title-id") === String(id), { key: titleKey, id: v.id });
        assert.equal(await row.getAttribute("data-title-acquisition"), gained ? "acquired" : "unacquired");
        assert.equal(await row.getAttribute("data-title-availability"), "present");
        assert.equal(await progress.textContent(), v.kind === 1 ? copy("条件达成") : v.target + " / " + v.threshold);
        assert.equal(await page.locator('[data-testid="prestige-available"]').innerText(), new Intl.NumberFormat(locale).format(earned - 50 + added));
        const done = await page.evaluate(key => ({ id: localStorage.getItem(key), calls: window.__calls,
          receipt: window.recoveredReceipt }), titleKey);
        assert.equal(done.id, null);
        assert.deepEqual(done.receipt, { ...original.receipt, state: "recovered", outcome: "applied", error: null });
        assert.deepEqual(done.calls.filter(c => /title_progress_(edit|recover)$/.test(c.method)),
          [original.edits[0], { method: "runtime.title_progress_recover", params: { operation_id: original.id } }]);
        assert.ok(done.calls.filter(c => c.method === "runtime.title_progress_status" &&
          c.params.operation_id === original.id).length >= 2);
        currentChecks.push({ build, locale, insertion: !!v.insert, id: v.id, key: v.key, fame: v.fame, credit: v.credit,
          consent: gained, target: v.target, edits: 1, recoveries: 1, calls: done.calls.length });
      }
    }
  }
  assert.equal(currentChecks.length, 30);
  assert.equal(currentChecks.filter(c => c.insertion).length, 6);
  checks.push("both-current-catalogs-three-locales-zero-event-defeat-gap-missing-cap-lost-reply-remount");
  await page.evaluate(() => window.setLocale("zh-CN"));
  await page.goto("http://127.0.0.1:1/?save");
  await page.addScriptTag({content:js,type:"module"});
  await page.getByText("存档模式仅供查看。").waitFor();
  assert.equal(await page.evaluate(()=>window.__calls.length),0);
  checks.push("save-view-no-ipc");

  assert.deepEqual(errors, [], `Console/page errors: ${errors.join("; ")}`);

  const result = {
    status: "passed",
    titles: 477,
    locales: ["zh-CN", "en-US", "ja-JP"],
    categories: CATEGORIES,
    checks,
    boundary: "Synthetic Chromium fixtures only, no native dispatch or live game access",
    currentChecks,
    ipcCallsCount: afterSeal.length + currentChecks.reduce((sum, item) => sum + item.calls, 0),
    geometry, matrixCells:geometry.filter(cell=>cell.stage==="browse").length,
    titleEdits:currentChecks.length+mutations.filter(c=>c.method==="runtime.title_progress_edit").length,
    titleRecoveries:currentChecks.length+afterSeal.filter(c=>c.method==="runtime.title_progress_recover").length,
    projection:projectionText,
    forbiddenCalls: forbidden.length,
    consoleErrors: errors.length,
  };
  await writeFile(join(outputDir, "result.json"), JSON.stringify(result, null, 2) + "\n", "utf8");
  await writeFile(join(outputDir,"verify-prestige-report.json"),JSON.stringify(result,null,2)+"\n","utf8");
  console.log(JSON.stringify({...result,geometry:geometry.length}));
} catch (err) {
  console.error("Verify failed. Console/page errors:", errors);
  throw err;
} finally {
  await browser.close();
}
