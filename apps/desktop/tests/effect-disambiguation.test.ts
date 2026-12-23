import assert from "node:assert/strict";
import { test } from "node:test";
import type { EffectValueParams } from "../../../packages/contracts/scroll-route";
import { EFFECT_SCOPE_BITS } from "../../../packages/contracts/scroll-route";
import {
  affixTierInfo,
  computeEffectValueRange,
  disambiguateEffects,
  foldPayloadDuplicates,
  formatScopeLabels,
  normalizeEffectValue,
  type EffectMetaInput,
} from "../../workshop/effect-disambiguation";

test("R5 level 200 uses installed lottery at value level 210 and respects worker ranges", () => {
  const curve = Array.from({ length: 211 }, (_, i) => [0, 0, i * 20, 0, 0]);
  const params = { scale: 2, base: 0, lo: 50, hi: 100, upper20: false,
    fam_scale: 0, fam_base: 9, fam_hi: 0, acc_scale: 0, acc_base: 0, acc_lo: 0, acc_hi: 0 };
  const items = [0xa0a7, 0xd75f].map(id => ({ id, name: "same" }));
  const ctx = { level: 200, rarity: 5, levelCurve: curve, familiar: false, accessory: false,
    getMeta: (id: number) => ({ value_params: id === 0xa0a7 ? params : { ...params, base: 50, hi: 50 } }) };
  const installed = { ...ctx, rollWindows: Array<[number, number]>(6).fill([90, 100]) };
  assert.deepEqual(computeEffectValueRange(params, curve, 210, false, false), [210, 420]);
  assert.equal(disambiguateEffects(items, ctx).get(0xa0a7)?.rangeText, "");
  const result = disambiguateEffects(items, installed);
  assert.equal(result.get(0xa0a7)?.rangeText, "399–420");
  assert.equal(result.get(0xd75f)?.rangeText, "260");
  assert.equal(disambiguateEffects([{ ...items[0], min: 7, max: 12 }], installed).get(0xa0a7)?.rangeText, "7–12");
  const r4 = disambiguateEffects(items, { ...installed, level: 210, rarity: 4 });
  assert.equal(r4.get(0xd75f)?.rangeText, "250");
  const r5 = disambiguateEffects(items, { ...installed, level: 201 });
  assert.equal(r5.get(0xd75f)?.rangeText, "260");
  assert.equal(r5.get(0xa0a7)?.rangeText, "399–420");
  const held = disambiguateEffects(items, { ...installed, appliedId: 0xd75f });
  assert.equal(held.get(0xd75f)?.rangeText, "269");
  assert.equal(held.get(0xa0a7)?.rangeText, "399–420");
});

function makeCurve(rows: [number, number, number, number, number][]): number[][] {
  return rows;
}

test("normalizeEffectValue matches equipment_rules.rs:754-799 including upper20, familiarity, and accessory", () => {
  const curve = makeCurve([
    [1000, 500, 2000, 800, 0],
    [1500, 750, 2500, 1200, 0],
    [2000, 1000, 3000, 1600, 0],
  ]);

  const linear: EffectValueParams = {
    scale: 0, base: 100, lo: 10, hi: 50,
    fam_scale: 1, fam_base: 5, fam_hi: 20,
    acc_scale: 2, acc_base: 2, acc_lo: 1, acc_hi: 11,
    upper20: false,
  };
  // level 1 -> scale(0)=1500 (1.5), roll 0 -> 100 + 1.5*10 = 115; roll 100 -> 100 + 1.5*50 = 175
  assert.equal(normalizeEffectValue(linear, curve, 0, 1, false, false), 115);
  assert.equal(normalizeEffectValue(linear, curve, 100, 1, false, false), 175);
  // familiarity (non-accessory): + fam_base(5) + trunc(750 * 20 / 1000) = + 20
  assert.equal(normalizeEffectValue(linear, curve, 100, 1, true, false), 195);
  // accessory skips fam bonus and adds acc interp: scale(2)=2500 (2.5), roll 100 -> 2 + 2.5*11 = 29
  assert.equal(normalizeEffectValue(linear, curve, 100, 1, true, true), 204);
  assert.deepEqual(computeEffectValueRange(linear, curve, 1, false, false), [115, 175]);
  assert.deepEqual(computeEffectValueRange(linear, curve, 1, true, false), [135, 195]);
  assert.deepEqual(computeEffectValueRange(linear, curve, 1, true, true), [119, 204]);

  // upper20 clamps roll < 80 to base, interpolates 80..100
  const upper: EffectValueParams = { ...linear, upper20: true };
  assert.equal(normalizeEffectValue(upper, curve, 0, 1, false, false), 100);
  assert.equal(normalizeEffectValue(upper, curve, 79, 1, false, false), 100);
  assert.equal(normalizeEffectValue(upper, curve, 80, 1, false, false), 115);
  assert.equal(normalizeEffectValue(upper, curve, 100, 1, false, false), 175);
  assert.deepEqual(computeEffectValueRange(upper, curve, 1, false, false), [100, 175]);

  // Out-of-range level returns null range safely
  assert.equal(computeEffectValueRange(linear, curve, 99, false, false), null);
});

