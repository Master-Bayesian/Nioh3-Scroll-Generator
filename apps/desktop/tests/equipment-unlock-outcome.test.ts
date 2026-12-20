import assert from "node:assert/strict";
import test from "node:test";
import type { EquipmentUnlockResult } from "../src/operations-api";
import { equipmentUnlockFailureMessage, notifyEquipmentUnlockChanges } from "../../workshop/equipment-unlock-outcome";
import { LiveCharacterAuthority } from "../../workshop/live-character-authority";
import locales from "../../workshop/ui-locales.json";

test("an uncertain unlock invalidates the live snapshot even with zero verified unlocks", () => {
  const authority = new LiveCharacterAuthority();
  const previousRevision = authority.revision;
  const uncertain: EquipmentUnlockResult = {
    state: "uncertain",
    verified_unlocked: 0,
    remaining_locked: 2,
    first_failed_container: "bag",
    first_failed_slot: 0,
    failure_code: "write_failed",
    error: "fixture detail",
  };
  const invalidate = () => authority.invalidate(true);
  notifyEquipmentUnlockChanges(null, invalidate);
  assert.equal(authority.permits(previousRevision), true);
  notifyEquipmentUnlockChanges(uncertain, invalidate);
  assert.equal(authority.permits(previousRevision), false);
  assert.equal(authority.reviewRequired, true);
  notifyEquipmentUnlockChanges(
    { state: "verified", verified_unlocked: 1, remaining_locked: 0 },
    () => authority.invalidate(false),
  );
  assert.equal(authority.revision, previousRevision + 2);
});

test("equipment unlock failure codes have distinct messages in all three locales", () => {
  const catalog: Record<string, string[]> = locales.ui;
  const keys = Object.values(equipmentUnlockFailureMessage);
  assert.equal(new Set(keys).size, keys.length);
  for (const key of keys) {
    assert.match(key, /\p{Script=Han}/u);
    const translation = catalog[key];
    assert.ok(translation, key);
    assert.equal(translation.length, 2);
    assert.match(translation[0], /[A-Za-z]/);
    assert.match(translation[1], /[\p{Script=Hiragana}\p{Script=Katakana}]/u);
  }
  assert.deepEqual(catalog[equipmentUnlockFailureMessage.write_failed], [
    "Could not write the equipment flag.",
    "装備のフラグを書き込めませんでした。",
  ]);
});
