import React, { useEffect, useRef, useState } from "react";
import type {
  HdrState, VisualAddonInspection, VisualAddonRequest, VisualAddonSettings,
} from "../desktop/src/review-api";
import { errorText, publicError } from "./public-errors";
import { useUiLocale } from "./presentation";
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

type PanelOperation = "inspect" | "quick_install" | "manual_install" | "uninstall" | "recover" | "preset";

type PanelPhase =
  | { kind: "loading" }
  | { kind: "idle" }
  | { kind: "busy"; operation: PanelOperation }
  | { kind: "failed"; code: string; message: string; suggestManualFallback: boolean };

const MANUAL_FALLBACK_CODES = new Set([
  "VISUAL_NETWORK_FAILED",
  "VISUAL_RESHADE_DOWNLOAD_UNAVAILABLE",
  "VISUAL_RESHADE_ARCHIVE_INVALID",
  "VISUAL_ADDON_RELEASE_UNAVAILABLE",
  "VISUAL_HASH_MISMATCH",
  "VISUAL_RESHADE_STANDARD_UNSUPPORTED",
]);

function classifyFailure(failure: unknown): { code: string; message: string; suggestManualFallback: boolean } {
  const raw = errorText(failure);
  const code = raw.match(/\b(?:VISUAL_[A-Z_]+|GAME_RUNNING_CLOSE_REQUIRED)\b/)?.[0] ?? "";
  return {
    code,
    message: publicError(raw),
    suggestManualFallback: MANUAL_FALLBACK_CODES.has(code),
  };
}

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
  const [info, setInfo] = useState<VisualAddonInspection | null>(null);
  const [settings, setSettings] = useState<VisualAddonSettings | null>(null);
  const [phase, setPhase] = useState<PanelPhase>({ kind: "loading" });
  const [saving, setSaving] = useState(false);
  const [consent, setConsent] = useState<Record<string, string>>({});
  const [unknown, setUnknown] = useState<string>();
  const [unknownAddon, setUnknownAddon] = useState<string>();
  const [manualOpen, setManualOpen] = useState(false);
  const [download, setDownload] = useState(false);
  const [url, setUrl] = useState("");
  const [sha256, setSha256] = useState("");
  const queued = useRef<VisualAddonSettings | null>(null);
  const writing = useRef(false);
  const mounted = useRef(false);
  const acting = useRef(false);
  const statusRevision = useRef(0);
  const request = window.review.visualAddon;

  async function action(operation: PanelOperation, params: VisualAddonRequest) {
    acting.current = true;
    statusRevision.current++;
    setPhase({ kind: "busy", operation });
    try {
      const result = await request(params);
      if (mounted.current) {
        if (result) {
          setInfo((previous) => ({ ...previous, ...result }));
          if (result.settings) setSettings(result.settings);
          setConsent({});
          setUnknown(undefined);
          setUnknownAddon(undefined);
        }
        setPhase({ kind: "idle" });
      }
    } catch (failure) {
      if (mounted.current) {
        const classified = classifyFailure(failure);
        if (classified.suggestManualFallback) setManualOpen(true);
        setPhase({ kind: "failed", ...classified });
      }
    } finally {
      acting.current = false;
    }
  }

  async function selectGameExecutable() {
    acting.current = true;
    statusRevision.current++;
    setPhase({ kind: "busy", operation: "inspect" });
    try {
      await window.review.gameInstallation("select");
      const result = await request({ action: "inspect" });
      if (mounted.current) {
        if (result) {
          setInfo((previous) => ({ ...previous, ...result }));
          if (result.settings) setSettings(result.settings);
          setConsent({});
          setUnknown(undefined);
          setUnknownAddon(undefined);
        }
        setPhase({ kind: "idle" });
      }
    } catch (failure) {
      if (mounted.current) {
        const classified = classifyFailure(failure);
        if (classified.suggestManualFallback) setManualOpen(true);
        setPhase({ kind: "failed", ...classified });
      }
    } finally {
      acting.current = false;
    }
  }

  useEffect(() => {
    mounted.current = true;
    void action("inspect", { action: "inspect" });
    return () => { mounted.current = false; };
    // The native bridge is stable for the lifetime of this panel.
  }, []);

  useEffect(() => {
    if (!info?.game_dir) return;
    let disposed = false;
    let pending = false;
    const timer = window.setInterval(() => {
      if (pending || writing.current || acting.current) return;
      pending = true;
      const revision = statusRevision.current;
      const isCurrent = () => !disposed && revision === statusRevision.current;
      void request({ action: "live_status" }).then((status) => {
        if (isCurrent() && status) setInfo((previous) => previous && {
          ...previous, game_running: status.game_running, live_sync: status.live_sync,
        });
      }).catch(() => {
        if (isCurrent()) setInfo((previous) => previous?.live_sync === "acknowledged"
          ? { ...previous, live_sync: "pending" }
          : previous);
      }).finally(() => { pending = false; });
    }, 700);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [request, info?.game_dir]);

  async function save(next: VisualAddonSettings) {
    setSettings(next);
    if (phase.kind === "failed") setPhase({ kind: "idle" });
    queued.current = next;
    if (writing.current) return;
    writing.current = true;
    statusRevision.current++;
    setSaving(true);
    try {
      while (queued.current) {
        const latest = queued.current;
        queued.current = null;
        try {
          const result = await request({ action: "save_settings", settings: latest });
          if (mounted.current && result) setInfo((previous) => previous && {
            ...previous, settings_invalid: false, game_running: result.game_running ?? previous.game_running,
            live_sync: result.live_sync,
          });
        } catch (failure) {
          if (mounted.current) {
            const classified = classifyFailure(failure);
            setPhase({ kind: "failed", ...classified });
          }
        }
      }
    } finally {
      writing.current = false;
      if (mounted.current) setSaving(false);
    }
  }

  const busy = phase.kind === "loading" || phase.kind === "busy";
  const others = info?.other_addons ?? [];
  const allConsented = others.every((other) => consent[other.name] === other.sha256);
  const dxgiStatus = info?.dxgi?.status;
  const requiresReshade = dxgiStatus !== "ReshadeAddon";
  const reshadeNeedsUpgrade = dxgiStatus === "ReshadeStandard" || dxgiStatus === "ReshadeUnknownFlavor";
  const reshadeVersion =
    info?.dxgi && "version" in info.dxgi ? info.dxgi.version ?? undefined : undefined;
  const needsAddon = info?.addon?.status === "Missing";
  const installedAddonSha = info?.addon?.status === "Installed" ? info.addon.sha256 : undefined;
  const addonInstalled = installedAddonSha !== undefined;
  const addonOutdated =
    installedAddonSha !== undefined &&
    !!info?.manifests?.renodx.sha256 &&
    installedAddonSha.toLowerCase() !== info.manifests.renodx.sha256.toLowerCase();
  const addonHash = info?.addon?.status === "Unrecognized" ? info.addon.sha256 : undefined;
  const dxgiHash = info?.dxgi?.status === "UnknownNonReshade" ? info.dxgi.sha256 : undefined;
  const hasRealConflicts = !!(dxgiHash || addonHash || others.length > 0);
  const fileDisabled = busy || saving || !info?.game_dir || info.game_running || info.pending_recovery;
  const consentsSatisfied =
    allConsented && (!dxgiHash || unknown === dxgiHash) && (!addonHash || unknownAddon === addonHash);
  const canManualInstall = !fileDisabled && consentsSatisfied;
  const isFullyReady = !requiresReshade && addonInstalled && !addonOutdated && others.length === 0;
  const canQuickInstall = !fileDisabled && consentsSatisfied && !isFullyReady;
  const canTune = !!info?.game_dir && !!settings;

  const primaryCtaLabel = isFullyReady
    ? "护眼模式已启用"
    : addonOutdated && !requiresReshade && !hasRealConflicts
      ? "更新护眼模式组件"
      : reshadeNeedsUpgrade || hasRealConflicts
        ? "一键修复并启用护眼模式"
        : "一键启用护眼模式";

  const hdrAnyEnabled = info?.hdr?.windows === "enabled" || info?.hdr?.game === "enabled";
  const hdrBothDisabled = info?.hdr?.windows === "disabled" && info?.hdr?.game === "disabled";

  function consentedOthers() {
    return others.filter((file) => consent[file.name] === file.sha256);
  }

  function quickInstall() {
    void action("quick_install", {
      action: "quick_install",
      confirm_replace_unknown_dxgi: unknown,
      confirm_replace_unknown_addon: unknownAddon,
      move_other_addons: consentedOthers(),
    });
  }

  function manualInstall(importAddon: boolean) {
    void action("manual_install", {
      action: needsAddon ? "install" : "update",
      import_reshade: requiresReshade,
      import_addon: importAddon,
      download: importAddon ? undefined : { url: url.trim(), sha256: sha256.trim() },
      confirm_replace_unknown_dxgi: unknown,
      confirm_replace_unknown_addon: unknownAddon,
      move_other_addons: consentedOthers(),
    });
  }

  return <div className="visual-addon" data-panel-phase={phase.kind}>
    <section>
      <h3>一键启用与状态</h3>
      <div
        className={`visual-addon-banner ${hdrAnyEnabled ? "is-warn" : hdrBothDisabled ? "is-ok" : "is-info"}`}
        data-testid="visual-addon-hdr-banner"
      >
        {hdrAnyEnabled
          ? "检测到 HDR 已开启：护眼模式为原生 SDR 方案，启动游戏前请关闭 Windows HDR 与游戏内 HDR。"
          : hdrBothDisabled
            ? "HDR 检测正常：Windows HDR 与游戏内 HDR 均已关闭。"
            : "请确认 Windows HDR 与游戏内 HDR 已关闭（部分设置未能自动读取）。"}
      </div>

      {!info ? null : info.game_dir ? (
        <code className="visual-addon-path">{info.game_dir}</code>
      ) : (
        <div className="visual-addon-missing-dir">
          <p>找不到游戏目录，请在设置中选择游戏程序。</p>
          <button
            type="button"
            disabled={busy || saving}
            onClick={() => void selectGameExecutable()}
            data-action="select-game-exe"
          >
            选择游戏程序
          </button>
        </div>
      )}

      {info && (info.game_dir || info.hdr) && (
        <dl className="visual-addon-status">
          {info.game_dir && <>
            <dt>ReShade</dt>
            <dd>
              {dxgiStatus === "ReshadeAddon" ? (
                <span className="visual-addon-ok-text">已安装（完整插件版）</span>
              ) : dxgiStatus === "ReshadeStandard" ? (
                <span className="visual-addon-warn-text">检测到标准版 ReShade（不支持插件），启用时将自动备份并升级为完整插件版</span>
              ) : dxgiStatus === "ReshadeUnknownFlavor" ? (
                <span className="visual-addon-warn-text">检测到未知版本 ReShade，启用时将自动备份并升级为完整插件版</span>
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
            <dd className={hdrStateTone(info.hdr.windows)}>{hdrStateLabel(info.hdr.windows)}</dd>
            <dt>游戏内 HDR</dt>
            <dd className={hdrStateTone(info.hdr.game)}>{hdrStateLabel(info.hdr.game)}</dd>
          </>}
        </dl>
      )}

      {info?.game_running && <p className="visual-addon-warn-text">安装、更新或还原前，请关闭游戏。</p>}

      {info?.game_dir && hasRealConflicts && (
        <div className="visual-addon-conflicts" data-testid="visual-addon-conflicts">
          {dxgiHash && <label className="visual-addon-check">
            <input
              type="checkbox"
              checked={unknown === dxgiHash}
              onChange={(event) => setUnknown(event.target.checked ? dxgiHash : undefined)}
            />
            <span>备份并替换现有的非 ReShade dxgi.dll <code title={dxgiHash}>{dxgiHash.slice(0, 12)}</code></span>
          </label>}
          {addonHash && <label className="visual-addon-check">
            <input
              type="checkbox"
              checked={unknownAddon === addonHash}
              onChange={(event) => setUnknownAddon(event.target.checked ? addonHash : undefined)}
            />
            <span>备份并替换无法识别的 RenoDX 文件 <code title={addonHash}>{addonHash.slice(0, 12)}</code></span>
          </label>}
          {others.map((file) => <label className="visual-addon-check" key={file.name}>
            <input
              type="checkbox"
              checked={consent[file.name] === file.sha256}
              onChange={(event) => setConsent({ ...consent, [file.name]: event.target.checked ? file.sha256 : "" })}
            />
            <span>备份并移走 <code title={file.sha256}>{file.name}</code></span>
          </label>)}
        </div>
      )}

      {info?.active_backup && <p className="visual-addon-muted">当前备份 <code>{info.active_backup}</code></p>}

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
          onClick={() => void action("uninstall", { action: "uninstall" })}
          data-action="uninstall"
        >
          还原并卸载
        </button>
        <button
          type="button"
          disabled={busy || saving}
          onClick={() => void action("inspect", { action: "inspect" })}
          data-action="inspect"
        >
          重新检测
        </button>
        {info?.pending_recovery && (
          <button
            type="button"
            disabled={busy || saving || info.game_running}
            onClick={() => void action("recover", { action: "recover" })}
            data-action="recover"
          >
            恢复未完成的安装
          </button>
        )}
      </div>

      {phase.kind === "busy" && phase.operation === "quick_install" && (
        <p className="visual-addon-busy" role="status" aria-busy="true">
          正在下载并校验官方组件（仅核心插件，不含特效包）…
        </p>
      )}

      <p className="visual-addon-caption">
        自动从官方来源下载 ReShade 完整插件版（仅提取核心 DLL，不安装任何特效包）与本项目 RenoDX SDR 插件，校验 SHA-256 并应用预设 1。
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
            <li>3. 或直接使用下方按钮导入本地 ReShade64.dll 与 renodx-nioh3-sdr.addon64，完成后点击「重新检测」。</li>
          </ol>
          <div className="visual-addon-actions">
            <button type="button" onClick={() => void window.review.openLink("reshade")}>ReShade 官网 · BSD-3-Clause</button>
            <button type="button" disabled={!canManualInstall} onClick={() => manualInstall(true)}>导入本地 ReShade 与插件</button>
            {addonInstalled && (
              <button
                type="button"
                disabled={!canManualInstall}
                onClick={() => void action("manual_install", {
                  action: "update",
                  import_reshade: true,
                  import_addon: false,
                  confirm_replace_unknown_dxgi: unknown,
                  move_other_addons: consentedOthers(),
                })}
              >
                仅导入 ReShade DLL
              </button>
            )}
            <button
              type="button"
              disabled={!canManualInstall}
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
              disabled={!canManualInstall || !url.trim() || !/^[0-9a-f]{64}$/i.test(sha256.trim())}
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
      <p role="status">{saving ? "正在保存护眼设置…"
        : info?.live_sync === "acknowledged" ? "游戏已接收最新设置"
        : !info?.game_running ? "设置将于游戏启动时载入"
        : info.live_sync === "saved_only" ? "设置已保存，实时同步失败。"
        : info.live_sync === "pending" ? "正在等待游戏确认最新设置…"
        : "游戏运行中，调整滑块后检测实时同步"}</p>
      {info?.settings_invalid && <p className="visual-addon-error" role="alert">护眼设置文件无效，请重置为预设 1。</p>}
      {canTune && settings && <>
        <div className="visual-addon-actions">
          <button type="button" disabled={busy || saving} onClick={() => void action("preset", { action: "apply_preset", preset: "one" })}>重置为预设 1</button>
          <button type="button" disabled={busy || saving || info.settings_invalid} onClick={() => void action("preset", { action: "apply_preset", preset: "off" })}>关闭护眼效果</button>
        </div>
        <fieldset disabled={busy || info.settings_invalid}>
          <label>色调映射基础
            <select value={settings.tone_map} onChange={(event) => void save({ ...settings, tone_map: Number(event.target.value) })}>
              {bases.map((base, index) => <option key={base} value={index}>{base}</option>)}
            </select>
          </label>
          {groups.map((group, index) => <details key={group}>
            <summary>{group} · {settings.groups[index] ? "已启用" : "已关闭"}</summary>
            <label className="visual-addon-check">
              <input type="checkbox" checked={settings.groups[index]} onChange={(event) => {
                const flags = settings.groups.slice();
                flags[index] = event.target.checked;
                void save({ ...settings, groups: flags });
              }} />
              <span>启用此组</span>
            </label>
            {index === 3 && <label>发光红色保护
              <select value={settings.emissive_red} onChange={(event) => void save({ ...settings, emissive_red: Number(event.target.value) })}>
                {["关闭", "强保护", "平衡保护", "只保护极亮红光"].map((mode, value) => <option key={mode} value={value}>{mode}</option>)}
              </select>
            </label>}
            {index === 5 && <label className="visual-addon-check">
              <input type="checkbox" checked={settings.perceptual_grain} onChange={(event) => void save({ ...settings, perceptual_grain: event.target.checked })} />
              <span>感知胶片颗粒</span>
            </label>}
            {sliders.filter((slider) => slider.group === index).map(({ label, index: sliderIndex, min = 0, max = 1 }) => <label className="visual-addon-slider" key={label}>
              <span>{label}</span>
              <input type="range" min={min} max={max} step="0.001" value={settings.values[sliderIndex]} onChange={(event) => {
                const values = settings.values.slice();
                values[sliderIndex] = Number(event.target.value);
                void save({ ...settings, values });
              }} />
              <output>{settings.values[sliderIndex].toFixed(2)}</output>
            </label>)}
          </details>)}
        </fieldset>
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
