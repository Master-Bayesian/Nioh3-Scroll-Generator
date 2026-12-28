import { test } from "node:test";
import assert from "node:assert/strict";
import { visiblePickerOptions, restoreHeldSlot } from "../../workshop/EffectPicker";
import locales from "../../workshop/ui-locales.json";
import {
  PC3_MODDED_FAMILIARITY_CAP, PC3_OUT_OF_RANGE,
  createSlotCache, manualStar, queuedEffect, rollRepair, matchingSetRow, validateEffectValuesResponse,
  blacksmithOnlyGraces,
  isBlacksmithOnlyGrace,
  resolveSelectedEffectValuePolicy, resolveFixedWrite,
  buildInstalledStarMap, canUseMaxValue, fetchSlotValuesWithRetry, hasRollAuditMismatch,
  lookupInstalledStar, maxStarMarkers, pc3LegalChangesFit, pc3LegalRange, pc3PlusCap,
  isSetBonusPlusDowngraded, resolveSlotStarMarker, setBonusPlusChange, setBonusPlusControl,
  setBonusPlusIntentOnModeChange, setBonusPlusIntentOnRarityChange, setBonusPlusIntentOnRulesResolved,
  setBonusPlusIntentOnToggle, setBonusPlusStatus, slotValuesIdentity, soulCoreKeepsMarker,
  starIntentEffective, starIntentOnIdChange, starIntentOnModeChange, starIntentPatchValue,
  starMarkerLimitMessage,
  type SetBonusPlusIntent,
} from "../../workshop/pc3-equipment-edit";
import { publicError } from "../../workshop/public-errors";

test("owned fixed writes preserve held rows and reject unresolved or locked replacements", () => {
  assert.deepEqual(resolveFixedWrite(true, true, false), { kind: "held" });
  assert.deepEqual(resolveFixedWrite(false, true, false), { kind: "unresolved" });
  assert.deepEqual(resolveFixedWrite(false, true, true), { kind: "resolved", value: 0, roll: 99, star: false });
  assert.deepEqual(resolveFixedWrite(false, false, true), { kind: "unresolved" });
  const set = { star: false, values: [{ value: 60, roll_max: 100 }] };
  assert.deepEqual(resolveFixedWrite(false, false, true, set), { kind: "resolved", value: 60, roll: 100, star: false });
  assert.deepEqual(resolveFixedWrite(false, false, true, { ...set, values: [...set.values, ...set.values] }),
    { kind: "unresolved" });
});

const legal = { level: 200, level_before_forge: 200, plus: 120, rarity: 5, familiarity: 99900 };

test("PC3 legal limits also apply to metadata-only plus edits and rarity changes", () => {
  assert.equal(pc3LegalChangesFit(legal, { ...legal, plus: 121 }, 99900), false);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, rarity: 2 }, 99900), false);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, rarity: 2, plus: 0, familiarity: 0 }, 0), true);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, level: 201 }, 99900), false);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, level_before_forge: 201 }, 99900), false);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, familiarity: 99901 }, 99900), false);
  assert.equal(pc3LegalChangesFit(legal, { ...legal, rarity: 6 }, 99900), false);
  assert.equal(pc3PlusCap(2), 0);
  assert.equal(pc3PlusCap(3), 120);
});

test("PC3 modded bounds yield legal advisories and preserve untouched imported values", () => {
  const imported = { ...legal, level: 65535, level_before_forge: 250, plus: 65535, familiarity: PC3_MODDED_FAMILIARITY_CAP };
  for (const field of ["level", "level_before_forge", "plus", "familiarity"] as const) {
    assert.ok(imported[field] > pc3LegalRange(field, imported.rarity, 99900)!.max);
  }
  assert.equal(PC3_MODDED_FAMILIARITY_CAP, 2147483647);
  assert.equal(pc3LegalChangesFit(imported, { ...imported }, 99900), true);
  assert.equal(pc3LegalRange("familiarity", 5, 0)?.max, 0);
  assert.ok(locales.ui[PC3_OUT_OF_RANGE].every(Boolean));
});

