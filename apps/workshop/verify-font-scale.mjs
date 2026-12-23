import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { join, resolve } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";

const repoRoot = resolve(import.meta.dirname, "../..");
const outDir = resolve(process.env.NIOH3_UI_OUTPUT || join(process.env.NIOH3_BUILD_ROOT, "deliverables/font-scale-sweep"));
await mkdir(outDir, { recursive: true });

// Build production Workshop bundle
const built = await build({
  entryPoints: [join(repoRoot, "apps/workshop/main.tsx")],
  bundle: true,
  write: false,
  outdir: "out",
  format: "iife",
  platform: "browser",
  minify: true,
  jsx: "transform",
  jsxFactory: "localizedElement",
  tsconfigRaw: { compilerOptions: { jsx: "react", jsxFactory: "localizedElement" } },
  inject: [join(repoRoot, "apps/workshop/presentation-jsx.ts")],
  loader: { ".woff2": "dataurl" },
  define: { "process.env.NODE_ENV": '"production"' },
});
const js = built.outputFiles.find((f) => f.path.endsWith(".js")).text;
const css = built.outputFiles.find((f) => f.path.endsWith(".css")).text;
const html = `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>${css}</style></head><body><div id="root"></div><script>${js.replaceAll("</script", "<\\/script")}</script></body></html>`;

