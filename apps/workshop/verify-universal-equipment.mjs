// Run through verify-character-draft.mjs --affix, with the same production bundle and mock bridge.
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { join } from "node:path";
import { writeFile } from "node:fs/promises";

function fixture(triple = false) {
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
    roles: triple ? ["random", "random"] : ["random"],
    set_bonus_plus: true,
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
  if (triple) {
    hit.slots[0].effect_id = 2279;
    hit.slots[1] = {...hit.slots[0], index: 1, effect_id: 2754};
  }
  window.affix = { calls: [], cancel: [], fault: "" };
  const test = window.affix;
  window.operations.execute = async (cmd) => {
    const { method, params: q } = cmd;
    test.calls.push(structuredClone(cmd));
    if (method === "save.equipment_affix_search") {
      const job_id = "fixture-" + test.calls.length;
      const page = {
        advanced: true,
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
        choices: [[2254, 1], [2279, 1], [triple ? 2754 : 44634, 1]],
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
      if (q.level === 179 && page.rows.length) {
        const outcome = page.rows[0].outcomes[0];
        outcome.level = q.level;
        outcome.roles = q.want.map(() => "random");
        outcome.slots = hit.slots.map((slot, index) => index < q.want.length
          ? {...hit.slots[0], index, effect_id: q.want[index][0]} : slot);
      }
      if (q.set_id && page.rows.length) {
        const item = {42913:6804,44682:9366,24986:54932}[q.set_id];
        page.rows[0].item_id = item;
        page.rows[0].outcomes[0].item_id = item;
      }
      if (q.action === "search" && ["stall","limit"].includes(test.fault)) {
        page.termination = "pass_limit";
        page.cursor = job_id;
        page.advanced = test.fault !== "stall";
        if (!page.advanced) page.rows = [];
      }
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
      assertFixture(candidate_digest.length === 64 && quality === 89 && roles.length === (triple ? 2 : 1));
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
    if (test.fault === "changed" && ["save.character","save.inventory"].includes(method))
      return {...await base(cmd),source_sha256:"c".repeat(64)};
    return base(cmd);
  };
  function assertFixture(ok) {
    if (!ok) throw Error("Invalid fixture");
  }
  window.operations.snapshot = async (role, id) => {
    assertFixture(role === "save");
    if (test.fault === "interrupt") {test.fault = "";test.lost = id;throw Error("INTERRUPTED");}
    if (test.lost) {assertFixture(id === test.lost);test.lost = null;}
    return structuredClone(jobs.get(id));
  };
  window.operations.cancel = async (role, id) => {
    assertFixture(role === "save" && jobs.has(id));
    test.cancel.push(id);
    return structuredClone(jobs.get(id));
  };
}
export async function verifyUniversal(openEditor, output, record) {
  let page = await openEditor("zh-CN", "ready", "?pc3");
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
    await action("universal-mode").click();
    const level = page.locator('.affix-fields input[type="number"]').first();
    const chips = page.locator(".affix-actions button").filter({hasText:"×"});
    const review = page.locator(".seed-want-chips .seed-chip");
    const switchLanguage = async title => {
      await page.locator(".language-button").click();
      await page.locator(".side-popup button").filter({hasText:title}).click();
    };
    const assertPair = async locator => {
      const labels = await locator.allInnerTexts();
      assert.equal(labels.length, 2);
      assert.match(labels[0], /#1/);
      assert.match(labels[1], /#2/);
      assert.notEqual(labels[0], labels[1]);
      return labels;
    };
    for (const [colors, remove, remaining] of [["on", 1, 2279], ["off", 2, 2254]]) {
      await page.evaluate(value => document.documentElement.dataset.affixRarityColors = value, colors);
      await level.fill("180");
      await action("affix-catalog").click();
      for (const id of [2254, 2279]) {
        await page.locator(".affix-search .effect-picker input").click();
        await page.locator('.affix-search [data-effect-id="'+id+'"]').click();
      }
      const original = await assertPair(chips);
      await level.fill("179");
      assert.equal(await page.locator(".affix-search .effect-picker").count(), 0);
      assert.deepEqual(await assertPair(chips), original);
      await switchLanguage("English");
      assert.notDeepEqual(await assertPair(chips), original);
      await action("affix-search").click();
      await phase("results");
      assert.deepEqual(await page.evaluate(() => window.affix.calls.at(-1).params.want), [[2254],[2279]]);
      await action("affix-adopt").click();
      await review.nth(1).waitFor();
      const english = await assertPair(review);
      await switchLanguage("简体中文");
      assert.notDeepEqual(await assertPair(review), english);
      await action("universal-mode").click();
      await chips.filter({hasText:"#"+remove}).click();
      assert.equal(await chips.innerText(), original[2-remove]);
      await action("affix-search").click();
      await phase("results");
      assert.deepEqual(await page.evaluate(() => window.affix.calls.at(-1).params.want), [[remaining]]);
      await action("affix-adopt").click();
      await review.nth(1).waitFor({state:"detached"});
      assert.ok((await review.innerText()).includes("#"+(3-remove)));
      await action("universal-mode").click();
      await chips.click();
    }
    await page.close();
    page = await openEditor("zh-CN", "ready", "?pc3");
    page.setDefaultTimeout(6500);
    await page.evaluate(fixture);
    await page.locator(".character-sections button").nth(1).click();
    record("Equal-count affix labels survive reset, locale, adoption and either removal with colors on/off", true);
    async function choose() {
      await action("specified-mode").press("ArrowRight");
      const set = page.locator('[data-field="affix-set"]');
      for (const id of [42913,44682,24986]) {
        await set.selectOption(String(id));
        await action("affix-catalog").click();
        await phase("draft");
        assert.equal(await page.evaluate(() => window.affix.calls.at(-1).params.set_id),id);
      }
      await set.selectOption("0");
      await action("affix-catalog").click();
      const picker = page.locator(".affix-search .effect-picker input");
      for (const colors of ["on","off"]) {
        await page.evaluate(value => document.documentElement.dataset.affixRarityColors = value, colors);
        await picker.click();
        const option = id => page.locator('.affix-search [data-effect-id="'+id+'"]');
        assert.notEqual(await option(2254).innerText(),await option(2279).innerText());
        await picker.press("Escape");
      }
      await picker.click();
      await page.locator('.affix-search [data-effect-id="2254"]').click();
      assert.match(await page.locator(".affix-actions button").filter({hasText:"体力"}).innerText(), /#1/);
      await picker.click();
      await page.locator('.affix-search [data-effect-id="2279"]').click();
      await page.locator(".affix-actions button").filter({hasText:"#2"}).click();
      await page.locator('.affix-search .affix-actions input[type=checkbox]').first().check();
      await picker.click();
      await page.locator('.affix-search [data-effect-id="44634"]').click();
      await action("affix-search").click();
      await phase("results");
    }
    await choose();
    await action("affix-continue").click();
    await action("affix-continue").waitFor({ state: "hidden" });
    await phase("results");
    await fault("interrupt");
    await action("affix-search").click();
    await phase("failed");
    await action("affix-search").click();
    await phase("results");
    assert.equal(await page.evaluate(() => window.affix.lost),null);
    const auto = page.locator('.affix-search input[type=checkbox]').last();
    for (const [mode, count] of [["stall",1],["limit",9]]) {
      await fault(mode);
      const before = (await calls()).length;
      await action("affix-search").click();
      await auto.check();
      await page.waitForFunction(() => ![...document.querySelectorAll('.affix-search input[type=checkbox]')].at(-1).checked);
      assert.equal((await calls()).length-before,count);
      assert.match(await page.locator('.affix-search > [role=status]').innerText(), /没有进展|8/);
    }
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
      const setLabels = {
        "zh-CN":["怨恨盖世","风流才智之士","绝景哉"],
        "en-US":["Matchless Resentment","Exemplary Eye for Elegance","Picturesque Scenery"],
        "ja-JP":["怨憎蓋世","風流の利発人","絶景かな"],
      };
      assert.ok((await page.locator(".affix-hit b").innerText()).includes(
        {"zh-CN":"套装效果+","en-US":"Set Bonus+","ja-JP":"揃え効果+"}[locale]));
      const options = await page.locator('[data-field="affix-set"] option').evaluateAll(rows => rows.map(o=>[o.value,o.textContent]));
      const byId = new Map(options);
      assert.equal(byId.size,options.length);
      for (const [i,id] of ["42913","44682","24986"].entries())
        assert.equal(byId.get(id),setLabels[locale][i]+" ("+(i===2?6:7)+")");
      const set = page.locator('[data-field="affix-set"]');
      const itemLabels = {
        "zh-CN":["凶王之剑","大般若长光·刨切","万两义贼手甲钩"],
        "en-US":["Kyo-Oh's Blade","Wisdom Sutra Sword & Plane Cutter","Thief's Talons"],
        "ja-JP":["凶王の剣","大般若長光・鉋切","万両義賊の手甲鉤"],
      };
      for (const [i,id] of [42913,44682,24986].entries()) {
        await set.selectOption(String(id));
        await action("affix-search").click();
        await phase("results");
        assert.equal(await page.evaluate(() => window.affix.calls.at(-1).params.set_id),id);
        assert.equal(await page.locator(".affix-search article h4").innerText(),itemLabels[locale][i]);
      }
      await set.selectOption("0");
      await action("affix-catalog").click();
      await phase("draft");
      await action("affix-search").click();
      await phase("results");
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
    await page.setViewportSize({width:1280,height:720});
    await action("affix-adopt").scrollIntoViewIfNeeded();
    const anchor = await page.locator(".affix-search").evaluate(el=>el.scrollTop);
    await action("affix-adopt").click();
    await action("queue-equipment-seed").waitFor();
    assert.match(await page.locator(".seed-want-chips .seed-chip").first().innerText(),/または.*✓/);
    await page.locator('[data-field-name="plus"] input').fill("1");
    await action("queue-equipment-seed").waitFor({state:"hidden"});
    assert.match(await page.locator(".seed-want-chips .seed-chip").first().innerText(),/体力.*または.*技の深奥/);
    await action("universal-mode").click();
    assert.equal(await page.locator(".affix-search").evaluate(el=>el.scrollTop),anchor);
    assert.ok(await action("affix-continue").isVisible());
    assert.ok(await action("affix-adopt").isVisible());
    const picks = () => page.evaluate(() => window.affix.calls.filter(c=>c.params?.action==="verify").length);
    const beforePick = await picks();
    await action("affix-adopt").click();
    await action("queue-equipment-seed").waitFor();
    assert.equal(await picks(),beforePick+1);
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
    await fault("changed");
    await page.locator(".character-toolbar > button").first().click();
    // Reading the save again retires the queue, but only once the player agrees.
    const departure = page.locator("dialog.review-departure");
    await departure.locator('[data-action="keep-editing"]').click();
    await departure.waitFor({ state: "detached" });
    assert.equal(await page.locator(".character-queue li").count(), 1);
    await page.locator(".character-toolbar > button").first().click();
    await departure.locator('[data-action="discard-unsubmitted"]').click();
    await departure.waitFor({ state: "detached" });
    await page.locator(".character-queue li").waitFor({ state: "detached" });
    assert.ok(!(await calls()).includes("save.prepare_character_edit"));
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
    /** Open the inventory section, giving up unsubmitted inputs when asked. */
    async function leaveLive() {
      await live.locator(".character-sections button").first().click();
      const discard = live.locator('dialog.review-departure [data-action="discard-unsubmitted"]');
      if (await discard.count()) await discard.click();
      await live.locator('.character-sections button[aria-pressed="true"]').first().waitFor();
    }
    async function chooseLive() {
      await button("universal-mode").click();
      await button("affix-catalog").click();
      await live.locator(".affix-search .effect-picker input").click();
      await live.locator('.affix-search [data-effect-id="2254"]').click();
      await live.locator('.affix-search .affix-actions input[type=checkbox]').first().check();
      await live.locator(".affix-search .effect-picker input").click();
      await live.locator('.affix-search [data-effect-id="44634"]').click();
      await button("affix-search").click();
      await button("affix-adopt").click();
      await button("prepare-equipment").waitFor();
      assert.equal(await live.locator('[data-field="seed"]').inputValue(), "321");
      assert.equal(await live.locator(".live-equipment-form .seed-chip").count(), 1);
    }
    await chooseLive();
    assert.equal(
      await live.evaluate(() => window.affix.calls.filter((c) => c.method.includes("_prepare")).length),
      0,
    );
    for (const problem of ["roll", "missing", "", "truncated", "absent", "invalid"]) {
      if (["truncated","absent","invalid"].includes(problem)) await chooseLive();
      await live.evaluate((f) => {
        window.affix.fault = f;
      }, problem);
      await button("prepare-equipment").click();
      await button("confirm-equipment").waitFor();
      assert.equal(await button("confirm-equipment").isDisabled(), ["roll","missing"].includes(problem));
      assert.ok(await button("execute-equipment").isDisabled());
      if (!["roll","missing"].includes(problem)) {
        assert.match(await live.locator(".live-equipment-state-panel").innerText(),/体力.*或者.*✓.*技之深奥/);
        await button("confirm-equipment").check();
        assert.ok(await button("execute-equipment").isEnabled());
        await live.evaluate((problem) => {
          const k = "nioh3-live-equipment-add";
          const v = JSON.parse(localStorage.getItem(k));
          if (problem === "absent") {localStorage.removeItem(k);return;}
          if (problem === "invalid") v.expected.slots.pop();
          else delete v.expected;
          if (problem === "truncated") delete v.version;
          localStorage.setItem(k, JSON.stringify(v));
        },problem);
        await leaveLive();
        await live.locator(".character-sections button").nth(1).click();
        await button("confirm-equipment").waitFor();
        assert.ok(await button("confirm-equipment").isDisabled());
      }
      await button("cancel-equipment").click();
      await button("new-equipment").click();
    }
    await chooseLive();
    await live.locator('[data-field="plus"]').fill("1");
    await live.locator('[data-field="level"]').fill("190");
    assert.match(await live.locator(".live-equipment-form .seed-chip").innerText(), /体力.*或者.*技之深奥/);
    assert.ok(await button("prepare-equipment").isDisabled());
    await leaveLive();
    const earlier = await live.evaluate(() => window.affix.calls.map(c => c.method));
    await live.evaluate(fixture, true);
    await live.locator(".character-sections button").nth(1).click();
    await button("universal-mode").click();
    await button("affix-catalog").click();
    for (const id of [2279, 2754]) {
      await live.locator(".affix-search .effect-picker input").click();
      await live.locator('.affix-search [data-effect-id="'+id+'"]').click();
    }
    await button("affix-search").click();
    await button("affix-adopt").click();
    await button("prepare-equipment").click();
    await button("confirm-equipment").waitFor();
    const key = "nioh3-live-equipment-add";
    const stored = await live.evaluate(k => JSON.parse(localStorage.getItem(k)), key);
    assert.deepEqual(stored.wanted, [[2279], [2754]]);
    assert.deepEqual(stored.scopeIds, [2254, 2279, 2754]);
    const digest = ids => createHash("sha256").update("scope-v1:" + ids.join(",")).digest("hex");
    assert.equal(stored.scopeDigest, digest(stored.scopeIds));
    const requirements = live.locator(".live-equipment-state-panel p.equipment-notes");
    const labels = {};
    async function checkLabels(stage) {
      for (const colors of ["on", "off"]) {
        await live.evaluate(value => document.documentElement.dataset.affixRarityColors = value, colors);
        for (const title of ["简体中文", "English", "日本語", "简体中文"]) {
          if (title !== "简体中文" || await live.locator("html").getAttribute("lang") !== "zh-CN") {
            await live.locator(".language-button").click();
            await live.locator(".side-popup button").filter({hasText:title}).click();
          }
          const text = await requirements.innerText();
          if (stage === "legacy") {
            assert.match(text, /0x08E7.*0x0AC2/);
            assert.doesNotMatch(text, /#\d/);
          } else {
            assert.match(text, title === "简体中文" ? /体力 · #2.*体力 · #3/ : /#2.*#3/);
            if (stage === "prepared") labels[title] = text;
            else assert.equal(text, labels[title]);
          }
        }
      }
      assert.ok(await button("confirm-equipment").isEnabled());
      assert.ok(await button("execute-equipment").isDisabled());
      await button("confirm-equipment").check();
      assert.ok(await button("execute-equipment").isEnabled());
    }
    async function remount(review) {
      await leaveLive();
      if (review) await live.evaluate(([k,v]) => localStorage.setItem(k, JSON.stringify(v)), [key,review]);
      await live.locator(".character-sections button").nth(1).click();
      await button("confirm-equipment").waitFor();
      assert.equal(await live.evaluate(() => window.affix.calls.filter(c => c.method.endsWith("_status")).at(-1).params.operation_id), stored.operation_id);
    }
    await checkLabels("prepared");
    await remount();
    await checkLabels("recovered");
    for (const patch of [
      {scopeIds: [2279, 2754]}, {scopeIds: [2279]}, {scopeDigest: undefined}, {scopeIds: undefined},
      {scopeDigest: "0".repeat(64)},
    ]) {
      await remount({...stored, ...patch});
      await checkLabels("legacy");
    }
    // Even a matching digest cannot make incomplete or noncanonical metadata usable.
    for (const scopeIds of [[], [2279], [2279, 2279, 2754], [2754, 2279],
      [-1, 2279, 2754], [1.5, 2279, 2754], [2279, 2754, 65536], Array.from({length:4097}, (_, i) => i)]) {
      await remount({...stored, scopeIds, scopeDigest: digest(scopeIds)});
      const text = await requirements.innerText();
      assert.match(text, /0x08E7.*0x0AC2/);
      assert.doesNotMatch(text, /#\d/);
      assert.ok(await button("confirm-equipment").isEnabled());
    }
    delete stored.expected;
    delete stored.version;
    await remount(stored);
    assert.ok(await button("confirm-equipment").isDisabled());
    await button("cancel-equipment").click();
    await button("new-equipment").click();
    record("Live review preserves sibling ordinals or exact IDs without weakening provenance", true);
    const trace = earlier.concat(await live.evaluate(() => window.affix.calls.map((c) => c.method)));
    assert.equal(trace.filter((m) => m.endsWith("_execute")).length, 0);
    assert.equal(trace.filter((m) => m.endsWith("_prepare")).length, 7);
    assert.ok(trace.includes("runtime.equipment_add_status"));
    await live.close();
    await writeFile(join(output, "universal-equipment.json"), JSON.stringify({ geometry, trace, labels }, null, 2));
    record("Universal live preview parity, missing and corrupt review recovery, no automatic write", true);
  } catch (error) {
    if (!page.isClosed()) await page.screenshot({ path: join(output, "affix-failure.png") });
    throw error;
  }
}