test("reverting a fixed-set rarity upgrade clears its pending Set Bonus+ repair", () => {
  const enabled = setBonusPlusIntentOnToggle(false, true);
  const reverted = setBonusPlusIntentOnRarityChange(enabled, 4);
  assert.equal(reverted, "inherit_stored");
  assert.deepEqual(setBonusPlusControl(false, reverted, false, false, false), { checked: false, disabled: true });
  assert.equal(setBonusPlusChange(false, reverted, false), undefined);
  const upgraded = setBonusPlusIntentOnRarityChange(reverted, 5);
  assert.deepEqual(setBonusPlusControl(false, upgraded, true, false, false), { checked: false, disabled: false });
});

test("Legal mode permits both checking and cancelling a missing Set Bonus+ repair", () => {
  const enabled = setBonusPlusIntentOnToggle(false, true);
  const cancelled = setBonusPlusIntentOnToggle(false, false);
  assert.equal(enabled, "explicit_enable");
  assert.deepEqual(setBonusPlusControl(false, cancelled, true, false, false), { checked: false, disabled: false });
  assert.deepEqual(setBonusPlusControl(false, enabled, true, false, false), { checked: true, disabled: false });
  assert.equal(setBonusPlusChange(false, enabled, false), true);
  assert.equal(setBonusPlusChange(false, cancelled, false), undefined);
});

test("a pending repair survives unresolved rules and clears when rules resolve ineligible", () => {
  const enabled = setBonusPlusIntentOnToggle(false, true);
  assert.deepEqual(setBonusPlusControl(false, enabled, false, false, false), { checked: true, disabled: true });
  assert.equal(setBonusPlusIntentOnRulesResolved(enabled, true), enabled);
  const rejected = setBonusPlusIntentOnRulesResolved(enabled, false);
  assert.equal(rejected, "inherit_stored");
  assert.equal(setBonusPlusChange(false, rejected, false), undefined);
});

test("a stored R5 flag is inherited through rarity 4, empty input and back to 5", () => {
  let intent: SetBonusPlusIntent = "inherit_stored";
  for (const rarity of [4, null, 5]) {
    intent = setBonusPlusIntentOnRarityChange(intent, rarity);
    assert.equal(intent, "inherit_stored");
    const downgraded = isSetBonusPlusDowngraded(true, 5, rarity);
    assert.equal(downgraded, rarity === 4);
    assert.deepEqual(setBonusPlusControl(true, intent, rarity === 5, true, downgraded),
      { checked: rarity !== 4, disabled: rarity !== 5 });
    assert.equal(setBonusPlusChange(true, intent, downgraded), rarity === 4 ? false : undefined);
  }
});

test("Modded keeps an explicit clear through a downgrade and Legal restores the stored flag", () => {
  const cleared = setBonusPlusIntentOnToggle(true, false);
  assert.equal(cleared, "explicit_clear");
  const lower = setBonusPlusIntentOnRarityChange(cleared, 4);
  const ineligible = setBonusPlusIntentOnRulesResolved(lower, false);
  const restoredRarity = setBonusPlusIntentOnRarityChange(ineligible, 5);
  const modded = setBonusPlusIntentOnModeChange(restoredRarity, true);
  assert.equal(modded, "explicit_clear");
  assert.deepEqual(setBonusPlusControl(true, modded, true, true, false), { checked: false, disabled: false });
  assert.equal(setBonusPlusChange(true, modded, false), false);

  const legal = setBonusPlusIntentOnModeChange(modded, false);
  assert.equal(legal, "inherit_stored");
  assert.deepEqual(setBonusPlusControl(true, legal, true, false, false), { checked: true, disabled: true });
  assert.equal(setBonusPlusChange(true, legal, false), undefined);
  assert.equal(setBonusPlusIntentOnToggle(true, true), legal);
  assert.deepEqual(locales.ui[setBonusPlusStatus(true)], ["Set Bonus+: On", "揃え効果+：あり"]);
});