const server = createServer((_, res) => {
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(html);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}`;

const scales = [80, 100, 125, 150];
const viewports = [
  { width: 1280, height: 720 },
  { width: 1366, height: 768 },
  { width: 1920, height: 1080 },
  { width: 2560, height: 1440 },
  { width: 3840, height: 2160 },
];

const browser = await chromium.launch({ headless: true });
const report = { pass: true, checks: [], fontSizes: {}, affixToggle: null, playerEditorSubtitleRemoved: false };

try {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));

  await page.addInitScript(() => {
    localStorage.setItem("nioh3-ui-locale", "zh-CN");
    localStorage.setItem("nioh3-beta-notice-dismissed", "1");
    localStorage.setItem("nioh3-theme", "light");
  });

  await page.goto(url);
  await page.waitForSelector(".topbar");

  // Dismiss beta notice if present
  const betaBtn = page.locator('[data-action="beta-notice-confirm"]');
  if (await betaBtn.count()) {
    await betaBtn.click();
    await betaBtn.waitFor({ state: "detached" }).catch(() => {});
  }

  // Open settings popup
  await page.locator('.topbar button[aria-label*="设置"], .topbar button:has-text("设置")').first().click();
  await page.waitForSelector('[data-testid="font-scale-slider"]');

  // Verify font scale slider default + persistence across reload
  assert.equal(await page.locator('[data-testid="font-scale-value"]').innerText(), "100%");
  assert.equal(await page.locator('[data-testid="font-scale-reset"]').isDisabled(), true);

  // Verify native affix rarity color toggle exists & defaults ON
  const colorToggle = page.locator('label:has-text("词条原生稀有度配色") input[type="checkbox"]');
  assert.equal(await colorToggle.isChecked(), true);
  assert.equal(await page.evaluate(() => document.documentElement.dataset.affixRarityColors), "on");
  await colorToggle.locator('..').click();
  assert.equal(await page.evaluate(() => document.documentElement.dataset.affixRarityColors), "off");
  assert.equal(await page.evaluate(() => localStorage.getItem("nioh3-native-affix-colors")), "off");
  await colorToggle.locator('..').click();
  assert.equal(await page.evaluate(() => document.documentElement.dataset.affixRarityColors), "on");
  report.affixToggle = { defaultOn: true, togglesOff: true, persistsOff: true, togglesBackOn: true };

  // Probe the actual card cascade on each shipped light surface.
  report.cardInks = await page.evaluate(() => {
    const root = document.documentElement;
    const savedStyle = root.dataset.style;
    const card = document.createElement("article");
    card.className = "scroll";
    document.body.append(card);
    const results = [];
    for (const style of ["default", "sharp"]) {
      root.dataset.style = style;
      for (const [tier, color] of ["white", "yellow", "blue", "purple", "green", "orange"].entries()) {
        const ink = document.createElement("span");
        ink.className = "affix-rarity-ink";
        ink.dataset.affixTier = String(tier);
        const dot = document.createElement("span");
        dot.className = "scroll-effect-rarity";
        dot.dataset.color = color;
        ink.append(dot);
        card.append(ink);
        const expected = document.createElement("span");
        expected.style.color = "var(--affix-tier-" + tier + ")";
        card.append(expected);
        const actual = getComputedStyle(ink).color;
        const light = getComputedStyle(expected).color;
        root.dataset.affixRarityColors = "off";
        const neutral = getComputedStyle(dot).backgroundColor;
        root.dataset.affixRarityColors = "on";
        results.push({ style, tier, actual, light, neutral });
      }
    }
    card.remove();
    if (savedStyle === undefined) delete root.dataset.style;
    else root.dataset.style = savedStyle;
    return results;
  });
  for (const ink of report.cardInks) assert.equal(ink.actual, ink.light);
  assert.equal(new Set(report.cardInks.map(ink => ink.neutral)).size, 1);

  // Set font scale to 125%, reload, verify persistence
  await page.locator('[data-testid="font-scale-slider"]').fill("125");
  await page.locator('[data-testid="font-scale-slider"]').dispatchEvent("input");
  await page.locator('[data-testid="font-scale-slider"]').evaluate((el) => {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(el, "125");
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await page.waitForFunction(() => document.documentElement.dataset.fontScale === "125");
  await page.reload();
  await page.waitForSelector(".topbar");
  const persisted = await page.evaluate(() => ({
    attr: document.documentElement.dataset.fontScale,
    ls: localStorage.getItem("nioh3-font-scale"),
    varVal: getComputedStyle(document.documentElement).getPropertyValue("--ui-font-scale").trim(),
  }));
  assert.equal(persisted.attr, "125");
  assert.equal(persisted.ls, "125");
  assert.equal(persisted.varVal, "1.25");

  // Sweep 80%, 100%, 125%, 150% across 1280x720, 1366x768, 1920x1080, 2560x1440, 3840x2160
  for (const scale of scales) {
    await page.evaluate((s) => {
      localStorage.setItem("nioh3-font-scale", String(s));
      document.documentElement.style.setProperty("--ui-font-scale", String(s / 100));
      document.documentElement.dataset.fontScale = String(s);
    }, scale);
    await page.waitForTimeout(40);
    const bodyPx = await page.evaluate(() => parseFloat(getComputedStyle(document.body).fontSize));
    report.fontSizes[scale] = bodyPx;

    for (const vp of viewports) {
      await page.setViewportSize(vp);
      await page.waitForTimeout(40);
      const metrics = await page.evaluate(() => {
        const overflow = document.documentElement.scrollWidth > window.innerWidth + 1;
        const topbar = document.querySelector(".topbar");
        const navBtns = [...document.querySelectorAll(".nav button")].map((b) => {
          const r = b.getBoundingClientRect();
          return { text: b.textContent?.trim(), left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height };
        });
        let navOverlap = false;
        for (let i = 0; i < navBtns.length; i++) {
          for (let j = i + 1; j < navBtns.length; j++) {
            const a = navBtns[i], b = navBtns[j];
            if (a.w <= 0 || b.w <= 0) continue;
            const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left);
            const oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
            if (ox > 2 && oy > 2) navOverlap = true;
          }
        }
        const topbarRightClip = topbar ? topbar.scrollWidth > topbar.clientWidth + 2 : false;
        const clipped = [];
        for (const selector of [".brand-metadata .credits", ".result-pane>header button", ".nav button"]) {
          const nodes = document.querySelectorAll(selector);
          if (!nodes.length) clipped.push(selector + " missing");
          for (const el of nodes) {
            const range = document.createRange();
            range.selectNodeContents(el);
            const box = el.getBoundingClientRect();
            const parent = el.parentElement.getBoundingClientRect();
            const inside = (a, b) => a.left >= b.left - 1 && a.right <= b.right + 1 &&
              a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
            if (!inside(box, parent) || !box.width || !box.height ||
                [...range.getClientRects()].some(rect => !inside(rect, box))) {
              clipped.push({selector, text: el.textContent, box, parent});
            }
          }
        }
        return { clipped, overflow, navOverlap, topbarRightClip, scrollW: document.documentElement.scrollWidth, innerW: window.innerWidth };
      });
      report.checks.push({ scale, viewport: `${vp.width}x${vp.height}`, ...metrics });
      assert.deepEqual(metrics.clipped, [], JSON.stringify(report.checks.at(-1)));
      assert.equal(metrics.topbarRightClip, false);
      assert.equal(metrics.overflow, false, `Horizontal overflow at scale=${scale}% vp=${vp.width}x${vp.height}: ${JSON.stringify(metrics)}`);
      assert.equal(metrics.navOverlap, false, `Nav overlap at scale=${scale}% vp=${vp.width}x${vp.height}`);
    }
  }

  // Confirm monotonic computed body font-size scaling
  assert.ok(report.fontSizes[80] < report.fontSizes[100], `80% (${report.fontSizes[80]}) < 100% (${report.fontSizes[100]})`);
  assert.ok(report.fontSizes[100] < report.fontSizes[125], `100% (${report.fontSizes[100]}) < 125% (${report.fontSizes[125]})`);
  assert.ok(report.fontSizes[125] < report.fontSizes[150], `125% (${report.fontSizes[125]}) < 150% (${report.fontSizes[150]})`);

  // Save representative screenshots at 1280x720 (80%, 100%, 150%) and 1920x1080 (150%)
  for (const [scale, vp] of [
    [80, { width: 1280, height: 720 }],
    [100, { width: 1280, height: 720 }],
    [150, { width: 1280, height: 720 }],
    [150, { width: 1920, height: 1080 }],
  ]) {
    await page.setViewportSize(vp);
    await page.evaluate((s) => {
      document.documentElement.style.setProperty("--ui-font-scale", String(s / 100));
      document.documentElement.dataset.fontScale = String(s);
    }, scale);
    await page.waitForTimeout(50);
    await page.screenshot({ path: join(outDir, `scale-${scale}-${vp.width}x${vp.height}.png`) });
  }

  // Assert zero redundant subtitle in PlayerEditor source & no page errors
  const { readFile } = await import("node:fs/promises");
  const peSrc = await readFile(join(repoRoot, "apps/workshop/PlayerEditor.tsx"), "utf8");
  assert.ok(!peSrc.includes("查看称号进度，修改恩惠点数、储存精华、武功、武家阶级、常世的残思与修罗血玉。"));
  report.playerEditorSubtitleRemoved = true;
  assert.deepEqual(errors, [], `Page errors: ${errors.join("; ")}`);

  await writeFile(join(outDir, "font-scale-sweep.json"), JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify({ pass: true, fontSizes: report.fontSizes, checkCount: report.checks.length }));
} finally {
  await browser.close();
  server.close();
}
