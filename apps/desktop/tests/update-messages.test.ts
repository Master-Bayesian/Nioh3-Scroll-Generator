import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { updateFailure, updateFallback, updateMessages } from "../../workshop/update-messages";
import { isDiagnosticCode } from "../src/invoke-with-diagnostics";
import { noticeContent } from "../../workshop/Notice";
import { setUiLocale } from "../../workshop/presentation";

const hostCodes = () => {
  const source = readFileSync("apps/tauri/src-tauri/src/storage.rs", "utf8");
  return [...new Set([...source.matchAll(/"(UPDATE_[A-Z_]+)"/g)].map((match) => match[1]))];
};

test("every update refusal the host can log is explained without save-write advice", () => {
  const codes = hostCodes();
  assert.ok(codes.length > 25);
  try {
    for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
      setUiLocale(locale);
      for (const code of codes) {
        assert.ok(isDiagnosticCode(code), code);
        const failure = updateFailure(code);
        const notice = noticeContent({ ...failure, tone: "error" });
        assert.equal(notice.technical, code);
        assert.doesNotMatch(notice.display, /写入时|involved a write|書き込みを伴う|UPDATE_/, code);
        if (locale === "zh-CN") assert.equal(notice.display, failure.text);
        else assert.notEqual(notice.display, failure.text, `${code} has no ${locale} text`);
      }
    }
  } finally {
    setUiLocale("zh-CN");
  }
});

test("network and disk refusals say what to do", () => {
  assert.match(updateFailure("UPDATE_NETWORK_UNREACHABLE").text, /网络或代理/);
  assert.match(updateFailure("UPDATE_RATE_LIMITED").text, /一小时/);
  assert.match(updateFailure("UPDATE_DISK_FULL").text, /清理磁盘/);
  assert.equal(updateFailure(new Error("UPDATE_CHANNEL_CHANGED")).text, updateMessages.UPDATE_CANDIDATE_CHANGED);
});

test("an unknown refusal stays private and startup errors keep their own guidance", () => {
  const unknown = updateFailure("error sending request for url (https://example.invalid/canary)");
  assert.deepEqual(unknown, { text: updateFallback, technical: "" });
  assert.equal(noticeContent({ ...updateFailure("PRIVATE_CANARY"), tone: "error" }).technical, "");
  const startup = updateFailure("GAME_EXECUTABLE_NOT_FOUND: no candidate", "retryStartup");
  assert.match(noticeContent({ ...startup, tone: "error" }).display, /没有找到《仁王3》的游戏程序/);
});