test("an imported R4 Set Bonus+ remains checked and omitted on unrelated edits", () => {
  const downgraded = isSetBonusPlusDowngraded(true, 4, 4);
  for (const modded of [false, true]) {
    assert.deepEqual(setBonusPlusControl(true, "inherit_stored", false, modded, downgraded), { checked: true, disabled: true });
  }
  assert.equal(setBonusPlusChange(true, "inherit_stored", downgraded), undefined);
});
test("every new equipment error maps to translated text in all three locales", () => {
  const translations: Record<string, string[]> = locales.ui;
  for (const code of [
    "EQUIPMENT_RARITY_UNSUPPORTED", "EQUIPMENT_FAMILIARITY_UNSUPPORTED",
    "EQUIPMENT_HELL_COMBINATION_UNSUPPORTED", "INVALID_ENHANCED_SKILL",
    "EQUIPMENT_SET_BONUS_PLUS_UNSUPPORTED", "EQUIPMENT_EFFECT_ID_UNSUPPORTED",
    "EQUIPMENT_EFFECT_SLOT_INVALID", "CHARACTER_EQUIPMENT_STALE",
    "EQUIPMENT_LEVEL_UNSUPPORTED", "EQUIPMENT_TEMPLATE_UNSUPPORTED",
  ]) {
    const message = publicError("Error: " + code + ": detail");
    assert.match(message, /[\u3400-\u9fff]/);
    assert.notEqual(message, code);
    assert.ok(translations[message]?.every(Boolean), code);
  }
});

test("PC 3.0.x soul cores update star markers on pick and allow up to 2 stars", () => {
  assert.equal(soulCoreKeepsMarker(true, true, "random"), false);
  assert.equal(soulCoreKeepsMarker(false, true, "random"), true);
  assert.equal(soulCoreKeepsMarker(false, true, "innate"), false);
  assert.equal(soulCoreKeepsMarker(true, false, "random"), false);

  assert.equal(maxStarMarkers(true, true), 2);
  assert.equal(maxStarMarkers(true, true, 0), 0);
  assert.equal(maxStarMarkers(true, true, 1), 0);
  assert.equal(maxStarMarkers(true, true, 2), 1);
  assert.equal(maxStarMarkers(true, true, 3), 2);
  assert.equal(maxStarMarkers(true, true, 4), 2);
  assert.equal(maxStarMarkers(true, true, 5), 2);
  assert.equal(maxStarMarkers(true, false, 0), 1);
  assert.equal(maxStarMarkers(true, false, 5), 1);
  assert.equal(maxStarMarkers(false, true, 0), 1);
  assert.equal(maxStarMarkers(false, true, 5), 1);
  assert.ok(locales.ui[starMarkerLimitMessage(2)]?.every(Boolean));
  assert.ok(locales.ui[starMarkerLimitMessage(1)]?.every(Boolean));
  assert.ok(locales.ui[starMarkerLimitMessage(0)]?.every(Boolean));

  // PC 3.0.x replacement updates to the newly picked effect's true star marker.
  assert.equal(resolveSlotStarMarker({
    isPc30001: true, soulCore: true, role: "random",
    savedEffectId: 0x100, savedStar: false, draftEffectId: 0x200, draftStar: true,
  }), true);
  assert.equal(resolveSlotStarMarker({
    isPc30001: true, soulCore: true, role: "random",
    savedEffectId: 0x100, savedStar: true, draftEffectId: 0x200, draftStar: false,
  }), false);

  // Legacy PC 2.0.2.0 retains the old slot's star bit on random slot replacement.
  assert.equal(resolveSlotStarMarker({
    isPc30001: false, soulCore: true, role: "random",
    savedEffectId: 0x100, savedStar: false, draftEffectId: 0x200, draftStar: true,
  }), false);
  assert.equal(resolveSlotStarMarker({
    isPc30001: false, soulCore: true, role: "random",
    savedEffectId: 0x100, savedStar: true, draftEffectId: 0x200, draftStar: false,
  }), true);
});

