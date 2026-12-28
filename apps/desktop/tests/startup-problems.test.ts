import test from "node:test";
import assert from "node:assert/strict";
import { publicError, startupProblems, unsupportedExecutable } from "../../workshop/public-errors";
import resources from "../../workshop/ui-locales.json";
import { fitShellMenu, backFromMenu } from "../../workshop/use-shell-menu";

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
    const messages = new Map<string, string>();
    for (const [code, suffix] of [
      ["WORKER_START_FAILED", "origin=host phase=spawn os_error=5"],
      ["WORKER_HANDSHAKE_FAILED", "origin=offline_search phase=handshake"],
      ["WORKER_EXIT_UNKNOWN", "origin=save phase=unknown_exit"],
      ["RUST_WORKER_CHANGED", "origin=host phase=binary_identity"],
      ["RUST_WORKER_MISSING", "origin=host phase=binary_identity"],
      ["WORKER_BACKEND_MISSING", "origin=host phase=binary_identity"],
      ["CONTRACT_MISMATCH", "origin=runtime phase=protocol"],
      ["WORKER_TIMEOUT", "origin=runtime phase=timeout"],
      ["WORKER_NOT_SENT", "request was not dispatched"],
      ["WORKER_RECONCILIATION_REQUIRED", "outcome unknown; do not replay writes"],
      ["INVALID_WORKER_RESPONSE", "origin=host phase=protocol"],
    ]) {
      const input = `${code}: ${suffix}`;
      const issue = startupProblems(input, false, format);
      assert.equal(issue.resource, format(publicError(code), {}), code);
      assert.equal(issue.unsupported, false);
      assert.doesNotMatch(issue.resource, /origin=|phase=|os_error|Steam|安全软件|security software|セキュリティ|[A-Z]+_[A-Z]+/i);
      if (locale === "en-US") assert.doesNotMatch(issue.resource, /[\u3400-\u9fff]/);
      messages.set(code, issue.resource);
    }
    assert.equal(new Set(messages.values()).size, messages.size);
    assert.equal(startupProblems("WORKER_START_FAILED: origin=host phase=arguments", false, format).resource,
      messages.get("WORKER_START_FAILED"));
    for (const error of ["unexpected end of file", "core:catalog: unexpected end of file", "early eof",
      "WORKER_PIPE_CLOSED", "OFFLINE_WORKER_CLOSED", "READ_FAILED", "INVALID_FRAME_SIZE", "UNEXPECTED_RESPONSE_ID"]) {
      const issue = startupProblems(error, false, format);
      assert.equal(issue.resource, messages.get("INVALID_WORKER_RESPONSE"), error);
      assert.equal(issue.unsupported, false);
      assert.doesNotMatch(issue.resource, /Steam|安全软件|缓存|security|cache|allowlist|セキュリティ|キャッシュ/i);
    }
    assert.equal(startupProblems("RUST_PROTECTED_WORKER_MISSING", false, format).resource, messages.get("RUST_WORKER_MISSING"));
    for (const code of ["WORKER_BACKEND_MALFORMED", "WORKER_BACKEND_ROLE_MISSING", "WORKER_BACKEND_RESOURCE_MISSING",
      "WORKER_BACKEND_ROOTS_DISAGREE", "PACKAGE_VERIFICATION_FAILED"])
      assert.equal(startupProblems(code, false, format).resource, messages.get("WORKER_BACKEND_MISSING"));
    for (const code of ["GAME_VERSION_UNSUPPORTED", "GAME_EXECUTABLE_UNSUPPORTED", "UNSUPPORTED_GAME_VERSION", "GAME_VERSION_MISMATCH"])
      assert.deepEqual(startupProblems(code + ": origin=host phase=resource_context", false, format), { resource: "", unsupported: true });
    for (const code of ["GAME_EXECUTABLE_NOT_FOUND", "GAME_EXECUTABLE_UNREADABLE", "GAME_EXECUTABLE_AMBIGUOUS",
      "GAME_EXECUTABLE_INVALID", "GAME_VERSION_UNAVAILABLE", "GAME_VERSION_UNREADABLE", "GAME_VERSION_MALFORMED"]) {
      const issue = startupProblems(code + ": origin=host phase=resource_context", false, format);
      assert.equal(issue.resource, format(publicError(code), {}));
      assert.equal(issue.unsupported, false);
      assert.match(issue.resource, /Nioh3\.exe/i);
    }
    for (const origin of ["catalog", "host", "offline_search", "save", "runtime"]) {
      const member = startupProblems(`PC30001_INVALID_DATA: archive 03 member 351 origin=${origin} phase=archive_member`, true, format);
      assert.deepEqual(member, startupProblems(direct, true, format));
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

test("transport guidance never promises that an uncertain operation did not run", () => {
  assert.match(publicError("WORKER_NOT_SENT"), /请求未发送/);
  assert.match(publicError("WORKER_RECONCILIATION_REQUIRED"), /核对上次操作.*不要重复写入/);
  assert.match(publicError("WORKER_EXIT_UNKNOWN"), /原因尚未确定/);
  assert.match(publicError("WORKER_HANDSHAKE_FAILED"), /建立连接/);
  assert.doesNotMatch(publicError("WORKER_START_FAILED: Access is denied. (os error 5)"), /文件夹|杀毒|白名单/);
  for (const code of ["WORKER_TIMEOUT", "WORKER_PIPE_CLOSED", "INVALID_WORKER_RESPONSE", "INVALID_FRAME_SIZE", "UNEXPECTED_RESPONSE_ID"]) {
    const message = publicError(code + ": origin=runtime phase=protocol");
    assert.match(message, /先核对结果.*不要重复写入/);
    assert.doesNotMatch(message, /未发送|未写入|没有执行|直接重试/);
  }
  const invalid = startupProblems("PC30001_INVALID_DATA: archive 03 member 4294967296 origin=host phase=archive_member", false);
  assert.doesNotMatch(invalid.resource, /4294967296/);
});

test("settings children return one level, direct installation details leave the menu", () => {
  for (const page of ["game", "about"] as const) {
    const parent = backFromMenu({ root: "settings", page });
    assert.deepEqual(parent, { root: "settings", page: "settings" });
    assert.ok(parent);
    assert.equal(backFromMenu(parent), null);
  }
  assert.equal(backFromMenu({ root: "installation", page: "game" }), null);
  assert.equal(backFromMenu({ root: "language", page: "language" }), null);
});

test("a menu stays in view after the header wraps or a non-header action invokes details", () => {
  for (const width of [320, 804, 1100, 1600]) {
    for (const height of [240, 706, 740, 900]) {
      for (const right of [20, 114, 745, width]) {
        const menuWidth = Math.min(440, width - 24);
        const placed = fitShellMenu(width, height, menuWidth, { right, bottom: height - 14 });
        assert.ok(placed.top >= 12 && placed.top <= height - 12 - Math.min(height - 24, 300));
        assert.ok(placed.right >= 12 && width - placed.right - menuWidth >= 12);
      }
    }
  }
  assert.deepEqual(fitShellMenu(1280, 740, 300, { right: 1030, bottom: 64 }), { right: 250, top: 72 });
});
