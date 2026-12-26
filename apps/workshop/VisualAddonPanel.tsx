import React, { useEffect, useLayoutEffect, useState, useSyncExternalStore } from "react";
import type {
  HdrState, VisualAddonInspection, VisualAddonRequest, VisualAddonSettings,
} from "../desktop/src/review-api";
import { Notice } from "./Notice";
import { errorText, publicError } from "./public-errors";
import { localizeFormat, useUiLocale } from "./presentation";
import "./visual-addon.css";

const bases = ["NeuTwo", "AgX", "ACES 1.3", "Gran Turismo", "Khronos PBR", "Uncharted 2"];
const groups = ["场景 LUT", "LUT 前暗部保护", "SDR 调色", "红紫色压制", "泛光与光斑", "后处理"];
const sliders = [
  { label: "主场景 LUT 强度", group: 0, index: 0 },
  { label: "常暗 LUT 强度", group: 0, index: 1 },
  { label: "暗部保护（EV）", group: 1, index: 2 },
  { label: "紫光压制", group: 3, index: 3 },
  { label: "曝光度", group: 2, index: 4, max: 2 },
  { label: "伽马", group: 2, index: 5, min: 0.75, max: 1.25 },
  { label: "高光亮度", group: 2, index: 6, max: 2 },
  { label: "阴影亮度", group: 2, index: 7, max: 2 },
  { label: "对比度", group: 2, index: 8, max: 2 },
  { label: "全局饱和度", group: 2, index: 9, max: 2 },
  { label: "高光饱和度", group: 2, index: 10, max: 2 },
  { label: "高光去彩", group: 2, index: 11 },
  { label: "暗部眩光", group: 2, index: 12 },
  { label: "泛光峰值上限", group: 4, index: 13, max: 64 },
  { label: "镜头光斑强度", group: 4, index: 14 },
  { label: "红光压制", group: 3, index: 15 },
  { label: "颗粒强度", group: 5, index: 16 },
  { label: "颗粒随机相位", group: 5, index: 17 },
  { label: "RCAS 锐化", group: 5, index: 18 },
  { label: "暗角强度", group: 5, index: 19 },
  { label: "泛光强度", group: 4, index: 20 },
];

type PanelOperation = "inspect" | "select" | "quick_install" | "manual_install" | "uninstall" | "recover" | "preset" | "save";
// The route host binds the displayed revision immediately before each dispatch.
type RequestDraft<T extends VisualAddonRequest = VisualAddonRequest> =
  T extends VisualAddonRequest ? Omit<T, "inspection_token"> : never;
type Failure = { kind: "failed"; code: string; message: string; suggestManualFallback: boolean };
type PanelPhase = { kind: "loading" | "idle" } | { kind: "busy"; operation: PanelOperation } | Failure;
type View = {
  info: VisualAddonInspection | null;
  phase: PanelPhase;
  desired: VisualAddonSettings | null;
  reattaching: boolean;
  inspectionRevision: number;
};

const SOURCE_ERRORS = new Set([
  "VISUAL_NETWORK_FAILED", "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE", "VISUAL_RESHADE_ARCHIVE_INVALID",
  "VISUAL_ADDON_RELEASE_UNAVAILABLE", "VISUAL_DOWNLOAD_INVALID",
]);

function classifyFailure(failure: unknown, downloading = false): Failure {
  const raw = errorText(failure, "");
  const code = raw.match(/\b(?:VISUAL_[A-Z_]+|GAME_RUNNING_CLOSE_REQUIRED)\b/)?.[0] ?? "VISUAL_REQUEST_INVALID";
  const suggestManualFallback = downloading && SOURCE_ERRORS.has(code);
  const message = suggestManualFallback && code === "VISUAL_DOWNLOAD_INVALID"
    ? "官方组件下载或校验失败，请重试或使用下方手动安装。"
    : publicError(code);
  return { kind: "failed", code, message, suggestManualFallback };
}

function usableToken(info: VisualAddonInspection | null): string | null {
  const token = info?.inspection_token;
  return info?.game_dir && !info.inspection_pending && info.outcome !== "committed_inspection_pending" &&
    typeof token === "string" && token.length > 0 && token === token.trim() &&
    token !== "refresh_required" && token !== "unavailable" ? token : null;
}

function needsRecovery(info: VisualAddonInspection | null) {
  return !!(info?.pending_recovery || info?.recovery_only || info?.legacy_pending_unbound);
}

function sameTarget(a: VisualAddonInspection | null, b: VisualAddonInspection | null) {
  return !!usableToken(a) && usableToken(a) === usableToken(b) && a?.game_dir === b?.game_dir;
}