test("EQUIPMENT_EFFECT_ROLE_AMBIGUOUS and new finding labels exist in all three locales", () => {
  const translations: Record<string, string[]> = locales.ui;
  const message = publicError("Error: EQUIPMENT_EFFECT_ROLE_AMBIGUOUS: detail");
  assert.match(message, /[\u3400-\u9fff]/);
  assert.ok(translations[message]?.every(Boolean));
  for (const label of [
    "角色标记与词条定义不一致",
    "存在多条恩宠词条",
    "未在神社变更过词条的魂核（洗词条次数为 0）最多只能带 1 条星号词条；双星魂核必须在神社变更过词条（次数 ≥ 1）。",
    "魂核星号词条数量超出该稀有度上限（R2 最多 1 条，R3–R5 最多 2 条）。",
    "不在所选范围内（已保留原有词条）",
    "数值范围加载失败",
    "重试",
    "数值评分异常",
    "修复数值评分",
    "切换星号",
    "恢复默认星号",
    "星号：开",
    "星号：关",
    "加载中…",
  ]) {
    assert.ok(translations[label]?.length === 2 && translations[label].every(Boolean), label);
  }
});

test("concurrent slot legalValues retry recovers slot #4 while keeping slot #3 and ignoring stale item switch", async () => {
  const mk = (effectId: number, value: number) => ({
    effect_id: effectId,
    rarity: 3,
    level: 180,
    star: false,
    values: [{ value, roll_min: 100, roll_max: 100, probability: 0.0005, top_fraction: 0.0005 }],
  });
  let slot4Attempts = 0;
  let currentItem = 55206;
  const results = await Promise.all([
    fetchSlotValuesWithRetry({
      retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 1, rarity: 3, level: 180, familiarityActive: false }),
      effectId: 1, rarity: 3, level: 180, load: async () => mk(1, 10), isCurrent: () => currentItem === 55206,
    }),
    fetchSlotValuesWithRetry({
      retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 2, rarity: 3, level: 180, familiarityActive: false }),
      effectId: 2, rarity: 3, level: 180, load: async () => mk(2, 20), isCurrent: () => currentItem === 55206,
    }),
    fetchSlotValuesWithRetry({
      retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 11841, rarity: 3, level: 180, familiarityActive: false }),
      effectId: 11841, rarity: 3, level: 180, load: async () => mk(11841, 124), isCurrent: () => currentItem === 55206,
    }),
    fetchSlotValuesWithRetry({
      retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 19171, rarity: 3, level: 180, familiarityActive: false }),
      effectId: 19171, rarity: 3, level: 180,
      load: async () => {
        slot4Attempts += 1;
        if (slot4Attempts <= 2) throw new Error("transient IPC failure");
        return mk(19171, 180);
      },
      isCurrent: () => currentItem === 55206,
    }),
  ]);
  assert.equal(canUseMaxValue(results[2]), true);
  assert.equal(results[2].kind === "ready" ? results[2].entries.values[0].value : null, 124);
  assert.equal(results[3].kind, "unavailable");
  assert.equal(canUseMaxValue(results[3]), false);

  // Explicit per-row retry recovers slot #4 to 180 with max enabled.
  const recovered = await fetchSlotValuesWithRetry({
    retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 19171, rarity: 3, level: 180, familiarityActive: false }),
    effectId: 19171, rarity: 3, level: 180,
    load: async () => mk(19171, 180),
    isCurrent: () => currentItem === 55206,
  });
  assert.equal(canUseMaxValue(recovered), true);
  assert.equal(recovered.kind === "ready" ? recovered.entries.values[0].value : null, 180);

  // Stale item switch drops in-flight completion.
  currentItem = 99999;
  const stale = await fetchSlotValuesWithRetry({
    retryKey: slotValuesIdentity({ isPc30001: true, mode: "save", itemId: 55206, effectId: 19171, rarity: 3, level: 180, familiarityActive: false }),
    effectId: 19171, rarity: 3, level: 180,
    load: async () => mk(19171, 180),
    isCurrent: () => currentItem === 55206,
  });
  assert.equal(stale.kind, "empty");
});

