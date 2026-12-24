import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { IngotOwnershipReason } from "../../../packages/contracts/player-editor";
import {
  canEditIngot,
  formatIngotOwnershipUnavailableMessage,
  ingotOwnershipReasonText,
  resolveIngotOwnershipState,
} from "../../workshop/player-resources-model";
import { setUiLocale } from "../../workshop/presentation";

const ALL_INGOT_REASONS: readonly IngotOwnershipReason[] = [
  "held_read_failed",
  "held_framing_mismatch",
  "held_unrecognized_item_flags",
  "storage_read_failed",
  "storage_framing_mismatch",
  "storage_unrecognized_item_flags",
];

test("FB-04: resolveIngotOwnershipState and canEditIngot fail closed on absent, unavailable, or inconsistent snapshots", () => {
  assert.equal(resolveIngotOwnershipState({ ingot_owned: true, ingot_ownership_state: "owned" }), "owned");
  assert.equal(canEditIngot({ ingot_owned: true, ingot_ownership_state: "owned" }), true);

  assert.equal(resolveIngotOwnershipState({ ingot_owned: false, ingot_ownership_state: "absent" }), "absent");
  assert.equal(canEditIngot({ ingot_owned: false, ingot_ownership_state: "absent" }), false);

  assert.equal(resolveIngotOwnershipState({ ingot_owned: false, ingot_ownership_state: "unavailable" }), "unavailable");
  assert.equal(canEditIngot({ ingot_owned: false, ingot_ownership_state: "unavailable" }), false);

  // Inconsistent owned flag fails closed to unavailable
  assert.equal(resolveIngotOwnershipState({ ingot_owned: false, ingot_ownership_state: "owned" }), "unavailable");
  assert.equal(canEditIngot({ ingot_owned: false, ingot_ownership_state: "owned" }), false);

  // Unknown runtime value fails closed to unavailable
  assert.equal(resolveIngotOwnershipState({ ingot_owned: true, ingot_ownership_state: "unknown_future" }), "unavailable");
  assert.equal(canEditIngot({ ingot_owned: true, ingot_ownership_state: "unknown_future" }), false);
});

test("FB-04: all 6 closed ingot_ownership_reason codes localize cleanly across zh-CN, en-US, and ja-JP without raw enum leaks", () => {
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = { documentElement: { lang: "zh-CN" } };

  try {
    for (const reason of ALL_INGOT_REASONS) {
      const zhReason = ingotOwnershipReasonText(reason);
      assert.ok(locales.ui[zhReason], `Missing translation for ${zhReason}`);
      assert.equal(locales.ui[zhReason].length, 2);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatIngotOwnershipUnavailableMessage(reason);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /held_|storage_|0x[0-9a-f]+|:\\|SAVEDATA/i, `${locale} leaked raw detail: ${msg}`);
      }
    }
    for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
      setUiLocale(locale);
      const fallback = formatIngotOwnershipUnavailableMessage(null);
      assert.ok(fallback.length > 0);
      assert.doesNotMatch(fallback, /null|undefined|held_|storage_/i);
    }
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }
});
