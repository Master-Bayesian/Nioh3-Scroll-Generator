import React, { useLayoutEffect, useState, useRef } from "react";
import { localize, localizeFormat } from "./presentation";

const choices = {
  accent: [["aizome", "蓝染黛青"], ["teal", "工坊青绿"], ["vermilion", "仁王朱砂"]],
  style: [["workshop", "现代工坊"], ["compact", "紧凑密排"], ["sharp", "和风硬朗"]],
} as const;

export type AppearanceKind = keyof typeof choices;

export const APPEARANCE_DEFAULTS: Record<AppearanceKind, string> = {
  accent: "vermilion",
  style: "workshop",
};

export const FONT_SCALE_STORAGE_KEY = "nioh3-font-scale";
export const FONT_SCALE_MIN = 80;
export const FONT_SCALE_MAX = 150;
export const FONT_SCALE_STEP = 5;
export const FONT_SCALE_DEFAULT = 100;

export const AFFIX_RARITY_COLORS_STORAGE_KEY = "nioh3-native-affix-colors";
export const AFFIX_RARITY_COLORS_DEFAULT = true;

export function resolveAppearancePreference(kind: AppearanceKind, saved: string | null | undefined): string {
  const options = choices[kind];
  return options.find(([value]) => value === saved)?.[0] ?? APPEARANCE_DEFAULTS[kind];
}

export function readAppearancePreference(kind: AppearanceKind, storage?: Pick<Storage, "getItem"> | null): string {
  let saved: string | null = null;
  try {
    const store = storage === undefined ? localStorage : storage;
    saved = store?.getItem("nioh3-" + kind) ?? null;
  } catch { /* Session only. */ }
  return resolveAppearancePreference(kind, saved);
}

export function clampFontScale(value: number): number {
  if (!Number.isFinite(value)) return FONT_SCALE_DEFAULT;
  const clamped = Math.min(FONT_SCALE_MAX, Math.max(FONT_SCALE_MIN, value));
  return Math.round(clamped / FONT_SCALE_STEP) * FONT_SCALE_STEP;
}

export function resolveFontScale(raw: string | number | null | undefined): number {
  if (raw === null || raw === undefined || raw === "") return FONT_SCALE_DEFAULT;
  const parsed = typeof raw === "number" ? raw : Number(raw);
  return Number.isFinite(parsed) ? clampFontScale(parsed) : FONT_SCALE_DEFAULT;
}

export function readFontScale(storage?: Pick<Storage, "getItem"> | null): number {
  let saved: string | null = null;
  try {
    const store = storage === undefined ? localStorage : storage;
    saved = store?.getItem(FONT_SCALE_STORAGE_KEY) ?? null;
  } catch { /* Session only. */ }
  return resolveFontScale(saved);
}

export function applyFontScale(percent: number): number {
  const clamped = clampFontScale(percent);
  if (typeof document !== "undefined") {
    document.documentElement.style.setProperty("--ui-font-scale", String(clamped / 100));
    document.documentElement.dataset.fontScale = String(clamped);
  }
  return clamped;
}

export function resolveAffixRarityColors(raw: string | boolean | null | undefined): boolean {
  if (raw === true || raw === "on" || raw === "true" || raw === "1") return true;
  if (raw === false || raw === "off" || raw === "false" || raw === "0") return false;
  return AFFIX_RARITY_COLORS_DEFAULT;
}

export function readAffixRarityColors(storage?: Pick<Storage, "getItem"> | null): boolean {
  let saved: string | null = null;
  try {
    const store = storage === undefined ? localStorage : storage;
    saved = store?.getItem(AFFIX_RARITY_COLORS_STORAGE_KEY) ?? null;
  } catch { /* Session only. */ }
  return resolveAffixRarityColors(saved);
}

export function applyAffixRarityColors(enabled: boolean): boolean {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.affixRarityColors = enabled ? "on" : "off";
  }
  return enabled;
}

export function useAppearance(kind: AppearanceKind) {
  const key = "nioh3-" + kind;
  const options = choices[kind];
  const [selected, select] = useState<string>(() => readAppearancePreference(kind));
  useLayoutEffect(() => {
    document.documentElement.dataset[kind] = selected;
    try { localStorage.setItem(key, selected); } catch { /* Session only. */ }
  }, [key, kind, selected]);
  const label = localize(kind === "accent" ? "重点色" : "界面风格");
  return <div className="theme-choice appearance-choice" role="group" aria-label={label}>
    <span>{label}</span>
    {options.map(([value, name]) => <button key={value} data-choice={value}
      className={selected === value ? "active" : ""} aria-pressed={selected === value}
      onClick={() => select(value)}>{localize(name)}</button>)}
  </div>;
}

export function useFontScaleControl() {
  const [scale, setScale] = useState<number>(() => readFontScale());
  const frame = useRef<number | null>(null);
  const pending = useRef(scale);
  const dragging = useRef(false);
  const persist = () => {
    try { localStorage.setItem(FONT_SCALE_STORAGE_KEY, String(pending.current)); } catch { /* Session only. */ }
  };
  const settle = () => { dragging.current = false; persist(); };
  function changeScale(next: number) {
    pending.current = clampFontScale(next);
    if (!dragging.current) persist();
    if (frame.current !== null) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = null;
      setScale(applyFontScale(pending.current));
    });
  }
  useLayoutEffect(() => {
    applyFontScale(pending.current);
    return () => { if (frame.current !== null) cancelAnimationFrame(frame.current); settle(); };
  }, []);
  const label = localize("全局文字大小");
  return <div className="font-scale-setting" role="group" aria-label={label}>
    <div className="font-scale-header">
      <span>{label}</span>
      <output className="font-scale-value" data-testid="font-scale-value">{scale}%</output>
    </div>
    <div className="font-scale-controls">
      <input
        type="range"
        min={FONT_SCALE_MIN}
        max={FONT_SCALE_MAX}
        step={FONT_SCALE_STEP}
        value={scale}
        aria-label={label}
        aria-valuetext={localizeFormat("{percent}%", { percent: scale })}
        data-testid="font-scale-slider"
        onPointerDown={() => { dragging.current = true; }}
        onPointerUp={settle} onPointerCancel={settle} onBlur={settle} onLostPointerCapture={settle}
        onChange={(event) => changeScale(Number(event.target.value))}
      />
      <button
        type="button"
        className="font-scale-reset"
        data-testid="font-scale-reset"
        disabled={scale === FONT_SCALE_DEFAULT}
        onClick={() => changeScale(FONT_SCALE_DEFAULT)}
      >
        {localize("恢复默认")}
      </button>
    </div>
  </div>;
}

export function useAffixRarityColors(): [boolean, (enabled: boolean) => void] {
  const [enabled, setEnabled] = useState<boolean>(() => readAffixRarityColors());
  useLayoutEffect(() => {
    applyAffixRarityColors(enabled);
    try { localStorage.setItem(AFFIX_RARITY_COLORS_STORAGE_KEY, enabled ? "on" : "off"); } catch { /* Session only. */ }
  }, [enabled]);
  return [enabled, setEnabled];
}