// This store belongs to the desktop route host, not to a mounted panel. An in-flight download
// or coalesced slider queue has exactly one owner even if the player switches tabs.
let view: View = { info: null, phase: { kind: "loading" }, desired: null, reattaching: false, inspectionRevision: 0 };
const listeners = new Set<() => void>();
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
const currentView = () => view;
function update(patch: Partial<View>) {
  view = { ...view, ...patch };
  listeners.forEach(notify => notify());
}
let generation = 0;
let inspectionRevision = 0;
let pollInFlight: Promise<void> | null = null;
let publication: { token: string; started: number; acknowledged: boolean } | null = null;
let queued: VisualAddonSettings | null = null;

function liveSync(info: VisualAddonInspection): VisualAddonInspection["live_sync"] {
  if (!publication || publication.token !== usableToken(info) || !info.game_running ||
      (info.live_sync === "pending" && (publication.acknowledged || Date.now() - publication.started > 10000))) {
    publication = null;
    return "idle";
  }
  if (info.live_sync === "acknowledged") publication.acknowledged = true;
  return info.live_sync;
}

async function scan(): Promise<VisualAddonInspection> {
  inspectionRevision++;
  const info = await window.review.visualAddon({ action: "inspect" });
  if (!info) throw Error("VISUAL_REQUEST_INVALID");
  return { ...info, live_sync: liveSync(info) };
}

async function refresh(): Promise<VisualAddonInspection> {
  const info = await scan();
  // A second unavailable result is read-only. Never spin or replay the original mutation.
  return usableToken(info) || info.legacy_pending_unbound ? info : scan();
}

async function reconcile(result: VisualAddonInspection, base: VisualAddonInspection, settings: boolean): Promise<VisualAddonInspection> {
  const info = settings ? { ...base, ...result, inspection_token: result.inspection_token } : result;
  if (!usableToken(info) || info.game_dir !== base.game_dir) {
    queued = null;
    publication = null;
    // A durable commit can precede a failed follow-up scan. Keep its receipt and controls,
    // but never lend the old target's consent or authority to the next installation.
    const pending = { ...base, ...result, inspection_token: "refresh_required", inspection_pending: true,
      live_sync: "idle" as const };
    try {
      const fresh = await scan();
      if (usableToken(fresh)) return fresh;
      if (fresh.game_dir !== base.game_dir && !fresh.game_dir) return { ...fresh, inspection_pending: true };
    } catch { /* Restore the durable receipt, not a failed operation. */ }
    return pending;
  }
  if (settings) {
    publication = { token: info.inspection_token!, started: Date.now(), acknowledged: false };
  }
  return { ...info, live_sync: liveSync(info) };
}

async function action(operation: PanelOperation, params: RequestDraft, displayed: VisualAddonInspection | null,
  downloading = false, preserveFailure = false) {
  if (view.phase.kind === "busy") return;
  const prior = view.phase;
  generation++;
  update({ phase: { kind: "busy", operation } });
  let info = view.info;
  let committed = false;
  let phase: PanelPhase = { kind: "idle" };
  try {
    // Claim the busy state first. Invalidate stale poll results, then let the
    // outstanding read release the store before opening it for a mutation.
    if (pollInFlight) await pollInFlight;
    if (operation === "select") await window.review.gameInstallation("select");
    if (params.action === "inspect") {
      info = await refresh();
      if (preserveFailure && prior.kind === "failed" && sameTarget(displayed, info)) phase = prior;
    } else if (!info || !sameTarget(displayed, info) || info.legacy_pending_unbound ||
        (needsRecovery(info) && params.action !== "recover")) {
      info = await refresh();
      phase = classifyFailure("VISUAL_FILES_CHANGED");
    } else {
      do {
        const base: VisualAddonInspection = info;
        const token = usableToken(base);
        if (!token) throw Error("VISUAL_FILES_CHANGED");
        const request: VisualAddonRequest = { ...params, inspection_token: token };
        try {
          const result = await window.review.visualAddon(request);
          if (!result) {
            if (operation !== "manual_install") throw Error("VISUAL_REQUEST_INVALID");
            info = await refresh(); // Native picker cancelled.
            break;
          }
          committed = true;
          info = await reconcile(result, base, operation === "save" || operation === "preset");
          phase = { kind: "idle" };
          if (info.game_dir !== base.game_dir || !usableToken(info)) queued = null;
        } catch (error) {
          phase = classifyFailure(error, downloading);
          publication = null;
          // Revert to the persisted revision. A newer queued value can proceed only when
          // reinspection proves the failed save did not change that exact revision.
          try { info = await refresh(); } catch { info = { ...base, inspection_token: "unavailable", live_sync: "idle" }; }
          if (phase.code === "VISUAL_FILES_CHANGED" || !sameTarget(info, base)) queued = null;
        }
        if (!queued || !usableToken(info) || needsRecovery(info)) break;
        params = { action: "save_settings", settings: queued };
        queued = null;
      } while (operation === "save");
    }
  } catch (error) {
    if (!info?.inspection_pending) phase = classifyFailure(error);
    info = info && { ...info, inspection_token: "unavailable", live_sync: "idle" };
  } finally {
    queued = null;
    if (view.reattaching) {
      try { info = await refresh(); }
      catch (error) {
        if (info && (committed || info.inspection_pending)) {
          info = { ...info, inspection_token: "refresh_required", inspection_pending: true };
        } else {
          info = info && { ...info, inspection_token: "unavailable", live_sync: "idle" };
          if (phase.kind !== "failed") phase = classifyFailure(error);
        }
      }
    }
    update({ info, phase, desired: null, reattaching: false, inspectionRevision });
  }
}

