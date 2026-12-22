import assert from "node:assert/strict";
import test from "node:test";
import {
  APPEARANCE_DEFAULTS,
  readAppearancePreference,
  resolveAppearancePreference,
} from "../../workshop/Appearance";

function makeStorage(entries: Record<string, string>) {
  const map = new Map(Object.entries(entries));
  return {
    getItem(key: string) {
      return map.has(key) ? map.get(key)! : null;
    },
  };
}

test("fresh appearance defaults resolve to vermilion and workshop", () => {
  assert.deepEqual(APPEARANCE_DEFAULTS, { accent: "vermilion", style: "workshop" });
  const empty = makeStorage({});
  assert.equal(readAppearancePreference("accent", empty), "vermilion");
  assert.equal(readAppearancePreference("style", empty), "workshop");
  assert.equal(resolveAppearancePreference("accent", null), "vermilion");
  assert.equal(resolveAppearancePreference("style", undefined), "workshop");
});

test("invalid stored appearance values fall back to defaults", () => {
  const invalid = makeStorage({
    "nioh3-accent": "indigo",
    "nioh3-style": "arc",
  });
  assert.equal(readAppearancePreference("accent", invalid), "vermilion");
  assert.equal(readAppearancePreference("style", invalid), "workshop");
  assert.equal(resolveAppearancePreference("accent", ""), "vermilion");
  assert.equal(resolveAppearancePreference("style", "modern"), "workshop");
});

test("inaccessible storage falls back cleanly to defaults", () => {
  const denied = {
    getItem() {
      throw new Error("SecurityError: storage denied");
    },
  };
  assert.equal(readAppearancePreference("accent", denied), "vermilion");
  assert.equal(readAppearancePreference("style", denied), "workshop");
  assert.equal(readAppearancePreference("accent", null), "vermilion");
  assert.equal(readAppearancePreference("style", null), "workshop");
});

test("valid persisted appearance pairs including aizome are preserved", () => {
  const savedAizome = makeStorage({
    "nioh3-accent": "aizome",
    "nioh3-style": "sharp",
  });
  assert.equal(readAppearancePreference("accent", savedAizome), "aizome");
  assert.equal(readAppearancePreference("style", savedAizome), "sharp");

  const savedTeal = makeStorage({
    "nioh3-accent": "teal",
    "nioh3-style": "compact",
  });
  assert.equal(readAppearancePreference("accent", savedTeal), "teal");
  assert.equal(readAppearancePreference("style", savedTeal), "compact");
});
