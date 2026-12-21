import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import {clearArchivedOperations, commitWarning, isCommitWarning} from "../../workshop/operation-feedback";

test("archival removes only operation handles", () => {
  const removed = new Set<string>();
  clearArchivedOperations({removeItem: key => removed.add(key)});
  assert.ok(removed.has("nioh3-live-equipment-add"));
  for (const suffix of ["theme", "accent", "style", "ui-locale", "gear-favorites", "pins"])
    assert.ok(!removed.has("nioh3-" + suffix));
});

test("a committed warning retains detail and discourages repeat writes", () => {
  assert.equal(commitWarning({commit_status: "committed", warning: null}), "");
  const warning = commitWarning({commit_status: "committed_with_warning", warning: "BACKUP"});
  assert.ok(isCommitWarning(warning));
  assert.match(warning, /BACKUP.*请勿重复写入/);
});

test("dismissal cannot exit compatibility and item actions identify their destination", () => {
  const source = (name: string) => readFileSync(new URL("../../workshop/" + name + ".tsx", import.meta.url), "utf8");
  const dialog = source("RuntimeCompatibility").split("<dialog ref={dialog}")[1].split("<header>")[0];
  assert.match(dialog, /onCancel=.*preventDefault/);
  assert.doesNotMatch(dialog, /closeTool/);
  assert.doesNotMatch(source("PrestigeEditor"), /人物资源分区/);
  const items = source("CharacterEditor").match(/onClick=\{applyItems\}.*<\/button>/g);
  assert.equal(items?.length, 1);
  assert.match(items![0], /生成修改计划.*写入游戏/);
});
