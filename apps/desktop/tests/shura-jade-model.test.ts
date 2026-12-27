import assert from "node:assert/strict";
import {existsSync, readFileSync} from "node:fs";
import {build} from "esbuild";
import {chromium} from "playwright";
import {test} from "node:test";
import type {ShuraJadeValues} from "../../../packages/contracts/player-editor";
import rules from "../../../packages/contracts/shura-jade-rules.json";
import extension from "../../../packages/contracts/player-editor-extension.json";
import localeData from "../../workshop/ui-locales.json";
import {jadeGainAvailability, jadeGainMessages, jadeProgress, previewJadeGain} from "../../workshop/shura-jade-model";

const before: ShuraJadeValues = {
  owned: true, quantity: 54, count_a: 224, count_b: 224, stat: "224",
  unlocked: false, notification_pending: false, paid: 150, available: 74, ...jadeProgress(224),
};

test("Set 2 gains exactly seven across all four balances and sets the notification", () => {
  const result = previewJadeGain(before, "7");
  assert.equal(result.kind, "preview");
  if (result.kind !== "preview") return;
  const after = result.after;
  assert.deepEqual([after.quantity, after.count_a, after.count_b, after.stat], [61, 231, 231, "231"]);
  assert.deepEqual([after.available, after.cumulative_tier, after.next_threshold, after.attack_bonus, after.defense_bonus],
    [81, 22, 257, 33, 33]);
  assert.equal(after.notification_pending, true);
  assert.equal(before.notification_pending, false);
  const pending = previewJadeGain({...before, notification_pending: true}, "7");
  assert.equal(pending.kind === "preview" && pending.after.notification_pending, true);
});

test("raw acquisition count can exceed the final tier threshold", () => {
  const result = previewJadeGain({...before, quantity: 0, count_b: 9998}, "5");
  assert.equal(result.kind, "preview");
  if (result.kind !== "preview") return;
  assert.deepEqual([result.after.quantity, result.after.count_b, result.after.cumulative_tier,
    result.after.next_threshold, result.after.attack_bonus, result.after.defense_bonus], [5, 10003, 100, null, 150, 150]);
  for (const [count, tier] of [[206, 20], [207, 21], [230, 21], [231, 22], [256, 22], [257, 23], [9998, 99], [9999, 100]]) {
    assert.equal(jadeProgress(count).cumulative_tier, tier);
  }
});

test("gain refuses missing evidence and never clamps a proposed delta", () => {
  for (const [change, code] of [
    [{quantity: null}, "JADE_STACK_ABSENT"],
    [{quantity: 9998}, "JADE_HELD_CAPACITY"],
    [{paid: null}, "JADE_LEDGER_UNAVAILABLE"],
    [{count_a: 149}, "JADE_BUDGET_UNDERFLOW"],
    [{merchant_spent: 75}, "JADE_BUDGET_UNDERFLOW"],
    [{stat: null}, "JADE_STAT_UNAVAILABLE"],
    [{notification_pending: null}, "JADE_NOTIFICATION_UNAVAILABLE"],
    [{count_a: rules.availableCap + 150}, "JADE_OVERFLOW"],
    [{count_b: 2 ** 32 - 1}, "JADE_OVERFLOW"],
    [{stat: "18446744073709551615"}, "JADE_OVERFLOW"],
  ] as const) {
    const result = previewJadeGain({...before, ...change}, "5");
    assert.equal(result.kind === "blocked" && result.code, code);
  }
  assert.deepEqual(jadeGainAvailability({...before, quantity: 9998}), {kind: "ready", maximum: 1});
  assert.deepEqual(previewJadeGain({...before, quantity: 9998}, "5"),
    {kind: "blocked", code: "JADE_HELD_CAPACITY", maximum: 1});
});

test("PC 3.1.1.0 merchant_spent subtracts from projected available balance and guards underflow", () => {
  const withMerchant: ShuraJadeValues = { ...before, merchant_spent: 24, available: 50 };
  const preview = previewJadeGain(withMerchant, "7");
  assert.equal(preview.kind, "preview");
  if (preview.kind !== "preview") return;
  assert.equal(preview.after.count_a, 231);
  assert.equal(preview.after.merchant_spent, 24);
  assert.equal(preview.after.available, 57);
  // count_a = 173 < paid (150) + merchant_spent (24) = 174 -> underflow
  assert.deepEqual(jadeGainAvailability({ ...withMerchant, count_a: 173 }), {
    kind: "blocked", code: "JADE_BUDGET_UNDERFLOW", maximum: 0,
  });
  // count_a = 174 == paid + merchant_spent -> ready with available = 0
  const exactZero = previewJadeGain({ ...withMerchant, count_a: 174, available: 0 }, "5");
  assert.equal(exactZero.kind, "preview");
  if (exactZero.kind === "preview") assert.equal(exactZero.after.available, 5);
  const copy = localeData.ui as Record<string, string[]>;
  assert.equal(copy["修罗商人已消耗"]?.length, 2);
  assert.equal(copy["可用血玉石等于强化总额度减去战界恩惠已消耗与修罗商人已消耗之和。"]?.length, 2);
  assert.equal(copy["实时模式（PC 3.0.2.0 / 3.1.1.0）"]?.length, 2);
});

