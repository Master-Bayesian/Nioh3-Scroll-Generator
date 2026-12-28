import { useState, type MouseEventHandler } from "react";
import { desktop } from "./desktop-bridge";
import { FeedbackSaved } from "./Notice";
import { useUiLocale } from "./presentation";
import { requestDeparture } from "./review-departure";

export function StartupRecovery({ inspect, backup }: {
  inspect: MouseEventHandler<HTMLButtonElement>;
  backup: () => void;
}) {
  useUiLocale();
  const [feedback, setFeedback] = useState<"idle" | "busy" | "saved" | "failed">("idle");
  const [notice, report] = useState("");
  const exportFeedback = async () => {
    setFeedback("busy");
    try {
      await window.review.exportFeedback();
      setFeedback("saved");
    } catch {
      setFeedback("failed");
    }
  };

  return (
    <section data-startup-recovery="" aria-labelledby="startup-recovery-title">
      <div>
        <h2 id="startup-recovery-title">绘卷编辑需要游戏资源</h2>
        <p>请核对游戏目录和版本。修复文件后可重新加载。更换游戏目录后，请重新启动工作室。</p>
        <div className="startup-recovery-actions">
          {desktop && <button type="button" data-action="inspect-installation" className="primary"
            onClick={inspect}>查看版本详情</button>}
          <button type="button" data-action="retry-catalog"
            onClick={() => requestDeparture("reload", () => window.location.reload(), report)}>重新加载资源</button>
          {desktop && <button type="button" data-action="open-backup-folder" onClick={backup}>打开备份目录</button>}
          {desktop && <button type="button" data-action="startup-feedback"
            disabled={feedback === "busy"} onClick={() => void exportFeedback()}>导出反馈文件</button>}
        </div>
        {notice && <p role="status">{notice}</p>}
        {feedback === "saved" && <FeedbackSaved onDismiss={() => setFeedback("idle")} />}
        {feedback === "failed" && <p role="alert">反馈文件没有导出成功，请在“设置”里再试一次。</p>}
      </div>
    </section>
  );
}
