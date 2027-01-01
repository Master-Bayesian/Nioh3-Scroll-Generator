// The equipment optimizer entry: navigation, waiting for a save, live mode and every blocked state.
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";
import { installLoadoutFixture } from "./loadout-fixture.mjs";

const base = resolve(process.env.NIOH3_CI_TASK_OUTPUT || "D:/Nioh3_v080_deliverables/deliverables/optimizer-entry");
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

async function open({ locale = "zh-CN", width = 1600, height = 1000, scale = 100, game = "3.1.1.0", saves = true } = {}) {
  const page = await browser.newPage({ viewport: { width, height } });
  page.setDefaultTimeout(8000);
  page.on("pageerror", e => report.errors.push(e.message));
  await page.route("**/*", route => route.fulfill({ contentType: "text/html", body: html }));
  await page.addInitScript(installLoadoutFixture, { locale, scale });
  await page.addInitScript(({ game, saves }) => {
    window.hasSaves = saves;
    window.failIndex = false;
    const execute = window.operations.execute;
    window.operations.execute = async command => {
      if (command.method === "save.loadout_index" && window.failIndex) throw new Error("LOADOUT_STALE");
      const reply = await execute(command);
      if (command.method === "save.discover" && !window.hasSaves) reply.saves = [];
      if (reply.result?.loadout_index) reply.result.loadout_index.build = game;
      if (reply.result?.loadout_detail) reply.result.loadout_detail.package.build = game;
      return reply;
    };
  }, { game, saves });
  await page.goto("http://workshop.test/");
  await page.locator('nav.nav [data-page="optimizer"]').waitFor();
  await page.evaluate(() => document.fonts.ready);
  return page;
}
const entry = page => page.locator('nav.nav [data-page="optimizer"]');
const gate = (page, name) => page.locator(`.wo-entry[data-gate="${name}"]`).waitFor();
const hint = page => page.locator("#wo-entry-hint").textContent();
const dialog = page => page.locator('dialog[open].co-dialog, dialog[open].wo-dialog');
const shot = async (page, name) => {
  const path = join(out, name + ".png");
  await page.screenshot({ path, animations: "disabled" });
  report.screenshots.push(path);
};

async function directOpen() {
  const page = await open();
  await shot(page, "navigation");
  await entry(page).click();
  await dialog(page).waitFor();
  check("One click from the search page opens the optimizer", await page.locator('.character-sections .active').textContent().then(t => t.startsWith("配装")));
  await shot(page, "opened");
  await page.keyboard.press("Escape");
  await dialog(page).waitFor({ state: "detached" });
  await gate(page, "ready");
  check("Closing it does not reopen it", await dialog(page).count() === 0);
  await shot(page, "ready");
  await page.locator(".character-sections button").nth(0).click();
  await page.locator(".character-sections button").nth(2).click();
  await gate(page, "ready");
  check("Opening Loadouts by hand does not open the optimizer", await dialog(page).count() === 0);
  await page.locator(".character-sections button").nth(1).click();
  await entry(page).click();
  await dialog(page).waitFor();
  check("The entry works from another equipment section", true);
  await page.keyboard.press("Escape");
  await dialog(page).waitFor({ state: "detached" });
  await entry(page).click();
  await dialog(page).waitFor();
  check("The entry works again on the same page", true);
  await page.keyboard.press("Escape");
  await page.locator("nav.nav > button").nth(0).click();
  await page.locator("nav.nav > button").nth(4).click();
  await page.locator(".character-sections").waitFor();
  check("An ordinary visit starts on existing items", await page.locator(".character-sections button").nth(0).getAttribute("aria-pressed") === "true");
  await page.close();
}

async function liveMode() {
  const page = await open();
  await page.locator("nav.nav > button").nth(4).click();
  await page.locator(".character-modes button").nth(0).click();
  await page.locator(".character-modes button.active").nth(0).waitFor();
  await entry(page).click();
  await gate(page, "live");
  check("Live mode shows a disabled entry and its reason", await page.locator(".wo-open").isDisabled() && (await hint(page)).includes("请先改用存档文件"));
  await shot(page, "live");
  await page.locator(".wo-use-save").click();
  await dialog(page).waitFor();
  check("Switching to the save file opens the requested optimizer", await page.locator(".character-modes button").nth(1).getAttribute("class") === "active");
  await page.close();
}

