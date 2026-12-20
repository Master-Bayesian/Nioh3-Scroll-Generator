import { test } from "node:test";
import assert from "node:assert/strict";
import locales from "../../workshop/ui-locales.json";
import {
  PC3_MODDED_FAMILIARITY_CAP, PC3_OUT_OF_RANGE, pc3LegalChangesFit,
  pc3LegalRange, pc3PlusCap, setBonusPlusChange, setBonusPlusStatus,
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

test("Set Bonus+ supports repair, explicit clear, and clear on downgrade", () => {
  assert.equal(setBonusPlusChange(false, true, false), true);
  assert.equal(setBonusPlusChange(true, false, false), false);
  assert.equal(setBonusPlusChange(true, true, true), false);
  assert.equal(setBonusPlusChange(false, true, true), undefined);
  assert.equal(setBonusPlusChange(false, false, false), undefined);
  assert.equal(setBonusPlusChange(undefined, false, false), undefined);
  assert.deepEqual(locales.ui[setBonusPlusStatus(true)], ["Set Bonus+: On", "揃え効果+：あり"]);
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