test("StarIntent, installed star map and same-value roll mismatch repair work as specified", () => {
  const starMap = buildInstalledStarMap({
    starred_effect_ids: [11841],
    known_effect_ranges: [[100, 110], [11840, 11845]],
  });
  assert.equal(lookupInstalledStar(11841, starMap), true);
  assert.equal(lookupInstalledStar(11842, starMap), false);
  assert.equal(lookupInstalledStar(50000, starMap), null);

  assert.equal(starIntentOnIdChange(), "derive");
  assert.equal(starIntentOnModeChange("force_on", false), "inherit");
  assert.equal(starIntentOnModeChange("force_off", true), "force_off");
  assert.equal(starIntentEffective("force_on", false, false), true);
  assert.equal(starIntentEffective("force_off", true, true), false);
  assert.equal(starIntentPatchValue("force_on", true, false, false), true);
  assert.equal(starIntentPatchValue("force_off", true, true, true), false);
  assert.equal(starIntentPatchValue("force_on", true, true, true), null);
  assert.equal(starIntentPatchValue("inherit", true, true, true), null);

  assert.equal(hasRollAuditMismatch({ findings: [{ code: "value_not_natural", slot: 3 }] }, 3), true);
  assert.equal(hasRollAuditMismatch({ findings: [{ code: "value_not_natural", slot: 3 }] }, 2), false);
  assert.equal(hasRollAuditMismatch({ unverified: [{ code: "roll_out_of_range", slot: 1 }] }, 1), true);
});

test("manual Add and edited favorites serialize both marker directions without losing inherited false", () => {
  for (const marker of [true, false]) {
    const direct = queuedEffect(0, 11841, 124, marker);
    for (const resolved of [manualStar(marker ? "force_on" : "force_off", !marker, !marker),
      manualStar("inherit", marker, !marker)]) {
      assert.deepEqual(JSON.parse(JSON.stringify(queuedEffect(0, 11841, 124, resolved))), direct);
      assert.equal(resolved, marker);
    }
  }
  assert.equal("star" in queuedEffect(0, 11841, 124, manualStar("inherit", undefined, null)), false);
});

test("55206 repair requires original identity and an exact value or explicit correction", () => {
  for (const [id, value] of [[11841, 124], [19171, 180]]) {
    const legal = [{ value, roll_min: 100, roll_max: 100 }];
    const check = (roll: number, familiarity_mismatch = false, current = id, raw = value, staged: number | null = null) =>
      rollRepair({ findings: [{ slot: 3, code: "value_not_natural", roll, familiarity_mismatch }] },
        3, id, current, String(raw), staged, legal);
    assert.deepEqual(check(99), { kind: "repair", roll: 100 });
    assert.deepEqual(check(100, true), { kind: "repair", roll: 100 });
    assert.equal(check(100)?.kind, "warning");
    assert.equal(check(99, false, id, 777)?.kind, "correct_value");
    assert.equal(check(99, false, id + 1), null);
    assert.equal(check(100, true, id, value, 100), null);
  }
});

test("late A, sibling failure and unmount cannot evict valid values", async () => {
  const cache = createSlotCache();
  const payload = { effect_id: 1, rarity: 3, level: 180, star: false,
    values: [{ value: 1, roll_min: 1, roll_max: 2, top_fraction: 1, probability: 1 }] };
  for (const bad of [{ ...payload, star: 1 }, { ...payload, values: [{}] },
    { ...payload, values: [{ ...payload.values[0], probability: NaN }] }]) {
    assert.equal(validateEffectValuesResponse(bad, 1, 3, 180), false);
  }
  let loads = 0;
  const duplicate = { retryKey: "same", effectId: 1, rarity: 3, level: 180, isCurrent: () => true,
    load: async () => { loads++; return payload; } };
  const slots = await Promise.all([cache.load(duplicate), cache.load(duplicate)]);
  assert.deepEqual(slots.map(slot => slot.kind), ["ready", "ready"]);
  assert.equal(loads, 1);
  const params = { retryKey: "A", effectId: 1, rarity: 3, level: 180 };
  let generation = 1;
  let rejectLate!: (error: Error) => void;
  const delayed = new Promise<unknown>((_, reject) => { rejectLate = reject; });
  const stale = cache.load({ ...params, isCurrent: () => generation === 1, load: () => delayed });
  generation++;
  await cache.load({ ...params, retryKey: "B", load: async () => payload });
  generation++;
  const sibling = cache.load({ ...params, load: () => delayed });
  assert.equal((await cache.load({ ...params, load: async () => payload })).kind, "ready");
  rejectLate(Error("late failure"));
  assert.equal((await stale).kind, "empty");
  assert.equal((await sibling).kind, "ready");
  assert.equal(cache.get("A"), payload);
  assert.equal((await cache.load({ ...params, retryKey: "C", load: async () => null })).kind, "unavailable");
  assert.equal((await cache.load({ ...params, retryKey: "C", load: async () => payload })).kind, "ready");
  const unmount = cache.load({ ...params, retryKey: "D", isCurrent: () => generation === 3, load: async () => payload });
  generation++;
  assert.equal((await unmount).kind, "empty");
  assert.equal(cache.get("D"), undefined);
});

