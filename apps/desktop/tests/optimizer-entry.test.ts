import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { optimizerGate, optimizerHints } from "../../workshop/optimizer-entry";

const ready = { live: false, blocked: false, selected: true, saveBusy: false, synced: true, reading: false, failed: false, build: "3.1.1.0" };

test("only a current, readable save on the supported game opens the optimizer", () => {
  assert.equal(optimizerGate(ready), "ready");
  assert.equal(optimizerGate({ ...ready, live: true }), "live");
  assert.equal(optimizerGate({ ...ready, blocked: true }), "review_write");
  assert.equal(optimizerGate({ ...ready, selected: false }), "choose_save");
  assert.equal(optimizerGate({ ...ready, selected: false, saveBusy: true }), "reading");
  assert.equal(optimizerGate({ ...ready, synced: false }), "reading");
  assert.equal(optimizerGate({ ...ready, reading: true }), "reading");
  assert.equal(optimizerGate({ ...ready, build: null }), "reading");
  assert.equal(optimizerGate({ ...ready, build: null, failed: true }), "read_failed");
  assert.equal(optimizerGate({ ...ready, build: "3.0.2.0" }), "old_game");
});

test("every state explains itself in all three languages", () => {
  const ui = JSON.parse(readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8")).ui;
  for (const hint of Object.values(optimizerHints)) assert.equal(ui[hint]?.filter(Boolean).length, 2, hint);
});
