import React, { useEffect, useRef } from "react";
import { nexusEdition } from "./edition";
import { useUiLocale } from "./presentation";
import { useDialogBackdropDismiss } from "./use-dialog-backdrop-dismiss";

const EARLY_STABLE_NOTICE_VERSIONS = new Set(["0.8.18", "0.8.19"]);

export function isBetaVersion(version: string): boolean {
  return typeof version === "string" && /-beta(?:\.\d+)?$/i.test(version.trim());
}

export function shouldShowStartupBetaNotice(version: string): boolean {
  if (typeof version !== "string") return false;
  const trimmed = version.trim();
  if (!trimmed) return false;
  if (isBetaVersion(trimmed)) return true;
  return EARLY_STABLE_NOTICE_VERSIONS.has(trimmed.replace(/^v/i, ""));
}

export function formatVersionLabel(version: string): string {
  const trimmed = version.trim();
  return /^v/i.test(trimmed) ? trimmed : `v${trimmed}`;
}

export function BetaStartupNotice({
  open,
  version,
  onClose,
  onOpenBackups,
  onOpenGithub,
  onJoinGroup,
}: {
  open: boolean;
  version: string;
  onClose: () => void;
  onOpenBackups: () => void;
  onOpenGithub: () => void;
  onJoinGroup: () => void;
}) {
  useUiLocale();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);
  const backdropDismiss = useDialogBackdropDismiss();
  const versionLabel = formatVersionLabel(version);

  useEffect(() => {
    const element = dialogRef.current;
    if (!element) return;
    if (open) {
      if (!element.open) {
        element.showModal();
        confirmRef.current?.focus();
      }
    } else if (element.open) {
      element.close();
    }
  }, [open]);

  if (!open) return null;

  return (
    <dialog
      ref={dialogRef}
      className="beta-startup-dialog"
      data-beta-startup-notice="true"
      data-beta-version={versionLabel}
      aria-labelledby="beta-startup-notice-title"
      {...backdropDismiss}
      onClose={onClose}
    >
      <header>
        <div className="beta-startup-heading">
          <h2 id="beta-startup-notice-title">测试版启动提示</h2>
          <code className="beta-startup-badge">{versionLabel}</code>
        </div>
        <button
          type="button"
          data-action="beta-notice-close"
          aria-label="关闭窗口"
          onClick={() => dialogRef.current?.close()}
        >
          ×
        </button>
      </header>
      <div className="beta-startup-body">
        <section className="beta-startup-item is-beta">
          <h3>当前仍是 Beta 测试版本</h3>
          <p>本构建仍处于 Beta 测试阶段，部分功能仍在验证与完善中，使用过程中可能遇到异常。</p>
        </section>
        <section className="beta-startup-item is-backup">
          <h3>请先备份存档</h3>
          <p>在编辑存档或使用游戏内实时内存功能前，请务必先备份存档。你可以随时在“存档管理”中创建备份与恢复。</p>
        </section>
        <section className="beta-startup-item is-feedback">
          <h3>欢迎反馈 Bug 与建议</h3>
          {!nexusEdition && <p>如遇到报错或异常，可导出反馈文件并附带操作步骤，通过 GitHub Issues 或作者 QQ 群提交反馈。</p>}
        </section>
      </div>
      <footer>
        <div className="beta-startup-links">
          <button
            type="button"
            data-action="beta-notice-backups"
            onClick={() => {
              onOpenBackups();
              dialogRef.current?.close();
            }}
          >
            打开存档管理
          </button>
          {!nexusEdition && <button
            type="button"
            data-action="beta-notice-github"
            onClick={onOpenGithub}
          >
            GitHub
          </button>}
          {!nexusEdition && <button
            type="button"
            data-action="beta-notice-qq"
            onClick={onJoinGroup}
          >
            加入QQ群
          </button>}
        </div>
        <button
          ref={confirmRef}
          type="button"
          className="primary"
          data-action="beta-notice-confirm"
          onClick={() => dialogRef.current?.close()}
        >
          我知道了
        </button>
      </footer>
    </dialog>
  );
}
