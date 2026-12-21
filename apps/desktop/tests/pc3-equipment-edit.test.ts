import { test } from "node:test";
import assert from "node:assert/strict";
import locales from "../../workshop/ui-locales.json";
import {
  PC3_MODDED_FAMILIARITY_CAP, PC3_OUT_OF_RANGE, maxStarMarkers, pc3LegalChangesFit,
  pc3LegalRange, pc3PlusCap, isSetBonusPlusDowngraded, resolveSlotStarMarker, setBonusPlusChange, setBonusPlusControl,
  setBonusPlusIntentOnModeChange, setBonusPlusIntentOnRarityChange, setBonusPlusIntentOnRulesResolved,
  setBonusPlusIntentOnToggle, setBonusPlusStatus, soulCoreKeepsMarker, starMarkerLimitMessage,
  type SetBonusPlusIntent,
} from "../../workshop/pc3-equipment-edit";
import { publicError } from "../../workshop/public-errors";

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
  assert.equal(maxStarMarkers(true, false), 1);
  assert.equal(maxStarMarkers(false, true), 1);
  assert.ok(locales.ui[starMarkerLimitMessage(2)]?.every(Boolean));
  assert.ok(locales.ui[starMarkerLimitMessage(1)]?.every(Boolean));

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
