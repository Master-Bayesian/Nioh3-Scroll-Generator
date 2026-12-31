import React, { useEffect, useState } from "react";
import { loadoutError, loadoutMessages, loadoutReadCode } from "./public-errors";
import { localize, useUiLocale } from "./presentation";

const stages = {
  index: "配装列表",
  detail: "配装详情",
  optimizer: "优化器读取",
  search: "配装计算",
};
export type ReadStatus = { stage: keyof typeof stages; code: string; reason: string };

export function readStatus(stage: ReadStatus["stage"], error: unknown): ReadStatus {
  const code = loadoutReadCode(error);
  return {
    stage,
    code,
    reason:
      code === "INVALID_LOADOUT_RESULT"
        ? "读取结果缺少必要的配装信息，请重新读取存档。"
        : loadoutError(error),
  };
}

export function ReadFeedback({ status }: { status: ReadStatus }) {
  useUiLocale();
  const [copy, setCopy] = useState<"ready" | "done" | "manual">("ready");
  const [version, setVersion] = useState("");
  useEffect(() => {
    let live = true;
    void window.support
      ?.diagnostics()
      .then((report) => {
        if (live) setVersion(report.version);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  const { stage, code, reason } = status;
  const diagnostic = [...(version ? [version] : []), localize(stages[stage]), code].join(" · ");
  async function send() {
    try {
      // Never copy an exception, receipt, path, job handle or localized detail.
      await navigator.clipboard.writeText(diagnostic);
      setCopy("done");
    } catch {
      setCopy("manual");
    }
  }
  return (
    <div className="wo-feedback" role="alert">
      <span>{localize(reason)}</span>
      <div>
        <code>{diagnostic}</code>
        <button type="button" onClick={send}>
          {localize(copy === "done" ? "诊断已复制" : "复制诊断")}
        </button>
      </div>
      {copy === "manual" && (
        <small>{localize("无法自动复制，请选中上面的诊断文字复制。")}</small>
      )}
    </div>
  );
}

export function LegacyFormatNotice() {
  return (
    <ReadFeedback
      status={{
        stage: "optimizer",
        code: "LOADOUT_OPT_REVISION",
        reason: loadoutMessages.LOADOUT_OPT_REVISION,
      }}
    />
  );
}