async function blockedStates() {
  const none = await open({ saves: false });
  await entry(none).click();
  await gate(none, "choose_save");
  check("No save names the next step", (await hint(none)).includes("请先在上方“目标存档”里选好角色存档"));
  check("No save is not reported as an error", await none.locator(".save-picker [role=alert]").count() === 0);
  await shot(none, "choose-save");
  await none.close();

  const old = await open({ game: "3.0.2.0" });
  await entry(old).click();
  await gate(old, "old_game");
  check("An old game names the supported version", (await hint(old)).includes("3.1.1.0") && await dialog(old).count() === 0);
  await old.close();

  const failed = await open();
  await failed.evaluate(() => { window.failIndex = true; });
  await entry(failed).click();
  await gate(failed, "read_failed");
  check("A failed read asks for a reload", (await hint(failed)).includes("重新读取"));
  await failed.evaluate(() => { window.failIndex = false; });
  await failed.locator(".character-toolbar > button").first().click();
  await dialog(failed).waitFor();
  check("A successful reload opens the requested optimizer", true);
  await failed.close();
}

async function layout(locale, sizes) {
  for (const [width, height, scale] of sizes) {
    const page = await open({ locale, width, height, scale });
    const metrics = await page.evaluate(() => {
      const buttons = [...document.querySelectorAll("nav.nav > button")];
      const boxes = [...buttons, ...document.querySelectorAll(".toplinks button, .toplinks a")].map(b => b.getBoundingClientRect()).filter(r => r.width);
      const overlap = boxes.some((a, i) => boxes.slice(i + 1).some(b =>
        Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 2));
      return { overlap, clipped: buttons.filter(b => b.scrollWidth > b.clientWidth + 1).length, rows: new Set(buttons.map(b => Math.round(b.getBoundingClientRect().top))).size,
        out: boxes.some(r => r.left < -1 || r.right > innerWidth + 1), layout: document.querySelector(".topbar").dataset.layout, height: document.querySelector(".topbar").clientHeight };
    });
    const id = [locale, width, scale].join("-");
    (report.layout ??= {})[id] = metrics;
    if (scale === 100) await shot(page, "bar-" + id);
    check("Top bar fits " + id + " " + JSON.stringify(metrics), !metrics.overlap && !metrics.clipped && !metrics.out);
    await entry(page).click();
    await dialog(page).waitFor();
    await page.keyboard.press("Escape");
    await gate(page, "ready");
    const side = await page.evaluate(() => [...document.querySelectorAll(".wo-entry, .wo-entry *")].filter(n => n.scrollWidth > n.clientWidth + 1 && n.clientWidth).length);
    check("Entry text fits " + id, side === 0 && await hint(page) === copy(locale, "从你已有的装备里挑出伤害最高的搭配，不会改存档。"));
    await page.close();
  }
}

try {
  const sizes = [[1100, 740, 100], [1280, 800, 100], [1600, 1000, 100], [1920, 1080, 100], [1280, 800, 150]];
  await Promise.all([directOpen(), liveMode(), blockedStates()]);
  await Promise.all(["zh-CN", "en-US", "ja-JP"].map(locale => layout(locale, sizes)));
  assert.deepEqual(report.errors, []);
  report.pass = true;
} catch (error) {
  report.failure = String(error.stack || error);
  for (const [i, page] of browser.contexts().flatMap(c => c.pages()).entries()) await page.screenshot({ path: join(out, `failure-${i}.png`) }).catch(() => {});
  process.exitCode = 1;
} finally {
  await browser.close();
  await writeFile(join(out, "optimizer-entry.json"), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ pass: report.pass, checks: report.checks.length, failure: report.failure?.slice(0, 900), errors: report.errors.slice(0, 3), layout: report.layout, out }));
}
