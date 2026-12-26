import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type {
  ClockUnavailableReason,
  GloryEditBlockReason,
  IngotOwnershipReason,
  PlayerEdit,
  PlayerResourceModuleReason,
  PlayerResources,
} from "../../../packages/contracts/player-editor";
import {
  canEditIngot,
  clockUnavailableReasonText,
  formatClockUnavailableMessage,
  formatCurrentClanMissingRecordMessage,
  formatGloryEditBlockedMessage,
  formatIngotOwnershipUnavailableMessage,
  formatModuleUnavailableMessage,
  formatPlayerResourcesError,
  ingotOwnershipReasonText,
  modulesForSection,
  moduleUnavailableReasonText,
  normalizePlayerResourcesSnapshot,
  playerReceiptDisposition,
  resolveIngotOwnershipState,
} from "../../workshop/player-resources-model";
import { playerResourceMessages, publicError } from "../../workshop/public-errors";
import { setUiLocale } from "../../workshop/presentation";

const ALL_INGOT_REASONS: readonly IngotOwnershipReason[] = [
  "held_read_failed",
  "held_framing_mismatch",
  "held_unrecognized_item_flags",
  "storage_read_failed",
  "storage_framing_mismatch",
  "storage_unrecognized_item_flags",
];

const ALL_MODULE_REASONS: readonly PlayerResourceModuleReason[] = [
  "signature_mismatch",
  "thresholds_mismatch",
  "wrapper_mismatch",
  "account_pointer_invalid",
  "memory_read_failed",
  "value_out_of_range",
  "mirror_out_of_range",
  "glory_mirror_mismatch",
  "unknown_current_clan",
  "current_clan_mirror_mismatch",
  "corrupted_clan_table",
  "contribution_overflow",
  "state_changed_while_reading",
];

const ALL_CLOCK_REASONS: readonly ClockUnavailableReason[] = [
  "clock_pointer_invalid",
  "clock_changed_while_reading",
  "clock_frequency_invalid",
  "clock_arithmetic_out_of_bounds",
  "clock_platform_unsupported",
];

const ALL_GLORY_REASONS: readonly GloryEditBlockReason[] = [
  "sequence_mismatch",
  "mirror_mismatch",
];

function withLocaleEnv(fn: () => void) {
  const priorDocument = (globalThis as { document?: unknown }).document;
  (globalThis as { document?: { documentElement: { lang: string } } }).document = {
    documentElement: { lang: "zh-CN" },
  };
  try {
    fn();
  } finally {
    setUiLocale("zh-CN");
    if (priorDocument === undefined) delete (globalThis as { document?: unknown }).document;
    else (globalThis as { document?: unknown }).document = priorDocument;
  }
}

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

test("FB-20261225-001: modulesForSection scopes reads strictly per tab", () => {
  assert.deepEqual(modulesForSection("ingot"), ["ingot"]);
  assert.deepEqual(modulesForSection("fragments"), ["fragments"]);
  assert.deepEqual(modulesForSection("glory"), ["glory", "clans"]);
});