test("wire decimal bounds agree with the shared gain rules", () => {
  for (const branch of extension.requests.filter(request =>
    ["save.shura_jade_prepare", "runtime.shura_jade_edit"].includes(request.properties.method.const))) {
    const properties = branch.properties.params.oneOf?.[1]?.properties;
    assert.ok(properties && "delta" in properties);
    const schema = properties.delta;
    assert.ok(schema);
    const pattern = new RegExp(schema.pattern);
    for (const value of [rules.minDelta, rules.maxDelta]) assert.match(String(value), pattern);
    for (const value of [rules.minDelta - 1, rules.maxDelta + 1]) assert.doesNotMatch(String(value), pattern);
  }
});

test("gain refusal messages resolve in English and Japanese", () => {
  const copy = localeData.ui as Record<string, string[]>;
  for (const message of Object.values(jadeGainMessages)) {
    assert.equal(copy[message]?.length, 2, message);
    assert.ok(copy[message].every(translation => translation.trim() && translation !== message), message);
  }
});

test("the Jade item shortcut targets the initial Player Editor tab without replacing stack edits", () => {
  const source = (name: string) => readFileSync(new URL("../../workshop/" + name + ".tsx", import.meta.url), "utf8");
  const items = source("CharacterEditor");
  assert.match(items, /SHURA_BLOOD_JADE_ITEM_ID = 0x6a7f/);
  assert.match(items, /itemRow.item_id === SHURA_BLOOD_JADE_ITEM_ID[\s\S]*?不会增加战界恩惠[\s\S]*?blocksNavigation\(\)[\s\S]*?onOpenShuraJade\(mode\)[\s\S]*?前往「修罗血玉」同步修改[\s\S]*?onClick=\{applyItems\}/);
  assert.match(source("main"), /setPlayerStart\("shura_jade"\).*setPage\("player"\)/);
});

test("returning to a previously selected save clears Jade drafts and the preview", {
  skip: existsSync(chromium.executablePath()) ? false : "Chromium fixture browser is not installed",
  timeout: 30_000,
}, async () => {
  const bundle = await build({
    stdin: {
      resolveDir: process.cwd(),
      contents: [
        'import React from "react";',
        'import {createRoot} from "react-dom/client";',
        'import {PlayerEditor} from "./apps/workshop/PlayerEditor";',
        'createRoot(document.getElementById("root")).render(React.createElement(PlayerEditor, {initialSection: "shura_jade"}));',
      ].join("\n"),
    },
    bundle: true, write: false, format: "iife", loader: {".css": "empty"},
  });
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({locale: "zh-CN"});
    await page.addInitScript(jade => {
      const saves = ["A", "B"].map((save_id, save_slot) => ({
        save_id, save_slot, account_id: "fixture", path: "D:/fixture/save.bin",
      }));
      Object.assign(window, {
        nioh: {}, review: {},
        operations: {
          async execute({method, params}: {method: string; params: {save_id?: string}}) {
            const source = {save_id: params.save_id, source_sha256: params.save_id, snapshot_id: params.save_id};
            if (method === "save.discover") return {saves};
            if (method === "save.inventory") return {...source, account_id: "fixture", entries: [], empty_slots: 0};
            if (method === "save.operations") return {operations: []};
            if (method === "save.shura_jade_snapshot") return {...source, shura_jade: jade};
            throw Error("Unexpected fixture operation " + method);
          },
        },
      });
    }, before);
    await page.route("http://jade.fixture/**", route => {
      if (route.request().url().endsWith("/jade.js")) {
        return route.fulfill({contentType: "application/javascript", body: bundle.outputFiles[0].text});
      }
      return route.fulfill({
        contentType: "text/html",
        body: '<meta charset="utf-8"><div id="root"></div><script src="/jade.js"></script>',
      });
    });
    await page.goto("http://jade.fixture/");
    await page.locator('#player-shura-jade-tab[aria-selected="true"]').waitFor();
    const picker = page.getByLabel("自动检测的存档");
    const read = page.getByRole("button", {name: "读取修罗血玉"});
    const gain = page.getByRole("textbox", {name: "增加数量"});
    const advanced = page.getByRole("textbox", {name: "新数值"});
    const preview = page.getByRole("heading", {name: "增加后预览"});
    await picker.selectOption("A");
    await read.click();
    await gain.fill("7");
    await preview.waitFor();
    await page.getByText("高级：单项微调").click();
    await advanced.fill("299");
    await picker.selectOption("B");
    const confirm = page.locator("dialog.review-departure");
    await confirm.waitFor();
    await page.keyboard.press("Escape");
    await confirm.waitFor({state:"detached"});
    assert.equal(await picker.inputValue(), "A");
    assert.equal(await advanced.inputValue(), "299");
    assert.equal(await gain.inputValue(), "7");
    await picker.selectOption("B");
    await confirm.locator('[data-action="discard-unsubmitted"]').click();
    await page.waitForFunction(() => document.querySelector<HTMLSelectElement>('select[aria-label="自动检测的存档"]')?.value === "B");
    await picker.selectOption("A");
    assert.equal(await gain.count(), 0);
    assert.equal(await preview.count(), 0);
    await read.click();
    await gain.waitFor();
    assert.equal(await gain.inputValue(), "");
    await page.getByText("高级：单项微调").click();
    assert.equal(await advanced.inputValue(), "224");
    assert.equal(await preview.count(), 0);
  } finally {
    await browser.close();
  }
});

