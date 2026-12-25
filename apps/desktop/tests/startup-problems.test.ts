import test from "node:test";
import assert from "node:assert/strict";
import { startupProblems, unsupportedExecutable } from "../../workshop/public-errors";
import resources from "../../workshop/ui-locales.json";

for (const [locale, index] of [
  ["zh-CN", -1],
  ["en-US", 0],
  ["ja-JP", 1],
] as const) {
  test("independent resource and version banners " + locale, () => {
    const format = (text: string, values: Record<string, string>) =>
      (index < 0 ? text : (resources.ui as Record<string, string[]>)[text][index]).replace(
        "{member}",
        values.member ?? "",
      );
    const direct = "PC30001_INVALID_DATA: archive 03 member 351 reason=length private";
    for (const failure of [direct, "RESOURCE_MISMATCH: RESOURCE_MISMATCH: " + direct]) {
      const known = startupProblems(failure, false, format);
      assert.match(known.resource, /archive 03.*351/);
      assert.doesNotMatch(known.resource, /private|length|RESOURCE|PC30001/);
      assert.equal(known.unsupported, false);
      assert.deepEqual(startupProblems(failure, true, format), { ...known, unsupported: true });
    }
    assert.match(startupProblems(direct.replace("351", "72"), false, format).resource, /72/);
    assert.deepEqual(startupProblems("", true, format), { resource: "", unsupported: true });
    assert.equal(startupProblems("UNSUPPORTED_GAME_VERSION", false, format).unsupported, true);
    assert.ok(format(unsupportedExecutable, {}));
    for (const error of ["RESOURCE_MISMATCH", "missing file", "PC30001_DATA_INCOMPLETE", "worker startup"]) {
      const issue = startupProblems(error, false, format);
      assert.ok(issue.resource && !issue.unsupported);
      assert.doesNotMatch(issue.resource, /version|版本|バージョン/i);
    }
    const expectedWorkerMsg = format(
      "后台搜索进程未能启动或意外退出（可能被安全软件拦截或缓存损坏）。请将其加入安全软件白名单，或删除 %LOCALAPPDATA%\\Nioh3Studio\\onefile 缓存后重试（也可改用便携版 ZIP）。",
      {},
    );
    for (const error of [
      "unexpected end of file",
      "core:catalog: unexpected end of file",
      "early eof",
      "WORKER_START_FAILED: access denied",
      "WORKER_PIPE_CLOSED",
      "WORKER_UNAVAILABLE",
      "WORKER_TIMEOUT",
      "OFFLINE_WORKER_CLOSED",
      "RUST_WORKER_MISSING",
      "RUST_PROTECTED_WORKER_MISSING",
      "READ_FAILED",
    ]) {
      const issue = startupProblems(error, false, format);
      assert.equal(issue.resource, expectedWorkerMsg);
      assert.equal(issue.unsupported, false);
      assert.doesNotMatch(issue.resource, /Steam/i);
    }
    const expectedResourceMsg = format(
      "无法加载游戏资源。请检查游戏目录，并在 Steam 验证游戏文件完整性。",
      {},
    );
    for (const error of [
      "PC30001_INVALID_DATA: unexpected end of file",
      "RESOURCE_MISMATCH: READ_FAILED",
    ]) {
      const issue = startupProblems(error, false, format);
      assert.equal(issue.resource, expectedResourceMsg);
      assert.equal(issue.unsupported, false);
    }
    assert.deepEqual(startupProblems("", false, format), { resource: "", unsupported: false });
  });
}