test("FB-20261225-001: normalizePlayerResourcesSnapshot supports both modular v2 and legacy flat payloads and fails closed on unknown statuses", () => {
  const flatLegacy: PlayerResources["player_resources"] = {
    process_id: 4242,
    process_birth: "133800000000000000",
    snapshot_id: "a".repeat(64),
    experimental: true,
    ingot_owned: true,
    ingot_ownership_state: "owned",
    ingot_ownership_reason: null,
    ingot: "1234",
    ingot_max: "9999999999999",
    fragments: "567",
    fragments_max: "999999999",
    glory: "8900",
    glory_max: "2000000000",
    glory_editable: true,
    current_clan_id: 12,
    clans: [{ clan_id: 7, rank: 2, stored: "3000", tenure: "0" }],
  };
  const fromLegacy = normalizePlayerResourcesSnapshot(flatLegacy);
  assert.equal(fromLegacy.modules.ingot.status, "available");
  assert.equal(fromLegacy.modules.fragments.status, "available");
  assert.equal(fromLegacy.modules.glory.status, "available");
  assert.equal(fromLegacy.modules.clans.status, "available");
  if (fromLegacy.modules.clans.status === "available") {
    assert.equal(fromLegacy.modules.clans.current_clan_state, "record_missing");
    assert.equal(fromLegacy.modules.clans.clans[0].editable, true);
  }

  const modular: PlayerResources["player_resources"] = {
    ...flatLegacy,
    modules: {
      ingot: { status: "not_requested" },
      fragments: { status: "unavailable", reason_code: "value_out_of_range" },
      glory: {
        status: "available",
        snapshot_id: "b".repeat(64),
        value: "8900",
        max: "2000000000",
        editable: false,
        edit_block_reason: "mirror_mismatch",
      },
      clans: {
        status: "available",
        snapshot_id: "c".repeat(64),
        current_clan_id: 7,
        current_clan_state: "tenure_clock_unavailable",
        clock_reason: "clock_pointer_invalid",
        clans: [
          { clan_id: 7, rank: null, stored: "1500", tenure: null, editable: false, read_only_reason: "tenure_clock_unavailable" },
          { clan_id: 3, rank: 2, stored: "3000", tenure: "0", editable: true, read_only_reason: null },
        ],
      },
    },
  };
  const fromModular = normalizePlayerResourcesSnapshot(modular);
  assert.equal(fromModular.modules.ingot.status, "not_requested");
  assert.deepEqual(fromModular.modules.fragments, { status: "unavailable", reason_code: "value_out_of_range" });
  assert.equal(fromModular.modules.glory.status, "available");
  if (fromModular.modules.glory.status === "available") {
    assert.equal(fromModular.modules.glory.snapshot_id, "b".repeat(64));
    assert.equal(fromModular.modules.glory.editable, false);
    assert.equal(fromModular.modules.glory.edit_block_reason, "mirror_mismatch");
  }
  assert.equal(fromModular.modules.clans.status, "available");
  if (fromModular.modules.clans.status === "available") {
    assert.equal(fromModular.modules.clans.snapshot_id, "c".repeat(64));
    assert.equal(fromModular.modules.clans.clans[0].editable, false);
    assert.equal(fromModular.modules.clans.clans[1].editable, true);
  }

  const { ingot, glory, clans } = modular.modules!;
  assert.equal(glory.status, "available");
  assert.equal(clans.status, "available");
  if (glory.status !== "available" || clans.status !== "available") throw Error("Missing fixture modules");
  const invalid: Array<["ingot" | "glory" | "clans", unknown]> = [
    ["ingot", { status: "available", snapshot_id: flatLegacy.snapshot_id, value: "1234", max: "9999",
      ingot_owned: false, ingot_ownership_state: "unavailable", ingot_ownership_reason: "CANARY_无效" }],
    ["ingot", { ...ingot, status: "available", snapshot_id: flatLegacy.snapshot_id, value: "1234", max: "9999",
      ingot_owned: true, ingot_ownership_state: "owned", ingot_ownership_reason: "held_read_failed" }],
    ["glory", { ...glory, editable: true }],
    ["glory", { ...glory, edit_block_reason: null }],
    ["glory", { ...glory, edit_block_reason: "CANARY" }],
    ["clans", { ...clans, clock_reason: null }],
    ["clans", { ...clans, current_clan_id: 12, current_clan_state: "record_missing", clock_reason: null }],
    ["clans", { ...clans, clans: [{ ...clans.clans[0], rank: 1, tenure: "0", editable: true }] }],
    ["clans", { ...clans, clans: [clans.clans[0], { ...clans.clans[1], rank: 4 }] }],
    ["clans", { ...clans, clans: [...clans.clans, clans.clans[1]] }],
  ];
  for (const [module, payload] of invalid) {
    const probe = structuredClone(modular);
    Object.assign(probe.modules!, { [module]: payload });
    const actual = normalizePlayerResourcesSnapshot(probe);
    assert.deepEqual(actual.modules[module], { status: "unavailable", reason_code: "memory_read_failed" });
    assert.deepEqual(actual.modules[module === "glory" ? "clans" : "glory"],
      fromModular.modules[module === "glory" ? "clans" : "glory"]);
    assert.doesNotMatch(JSON.stringify(actual), /CANARY/);
  }

  // Unknown module status / reason fails closed
  const bad = structuredClone(modular) as unknown as PlayerResources["player_resources"];
  (bad.modules as unknown as Record<string, unknown>).ingot = { status: "future_status" };
  (bad.modules as unknown as Record<string, unknown>).fragments = { status: "unavailable", reason_code: "unknown_future_reason" };
  const coerced = normalizePlayerResourcesSnapshot(bad);
  assert.deepEqual(coerced.modules.ingot, { status: "unavailable", reason_code: "memory_read_failed" });
  assert.deepEqual(coerced.modules.fragments, { status: "unavailable", reason_code: "memory_read_failed" });
});