test("ShuraJadeEditor displays merchant_spent and blocks count_a underflow below paid + merchant_spent", {
  skip: existsSync(chromium.executablePath()) ? false : "Chromium fixture browser is not installed",
  timeout: 30_000,
}, async () => {
  const jade311: ShuraJadeValues = { ...before, merchant_spent: 24, available: 50 };
  const bundle = await build({
    stdin: {
      resolveDir: process.cwd(),
      contents: [
        'import React from "react";',
        'import {createRoot} from "react-dom/client";',
        'import {PlayerEditor} from "./apps/workshop/PlayerEditor";',
        'createRoot(document.getElementById("root")).render(React.createElement(PlayerEditor, {initialSection: "shura_jade"}));',
      ].join("\n"),
    },
    bundle: true, write: false, format: "iife", loader: {".css": "empty"},
  });
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({locale: "zh-CN"});
    await page.addInitScript(jade => {
      const saves = [{save_id: "A", save_slot: 0, account_id: "fixture", path: "D:/fixture/save.bin"}];
      Object.assign(window, {
        nioh: {}, review: {},
        operations: {
          async execute({method, params}: {method: string; params: {save_id?: string}}) {
            const source = {save_id: params.save_id, source_sha256: "a".repeat(64), snapshot_id: "snap-1"};
            if (method === "save.discover") return {saves};
            if (method === "save.inventory") return {...source, account_id: "fixture", entries: [], empty_slots: 0};
            if (method === "save.operations") return {operations: []};
            if (method === "save.shura_jade_snapshot") return {...source, shura_jade: jade};
            throw Error("Unexpected fixture operation " + method);
          },
        },
      });
    }, jade311);
    await page.route("http://jade311.fixture/**", route => {
      if (route.request().url().endsWith("/jade.js")) {
        return route.fulfill({contentType: "application/javascript", body: bundle.outputFiles[0].text});
      }
      return route.fulfill({
        contentType: "text/html",
        body: '<meta charset="utf-8"><div id="root"></div><script src="/jade.js"></script>',
      });
    });
    await page.goto("http://jade311.fixture/");
    await page.getByLabel("自动检测的存档").selectOption("A");
    await page.getByRole("button", {name: "读取修罗血玉"}).click();
    await page.getByText("修罗商人已消耗", { exact: true }).waitFor();
    const merchantValue = await page.locator("dt", {hasText: "修罗商人已消耗"}).locator("+ dd").textContent();
    assert.equal(merchantValue, "24");
    await page.getByText("高级：单项微调").click();
    await page.getByRole("textbox", {name: "新数值"}).fill("170");
    await page.getByRole("button", {name: "核对修改"}).click();
    await page.getByText(jadeGainMessages.JADE_BUDGET_UNDERFLOW).waitFor();
  } finally {
    await browser.close();
  }
});
