// The optional tip line: where it may appear, what it opens, and the one opt-out that covers every prompt.
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";
import { installLoadoutFixture } from "./loadout-fixture.mjs";

const base = resolve(process.env.NIOH3_CI_TASK_OUTPUT || "D:/Nioh3_v080_deliverables/deliverables/support-prompts");
await mkdir(base, { recursive: true });
const out = await mkdtemp(join(base, "run-"));
const compiled = await build({
  stdin: { contents: "import {markUnavailable} from './apps/tauri/pc30001-data'; require('./apps/workshop/main'); markUnavailable('');",
    resolveDir: process.cwd(), loader: "ts" },
  bundle: true, write: false, outdir: out, platform: "browser", format: "iife", minify: true, jsx: "transform",
  jsxFactory: "localizedElement", tsconfigRaw: { compilerOptions: { jsx: "react", jsxFactory: "localizedElement" } },
  inject: ["apps/workshop/presentation-jsx.ts"], external: ["game-reference.png"], loader: { ".woff2": "dataurl" },
  define: { "process.env.NODE_ENV": '"production"' },
});
const asset = suffix => compiled.outputFiles.find(f => f.path.endsWith(suffix)).text;
const html = '<!doctype html><html><head><meta charset="UTF-8"><style>' + asset(".css") +
  '</style></head><body><div id="root"></div><script>' + asset(".js").replaceAll("</script", "<\\/script") + "</script></body></html>";
const messages = JSON.parse(await readFile(new URL("./ui-locales.json", import.meta.url), "utf8")).ui;
const copy = (locale, key) => locale === "zh-CN" ? key : messages[key][locale === "en-US" ? 0 : 1];

const report = { boundary: "Scripted Chromium, production Workshop components, synthetic save and runtime bridge", checks: [], errors: [], screenshots: [], pass: false };
const check = (name, value) => { assert.ok(value, name); report.checks.push(name); };
const browser = await chromium.launch();


async function open({ locale = "zh-CN", width = 1280, height = 800, phase = "available", history = null, linkFails = false } = {}) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.setDefaultTimeout(8000);
  page.on("pageerror", e => report.errors.push(e.message));
  await page.route("**/*", route => route.fulfill({ contentType: "text/html", body: html }));
  await page.addInitScript(installLoadoutFixture, { locale, scale: 100 });
  await page.addInitScript(({ phase, history, linkFails }) => {
    // The fixture may clear storage on load; an opt-out made on the page must survive a reload.
    const kept = history ?? sessionStorage.getItem("kept-history");
    if (kept) localStorage.setItem("nioh3-support-prompts", kept);
    window.addEventListener("pagehide", () => sessionStorage.setItem("kept-history", localStorage.getItem("nioh3-support-prompts") ?? ""));
    window.openedLinks = [];
    window.review.openLink = async name => { window.openedLinks.push(name); if (linkFails) throw new Error("OPEN_FAILED"); };
    window.review.update = async () => ({ phase, version: "0.8.39", channel: "stable", generation: 1, canDownload: true, canApply: false,
      canCheck: true, notes: phase === "available" ? "修好了称号进度卡住的问题。" : undefined });
  }, { phase, history, linkFails });
  await page.goto("http://workshop.test/");
  await page.locator(".icon-button.settings").waitFor();
  await page.evaluate(() => document.fonts.ready);
  return page;
}
const tip = page => page.locator('dialog[open] [data-support-prompt="update"]');
const shot = async (page, name) => {
  const path = join(out, name + ".png");
  await page.screenshot({ path, animations: "disabled" });
  report.screenshots.push(path);
};
const fits = (page, selector) => page.locator(selector).evaluate(el => [el, ...el.querySelectorAll("button,h2,h3,p,figure")]
  .every(n => n.scrollWidth <= n.clientWidth + 2));
const images = scope => scope.locator("img").evaluateAll(list => Promise.all(list.map(i => i.decode().then(() => i.getBoundingClientRect().width))));

async function updatePrompt(locale) {
  const page = await open({ locale });
  await tip(page).waitFor();
  check(locale + " update shows one line and no code", await tip(page).locator("img").count() === 0 &&
    await tip(page).locator("button").count() === 2);
  check(locale + " update actions stay available", await page.locator("dialog[open] .update-actions button").count() === 3);
  await shot(page, locale + "-update-line");
  await tip(page).locator(".support-prompt-open").click();
  const widths = await images(tip(page));
  check(locale + " opens both codes large enough to scan", widths.length === 2 && widths.every(w => w >= 150));
  const order = await tip(page).locator("h3 bdi").allTextContents();
  check(locale + " names each recipient, local way first",
    order.join() === (locale === "zh-CN" ? "Saber_Li,MasterBayesian" : "MasterBayesian,Saber_Li"));
  check(locale + " expanded line fits", await fits(page, "dialog[open] .update-panel"));
  await shot(page, locale + "-update-open");
  await tip(page).locator(".support-kofi button").click();
  check(locale + " Ko-fi opens through the host", (await page.evaluate(() => window.openedLinks)).join() === "kofi");
  await tip(page).locator(".support-prompt-stop").click();
  check(locale + " opt-out removes the line", await tip(page).count() === 0);
  await page.reload();
  await page.locator("dialog[open] .update-panel .release-notes").waitFor();
  check(locale + " opt-out survives a restart", await tip(page).count() === 0);
  await page.keyboard.press("Escape");
  await page.locator(".icon-button.settings").click();
  const panel = page.locator(".settings-support");
  await panel.waitFor();
  const settingsWidths = await images(panel);
  check(locale + " Settings keeps its panel after the opt-out", settingsWidths.length === 2 && settingsWidths.every(w => w >= 150) &&
    await panel.locator(".support-kofi button").count() === 1);
  check(locale + " Settings panel fits", await fits(page, ".settings-support"));
  await shot(page, locale + "-settings");
  await page.close();
}

async function quietCases() {
  const noUpdate = await open({ phase: "current" });
  await noUpdate.waitForTimeout(500);
  check("No update, no line", await noUpdate.locator("[data-support-prompt]").count() === 0);
  await noUpdate.close();
  const damaged = await open({ history: "{broken" });
  await damaged.locator("dialog[open] .update-panel .release-notes").waitFor();
  check("Unreadable history stays quiet", await tip(damaged).count() === 0);
  await damaged.close();
  const offline = await open({ linkFails: true });
  await tip(offline).locator(".support-prompt-open").click();
  await tip(offline).locator(".support-kofi button").click();
  await tip(offline).locator('[role="alert"]').waitFor();
  check("A page that cannot open shows its address", (await tip(offline).locator('[role="alert"]').textContent()).includes("https://ko-fi.com/masterbayesian"));
  await offline.close();
}

try {
  await Promise.all([quietCases(), ...["zh-CN", "en-US", "ja-JP"].map(updatePrompt)]);
  assert.deepEqual(report.errors, []);
  report.pass = true;
} catch (error) {
  report.failure = String(error.stack || error);
  for (const [i, page] of browser.contexts().flatMap(c => c.pages()).entries()) await page.screenshot({ path: join(out, `failure-${i}.png`) }).catch(() => {});
  process.exitCode = 1;
} finally {
  await browser.close();
  await writeFile(join(out, "support-prompts.json"), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ pass: report.pass, checks: report.checks.length, failure: report.failure?.slice(0, 900), errors: report.errors.slice(0, 3), out }));
}
