import { parseBackendError } from "../desktop/src/invoke-with-diagnostics";
import type { UpdateAction } from "../desktop/src/update-state";

const verification = "更新文件没有通过校验，已停止更新，当前版本不受影响。请稍后重试，或到 GitHub 手动下载新版本。";
const unanswered = "GitHub 没有返回可用的更新信息，当前版本不受影响。请稍后重试，或到 GitHub 手动下载新版本。";
const changed = "更新候选已变更，请重新检查。";
export const updateFallback = "更新没有完成，当前版本不受影响。请稍后再试，或到 GitHub 下载最新版本。";

/** What each refusal means here and what to do next. An update never touches a save. */
export const updateMessages: Readonly<Record<string, string>> = {
  UPDATE_NETWORK_UNREACHABLE: "连不上 GitHub，当前版本不受影响。请检查网络或代理后重试，或到 GitHub 手动下载新版本。",
  UPDATE_NETWORK_TIMEOUT: "GitHub 响应太慢，已停止更新，当前版本不受影响。请稍后重试，或到 GitHub 手动下载新版本。",
  UPDATE_NETWORK_INTERRUPTED: "和 GitHub 的连接中断了，当前版本不受影响。请检查网络后重试，或到 GitHub 手动下载新版本。",
  UPDATE_RATE_LIMITED: "当前网络访问 GitHub 太频繁，暂时被限制。请过一小时再检查，或到 GitHub 手动下载新版本。",
  UPDATE_SERVER_REFUSED: unanswered,
  UPDATE_RESPONSE_INVALID: unanswered,
  UPDATE_FILE_DENIED: "更新文件写不进去，当前版本不受影响。请检查杀毒软件是否拦截了本程序，再重试。",
  UPDATE_DISK_FULL: "磁盘空间不足，更新文件没有保存。请清理磁盘后再重试。",
  UPDATE_HASH_MISMATCH: verification,
  UPDATE_SIGNATURE_INVALID: verification,
  UPDATE_ARCHIVE_INVALID: verification,
  UPDATE_MANIFEST_INVALID: verification,
  UPDATE_ASSET_INVALID: verification,
  UPDATE_ASSET_ORIGIN_INVALID: verification,
  UPDATE_KEY_INVALID: verification,
  UPDATE_ORIGIN_INVALID: verification,
  UPDATE_PACKAGE_INVALID: verification,
  UPDATE_VERSION_MISMATCH: verification,
  UPDATE_TOO_LARGE: verification,
  UPDATE_RESPONSE_TOO_LARGE: verification,
  UPDATE_TOO_MANY_FILES: verification,
  UPDATE_CANDIDATE_CHANGED: changed,
  UPDATE_CHANNEL_CHANGED: changed,
  UPDATE_CLOSE_BUSY: "后台任务还没结束，暂时无法安装更新。安装包已保留，请稍后再点“安全退出并安装更新”。",
};

export interface UpdateFailure { text: string; technical: string }

/**
 * Explain a refused update without the shared save-write advice. Retrying the
 * startup check loads game data, so its other errors keep their own guidance.
 */
export function updateFailure(error: unknown, action?: UpdateAction): UpdateFailure {
  const { code } = parseBackendError(error);
  if (action === "retryStartup" && !code.startsWith("UPDATE_")) return { text: String(error), technical: "" };
  return { text: Object.hasOwn(updateMessages, code) ? updateMessages[code] : updateFallback, technical: code };
}