function inspect(reattach = false) {
  if (view.phase.kind === "busy") {
    if (reattach) update({ reattaching: true });
    return;
  }
  void action("inspect", { action: "inspect" }, view.info, false, reattach);
}

function save(next: VisualAddonSettings, displayed: VisualAddonInspection | null) {
  if (view.reattaching || !sameTarget(displayed, view.info)) return;
  if (view.phase.kind === "busy") {
    if (view.phase.operation !== "save") return;
    queued = next;
    update({ desired: next });
    return;
  }
  publication = null;
  update({ desired: next });
  void action("save", { action: "save_settings", settings: next }, displayed);
}

function watchInstallation() {
  let disposed = false;
  const poll = async (token: string, ticket: number) => {
    try {
      const status = await window.review.visualAddon({ action: "live_status", inspection_token: token });
      if (disposed || ticket !== generation || !view.info) return;
      if (!status || (status.game_dir !== undefined && status.game_dir !== view.info.game_dir) ||
          (status.inspection_token !== undefined && status.inspection_token !== token)) {
        inspect();
        return;
      }
      const info = { ...view.info, game_running: status.game_running, live_sync: status.live_sync };
      update({ info: { ...info, live_sync: liveSync(info) } });
    } catch {
      if (!disposed && ticket === generation) inspect();
    }
  };
  const timer = window.setInterval(() => {
    const token = usableToken(view.info);
    if (pollInFlight || !token || view.phase.kind === "busy") return;
    pollInFlight = poll(token, generation).finally(() => { pollInFlight = null; });
  }, 1500);
  const onFocus = () => inspect();
  window.addEventListener("focus", onFocus);
  const screenTarget = window.screen as (Screen & Partial<EventTarget>) | undefined;
  screenTarget?.addEventListener?.("change", onFocus);
  inspect(true);
  return () => {
    disposed = true;
    window.clearInterval(timer);
    window.removeEventListener("focus", onFocus);
    screenTarget?.removeEventListener?.("change", onFocus);
  };
}

function literal(value: string, className?: string) {
  return React.createElement("code", { className, dir: "ltr", translate: "no" }, value);
}

const loaderMessages = {
  custom_path: "ReShade 使用自定义插件目录。请将 AddonPath 指向游戏目录后重新检测。",
  disabled: "ReShade 已禁用插件。请检查 DisabledAddons，启用 RenoDX 后重新检测。",
  invalid_config: "无法核实 ReShade.ini 的插件配置，请检查文件内容和读取权限后重新检测。",
};

const loaderSettingMessages: Record<NonNullable<VisualAddonInspection["loader_conflict_setting"]>, string> = {
  base_path: "请检查 ReShade.ini 中的 BasePath，将基础目录设为游戏目录后重新检测。",
  base_path_override: "请检查环境变量 RESHADE_BASE_PATH_OVERRIDE，确保它指向游戏目录，重启工具后重新检测。",
  addon_path: loaderMessages.custom_path,
  disabled_addons: loaderMessages.disabled,
  reshade_ini: loaderMessages.invalid_config,
};

function hdrStateLabel(state: HdrState | undefined): string {
  if (state === "enabled") return "已开启（请关闭）";
  if (state === "disabled") return "已关闭";
  return "未能自动检测";
}

function hdrStateTone(state: HdrState | undefined): string {
  if (state === "enabled") return "is-warn";
  if (state === "disabled") return "is-ok";
  return "is-muted";
}