test("pending Set Bonus+ survives incomplete rules and only a matching Set renders", () => {
  for (const state of ["checking", "unavailable", true] as const)
    assert.equal(setBonusPlusIntentOnRulesResolved("explicit_enable", state), "explicit_enable");
  assert.equal(matchingSetRow("set", 15, 15), true);
  for (const id of [null, 0xffffffff, 16]) assert.equal(matchingSetRow("set", id, 15), false);
});

test("held seventh effect stays pinned after selecting away and restores every stored byte locally", () => {
  const candidates = Array.from({ length: 500 }, (_, i) => ({ id: i + 10 }));
  const saved = Array.from({ length: 7 }, (_, i) => ({ id: i === 6 ? "1" : "20", raw: "187", prefix: "2", metadata: "262144", tail0: "61", tail1: "63" }));
  const draft = structuredClone(saved);
  draft[6] = { ...saved[6], id: "22", raw: "0", metadata: "0" };
  for (const filtered of [candidates, []]) {
    const visible = visiblePickerOptions(candidates, filtered, Number(saved[6].id));
    assert.equal(visible[0].id, 1);
    assert.ok(visible.length <= 400);
    assert.ok(!visiblePickerOptions(candidates, filtered, Number(saved[0].id)).some(c => c.id === 1));
  }
  assert.equal(restoreHeldSlot(saved, 0, 1, new Set()), null);
  draft[6] = restoreHeldSlot(saved, 6, 1, new Set())!;
  // The six little-endian u32 fields in nioh3-save/src/transform.rs.
  const bytes = (slots: typeof saved) => {
    const buffer = Buffer.alloc(slots.length * 24);
    slots.forEach((slot, index) => {
      [slot.prefix, slot.id, slot.raw, slot.metadata, slot.tail0, slot.tail1].forEach((word, field) =>
        buffer.writeUInt32LE(Number(word), index * 24 + field * 4));
    });
    return buffer;
  };
  assert.deepEqual(bytes(draft), bytes(saved));
});

test("blacksmithOnlyGraces keeps natural graces separate and tags smith-only graces", () => {
  const rules = {
    graces: [0x6553, 0xCE68],
    blacksmith_graces: [0x6553, 0xCE68, 0x4FA3, 0x4FA3, 0xB1E9],
  };
  assert.deepEqual(blacksmithOnlyGraces(rules), [0x4FA3, 0xB1E9]);
  assert.equal(isBlacksmithOnlyGrace(0x4FA3, rules), true);
  assert.equal(isBlacksmithOnlyGrace(0x6553, rules), false);
  assert.equal(isBlacksmithOnlyGrace(0x1234, rules), false);
  assert.deepEqual(blacksmithOnlyGraces({ graces: [0x6553] }), []);
  assert.deepEqual(blacksmithOnlyGraces({ graces: [], blacksmith_graces: [] }), []);
});

