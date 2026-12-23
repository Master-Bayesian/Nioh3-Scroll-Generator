import assert from "node:assert/strict";
import test from "node:test";
import {
  AFFIX_RARITY_COLORS_DEFAULT,
  AFFIX_RARITY_COLORS_STORAGE_KEY,
  APPEARANCE_DEFAULTS,
  clampFontScale,
  FONT_SCALE_DEFAULT,
  FONT_SCALE_STORAGE_KEY,
  readAffixRarityColors,
  readAppearancePreference,
  readFontScale,
  resolveAffixRarityColors,
  resolveAppearancePreference,
  resolveFontScale,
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

test("font scale clamps safely to 80..150 in steps of 5 and persists", () => {
  assert.equal(FONT_SCALE_DEFAULT, 100);
  assert.equal(clampFontScale(50), 80);
  assert.equal(clampFontScale(80), 80);
  assert.equal(clampFontScale(122), 120);
  assert.equal(clampFontScale(123), 125);
  assert.equal(clampFontScale(200), 150);
  assert.equal(clampFontScale(Number.NaN), 100);
  assert.equal(resolveFontScale(null), 100);
  assert.equal(resolveFontScale("bad"), 100);
  assert.equal(resolveFontScale("135"), 135);
  assert.equal(readFontScale(makeStorage({ [FONT_SCALE_STORAGE_KEY]: "125" })), 125);
  assert.equal(readFontScale(makeStorage({ [FONT_SCALE_STORAGE_KEY]: "30" })), 80);
  assert.equal(readFontScale(makeStorage({ [FONT_SCALE_STORAGE_KEY]: "999" })), 150);
  assert.equal(readFontScale(null), 100);
  assert.equal(
    readFontScale({
      getItem() {
        throw new Error("denied");
      },
    }),
    100,
  );
});

test("native affix rarity color toggle defaults ON and parses persisted values", () => {
  assert.equal(AFFIX_RARITY_COLORS_DEFAULT, true);
  assert.equal(resolveAffixRarityColors(null), true);
  assert.equal(resolveAffixRarityColors(undefined), true);
  assert.equal(resolveAffixRarityColors("invalid"), true);
  assert.equal(resolveAffixRarityColors("on"), true);
  assert.equal(resolveAffixRarityColors("off"), false);
  assert.equal(resolveAffixRarityColors("false"), false);
  assert.equal(readAffixRarityColors(makeStorage({})), true);
  assert.equal(readAffixRarityColors(makeStorage({ [AFFIX_RARITY_COLORS_STORAGE_KEY]: "off" })), false);
  assert.equal(readAffixRarityColors(makeStorage({ [AFFIX_RARITY_COLORS_STORAGE_KEY]: "on" })), true);
  assert.equal(
    readAffixRarityColors({
      getItem() {
        throw new Error("denied");
      },
    }),
    true,
  );
});