test("FB-04 & FB-20261225-001: all closed reason and error codes localize cleanly across zh-CN, en-US, and ja-JP without raw leaks", () => {
  const locales = JSON.parse(
    readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"),
  ) as { ui: Record<string, [string, string]> };

  withLocaleEnv(() => {
    for (const reason of ALL_INGOT_REASONS) {
      const zhReason = ingotOwnershipReasonText(reason);
      assert.ok(locales.ui[zhReason], `Missing translation for ${zhReason}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatIngotOwnershipUnavailableMessage(reason);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /held_|storage_|0x[0-9a-f]+|:\\|SAVEDATA/i, `${locale} leaked raw detail: ${msg}`);
        if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed: ${msg}`);
      }
    }

    for (const reason of ALL_MODULE_REASONS) {
      const zhReason = moduleUnavailableReasonText(reason);
      assert.ok(locales.ui[zhReason], `Missing translation for ${zhReason}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        for (const mod of ["ingot", "fragments", "glory", "clans"] as const) {
          const msg = formatModuleUnavailableMessage(mod, reason);
          assert.ok(msg.length > 0);
          assert.doesNotMatch(msg, /_mismatch|_invalid|_failed|_range|_overflow|0x[0-9a-f]+|:\\|SAVEDATA/i, `${locale} leaked raw detail: ${msg}`);
          if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed: ${msg}`);
        }
      }
    }

    for (const reason of ALL_CLOCK_REASONS) {
      const zhReason = clockUnavailableReasonText(reason);
      assert.ok(locales.ui[zhReason], `Missing translation for ${zhReason}`);
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatClockUnavailableMessage(reason);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /clock_|0x[0-9a-f]+|:\\/i, `${locale} leaked raw detail: ${msg}`);
        if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed: ${msg}`);
      }
    }

    for (const reason of ALL_GLORY_REASONS) {
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatGloryEditBlockedMessage(reason);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /sequence_mismatch|mirror_mismatch/i);
        if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed: ${msg}`);
      }
    }

    for (const hasOther of [true, false]) {
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatCurrentClanMissingRecordMessage("丰臣", hasOther);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /record_missing|\{clan\}/);
        if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed: ${msg}`);
      }
    }

    for (const code of Object.keys(playerResourceMessages)) {
      for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
        setUiLocale(locale);
        const msg = formatPlayerResourcesError(new Error(`${code}: internal detail 0x7ff70001 C:\\secret`), false);
        assert.ok(msg.length > 0);
        assert.doesNotMatch(msg, /PLAYER_RESOURCE_|0x7ff70001|C:\\secret/);
        if (locale === "en-US") assert.doesNotMatch(msg, /[\u4e00-\u9fff]/, `en-US CJK bleed for ${code}: ${msg}`);
      }
    }

    for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
      setUiLocale(locale);
      const diagnostic = "Error: CANARY_STATE: 未知エラー 0xDEADBEEF\nC:\\private\\SAVEDATA";
      for (const input of [diagnostic, new Error(diagnostic), { code: "CANARY_STATE", message: diagnostic }]) {
        const message = formatPlayerResourcesError(input, false);
        assert.equal(message, formatPlayerResourcesError("", false));
        assert.doesNotMatch(publicError(message), /CANARY|DEADBEEF|private|SAVEDATA|未知エラー/);
      }
      for (const code of ["PLAYER_RESOURCE_SNAPSHOT_STALE", "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE",
        "PLAYER_RESOURCE_OPEN_DENIED", "PLAYER_RESOURCE_PROCESS_ABSENT", "PLAYER_RESOURCE_LAYOUT_UNAVAILABLE",
        "PLAYER_RESOURCE_REFUSED"]) {
        const cause = formatPlayerResourcesError({ code, message: diagnostic }, true);
        assert.equal(cause, formatPlayerResourcesError("", true));
        assert.notEqual(cause, formatPlayerResourcesError(code, false));
        assert.doesNotMatch(cause, /CANARY|DEADBEEF|private|SAVEDATA/);
      }
    }

    setUiLocale("en-US");
    const pendingMsg = formatPlayerResourcesError(new Error("PLAYER_RESOURCE_PROCESS_ABSENT"), true);
    assert.doesNotMatch(pendingMsg, /[\u4e00-\u9fff]|PLAYER_RESOURCE_/);
    const unknownMsg = formatPlayerResourcesError(new Error("MYSTERY_INTERNAL_CODE: 0xdeadbeef"), false);
    assert.doesNotMatch(unknownMsg, /MYSTERY_INTERNAL_CODE|0xdeadbeef|[\u4e00-\u9fff]/);
  });
});

test("Player receipts distinguish absent, sealed, uncertain and mismatched targets", () => {
  const id = "12345678-aaaa-4bbb-8ccc-123456789abc";
  const expected = { field: "clan_rank", clan: 7, before: "5", after: "6" } as const;
  const receipt: PlayerEdit["player_edit"] = {
    operation_id: id, field: "clan_rank", clan_id: 7, before: "5", after: "6", error: null, state: "verified",
  };
  const classify = (patch: Partial<typeof receipt>) => playerReceiptDisposition({ ...receipt, ...patch }, id, expected);
  for (const state of ["verified", "rejected", "expired", "not_applied"] as const) {
    assert.equal(classify({ state }), "terminal");
  }
  assert.equal(classify({ state: "uncertain" }), "uncertain");
  for (const patch of [{ operation_id: null }, { operation_id: id.replace("1234", "5678") },
    { field: "glory", clan_id: 0 } as const, { clan_id: 3 }, { before: "2" }, { after: "9" }]) {
    assert.equal(classify(patch), "mismatch");
  }
  const empty = { field: null, clan_id: 0, before: null, after: null, error: null };
  assert.equal(classify({ ...empty, state: "uncertain" }), "missing");
  assert.equal(classify({ ...empty, state: "not_applied" }), "sealed");
  for (const state of ["uncertain", "not_applied"] as const) {
    assert.equal(playerReceiptDisposition({ ...empty, operation_id: id, state }, id, expected, "edit"), "mismatch");
  }
  for (const state of ["verified", "rejected", "expired"] as const) {
    assert.equal(classify({ ...empty, state }), "mismatch");
  }
  assert.equal(classify({ ...empty, state: "not_applied", error: "PLAYER_RESOURCE_SNAPSHOT_STALE" }), "sealed");
  assert.equal(playerReceiptDisposition({ ...empty, operation_id: id, state: "not_applied", error: "PLAYER_RESOURCE_SNAPSHOT_STALE" }, id, expected, "edit"), "mismatch");
  assert.equal(classify({ ...empty, state: "not_applied", error: "untrusted" }), "mismatch");
});
