// Run through verify-character-draft.mjs --affix, with the same production bundle and mock bridge.
import assert from "node:assert/strict";
import { join } from "node:path";
import { writeFile } from "node:fs/promises";

function fixture() {
  const base = window.operations.execute;
  const jobs = new Map();
  let operation;
  const hit = {
    item_id: 10175,
    level: 200,
    plus: 0,
    seed: 321,
    rarity: 4,
    candidate_digest: "e".repeat(64),
    quality: 89,
    roles: ["random"],
    set_bonus_plus: false,
    slots: Array.from({ length: 7 }, (_, index) => ({
      index,
      effect_id: index ? 4294967295 : 44634,
      roll: index ? 0 : 89,
      marker: 0,
      flags: 0,
      value: index ? 0 : 50,
      star: false,
    })),
  };
  window.affix = { calls: [], cancel: [], fault: "" };
  const test = window.affix;
  window.operations.execute = async (cmd) => {
    const { method, params: q } = cmd;
    test.calls.push(structuredClone(cmd));
    if (method === "save.equipment_affix_search") {
      const job_id = "fixture-" + test.calls.length;
      const page = {
        job_id,
        query: structuredClone(q),
        generation_context: "reward_zero_flags",
        progress: [3, 2, 1, 0],
        termination:
          q.action === "catalog"
            ? "catalog"
            : q.action === "verify"
              ? "verified"
              : q.cursor
                ? "exhausted"
                : "pass_limit",
        cursor: q.action === "search" && !q.cursor ? "next" : null,
        choices: [[44634, 1]],
        graces: [],
        counts: {
          scope: 1,
          scanned: 256,
          total: 65536,
          matched: 1,
          elapsed_ms: 10,
          pending: 1,
          exhausted: 0,
          excluded: 0,
          unsupported: 0,
          blocked: 0,
          unknown: 0,
          placeholders: 0,
        },
        rows:
          q.action === "catalog"
            ? []
            : [
                {
                  item_id: hit.item_id,
                  covered: 256,
                  empty: 0,
                  matches: 1,
                  hell_skills: [],
                  outcomes: [structuredClone(hit)],
                },
              ],
      };
      if (q.action === "verify" && test.fault === "seed") page.rows[0].outcomes[0].seed++;
      if (q.action === "verify" && test.fault === "mask") page.query.mode_mask = 4;
      const job = {
        job_id,
        kind: method,
        state: "completed",
        cancellable: true,
        sequence: 2,
        result: { equipment_affix: page },
        error: null,
        progress: null,
      };
      jobs.set(job_id, job);
      if (test.fault === "hold")
        await new Promise((resolve) => {
          test.release = resolve;
        });
      return { ...job, state: "running", sequence: 1, result: null };
    }
    if (method === "runtime.equipment_add_prepare") {
      const { candidate_digest, quality, roles, ...header } = hit;
      assertFixture(candidate_digest.length === 64 && quality === 89 && roles.length === 1);
      const plan_digest = "a".repeat(64);
      const comparison = {
        ...structuredClone(header),
        operation_id: q.operation_id,
        plan_digest,
        enhanced_skill: 0,
      };
      if (test.fault === "roll") comparison.slots[0].roll++;
      operation = {
        state: "prepared",
        operation_id: q.operation_id,
        plan_digest,
        slot_index: 4,
        process_id: 99,
        error: null,
        comparison: test.fault === "missing" ? undefined : comparison,
        preview: { ...header, effects: hit.slots },
      };
      return { equipment_add: structuredClone(operation) };
    }
    if (method === "runtime.equipment_add_cancel") operation.state = "cancelled";
    if (["runtime.equipment_add_status", "runtime.equipment_add_cancel"].includes(method))
      return { equipment_add: structuredClone(operation) };
    if (method.includes("_execute") || method === "save.commit") throw Error("Unexpected write");
    return base(cmd);
  };
  function assertFixture(ok) {
    if (!ok) throw Error("Invalid fixture");
  }
  window.operations.snapshot = async (role, id) => {
    assertFixture(role === "save");
    return structuredClone(jobs.get(id));
  };
  window.operations.cancel = async (role, id) => {
    assertFixture(role === "save" && jobs.has(id));
    test.cancel.push(id);
    return structuredClone(jobs.get(id));
  };
}
export async function verifyUniversal(openEditor, output, record) {
  const page = await openEditor("zh-CN", "ready", "?pc3");
  page.setDefaultTimeout(6500);
  const action = (name) => page.locator('[data-action="' + name + '"]');
  const phase = (name) => page.locator('.affix-search[data-phase="' + name + '"]').waitFor();
  const fault = (value) =>
    page.evaluate((value) => {
      window.affix.fault = value;
    }, value);
  const calls = () => page.evaluate(() => window.affix.calls.map((c) => c.method));
  const geometry = [];
  try {
    await page.evaluate(fixture);
    await page.locator(".character-sections button").nth(1).click();
    assert.equal(await action("specified-mode").getAttribute("aria-pressed"), "true");
    async function choose() {
      await action("specified-mode").press("ArrowRight");
      await action("affix-catalog").click();
      const picker = page.locator(".affix-search .effect-picker input");
      await picker.click();
      await page.locator('.affix-search [data-effect-id="44634"]').click();
      await action("affix-search").click();
      await phase("results");
    }
    await choose();
    await action("affix-continue").click();
    await action("affix-continue").waitFor({ state: "hidden" });
    await phase("results");
    for (const f of ["seed", "mask"]) {
      await fault(f);
      await action("affix-adopt").click();
      await phase("failed");
      assert.equal(await action("queue-equipment-seed").count(), 0);
      await fault("");
      await action("affix-search").click();
      await phase("results");
    }
    await fault("hold");
    await action("affix-search").click();
    await page.waitForFunction(() => !!window.affix.release);
    await action("affix-cancel").click();
    await page.evaluate(() => window.affix.release());
    await phase("cancelled");
    assert.equal(await page.evaluate(() => window.affix.cancel.length), 1);
    await fault("");
    await action("affix-search").click();
    await phase("results");
    for (const [locale, title] of [
      ["zh-CN", "简体中文"],
      ["en-US", "English"],
      ["ja-JP", "日本語"],
    ]) {
      if (locale !== "zh-CN") {
        await page.locator(".language-button").click();
        await page.locator(".side-popup button").filter({ hasText: title }).click();
      }
      await action("affix-adopt").focus();
      for (const [width, height] of [
        [1280, 720],
        [1366, 768],
        [1920, 1080],
      ]) {
        await page.setViewportSize({ width, height });
        for (let font = 80; font <= 150; font += 5) {
          const g = await page.locator(".affix-search").evaluate((el, font) => {
            document.documentElement.style.fontSize = font + "%";
            return {
              font,
              dpr: devicePixelRatio,
              overflow: el.scrollWidth - el.clientWidth,
              focus: document.activeElement?.tagName,
            };
          }, font);
          geometry.push({ locale, width, height, ...g });
          assert.ok(g.overflow <= 2, JSON.stringify(g));
          assert.equal(g.focus, "BUTTON");
        }
      }
      await action("affix-adopt").scrollIntoViewIfNeeded();
      await page.screenshot({ path: join(output, "affix-save-" + locale + ".png") });
    }
    await page.evaluate(() => document.documentElement.style.removeProperty("font-size"));
    await action("affix-adopt").click();
    await action("queue-equipment-seed").waitFor();
    assert.equal(await page.locator(".character-queue li").count(), 0);
    assert.ok(!(await calls()).some((m) => m.includes("prepare") || m.includes("execute")));
    await action("queue-equipment-seed").click();
    const request = JSON.parse(
      await page.locator("[data-equipment-request]").first().getAttribute("data-equipment-request"),
    );
    assert.deepEqual(
      [request.item_id, request.seed, request.mode_mask, request.candidate_digest, request.generation_progress],
      [10175, 321, 1, "e".repeat(64), [3, 2, 1, 0]],
    );
    assert.equal((await calls()).filter((m) => m === "save.character").length, 0);
    record(
      "Universal save adoption, wrong seed/mask, continuation, pre-ack cancellation and explicit queue",
      true,
    );
    await page.close();
    const live = await openEditor("zh-CN", "ready", "?pc3");
    live.setDefaultTimeout(7000);
    await live.evaluate(fixture);
    await live.locator(".character-modes button").first().click();
    await live.locator(".character-sections button").nth(1).click();
    const button = (name) => live.locator('[data-action="' + name + '"]');
    await button("universal-mode").click();
    await button("affix-catalog").click();
    await live.locator(".affix-search .effect-picker input").click();
    await live.locator('.affix-search [data-effect-id="44634"]').click();
    await button("affix-search").click();
    await button("affix-adopt").click();
    await button("prepare-equipment").waitFor();
    assert.equal(await live.locator('[data-field="seed"]').inputValue(), "321");
    assert.equal(await live.locator(".live-equipment-form .seed-chip").count(), 1);
    assert.equal(
      await live.evaluate(() => window.affix.calls.filter((c) => c.method.includes("_prepare")).length),
      0,
    );
    for (const problem of ["roll", "missing", ""]) {
      await live.evaluate((f) => {
        window.affix.fault = f;
      }, problem);
      await button("prepare-equipment").click();
      await button("confirm-equipment").waitFor();
      assert.equal(await button("confirm-equipment").isDisabled(), !!problem);
      assert.ok(await button("execute-equipment").isDisabled());
      if (!problem) {
        await button("confirm-equipment").check();
        assert.ok(await button("execute-equipment").isEnabled());
        await live.evaluate(() => {
          const k = "nioh3-live-equipment-add";
          const v = JSON.parse(localStorage.getItem(k));
          delete v.expected;
          localStorage.setItem(k, JSON.stringify(v));
        });
        await live.locator(".character-sections button").first().click();
        await live.locator(".character-sections button").nth(1).click();
        await button("confirm-equipment").waitFor();
        assert.ok(await button("confirm-equipment").isDisabled());
      }
      await button("cancel-equipment").click();
      await button("new-equipment").click();
    }
    const trace = await live.evaluate(() => window.affix.calls.map((c) => c.method));
    assert.equal(trace.filter((m) => m.endsWith("_execute")).length, 0);
    assert.equal(trace.filter((m) => m.endsWith("_prepare")).length, 3);
    assert.ok(trace.includes("runtime.equipment_add_status"));
    await live.close();
    await writeFile(join(output, "universal-equipment.json"), JSON.stringify({ geometry, trace }, null, 2));
    record("Universal live preview parity, missing and corrupt review recovery, no automatic write", true);
  } catch (error) {
    if (!page.isClosed()) await page.screenshot({ path: join(output, "affix-failure.png") });
    throw error;
  }
}