test("affixTierInfo maps exactly 0..5 to C/B/A/S/SS/SSS and leaves unknown null", () => {
  assert.deepEqual(
    [0, 1, 2, 3, 4, 5].map((t) => affixTierInfo(t)?.code),
    ["C", "B", "A", "S", "SS", "SSS"],
  );
  for (const bad of [-1, 6, 99, null, undefined, Number.NaN, 1.5]) {
    assert.equal(affixTierInfo(bad), null);
  }
});

test("formatScopeLabels decodes 6-bit equipment scope mask", () => {
  assert.deepEqual(formatScopeLabels(0), []);
  assert.deepEqual(formatScopeLabels(EFFECT_SCOPE_BITS.melee | EFFECT_SCOPE_BITS.scroll), ["近战", "绘卷"]);
  assert.deepEqual(
    formatScopeLabels(
      EFFECT_SCOPE_BITS.melee |
      EFFECT_SCOPE_BITS.ranged |
      EFFECT_SCOPE_BITS.armor |
      EFFECT_SCOPE_BITS.accessory |
      EFFECT_SCOPE_BITS.soul_core |
      EFFECT_SCOPE_BITS.scroll,
    ),
    ["近战", "远程", "防具", "饰品", "魂核", "绘卷"],
  );
});

test("disambiguateEffects distinguishes 13 auto-life-recovery (0x431C) and 10 damage (0x2F79) rows without hex", () => {
  const curve = makeCurve([[1000, 1000, 1000, 1000, 1000]]);
  const metaMap = new Map<number, EffectMetaInput>();
  const mk = (base: number, tier: number, scope: number, journey: number | null = null): EffectMetaInput => ({
    raw_rarity_tier: tier,
    star: false,
    hell: false,
    grace: false,
    journey_start: journey,
    scope,
    payload_group: null,
    value_params: {
      scale: 0, base, lo: 0, hi: 0,
      fam_scale: 0, fam_base: 0, fam_hi: 0,
      acc_scale: 0, acc_base: 0, acc_lo: 0, acc_hi: 0,
      upper20: false,
    },
  });

  // 13 rows mirroring group 0x431C (打倒敌人时赋予自动恢复体力)
  const autoLifeRows: [number, EffectMetaInput][] = [
    [0x2493, mk(100, 3, 0, 1)],
    [0xc965, mk(100, 3, 0, null)],
    [0xe7e5, mk(150, 3, 0, null)],
    [0x8d11, mk(200, 3, 0, null)],
    [0x400f, mk(33, 2, EFFECT_SCOPE_BITS.melee | EFFECT_SCOPE_BITS.armor, 1)],
    [0xe0c6, mk(10, 2, EFFECT_SCOPE_BITS.ranged, 1)],
    [0xed4a, mk(33, 2, EFFECT_SCOPE_BITS.armor, 1)],
    [0x84e9, mk(17, 2, EFFECT_SCOPE_BITS.accessory, 1)],
    [0xbfd3, mk(17, 0, 0, null)],
    [0x23a7, mk(33, 0, 0, null)],
    [0xf8ad, mk(17, 0, 0, null)],
    [0xaa67, mk(27, 0, 0, null)],
    [0x6b5b, mk(9, 0, 0, null)],
  ];
  for (const [id, meta] of autoLifeRows) metaMap.set(id, meta);

  const items13 = autoLifeRows.map(([id]) => ({ id, name: "打倒敌人时赋予自动恢复体力" }));
  const result13 = disambiguateEffects(items13, {
    level: 0, rarity: 0, rollWindows: [[0, 100]], familiar: false, accessory: false,
    levelCurve: curve,
    showIds: false,
    getMeta: (id) => metaMap.get(id),
  });
  const texts13 = [...result13.values()].map((e) => e.text);
  assert.equal(new Set(texts13).size, 13, "all 13 rows must have distinct labels");
  for (const text of texts13) {
    assert.ok(text.length > 0);
    assert.doesNotMatch(text, /2493|C965|E7E5|8D11|400F|E0C6|ED4A|84E9|BFD3|23A7|F8AD|AA67|6B5B/i);
    assert.doesNotMatch(text, /%|秒/); // never invent unverified units
  }
  // Value comes first
  assert.match(result13.get(0x8d11)!.text, /^200 · S/);

  // 10 rows mirroring group 0x2F79 (打倒敌人时赋予造成伤害增加)
  const damageRows: [number, EffectMetaInput][] = [
    [0xda6e, mk(100, 3, 0, 1)],
    [0xff1e, mk(300, 3, 0, null)],
    [0xfdbb, mk(100, 3, 0, null)],
    [0x3cd7, mk(150, 3, 0, null)],
    [0x886c, mk(200, 3, 0, null)],
    [0x7640, mk(200, 3, 0, null)],
    [0x38ae, mk(150, 3, 0, 1)],
    [0x5d27, mk(50, 2, EFFECT_SCOPE_BITS.melee, 1)],
    [0xc5ea, mk(25, 2, EFFECT_SCOPE_BITS.armor, 1)],
    [0x4c13, mk(25, 2, EFFECT_SCOPE_BITS.accessory, 1)],
  ];
  for (const [id, meta] of damageRows) metaMap.set(id, meta);
  const items10 = damageRows.map(([id]) => ({ id, name: "打倒敌人时赋予造成伤害增加" }));
  const result10 = disambiguateEffects(items10, {
    level: 0, rarity: 0, rollWindows: [[0, 100]], familiar: false, accessory: false,
    levelCurve: curve,
    showIds: false,
    getMeta: (id) => metaMap.get(id),
  });
  const texts10 = [...result10.values()].map((e) => e.text);
  assert.equal(new Set(texts10).size, 10, "all 10 rows must have distinct labels");
  for (const text of texts10) {
    assert.doesNotMatch(text, /DA6E|FF1E|FDBB|3CD7|886C|7640|38AE|5D27|C5EA|4C13/i);
  }
});

test("foldPayloadDuplicates folds identical payload groups without dropping IDs and keeps preferred ID primary", () => {
  const items = [
    { id: 0x4e5f, name: "备用" },
    { id: 0xd5b4, name: "备用" },
    { id: 0xbfa0, name: "备用" },
    { id: 0x1234, name: "体力" },
  ];
  const pg = new Map<number, number | null>([
    [0x4e5f, 1],
    [0xd5b4, 1],
    [0xbfa0, 1],
    [0x1234, null],
  ]);

  const folded = foldPayloadDuplicates(items, (i) => i.name, (id) => pg.get(id) ?? null, 0xd5b4);
  assert.equal(folded.length, 2);
  assert.equal(folded[0].primary.id, 0xd5b4);
  assert.deepEqual(folded[0].variants.map((v) => v.id), [0x4e5f, 0xbfa0]);
  assert.equal(folded[1].primary.id, 0x1234);
  assert.equal(folded[1].variants.length, 0);
});