export function VisualAddonPanel() {
  useUiLocale();
  const { info, phase, desired, reattaching, inspectionRevision: revision } = useSyncExternalStore(subscribe, currentView);
  const settings = desired ?? info?.settings;
  const [consent, setConsent] = useState<Record<string, string>>({});
  const [unknown, setUnknown] = useState<string>();
  const [unknownAddon, setUnknownAddon] = useState<string>();
  const [repair, setRepair] = useState(false);
  const [manualOpen, setManualOpen] = useState(false);
  const [download, setDownload] = useState(false);
  const [url, setUrl] = useState("");
  const [sha256, setSha256] = useState("");
  const [copied, setCopied] = useState(false);

  useEffect(watchInstallation, []);
  useLayoutEffect(() => {
    setConsent({});
    setUnknown(undefined);
    setUnknownAddon(undefined);
    setRepair(false);
  }, [info?.game_dir, info?.inspection_token, revision]);
  useEffect(() => {
    if (phase.kind === "failed" && phase.suggestManualFallback) setManualOpen(true);
  }, [phase]);

  const busy = phase.kind === "loading" || phase.kind === "busy";
  const saving = phase.kind === "busy" && phase.operation === "save";
  const authorized = !!usableToken(info);
  const others = info?.other_addons ?? [];
  const missing = info?.managed_missing ?? [];
  const modified = info?.managed_modified ?? [];
  const setting = info?.loader_conflict_setting;
  const loader = info?.loader_conflict ?? (setting ? "invalid_config" : null);
  const recovery = needsRecovery(info);
  const blockedFiles = info?.recovery_blocked_files ?? [];
  const resetSupported = info?.settings_reset_supported !== false;
  const settingsStatus = info?.settings_status;
  const settingsPending = info?.settings_pending || info?.outcome === "committed_settings_pending";
  const invalid = !!info?.settings_invalid || settingsStatus === "invalid" || settingsStatus === "oversized" ||
    settingsStatus === "unreadable";
  const dxgiStatus = info?.dxgi?.status;
  const requiresReshade = dxgiStatus !== "ReshadeAddon";
  const reshadeNeedsUpgrade = dxgiStatus === "ReshadeStandard" || dxgiStatus === "ReshadeUnknownFlavor";
  const reshadeVersion = info?.dxgi && "version" in info.dxgi ? info.dxgi.version : null;
  const needsAddon = info?.addon?.status === "Missing";
  const installedAddon = info?.addon?.status === "Installed" ? info.addon : null;
  const addonInstalled = !!installedAddon;
  const addonOutdated = !!installedAddon && !!info?.manifests?.renodx.sha256 &&
    installedAddon.sha256.toLowerCase() !== info.manifests.renodx.sha256.toLowerCase();
  const addonHash = info?.addon?.status === "Unrecognized" ? info.addon.sha256
    : addonOutdated && !installedAddon?.managed ? installedAddon?.sha256 : undefined;
  const dxgiHash = info?.dxgi?.status === "UnknownNonReshade" || info?.dxgi?.status === "ReshadeUnknownFlavor"
    ? info.dxgi.sha256 : undefined;
  const hasRealConflicts = !!(dxgiHash || addonHash || others.length > 0);
  const fileDisabled = busy || !authorized || info?.game_running || recovery || modified.length > 0;
  const frozen = busy || !authorized || !!loader || recovery || modified.length > 0;
  // A DLL-only import retains the installed RenoDX file, even when it is unmanaged.
  const canReplaceDll = !fileDisabled && !loader && (!dxgiHash || unknown === dxgiHash) &&
    others.every(other => consent[other.name] === other.sha256);
  const canInstall = canReplaceDll && (!addonHash || unknownAddon === addonHash);
  const componentsReady = !requiresReshade && addonInstalled && !addonOutdated && !hasRealConflicts &&
    !loader && !missing.length && !modified.length;
  const effectsOn = info?.settings?.groups.some(Boolean);
  const active = authorized && componentsReady && effectsOn && settingsStatus === "valid" && !invalid && !recovery &&
    !settingsPending && !saving;
  const canQuickInstall = canInstall && !componentsReady && (!missing.length || repair);
  const canTune = authorized && !!settings && !recovery && !reattaching;
  const release = "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/" +
    encodeURIComponent(info?.manifests?.renodx.tag ?? "renodx-1.3.0");
  const primaryCtaLabel = missing.length ? "修复缺失组件"
    : active ? "护眼模式已启用"
    : componentsReady ? "已安装"
    : addonOutdated && !requiresReshade && !hasRealConflicts ? "更新护眼模式组件"
    : invalid || !effectsOn ? "安装护眼组件"
    : reshadeNeedsUpgrade || hasRealConflicts ? "一键修复并启用护眼模式"
    : "一键启用护眼模式";

  const hdr = info?.hdr;
  const windowsHdr = hdr?.windows === "enabled" || (hdr?.hdr_displays ?? 0) > 0 ? "enabled"
    : hdr?.windows === "disabled" && hdr.active_displays > 0 && hdr.queried_displays === hdr.active_displays &&
      hdr.indeterminate_displays === 0 ? "disabled" : "unknown";
  const hdrAnyEnabled = windowsHdr === "enabled" || hdr?.game === "enabled";
  const hdrBothDisabled = windowsHdr === "disabled" && hdr?.game === "disabled";

  function consentedOthers() {
    return others.filter(file => consent[file.name] === file.sha256);
  }

  function quickInstall() {
    if (!canQuickInstall) return;
    const needsDownload = (requiresReshade && !missing.some(name => name.toLowerCase() === "dxgi.dll")) ||
      ((!addonInstalled || addonOutdated) && !missing.some(name => name.toLowerCase() === "renodx-nioh3-sdr.addon64"));
    void action("quick_install", {
      action: "quick_install",
      confirm_replace_unknown_dxgi: dxgiHash,
      confirm_replace_unknown_addon: addonHash,
      move_other_addons: consentedOthers(),
    }, info, needsDownload);
  }

  function manualInstall(importAddon: boolean) {
    if (!canInstall) return;
    void action("manual_install", {
      action: needsAddon ? "install" : "update",
      import_reshade: requiresReshade,
      import_addon: importAddon,
      download: importAddon ? undefined : { url: url.trim(), sha256: sha256.trim() },
      confirm_replace_unknown_dxgi: dxgiHash,
      confirm_replace_unknown_addon: addonHash,
      move_other_addons: consentedOthers(),
    }, info);
  }

  function changeSettings(next: VisualAddonSettings) {
    if (canTune && !invalid) save(next, info);
  }

  return <div className="visual-addon" data-panel-phase={phase.kind} data-settings-status={settingsStatus} aria-busy={busy}>
    <section>
      <h3>一键启用与状态</h3>
      <div
        className={`visual-addon-banner ${hdrAnyEnabled ? "is-warn" : hdrBothDisabled ? "is-ok" : "is-info"}`}
        data-testid="visual-addon-hdr-banner" role="status" aria-atomic="true"
      >
        {hdrAnyEnabled
          ? "检测到 HDR 已开启：护眼模式为原生 SDR 方案，启动游戏前请关闭 Windows HDR 与游戏内 HDR。"
          : hdrBothDisabled
            ? "HDR 检测正常：Windows HDR 与游戏内 HDR 均已关闭。"
            : "请确认 Windows HDR 与游戏内 HDR 已关闭（部分设置未能自动读取）。"}
      </div>

      {!info ? null : info.game_dir ? (
        literal(info.game_dir, "visual-addon-path")
      ) : (
        <div className="visual-addon-missing-dir">
          <p>找不到游戏目录，请在设置中选择游戏程序。</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void action("select", { action: "inspect" }, info)}
            data-action="select-game-exe"
          >
            选择游戏程序
          </button>
        </div>
      )}

      {info && (info.game_dir || info.hdr) && (
        <dl className="visual-addon-status">
          {info.game_dir && !info.inspection_pending && !info.recovery_only && !info.legacy_pending_unbound && <>
            <dt>ReShade</dt>
            <dd>
              {dxgiStatus === "ReshadeAddon" ? (
                <span className="visual-addon-ok-text">已安装（完整插件版）</span>
              ) : dxgiStatus === "ReshadeStandard" ? (
                <span className="visual-addon-warn-text">检测到标准版 ReShade（不支持插件），启用时将自动备份并升级为完整插件版</span>
              ) : dxgiStatus === "ReshadeUnknownFlavor" ? (
                <span className="visual-addon-warn-text">无法确定 ReShade 的插件支持情况，请核对后确认替换。</span>
              ) : dxgiStatus === "UnknownNonReshade" ? (
                <span className="visual-addon-warn-text">检测到其他 DXGI 插件</span>
              ) : (
                <span>未安装</span>
              )}
              {reshadeVersion && <code className="visual-addon-badge">{reshadeVersion}</code>}
            </dd>
            <dt>RenoDX SDR</dt>
            <dd>
              {addonInstalled ? (
                <span className="visual-addon-ok-text">已安装</span>
              ) : addonHash ? (
                <span className="visual-addon-warn-text">检测到无法识别的插件</span>
              ) : (
                <span>未安装</span>
              )}
              {addonOutdated && <span className="visual-addon-badge is-warn">可更新</span>}
            </dd>
          </>}
          {info.hdr && <>
            <dt>Windows HDR</dt>
            <dd className={hdrStateTone(windowsHdr)}>{hdrStateLabel(windowsHdr)}</dd>
            <dt>系统显示器快照</dt>
            <dd data-testid="hdr-coverage">{localizeFormat("已查询 {queried}/{active}，HDR 开启 {enabled}，状态不明 {unknown}。", {
              queried: info.hdr.queried_displays, active: info.hdr.active_displays,
              enabled: info.hdr.hdr_displays, unknown: info.hdr.indeterminate_displays,
            })}</dd>
            <dt>游戏内 HDR</dt>
            <dd className={hdrStateTone(info.hdr.game)}>{hdrStateLabel(info.hdr.game)}</dd>
          </>}
        </dl>
      )}

      {info?.game_running && !info.inspection_pending && <p className="visual-addon-warn-text">安装、更新或还原前，请关闭游戏。</p>}

      {info?.inspection_pending && <p role="status" data-testid="inspection-pending">
        文件已提交，暂时无法核实最新状态，请重新检测。
      </p>}
      {info?.game_dir && !authorized && !info.inspection_pending && !info.legacy_pending_unbound && <p role="status">请重新检测后再操作。</p>}
      {info?.legacy_pending_unbound ? (
        <Notice tone="error" className="visual-legacy-recovery" text="旧版恢复记录无法核实。请保留原目录和备份，核对安装记录并导出反馈文件交给开发者。" />
      ) : recovery && <p role="status">上一次文件操作需要恢复，请关闭游戏后重试恢复。</p>}
      {!info?.legacy_pending_unbound && blockedFiles.length > 0 && <div role="alert" className="visual-addon-conflicts" data-testid="recovery-blocked">
        <p>目前只能恢复。请解除以下文件的占用或检查读取权限，再重新检测。</p>
        {blockedFiles.map(name => <div key={name}>{literal(name)}</div>)}
      </div>}
      {(info?.legacy_pending_unbound || modified.length > 0) && <p className="visual-addon-warn-text">
        即使内容完全相同，复制的文件也可能具有不同的系统文件标识。
      </p>}
      {settingsPending && !recovery && <p role="status" data-testid="settings-pending">
        文件已提交，护眼设置仍需处理。请在下方检查设置。
      </p>}
      {info?.addon_path != null && <div>AddonPath {literal(info.addon_path, "visual-addon-path")}</div>}
      {loader && <p className="visual-addon-warn-text" role="alert" data-loader-conflict={loader}>
        {setting ? loaderSettingMessages[setting] : loaderMessages[loader]}
      </p>}
      {!!modified.length && <div role="alert" className="visual-addon-conflicts" data-testid="managed-modified">
        <p>以下组件已被修改。请先另存修改并放回原文件，再重新检测。</p>
        {modified.map(name => <div key={name}>{literal(name)}</div>)}
      </div>}
      {!!missing.length && <div className="visual-addon-conflicts" data-testid="managed-missing">
        <p>以下组件缺失，可从已校验的备份修复，也可还原并卸载。</p>
        {missing.map(name => <div key={name}>{literal(name)}</div>)}
        <label className="visual-addon-check">
          <input type="checkbox" disabled={frozen} checked={repair} onChange={event => setRepair(event.target.checked)} />
          <span>从备份修复缺失组件，保留原卸载备份</span>
        </label>
      </div>}

      {info?.game_dir && hasRealConflicts && (
        <div className="visual-addon-conflicts" data-testid="visual-addon-conflicts">
          {!!others.length && <p>游戏目录中的其他插件（.addon 和 .addon64）</p>}
          {dxgiHash && <label className="visual-addon-check">
            <input
              type="checkbox"
              disabled={frozen}
              checked={unknown === dxgiHash}
              onChange={(event) => setUnknown(event.target.checked ? dxgiHash : undefined)}
            />
            <span>{dxgiStatus === "ReshadeUnknownFlavor"
              ? "备份并替换版本不明的 ReShade dxgi.dll" : "备份并替换现有的非 ReShade dxgi.dll"} <code title={dxgiHash}>{dxgiHash.slice(0, 12)}</code></span>
          </label>}
          {addonHash && <label className="visual-addon-check">
            <input
              type="checkbox"
              disabled={frozen}
              checked={unknownAddon === addonHash}
              onChange={(event) => setUnknownAddon(event.target.checked ? addonHash : undefined)}
            />
            <span>{installedAddon ? "备份并替换现有的 RenoDX 文件" : "备份并替换无法识别的 RenoDX 文件"} <code title={addonHash}>{addonHash.slice(0, 12)}</code></span>
          </label>}
          {others.map((file) => <label className="visual-addon-check" key={file.name}>
            <input
              type="checkbox"
              disabled={frozen}
              checked={consent[file.name] === file.sha256}
              onChange={(event) => setConsent({ ...consent, [file.name]: event.target.checked ? file.sha256 : "" })}
            />
            <span>备份并移走 {literal(file.name)} <code title={file.sha256}>{file.sha256.slice(0, 12)}</code></span>
          </label>)}
        </div>
      )}

      {info?.active_backup && <p className="visual-addon-muted">当前备份 {literal(info.active_backup)}</p>}

      <div className="visual-addon-actions">
        <button
          type="button"
          className="visual-addon-primary"
          disabled={!canQuickInstall}
          onClick={() => quickInstall()}
          data-action="quick-install"
        >
          {primaryCtaLabel}
        </button>
        <button
          type="button"
          disabled={fileDisabled || !info?.active_backup}
          onClick={() => void action("uninstall", { action: "uninstall" }, info)}
          data-action="uninstall"
        >
          还原并卸载
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => inspect()}
          data-action="inspect"
        >
          重新检测
        </button>
        {info && recovery && !info.legacy_pending_unbound && (
          <button
            type="button"
            disabled={busy || !authorized || info.game_running}
            onClick={() => void action("recover", { action: "recover" }, info)}
            data-action="recover"
          >
            恢复未完成的安装
          </button>
        )}
      </div>

      {phase.kind === "busy" && phase.operation === "quick_install" && (
        <p className="visual-addon-busy" role="status" aria-busy="true">
          {missing.length ? "正在修复缺失组件…" : "正在下载并校验官方组件（仅核心插件，不含特效包）…"}
        </p>
      )}

      <p className="visual-addon-caption">
        一键安装会校验官方 ReShade 完整插件版和本项目 RenoDX SDR 插件的 SHA-256，不安装特效包。重装保留现有设置，仅在设置文件缺失时初始化为预设 1。
      </p>

      {phase.kind === "failed" && (
        <p className="visual-addon-error" role="alert" data-error-code={phase.code || undefined}>
          {phase.message}
        </p>
      )}

      <details
        className="visual-addon-manual"
        open={manualOpen}
        onToggle={(event) => setManualOpen(event.currentTarget.open)}
        data-testid="visual-addon-manual"
      >
        <summary>高级选项与手动安装（离线或网络受限时）</summary>
        <div className="visual-addon-manual-body">
          <p className="visual-addon-manual-heading">手动安装说明：</p>
          <ol className="visual-addon-manual-steps">
            <li>1. 前往 ReShade 官网下载带完整插件支持的版本（ReShade with full add-on support，不要下载标准版）。</li>
            <li>2. 若手动运行 ReShade 安装程序：选择 Nioh3.exe → 选择 DirectX 10/11/12 → 在效果包列表界面「全部不勾选」（护眼模式不需要任何特效包）。</li>
            <li>{requiresReshade
              ? "3. 依次导入 ReShade64.dll 和 renodx-nioh3-sdr.addon64，完成后点击「重新检测」。"
              : "3. 已有完整插件版，只需导入 renodx-nioh3-sdr.addon64，完成后点击「重新检测」。"}
            </li>
          </ol>
          <div className="visual-addon-actions">
            <a href={release} target="_blank" rel="noopener noreferrer" data-testid="addon-release">
              RenoDX SDR · {info?.manifests?.renodx.tag ?? "renodx-1.3.0"}
            </a>
            <button type="button" onClick={() => {
              void window.review.copyText(release).then(() => setCopied(true)).catch(() => setCopied(false));
            }}>{copied ? "已复制。" : "复制"}</button>
            <button type="button" onClick={() => void window.review.openLink("reshade")}>ReShade 官网 · BSD-3-Clause</button>
            <button type="button" disabled={!canInstall} data-action="manual-install" onClick={() => manualInstall(true)}>
              {requiresReshade ? "导入本地 ReShade 与插件" : "仅导入 RenoDX 插件"}
            </button>
            {addonInstalled && (
              <button
                type="button"
                disabled={!canReplaceDll}
                data-action="manual-dll"
                onClick={() => void action("manual_install", {
                  action: "update",
                  import_reshade: true,
                  import_addon: false,
                  confirm_replace_unknown_dxgi: dxgiHash,
                  move_other_addons: consentedOthers(),
                }, info)}
              >
                仅导入 ReShade DLL
              </button>
            )}
            <button
              type="button"
              disabled={!canInstall}
              aria-expanded={download}
              onClick={() => setDownload(!download)}
            >
              手动输入下载链接与 SHA-256
            </button>
          </div>
          {download && <div className="visual-addon-download">
            <label>发布资产链接<input type="url" value={url} onChange={(event) => setUrl(event.target.value)} /></label>
            <label>发布资产 SHA-256<input value={sha256} onChange={(event) => setSha256(event.target.value)} /></label>
            <button
              type="button"
              disabled={!canInstall || !url.trim() || !/^[0-9a-f]{64}$/i.test(sha256.trim())}
              onClick={() => manualInstall(false)}
            >
              下载并安装
            </button>
          </div>}
        </div>
      </details>
    </section>

    <section>
      <h3>预设与滑块</h3>
      <p className="visual-addon-caption" data-testid="visual-addon-guide">
        装完即默认开启「预设 1」护眼效果，首次一键安装会自动跳过 ReShade 英文教程条，无需在游戏里按 Home 操作 ReShade 菜单。首次进游戏可能重编一次着色器属正常现象；之后直接在本页切换或微调，游戏运行中实时生效。
      </p>
      <p role="status" data-testid="settings-sync">
        {saving ? "正在保存护眼设置…"
          : !canTune || invalid || settingsPending ? null
          : settingsStatus === "missing" ? "尚无护眼设置文件，当前显示预设 1。"
          : !componentsReady ? (requiresReshade || !addonInstalled ? "设置可提前保存，安装完成后生效。" : null)
          : !effectsOn ? "护眼效果已关闭"
          : info?.live_sync === "acknowledged" ? "游戏已接收最新设置"
          : !info?.game_running ? "设置将于游戏启动时载入"
          : info.live_sync === "saved_only" ? "设置已保存，实时同步失败。"
          : info.live_sync === "pending" ? "正在等待游戏确认最新设置…"
          : "游戏运行中，调整滑块后检测实时同步"}
      </p>
      {!resetSupported ? <div className="visual-addon-error" role="alert" data-testid="settings-manual-backup">
        <p>无法安全重置。请先手动备份以下设置文件，将原文件移出游戏目录后重新检测。</p>
        {literal("renodx-nioh3-sdr-studio.json")}
      </div> : invalid && <p className="visual-addon-error" role="alert">
        {settingsStatus === "unreadable" ? "无法读取护眼设置。请检查文件权限或占用情况后重新检测。"
          : settingsStatus === "oversized" ? "护眼设置文件过大。重置为预设 1 前会先备份原文件。"
          : "护眼设置文件无效。重置为预设 1 前会先备份原文件。"}
      </p>}
      {canTune && settings && <>
        <div className="visual-addon-actions">
          <button type="button" data-action="preset-one" disabled={busy || !resetSupported}
            onClick={() => void action("preset", { action: "apply_preset", preset: "one" }, info)}>重置为预设 1</button>
          <button type="button" data-action="preset-off" disabled={busy || invalid}
            onClick={() => void action("preset", { action: "apply_preset", preset: "off" }, info)}>关闭护眼效果</button>
          {settingsPending && settingsStatus === "valid" && <button type="button" disabled={busy}
            onClick={() => changeSettings(settings)}>保留并保存当前设置</button>}
        </div>
        <details className="visual-addon-advanced" data-testid="visual-addon-advanced">
          <summary>高级微调滑块（选填，普通用户无需调整）</summary>
          <fieldset disabled={(busy && !saving) || invalid}>
            <label>色调映射基础
              <select value={settings.tone_map} onChange={(event) => changeSettings({ ...settings, tone_map: Number(event.target.value) })}>
                {bases.map((base, index) => <option key={base} value={index}>{base}</option>)}
              </select>
            </label>
            {groups.map((group, index) => <details key={group}>
              <summary>{group} · {settings.groups[index] ? "已启用" : "已关闭"}</summary>
              <label className="visual-addon-check">
                <input type="checkbox" checked={settings.groups[index]} onChange={(event) => {
                  const flags = settings.groups.slice();
                  flags[index] = event.target.checked;
                  changeSettings({ ...settings, groups: flags });
                }} />
                <span>启用此组</span>
              </label>
              {index === 3 && <label>发光红色保护
                <select value={settings.emissive_red} onChange={(event) => changeSettings({ ...settings, emissive_red: Number(event.target.value) })}>
                  {["关闭", "强保护", "平衡保护", "只保护极亮红光"].map((mode, value) => <option key={mode} value={value}>{mode}</option>)}
                </select>
              </label>}
              {index === 5 && <label className="visual-addon-check">
                <input type="checkbox" checked={settings.perceptual_grain} onChange={(event) => changeSettings({ ...settings, perceptual_grain: event.target.checked })} />
                <span>感知胶片颗粒</span>
              </label>}
              {sliders.filter((slider) => slider.group === index).map(({ label, index: sliderIndex, min = 0, max = 1 }) => <label className="visual-addon-slider" key={label}>
                <span>{label}</span>
                <input type="range" data-slider-index={sliderIndex} min={min} max={max} step={sliderIndex === 18 ? "any" : "0.001"} value={settings.values[sliderIndex]} onChange={(event) => {
                  const values = settings.values.slice();
                  values[sliderIndex] = Number(event.target.value);
                  changeSettings({ ...settings, values });
                }} />
                <output>{settings.values[sliderIndex].toFixed(2)}</output>
              </label>)}
            </details>)}
          </fieldset>
        </details>
      </>}
    </section>

    <section>
      <h3>鸣谢与开源许可</h3>
      <div className="visual-addon-actions">
        <button type="button" onClick={() => void window.review.openLink("reshade")}>ReShade · BSD-3-Clause</button>
        <button type="button" onClick={() => void window.review.openLink("renodx")}>RenoDX · Carlos Lopez · MIT</button>
        <button type="button" onClick={() => void window.review.openLink("lilium")}>Lilium · EndlesslyFlowering · GPL-3.0</button>
        <button type="button" onClick={() => void window.review.openLink("ruaavictor")}>RUAAVICTOR · 原生 SDR 贡献</button>
      </div>
    </section>
  </div>;
}
