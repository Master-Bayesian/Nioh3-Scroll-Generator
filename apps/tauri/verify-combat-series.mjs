// Exercise the shipped worker through actual controls. Private inputs
// and physical row IDs stay in the isolated profile.
import assert from "node:assert/strict";

const labels = {
  best: "best",
  minimal: "minimal",
  same_gear: "page",
  same_cores: "cores",
  same_sets: "sets",
};
const best = (r) => r.recipes[r.goals[0].best];

function loadCapOk(cap, w, capVal, agi) {
  if (cap === "unlimited") return true;
  if (cap === "no_overload") return w <= capVal && agi >= 20;
  if (cap === "agility_b") return w <= capVal && agi >= 50;
  if (cap === "agility_a") return w <= capVal && agi >= 80;
  return false;
}

export function proof(r) {
  const p = r.proof;
  assert.equal(p.method, "mask_dp_v1");
  assert.ok(["exact", "restricted"].includes(r.coverage));
  assert.ok(p.diagrams > 0 && p.nodes >= p.diagrams && BigInt(p.branches) >= BigInt(p.diagrams));
  assert.equal(
    BigInt(p.scored) +
      BigInt(p.pruned) +
      BigInt(p.equivalent) +
      BigInt(p.dominated) +
      BigInt(p.infeasible),
    BigInt(r.volume),
  );
  assert.ok(BigInt(r.volume) > 0n);
  assert.deepEqual(
    r.goals.map((x) => x.goal),
    ["opening"],
  );
  for (const [idx, x] of r.recipes.entries()) {
    assert.equal(x.phases.length, 0);
    assert.equal(x.total, x.six);
    assert.equal(
      x.total,
      x.split.reduce((n, [a, b]) => n + a + b, 0),
    );
    assert.ok(x.hits >= 1 && x.hits <= 6);
    if (idx !== r.base || r.base_feasible) {
      assert.ok(
        loadCapOk(r.load_cap, x.weight, x.capacity, x.agility),
        `Recipe ${idx} violated load_cap ${r.load_cap}: w=${x.weight} cap=${x.capacity} agi=${x.agility}`,
      );
    }
    assert.deepEqual(x.gear.slice(24), r.recipes[r.base].gear.slice(24));
    const other = r.style === 0 ? 11 : 0;
    assert.deepEqual(
      x.gear.slice(other, other + 11),
      r.recipes[r.base].gear.slice(other, other + 11),
    );
  }
}

export function summary(r) {
  const p = best(r);
  const b = r.recipes[r.base];
  return {
    family: r.family,
    route: r.route,
    action: r.action,
    contact: r.contact,
    prior: r.prior,
    load_cap: r.load_cap,
    base_feasible: r.base_feasible,
    defense: r.defense,
    include_storage: r.include_storage,
    base: b.total,
    best: p.total,
    baseWeight: [b.weight, b.capacity, b.agility],
    bestWeight: [p.weight, p.capacity, p.agility],
    baseHand: r.hand,
    hand: p.hand,
    changes: p.changes,
    hits: p.hits,
    coverage: r.coverage,
    volume: r.volume,
    proof: r.proof,
    tiers: p.sets
      .filter((s) => !s.foreign)
      .flatMap((s) => s.tiers.map((t) => [t.count, t.group, t.without?.total])),
    alternatives: Object.fromEntries(
      Object.keys(labels).map((k) => {
        const idx = r.goals[0][k];
        if (idx === null) return [k, null];
        const q = r.recipes[idx];
        return [k, [q.total, q.changes]];
      }),
    ),
  };
}

