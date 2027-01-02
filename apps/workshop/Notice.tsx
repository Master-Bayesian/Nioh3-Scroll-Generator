import { nexusEdition } from "./edition";
import { isCommitWarning } from "./operation-feedback";
import React, { useEffect, useState } from "react";
import { desktop } from "./desktop-bridge";
import { GameInstallation } from "./GameInstallation";
import { isFileLiteral, localize } from "./presentation";
import { isDiagnosticCode, parseBackendError } from "../desktop/src/invoke-with-diagnostics";
import {
  isFailureText,
  isInterfaceText,
  isLiveAddLockError,
  isUserCorrectable,
  publicError,
  outcomeTone,
  type FailureTone,
  type ErrorNameContext,
  type ErrorSubject,
} from "./public-errors";

export type NoticeTone = FailureTone;

interface NoticeProps {
  text: string;
  tone?: NoticeTone;
  className?: string;
  installationRecovery?: boolean;
  dismissible?: boolean;
  explanation?: string;
  subject?: ErrorSubject;
  technical?: string;
  names?: ErrorNameContext;
}

const literalStyle = { whiteSpace: "pre-wrap", unicodeBidi: "isolate", overflowWrap: "anywhere" } as const;

/** Resolve once. Translated outcomes and literal file names never enter error matching. */
export function noticeContent({ text, tone, subject, names, technical = "" }: NoticeProps) {
  const copy = isInterfaceText(text);
  const literal = !copy && tone !== "error" && isFileLiteral(text);
  const backend = !copy && !literal && (tone === "error" || isFailureText(text));
  const source = backend ? publicError(text, subject, names) : text;
  const detail = technical || (backend ? text : "");
  const { code } = parseBackendError(detail);
  const safeCode = isDiagnosticCode(code) ? code : "";
  const effective: NoticeTone = tone ?? outcomeTone(source) ??
    (isCommitWarning(text) || (detail && isUserCorrectable(detail)) ? "warning" :
      backend || technical ? "error" : "info");
  return {
    display: literal ? text : localize(source), literal, tone: effective, technical: safeCode,
    liveAddLock: !literal && isLiveAddLockError(source),
    gameInstall: /^(?:GAME_(?:EXECUTABLE|VERSION|INSTALL_CONFIG)_|COMPATIBILITY_RESOURCE_CONTEXT_CHANGED$)/.test(code),
    compatibility: /^COMPATIBILITY_(?:CONFIRMATION_REQUIRED|PLAN_EXPIRED|PLAN_MISMATCH|BACKUP_REQUIRED|BACKUP_UNVERIFIED|AUDIT_FAILED|IDENTITY_CHANGED|FEATURE_UNSUPPORTED)$/.test(code),
  };
}

/** One status or failure, with optional closed diagnostics and feedback export. */
export function Notice({
  text,
  tone,
  className = "",
  installationRecovery = true,
  dismissible = true,
  explanation,
  subject = "scroll",
  technical: providedTechnical = "",
  names,
}: NoticeProps) {
  const [feedback, setFeedback] = useState<"" | "busy" | "saved" | "failed">("");
  const [dismissed, setDismissed] = useState(false);
  const [lockReset, setLockReset] = useState<"" | "busy" | "cleared" | "held" | "failed">("");
  // A new message replaces the previous one together with its feedback hint,
  // and shows again even if the player closed the previous one.
  useEffect(() => {
    setFeedback("");
    setDismissed(false);
    setLockReset("");
  }, [text, providedTechnical]);
  if (!text.trim() || dismissed) return null;
  const notice = noticeContent({ text, tone, subject, technical: providedTechnical, names });
  const { display, technical, tone: effective } = notice;
  const gameInstallError = desktop && installationRecovery && notice.gameInstall;
  const compatibilityError = desktop && notice.compatibility;
  async function resetLiveAddLock() {
    setLockReset("busy");
    try {
      const result = await window.operations.execute({
        method: "runtime.reset_live_add_lock",
        params: {},
      });
      setLockReset(
        result && "state" in result && result.state === "held" ? "held" : "cleared",
      );
    } catch {
      setLockReset("failed");
    }
  }
  async function exportFeedback() {
    setFeedback("busy");
    try {
      await window.review.exportFeedback();
      setFeedback("saved");
    } catch {
      setFeedback("failed");
    }
  }
  return (
    <div
      className={`notice notice-${effective} ${className}`.trim()}
      role={effective === "error" ? "alert" : "status"}
    >
      {effective === "error" && dismissible && (
        <button
          type="button"
          className="notice-close"
          aria-label="关闭提示"
          title="关闭提示"
          onClick={() => setDismissed(true)}
        >
          ×
        </button>
      )}
      {React.createElement("p", notice.literal ? { dir: "auto", style: literalStyle } : null, display)}
      {explanation && <p>{localize(explanation)}</p>}
      {effective === "error" && (
        <div className="notice-actions">
          {technical && (
            <details>
              <summary>技术详情</summary>
              <code>{technical}</code>
            </details>
          )}
          {desktop && notice.liveAddLock && (
            <button
              type="button"
              disabled={lockReset === "busy"}
              onClick={() => void resetLiveAddLock()}
            >
              重置实时添加状态
            </button>
          )}
          {desktop && (
            <button
              type="button"
              disabled={feedback === "busy"}
              onClick={() => void exportFeedback()}
            >
              导出反馈文件
            </button>
          )}
          {compatibilityError&&<button onClick={()=>window.dispatchEvent(new Event("nioh3:compatibility-review"))}>查看兼容提示</button>}
        </div>
      )}
      {lockReset === "cleared" && (
        <p className="notice-hint">已重置。请重新操作一次（例如再点“核对添加”）；如果还是出现这个提示，请导出反馈文件发给开发者。</p>
      )}
      {lockReset === "held" && (
        <p className="notice-hint">还有一次实时添加正在进行。请等几秒后再点一次“重置实时添加状态”；仍不行请完全关闭本程序后重新打开，或重启电脑。</p>
      )}
      {lockReset === "failed" && (
        <p className="notice-hint">重置没有成功。请完全关闭本程序后重新打开再试；仍不行请导出反馈文件发给开发者。</p>
      )}
      {feedback === "saved" && <FeedbackSaved onDismiss={() => setFeedback("")} />}
      {gameInstallError&&<GameInstallation compact/>}
      {feedback === "failed" && (
        <p className="notice-hint">反馈文件没有导出成功，请在“设置”里再试一次。</p>
      )}
    </div>
  );
}

/** Where the feedback file went and where to send it. */
export function FeedbackSaved({ onDismiss }: { onDismiss?: () => void }) {
  return (
    <div className="notice-hint">
      <p>{nexusEdition
        ? "反馈文件已保存，所在文件夹已经打开。请到 Nexus Mods 的本工具页面说明出问题前的操作步骤，并附上这个文件。"
        : "反馈文件已保存，所在文件夹已经打开。把这个文件和出问题前的操作步骤一起发到 QQ 群或 GitHub 即可。"}</p>
      <div className="notice-links">
        {!nexusEdition && <button type="button" onClick={() => void window.review.openLink("qq")}>
          加入QQ群
        </button>}
        {!nexusEdition && <button type="button" onClick={() => void window.review.openLink("github")}>
          GitHub
        </button>}
        {onDismiss && (
          <button type="button" onClick={onDismiss}>
            知道了
          </button>
        )}
      </div>
    </div>
  );
}
