import React, { useEffect, useRef, useState } from "react";
import type {
  VisualAddonInspection, VisualAddonRequest, VisualAddonSettings,
} from "../desktop/src/review-api";
import { errorText } from "./public-errors";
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

export function VisualAddonPanel() {
  useUiLocale();
  const [info, setInfo] = useState<VisualAddonInspection | null>(null);
  const [settings, setSettings] = useState<VisualAddonSettings | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const [consent, setConsent] = useState<Record<string, string>>({});
  const [unknown, setUnknown] = useState<string>();
  const [unknownAddon, setUnknownAddon] = useState<string>();
  const [download, setDownload] = useState(false);
  const [url, setUrl] = useState("");
  const [sha256, setSha256] = useState("");
  const queued = useRef<VisualAddonSettings | null>(null);
  const writing = useRef(false);
  const mounted = useRef(false);
  const acting = useRef(false);
  const statusRevision = useRef(0);
  const request = window.review.visualAddon;

  async function action(params: VisualAddonRequest) {
    acting.current = true;
    statusRevision.current++;
    setBusy(true);
    setError("");
    try {
      const result = await request(params);
      if (result) {
        setInfo((previous) => ({ ...previous, ...result }));
        if (result.settings) setSettings(result.settings);
        setConsent({});
        setUnknown(undefined);
        setUnknownAddon(undefined);
      }
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      acting.current = false;
      setBusy(false);
    }
  }

  useEffect(() => {
    mounted.current = true;
    void action({ action: "inspect" });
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
    setError("");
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
          if (mounted.current) setError(errorText(failure));
        }
      }
    } finally {
      writing.current = false;
      if (mounted.current) setSaving(false);
    }
  }

  const others = info?.other_addons ?? [];
  const allConsented = others.every((other) => consent[other.name] === other.sha256);
  const requiresReshade = info?.dxgi?.status !== "Reshade";
  const needsAddon = info?.addon?.status === "Missing";
  const addonHash = info?.addon?.status === "Unrecognized" ? info.addon.sha256 : undefined;
  const dxgiHash = info?.dxgi?.status === "UnknownNonReshade" ? info.dxgi.sha256 : undefined;
  const fileDisabled = busy || saving || !info?.game_dir || info.game_running || info.pending_recovery;
  const canInstall = !fileDisabled && allConsented && (!dxgiHash || unknown === dxgiHash)
    && (!addonHash || unknownAddon === addonHash);
  const canTune = !!info?.game_dir && !!settings;
  function install(importAddon: boolean) {
    void action({
      action: needsAddon ? "install" : "update",
      import_reshade: requiresReshade,
      import_addon: importAddon,
      download: importAddon ? undefined : { url: url.trim(), sha256: sha256.trim() },
      confirm_replace_unknown_dxgi: unknown,
      confirm_replace_unknown_addon: unknownAddon,
      move_other_addons: others.filter((file) => consent[file.name] === file.sha256),
    });
  }

  return <div className="visual-addon">
    <section>
      <h3>安装与状态</h3>
      <p className="visual-addon-warning">请关闭 Windows HDR 和游戏内 HDR。</p>
      <div className="visual-addon-actions">
        <button onClick={() => void window.review.openLink("reshade")}>ReShade 官网 · BSD-3-Clause</button>
      </div>
      {!info ? null : info.game_dir ? <code className="visual-addon-path">{info.game_dir}</code> : <p>找不到游戏目录，请在设置中选择游戏程序。</p>}
      {info?.game_dir && <>
        <dl>
          <dt>ReShade</dt><dd>{info.dxgi?.status === "Reshade" ? "已安装" : info.dxgi?.status === "Missing" ? "未安装" : "检测到其他 DXGI 插件"}</dd>
          <dt>RenoDX SDR</dt><dd>{info.addon?.status === "Installed" ? "已安装" : addonHash ? "检测到无法识别的插件" : "未安装"}</dd>
        </dl>
        {info.game_running && <p>安装、更新或还原前，请关闭游戏。</p>}
        {dxgiHash && <label className="visual-addon-check">
          <input type="checkbox" checked={unknown === dxgiHash} onChange={(event) => setUnknown(event.target.checked ? dxgiHash : undefined)} />
          <span>备份并替换现有的非 ReShade dxgi.dll <code title={dxgiHash}>{dxgiHash.slice(0, 12)}</code></span>
        </label>}
        {addonHash && <label className="visual-addon-check">
          <input type="checkbox" checked={unknownAddon === addonHash} onChange={(event) => setUnknownAddon(event.target.checked ? addonHash : undefined)} />
          <span>备份并替换无法识别的 RenoDX 文件 <code title={addonHash}>{addonHash.slice(0, 12)}</code></span>
        </label>}
        {others.map((file) => <label className="visual-addon-check" key={file.name}>
          <input type="checkbox" checked={consent[file.name] === file.sha256} onChange={(event) => setConsent({ ...consent, [file.name]: event.target.checked ? file.sha256 : "" })} />
          <span>备份并移走 <code title={file.sha256}>{file.name}</code></span>
        </label>)}
        {info.active_backup && <p>当前备份 <code>{info.active_backup}</code></p>}
      </>}
      <div className="visual-addon-actions">
        <button disabled={busy || saving} onClick={() => void action({ action: "inspect" })}>重新检测</button>
        <button disabled={!canInstall} onClick={() => install(true)}>{needsAddon ? "导入并安装" : "导入并更新"}</button>
        {info?.addon?.status === "Installed" && <button disabled={!canInstall} onClick={() => void action({
          action: "update", import_reshade: true, import_addon: false,
          confirm_replace_unknown_dxgi: unknown,
          move_other_addons: others.filter((file) => consent[file.name] === file.sha256),
        })}>导入 ReShade DLL</button>}
        <button disabled={!canInstall} aria-expanded={download} onClick={() => setDownload(!download)}>验证下载</button>
        <button disabled={fileDisabled || !info?.active_backup} onClick={() => void action({ action: "uninstall" })}>还原并卸载</button>
        {info?.pending_recovery && <button disabled={busy || saving || info.game_running} onClick={() => void action({ action: "recover" })}>恢复未完成的安装</button>}
      </div>
      {download && <div className="visual-addon-download">
        <label>发布资产链接<input type="url" value={url} onChange={(event) => setUrl(event.target.value)} /></label>
        <label>发布资产 SHA-256<input value={sha256} onChange={(event) => setSha256(event.target.value)} /></label>
        <button disabled={!canInstall || !url.trim() || !/^[0-9a-f]{64}$/i.test(sha256.trim())} onClick={() => install(false)}>下载并安装</button>
      </div>}
    </section>
    <section>
      <h3>预设与滑块</h3>
      <p role="status">{saving ? "正在保存护眼设置…"
        : info?.live_sync === "acknowledged" ? "游戏已接收最新设置"
        : !info?.game_running ? "设置将于游戏启动时载入"
        : info.live_sync === "saved_only" ? "设置已保存，实时同步失败。"
        : info.live_sync === "pending" ? "正在等待游戏确认最新设置…"
        : "游戏运行中，调整滑块后检测实时同步"}</p>
      {info?.settings_invalid && <p role="alert">护眼设置文件无效，请重置为预设 1。</p>}
      {canTune && settings && <>
        <div className="visual-addon-actions">
          <button disabled={busy || saving} onClick={() => void action({ action: "apply_preset", preset: "one" })}>重置为预设 1</button>
          <button disabled={busy || saving || info.settings_invalid} onClick={() => void action({ action: "apply_preset", preset: "off" })}>关闭护眼效果</button>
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
            {sliders.filter((slider) => slider.group === index).map(({ label, index, min = 0, max = 1 }) => <label className="visual-addon-slider" key={label}>
              <span>{label}</span>
              <input type="range" min={min} max={max} step="0.001" value={settings.values[index]} onChange={(event) => {
                const values = settings.values.slice();
                values[index] = Number(event.target.value);
                void save({ ...settings, values });
              }} />
              <output>{settings.values[index].toFixed(2)}</output>
            </label>)}
          </details>)}
        </fieldset>
      </>}
    </section>
    {error && <p className="visual-addon-warning" role="alert">{error}</p>}
    <section>
      <h3>鸣谢与开源许可</h3>
      <div className="visual-addon-actions">
        <button onClick={() => void window.review.openLink("reshade")}>ReShade · BSD-3-Clause</button>
        <button onClick={() => void window.review.openLink("renodx")}>RenoDX · Carlos Lopez · MIT</button>
        <button onClick={() => void window.review.openLink("lilium")}>Lilium · EndlesslyFlowering · GPL-3.0</button>
        <button onClick={() => void window.review.openLink("ruaavictor")}>RUAAVICTOR</button>
      </div>
    </section>
  </div>;
}