test("resolveSelectedEffectValuePolicy resolves selected identity instead of template slot role", () => {
  const baseRules = {
    innate: [0x7266],
    set_effect: null as number | null,
    graces: [0x6553],
    blacksmith_graces: [0x6553, 0x4FA3],
    random_pool: [{ effect_id: 0xEA53 }],
    hell_pool: [{ effect_id: 0x1111 }],
    roles: ["innate", "random", "random", "random", "random", "grace"],
  };

  // Empty slot always hides numeric input and writes 0.
  for (const modded of [false, true]) {
    const empty = resolveSelectedEffectValuePolicy({ effectId: 0xffffffff, rules: baseRules, modded });
    assert.equal(empty.isEmpty, true);
    assert.equal(empty.showNumericInput, false);
    assert.equal(empty.allowMaximize, false);
    assert.equal(empty.emptyWriteValue, 0);
  }

  // Legal mode: Grace (natural OR blacksmith-only) is fixed with no numeric input.
  const smithGraceLegal = resolveSelectedEffectValuePolicy({ effectId: 0x4FA3, rules: baseRules, modded: false });
  assert.equal(smithGraceLegal.actualRole, "grace");
  assert.equal(smithGraceLegal.showNumericInput, false);
  assert.equal(smithGraceLegal.isFixedValue, true);
  assert.equal(smithGraceLegal.allowMaximize, false);
  assert.equal(smithGraceLegal.validateNaturalValue, false);
  assert.equal(smithGraceLegal.requiresRoll, false);
  assert.equal(smithGraceLegal.showValueDetails, false);

  // Modded mode: replacing a Grace slot with an ordinary/innate/hell affix exposes numeric input with NO raw-value warning.
  for (const [id, expectedRole] of [[0xEA53, "random"], [0x7266, "innate"], [0x1111, "hell"], [0x9999, "ordinary"]] as const) {
    const policy = resolveSelectedEffectValuePolicy({ effectId: id, rules: baseRules, modded: true });
    assert.equal(policy.actualRole, expectedRole);
    assert.equal(policy.showNumericInput, true);
    assert.equal(policy.allowMaximize, true);
    assert.equal(policy.validateNaturalValue, false);
    assert.equal(policy.showModdedRawValueHint, false);
  }

  // Modded mode: Grace or Set or flag-only effect STILL exposes raw numeric input with non-blocking hint.
  const graceModded = resolveSelectedEffectValuePolicy({ effectId: 0x4FA3, rules: baseRules, modded: true });
  assert.equal(graceModded.actualRole, "grace");
  assert.equal(graceModded.showNumericInput, true);
  assert.equal(graceModded.allowMaximize, false);
  assert.equal(graceModded.showModdedRawValueHint, true);

  const setModded = resolveSelectedEffectValuePolicy({
    effectId: 0xF6B6,
    rules: { ...baseRules, set_effect: 0xF6B6 },
    modded: true,
    isCatalogSet: true,
  });
  assert.equal(setModded.actualRole, "set");
  assert.equal(setModded.showNumericInput, true);
  assert.equal(setModded.showModdedRawValueHint, true);

  const flagOnlyLegal = resolveSelectedEffectValuePolicy({
    effectId: 0x2222,
    rules: baseRules,
    modded: false,
    isFlagOnly: true,
  });
  assert.equal(flagOnlyLegal.showNumericInput, false);
  assert.equal(flagOnlyLegal.isFixedValue, true);

  const flagOnlyModded = resolveSelectedEffectValuePolicy({
    effectId: 0x2222,
    rules: baseRules,
    modded: true,
    isFlagOnly: true,
  });
  assert.equal(flagOnlyModded.showNumericInput, true);
  assert.equal(flagOnlyModded.showModdedRawValueHint, true);

  // Bug 5: PC3 Yokai weapon innate collision (0xF6B6 / 63158) is innate with numeric input, NOT Set.
  const yokaiRules = {
    innate: [0xF6B6],
    set_effect: null,
    graces: [],
    blacksmith_graces: [],
    random_pool: [],
    hell_pool: [],
  };
  const yokaiLegal = resolveSelectedEffectValuePolicy({
    effectId: 0xF6B6,
    rules: yokaiRules,
    isCatalogSet: true,
    modded: false,
  });
  assert.equal(yokaiLegal.actualRole, "innate");
  assert.equal(yokaiLegal.showNumericInput, true);
  assert.equal(yokaiLegal.allowMaximize, true);
  assert.equal(yokaiLegal.validateNaturalValue, true);
  assert.equal(yokaiLegal.requiresRoll, true);

  // Real Set control carrying 0xF6B6 at local set_effect stays Set.
  const realSetLegal = resolveSelectedEffectValuePolicy({
    effectId: 0xF6B6,
    rules: { ...yokaiRules, innate: [], set_effect: 0xF6B6 },
    isCatalogSet: true,
    modded: false,
  });
  assert.equal(realSetLegal.actualRole, "set");
  assert.equal(realSetLegal.showNumericInput, false);
  assert.equal(realSetLegal.isFixedValue, true);
});