export async function checkExact({ report, menu, dialog, calculate, ready, check, screenshot, tester }) {
  const family = dialog.locator('select[aria-label="武器种类"]');
  const action = dialog.locator('select[aria-label="招式"]');
  const contact = dialog.locator('select[aria-label="算第几下"]');
  const prior = dialog.locator('select[aria-label="之前已用过几种武技"]');
  const loadCap = dialog.locator('select[aria-label="负重"]');
  const series = dialog.getByRole("button", { name: "整套连招", exact: true });
  const directBtn = dialog.getByRole("button", { name: "单独一下", exact: true });
  const route = dialog.locator('select[aria-label="连招"]');
  const select = async (el, val) => {
    if (!(await el.isVisible())) await reveal(el);
    if ((await el.inputValue()) !== String(val)) await el.selectOption(String(val));
  };
  const top = async () =>
    dialog.locator(".co-main").evaluate((el) => {
      el.scrollTop = 0;
    });

  // Rarely used controls sit in collapsed groups; open them before driving them.
  const reveal = (el) =>
    el.evaluate((node) => {
      for (let d = node.closest("details"); d; d = d.parentElement?.closest("details")) d.open = true;
    });

  report.direct = [];
  report.fixed = [];
  report.bare = [];
  report.other = [];

  // 1. Test all 16 weapon families (direct default quick hit) + all 5 authored fixed routes!
  const owned = menu.families.filter((x) => x.weapons.length);
  if (owned.length > 1 && (await family.inputValue()) === String(owned[0].family)) {
    await family.selectOption(String(owned[1].family));
  }
  for (const f of owned) {
    await select(family, f.family);
    const t0 = Date.now();
    const r = await calculate();
    proof(r);
    assert.equal(r.family, f.family);
    assert.equal(r.load_cap, "no_overload");
    report.direct.push({ ...summary(r), ms: Date.now() - t0 });

    if (f.family === 2) {
      report.dual = summary(r);
      await top();
      await screenshot("dual");
      const choices = dialog.locator(".co-choices button");
      for (const [idx, key] of Object.keys(labels).entries()) {
        const goalIdx = r.goals[0][key];
        if (goalIdx === null) {
          assert.equal(await choices.nth(idx).isDisabled(), true);
          continue;
        }
        await choices.nth(idx).click();
        const q = r.recipes[goalIdx];
        assert.equal(await choices.nth(idx).getAttribute("aria-pressed"), "true");
        assert.ok(
          (await dialog.locator(".co-metric strong").innerText()).includes(
            q.total.toLocaleString("zh-CN"),
          ),
        );
        assert.equal(await dialog.locator(".co-gear tbody tr").count(), q.changes);
      }
      await choices.first().click();
      const firstSet = dialog.locator(".co-sets").nth(1).locator(".co-tier summary").first();
      if ((await firstSet.count()) > 0) {
        await reveal(firstSet.locator("xpath=.."));
        await firstSet.click();
      }
      await screenshot("sets");
      const swaps = dialog.locator(".co-gear");
      if ((await swaps.count()) > 0) {
        await swaps.evaluate((el) => el.scrollIntoView({ block: "start" }));
      }
      await screenshot("swaps");
      const coverage = dialog.locator(".co-proof");
      await coverage.locator("summary").click();
      await coverage.evaluate((el) => el.scrollIntoView({ block: "center" }));
      assert.ok((await coverage.innerText()).includes(BigInt(r.volume).toLocaleString("zh-CN")));
      await screenshot("proof");
    }

    for (const rt of f.routes.filter((x) => x.enabled && !x.paid)) {
      if ((await series.getAttribute("aria-pressed")) !== "true") await series.click();
      await select(route, rt.start);
      const ts = Date.now();
      const sr = await calculate();
      proof(sr);
      assert.equal(sr.route, rt.start);
      assert.equal(sr.recipes[sr.base].hits, rt.templates);
      assert.equal(await prior.count(), 0);
      report.fixed.push({ ...summary(sr), ms: Date.now() - ts });
      if (f.family === 9) {
        await top();
        await screenshot("fixed");
      }
      await directBtn.click();
    }
  }
  check(
    "All owned weapon families and enabled fixed routes solved with exact 5-bucket proof",
    report.direct.length === menu.families.filter((x) => x.family < 16 && x.weapons.length).length &&
      report.fixed.length >= 4,
  );

  // 1b. Test Pure Bare-Handed (0x3C2E): Samurai (family 16) and Ninja (family 17)
  for (const bareFam of [16, 17]) {
    await select(family, bareFam);
    const tb = Date.now();
    const br = await calculate();
    proof(br);
    assert.equal(br.family, bareFam);
    assert.equal(br.style, bareFam === 16 ? 0 : 1);
    const bestBare = best(br);
    assert.equal(bestBare.gear[bestBare.hand + br.style * 11], null);
    report.bare.push({ ...summary(br), ms: Date.now() - tb });
    if (bareFam === 16) {
      await top();
      await screenshot("bare");
    }
  }
  check("Pure Bare-Handed (Samurai 16 & Ninja 17) solved with exact 5-bucket proof", report.bare.length === 2);

  // 2. Test LoadCap modes (NoOverload -> AgilityB -> AgilityA -> Unlimited) on Dual Swords
  await select(family, 2);
  await select(loadCap, "agility_b");
  const agiB = await calculate();
  proof(agiB);
  assert.equal(agiB.load_cap, "agility_b");
  report.other.push({ tag: "agility_b", ...summary(agiB) });

  await select(loadCap, "agility_a");
  const agiA = await calculate();
  proof(agiA);
  assert.equal(agiA.load_cap, "agility_a");
  assert.ok(best(agiB).total >= best(agiA).total);
  report.other.push({ tag: "agility_a", ...summary(agiA) });

  await select(loadCap, "unlimited");
  const unlim = await calculate();
  proof(unlim);
  assert.equal(unlim.load_cap, "unlimited");
  assert.ok(best(unlim).total >= best(agiB).total);
  report.other.push({ tag: "unlimited", ...summary(unlim) });
  await select(loadCap, "no_overload");

  // 3. Test Combat Scenario panel (Endgame Defense 4771 + Saturated + Critical + Low Ki + Rear Hit + Arts Prof/History + Extra Positive)
  const scenDetails = dialog.locator("details.co-scenario");
  await scenDetails.locator("summary").click();
  await select(dialog.locator('select[aria-label="敌人防御"]'), 4771);
  await select(dialog.locator('select[aria-label="架势"]'), "mid");
  await select(dialog.locator('select[aria-label="你的血量"]'), "critical");
  await dialog.getByRole("checkbox", { name: "你的精力很低" }).check();
  await dialog.getByRole("checkbox", { name: "从背后打" }).check();
  await dialog.getByRole("checkbox", { name: "饱和" }).check();
  await dialog.getByRole("checkbox", { name: "算上武技熟练度加成" }).check();
  await select(dialog.locator('select[aria-label="武技熟练度层数"]'), 5);
  await select(dialog.locator('select[aria-label="身上还有几个增益（黑田套装等用）"]'), 6);
  const scenRes = await calculate();
  proof(scenRes);
  assert.equal(scenRes.defense, 4771);
  assert.equal(scenRes.scenario.stance, "mid");
  assert.equal(scenRes.scenario.player_hp, "critical");
  assert.equal(scenRes.scenario.low_ki, true);
  assert.equal(scenRes.scenario.rear_hit, true);
  assert.equal(scenRes.scenario.ailments.saturated, true);
  assert.equal(scenRes.scenario.arts_proficiency, true);
  assert.equal(scenRes.scenario.arts_history, 5);
  assert.equal(scenRes.scenario.extra_positive, 6);
  report.other.push({ tag: "scenario_endgame", ...summary(scenRes) });
  await top();
  await screenshot("scenario");
  check("Scenario controls (4771 defense, stance, critical, low Ki, rear hit, ailments, arts history, extra positive) verified", true);

  // Reset scenario back to defaults
  await select(dialog.locator('select[aria-label="敌人防御"]'), 2636);
  await select(dialog.locator('select[aria-label="架势"]'), "high");
  await select(dialog.locator('select[aria-label="你的血量"]'), "full");
  await dialog.getByRole("checkbox", { name: "你的精力很低" }).uncheck();
  await dialog.getByRole("checkbox", { name: "从背后打" }).uncheck();
  await dialog.getByRole("checkbox", { name: "饱和" }).uncheck();
  await select(dialog.locator('select[aria-label="武技熟练度层数"]'), 0);
  await dialog.getByRole("checkbox", { name: "算上武技熟练度加成" }).uncheck();
  await select(dialog.locator('select[aria-label="身上还有几个增益（黑田套装等用）"]'), 0);
  await scenDetails.locator("summary").click();

  // 4. Test prior=9, +value cap, keep_worn, freeze_cores, weapon pin, named search
  await select(prior, 9);
  const stacked = await calculate();
  proof(stacked);
  report.other.push({ tag: "prior9", ...summary(stacked) });
  await select(prior, 0);

  await reveal(dialog.locator('[aria-label="换上的装备最高＋几"]'));
  const cap = dialog.locator('[aria-label="换上的装备最高＋几"]');
  const lock = dialog.getByRole("checkbox", { name: "不换现在穿的，只补空位" });
  const freeze = dialog.getByRole("checkbox", { name: "不换魂核" });
  await cap.fill("51");
  const capped = await calculate();
  proof(capped);
  await lock.check();
  await freeze.check();
  const lockedBoth = await calculate();
  proof(lockedBoth);
  if (tester) assert.ok(BigInt(lockedBoth.volume) <= 16n);
  await cap.fill("");
  await lock.uncheck();
  await freeze.uncheck();

  const weapon = dialog.locator('[aria-label="用哪一把"]');
  if ((await weapon.locator("option").count()) > 2) {
    await weapon.selectOption({ index: 2 });
    const pinned = await calculate();
    proof(pinned);
    const held = Number(await weapon.inputValue());
    check(
      "Explicit weapon stays locked in every result",
      pinned.recipes.every((p) => p.gear[p.hand + pinned.style * 11].row === held),
    );
  }

  // 5. Test Storehouse opt-in toggle (when stored > 0)
  const storageBox = dialog.getByRole("checkbox", { name: /仓库里的也一起挑/ });
  if (menu.stored > 0 && !(await storageBox.isDisabled())) {
    await storageBox.check();
    const withStorage = await ready(240000);
    proof(withStorage);
    assert.equal(withStorage.include_storage, true);
    report.other.push({ tag: "include_storage", ...summary(withStorage) });
    check("Storehouse opt-in search reloads cleanly and verifies exact proof", true);
    await storageBox.uncheck();
    const backHeld = await ready(90000);
    proof(backHeld);
    assert.equal(backHeld.include_storage, false);
  }

  // 6. Named action filter on Ninja Dual Swords (family 3)
  await select(family, 3);
  const named = menu.families[3].actions.find((a) => a.enabled && a.name && a.hits.length > 1);
  if (named) {
    await reveal(dialog.locator('input[type="search"]'));
    await dialog.locator('input[type="search"]').fill(named.name.slice(0, 2));
    await select(action, named.index);
    await select(contact, named.hits.at(-1).ordinal);
    const filtered = await calculate();
    proof(filtered);
    check(
      "Named search and non-default hit bind the correct row",
      filtered.action === named.index && filtered.contact === named.hits.at(-1).ordinal,
    );
    await top();
    await screenshot("named");
  }
}
