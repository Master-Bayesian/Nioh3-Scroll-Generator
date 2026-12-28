// Run from the repository root. No installed game, native host or save required.
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { build } from "esbuild";
import { chromium } from "playwright";

const outDirArgIndex = process.argv.indexOf("--out-dir");
const outputDir =
  outDirArgIndex >= 0 && process.argv[outDirArgIndex + 1]
    ? process.argv[outDirArgIndex + 1]
    : process.env.NIOH3_UI_OUTPUT || "D:\\Nioh3_v080_deliverables\\tmp\\verify-grace-seeker";

// Keep the real component and operation controller. Replace only the desktop
// transport, including job polling and cancellation, with synthetic replies.
const bundle = await build({
  stdin: {
    resolveDir: process.cwd(),
    loader: "tsx",
    contents: `
      import React from "react";
      import { createRoot } from "react-dom/client";
      import { GraceSeeker } from "./apps/workshop/GraceSeeker";
      import { setUiLocale } from "./apps/workshop/presentation";
      import "./apps/workshop/style.css";
      import "./apps/workshop/arc.css";

      const row = { slot_index: 6, level: 185, plus: 37, effects: [
        { index: 0, effect_id: 1 }, { index: 2, effect_id: 2 }, { index: 5, effect_id: 5 },
      ] };
      const names = ["", "坚忍度", "攻击力", "", "", "少彦名", "大国主", "思兼神", "天手力男", "精力", "月读"];
      const preview = { grace_slot: 5, sequence: [5, 6, 7, 8], cycle_start: 2,
        targets: [5, 6, 7, 8, 10], editable_mask: 4, status: "preview", moves: [] };
      const running = { job_id: "a".repeat(32), kind: "save.grace_search",
        state: "running", sequence: 1, cancellable: true, progress: null, result: null, error: null };
      window.calls = [];
      window.cancelled = [];
      let active = running;
      window.setLocale = setUiLocale;
      window.operations = {
        async execute(request) {
          window.calls.push(request);
          const { target, replace_mask } = request.params;
          if (window.scenario === "stale") return { ...running, state: "failed",
            error: { code: "GRACE_STALE", message: "GRACE_STALE" } };
          if (window.scenario === "slow" || window.scenario === "delayed") {
            active = { ...running, job_id: String(window.cancelled.length + 1).repeat(32) };
            if (window.scenario === "delayed") await new Promise(resolve => { window.release = resolve; });
            return active;
          }
          if (window.scenario === "locked")
            return { ...preview, status: "locked", cycle_start: -1, sequence: [5] };
          if (window.scenario === "restricted")
            return { ...preview, status: "restricted", cycle_start: -1, sequence: [5] };
          if (!target) return preview;
          if (target === 5) return { ...preview, status: "found" };
          if (!replace_mask) return { ...preview, status: "unreachable" };
          return { ...preview, status: "found", moves: [
            { slot: 2, effect: 9, value: 10, next: 7 },
            { slot: 5, effect: 7, value: 0, next: 8 },
          ] };
        },
        snapshot: async () => { window.observedId = active.job_id; return active; },
        cancel: async (role, id) => {
          window.cancelled.push(id);
          return { ...active, sequence: 2, state: "completed", result: { ...preview, status: "found", moves: [{slot:2,effect:9,value:10,next:7}] } };
        },
        current: async () => ({ job: null, busy: false }),
      };
      const root = createRoot(document.getElementById("root"));
      window.unmount = () => root.unmount();
      root.render(
        <div style={{ padding: "24px", maxWidth: "420px" }}>
          <GraceSeeker row={row} saveId={"a".repeat(32)} digest={"B".repeat(64)}
            title="测试装备" busy={false} effectText={id => names[id] || ""} />
        </div>
      );
    `,
  },
  plugins: [
    {
      name: "save-observer",
      setup(builder) {
        builder.onResolve({ filter: /^\.\/save-workspace$/ }, () => ({
          path: "observer",
          namespace: "test",
        }));
        builder.onLoad({ filter: /.*/, namespace: "test" }, () => ({
          resolveDir: process.cwd(),
          contents: `
            import { OperationController } from "./apps/desktop/src/operation-controller";
            export const saveObserver = window.observer = new OperationController("save",
              new Proxy({}, { get: (_, method) => window.operations[method] }));
          `,
        }));
      },
    },
  ],
  bundle: true,
  write: false,
  outdir: "out",
  loader: { ".woff2": "dataurl" },
  external: ["game-reference.png"],
});

