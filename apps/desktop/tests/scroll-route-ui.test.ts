import assert from "node:assert/strict";
import { test } from "node:test";
import { SCROLL_ROUTE_REASONS, type ScrollRouteStatus } from "../../../packages/contracts/scroll-route";
import locales from "../../workshop/ui-locales.json";
import {
  clampRouteInt,
  isNonExhaustiveStatus,
  parseScrollRecordSlots,
  SCROLL_ROUTE_REASON_LABELS,
  SCROLL_ROUTE_STATUS_LABELS,
  scrollRouteMethod,
  scrollRouteReasonText,
  scrollRouteStatusText,
} from "../../workshop/scroll-route-ui";

test("parseScrollRecordSlots decodes attempts, counter, occupied slots, and fixed flags", () => {
  const bytes = new Uint8Array(232);
  // counter at offset 12..13 = 0x0102 (258)
  bytes[12] = 0x02;
  bytes[13] = 0x01;
  // attempts at offset 51 = 7
  bytes[51] = 7;

  // Slot 0 (offset 52): replaceable effect 0x0044, value 25, roll 80
  bytes[52] = 1; // nonzero prefix
  bytes[56] = 0x44;
  bytes[60] = 25;
  bytes[64] = 80;

  // Slot 1 (offset 76): fixed via byte 13 bit 0x40
  bytes[76] = 1;
  bytes[80] = 0x55;
  bytes[84] = 12;
  bytes[88] = 100;
  bytes[89] = 0x40;

  // Slot 2 (offset 100): zero prefix stops iteration
  const hex = [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
  const parsed = parseScrollRecordSlots(hex);
  assert.ok(parsed);
  assert.equal(parsed.counter, 258);
  assert.equal(parsed.attempts, 7);
  assert.equal(parsed.slots.length, 2);
  assert.deepEqual(parsed.slots[0], {
    slot: 0,
    effect_id: 0x0044,
    value: 25,
    roll_percent: 80,
    fixed: false,
  });
  assert.deepEqual(parsed.slots[1], {
    slot: 1,
    effect_id: 0x0055,
    value: 12,
    roll_percent: 100,
    fixed: true,
  });

  assert.equal(parseScrollRecordSlots("short"), null);
  assert.equal(parseScrollRecordSlots("z".repeat(464)), null);
});

test("all 9 scroll route statuses and all reason codes have trilingual entries", () => {
  const ui = locales.ui as Record<string, string[]>;
  const statuses: ScrollRouteStatus[] = [
    "already_satisfied",
    "found",
    "impossible",
    "exhausted",
    "depth_limit",
    "state_limit",
    "time_limit",
    "cancelled",
    "insufficient_data",
  ];
  for (const status of statuses) {
    const label = scrollRouteStatusText(status);
    assert.equal(label, SCROLL_ROUTE_STATUS_LABELS[status]);
    const entry = ui[label];
    assert.ok(entry && entry.length === 2 && entry[0].trim() && entry[1].trim(), `missing locale for ${status}`);
  }
  assert.deepEqual(Object.keys(SCROLL_ROUTE_REASON_LABELS).sort(), [...SCROLL_ROUTE_REASONS].sort());
  assert.ok(ui[scrollRouteReasonText("unexpected")]?.every(Boolean));
  for (const [code, label] of Object.entries(SCROLL_ROUTE_REASON_LABELS)) {
    assert.equal(scrollRouteReasonText(code), label);
    const entry = ui[label];
    assert.ok(entry && entry.length === 2 && entry[0].trim() && entry[1].trim(), `missing locale for ${code}`);
  }
  assert.equal(isNonExhaustiveStatus("depth_limit"), true);
  assert.equal(isNonExhaustiveStatus("state_limit"), true);
  assert.equal(isNonExhaustiveStatus("time_limit"), true);
  assert.equal(isNonExhaustiveStatus("impossible"), false);
  assert.equal(isNonExhaustiveStatus("found"), false);
  assert.equal(scrollRouteMethod(true), "save.scroll_completion_plan");
  assert.equal(scrollRouteMethod(false), "runtime.scroll_completion_plan");
  assert.equal(clampRouteInt(99, 1, 10, 5), 10);
  assert.equal(clampRouteInt(-3, 0, 10000, 0), 0);
  assert.equal(clampRouteInt(Number.NaN, 1, 5, 3), 3);
});