await mkdir(outputDir, { recursive: true });
const browser = await chromium.launch();
const localeChecks = [];
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  const errors = [];
  const consoleErrors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
  });
  page.setDefaultTimeout(5000);
  await page.route("http://grace-seeker.test/", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      body: '<!doctype html><html lang="zh-CN" data-theme="light" data-accent="vermilion" data-surface="workshop"><body><div id="root"></div></body></html>',
    }),
  );
  await page.goto("http://grace-seeker.test/");
  for (const file of bundle.outputFiles) {
    if (file.path.endsWith(".css")) await page.addStyleTag({ content: file.text });
    else await page.addScriptTag({ content: file.text });
  }
  const click = (name) => page.getByRole("button", { name, exact: true }).click();
  const scenario = (name) =>
    page.evaluate((value) => {
      window.scenario = value;
    }, name);
  const search = () => click("搜索最短路径");
  const target = page.locator("#grace-target");
  const slots = page.locator(".grace-slots input");
  const moves = page.locator(".grace-seeker li");
  const launcher = page.locator(".grace-seeker-launch");

  // Main zh-CN flow
  await click("恩宠搜索");
  await page.waitForSelector(".grace-slots");
  assert.match(await page.locator(".grace-chain").innerText(), /循环周期\s*2/);
  assert.match(
    await page.locator(".grace-seeker").innerText(),
    /只读取已保存的装备/,
  );
  assert.match(
    await page.locator(".grace-seeker").innerText(),
    /显示的是工具算出的最短做法/,
  );
  assert.equal(await slots.count(), 2);
  assert(await slots.first().isDisabled());
  assert(await slots.last().isChecked());
  await target.selectOption("5");
  await search();
  await page.getByText("当前已是目标恩宠。").waitFor();
  await target.selectOption("10");
  await search();
  await page.getByText(/在当前保护设置下/).waitFor();
  await slots.last().uncheck();
  await target.selectOption("7");
  await search();
  await moves.nth(1).waitFor();
  assert.match(await moves.first().textContent(), /攻击力.*精力.*思兼神/);
  assert.match(await moves.last().textContent(), /少彦名.*思兼神/);
  assert.deepEqual(await page.evaluate(() => window.calls.at(-1).params), {
    save_id: "a".repeat(32),
    source_sha256: "B".repeat(64),
    slot_index: 6,
    target: 7,
    replace_mask: 4,
  });

  await page.screenshot({ path: join(outputDir, "grace-seeker-route-zh-CN.png") });

  // Locale sweep while dialog is open with found route
  for (const [locale, expectedHeading] of [
    ["zh-CN", "恩宠搜索"],
    ["en-US", "Grace Seeker"],
    ["ja-JP", "恩寵検索"],
  ]) {
    await page.evaluate((loc) => window.setLocale(loc), locale);
    await page.waitForTimeout(50);
    const heading = await page.locator("#grace-title").innerText();
    assert.equal(heading, expectedHeading);
    const overflow = await page.locator("dialog").evaluate((d) => ({
      scrollWidth: d.scrollWidth,
      clientWidth: d.clientWidth,
    }));
    assert(overflow.scrollWidth <= overflow.clientWidth + 1, `${locale} horizontal overflow`);
    await page.screenshot({ path: join(outputDir, `grace-seeker-${locale}.png`) });
    localeChecks.push({ locale, heading, ...overflow });
  }
  await page.evaluate(() => window.setLocale("zh-CN"));

  for (const width of [1366, 1280, 600, 390]) {
    await page.setViewportSize({ width, height: 700 });
    assert(await page.locator("dialog").evaluate((d) => d.scrollWidth <= d.clientWidth + 1));
  }
  await slots.last().check();
  assert.equal(await moves.count(), 0);
  await scenario("slow");
  await search();
  await click("取消搜索");
  await page.getByText("搜索已取消。").waitFor();
  await page.waitForFunction(() => window.cancelled.length === 1);
  for (const action of ["escape", "button"]) {
    await scenario("delayed");
    await search();
    await page.waitForFunction(() => !!window.release);
    if (action === "escape") await page.keyboard.press("Escape");
    else await click("取消搜索");
    await page.evaluate(() => { window.release(); window.release = null; });
    await page.waitForFunction(() => window.observer.getSnapshot().phase === "completed");
    await page.getByText("搜索已取消。").waitFor();
    assert.equal(await moves.count(), 0);
  }
  assert.deepEqual(await page.evaluate(() => window.cancelled), ["1", "2", "3"].map(id => id.repeat(32)));
  await scenario("stale");
  await search();
  await page.getByText(/存档已更新/).waitFor();
  assert(await target.isHidden());
  await click("关闭");
  assert(await launcher.evaluate((el) => document.activeElement === el));
  await scenario("locked");
  await click("恩宠搜索");
  await page.getByText(/恩宠已锁定/).waitFor();
  assert(await target.isHidden());
  await click("关闭");
  await scenario("restricted");
  await click("恩宠搜索");
  await page.getByText(/不在可加工范围内/).waitFor();
  assert(await target.isHidden());
  await click("关闭");
  assert(await page.locator("dialog").isHidden());
  assert(await page.evaluate(() => window.calls.every((c) => c.method === "save.grace_search")));
  await scenario("slow");
  await page.evaluate(() => {
    window.observer.run(() => window.operations.execute({ method: "save.grace_search", params: {} }));
  });
  await page.waitForFunction(() => window.observer.getSnapshot().phase === "running");
  await click("恩宠搜索");
  await page.waitForFunction(() => window.observedId === "4".repeat(32));
  await page.evaluate(() => window.unmount());
  assert.equal(await page.evaluate(() => window.cancelled.length), 3);
  await page.evaluate(() => window.observer.cancel());
  await page.waitForFunction(() => window.observer.getSnapshot().phase === "idle");
  assert.deepEqual(await page.evaluate(() => window.cancelled), ["1", "2", "3", "4"].map(id => id.repeat(32)));
  assert.deepEqual(errors, []);
  assert.deepEqual(consoleErrors, []);
} finally {
  await browser.close();
}

await writeFile(
  join(outputDir, "grace-seeker-ui.json"),
  JSON.stringify({ pass: true, locales: localeChecks, outputDir }, null, 2) + "\n",
);
console.log("Grace Seeker UI regression passed.");
