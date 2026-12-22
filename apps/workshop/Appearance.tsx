import React, {useLayoutEffect, useState} from "react";
import {localize} from "./presentation";

const choices = {
  accent: [["aizome", "蓝染黛青"], ["teal", "工坊青绿"], ["vermilion", "仁王朱砂"]],
  style: [["workshop", "现代工坊"], ["compact", "紧凑密排"], ["sharp", "和风硬朗"]],
} as const;

export type AppearanceKind = keyof typeof choices;

export const APPEARANCE_DEFAULTS: Record<AppearanceKind, string> = {
  accent: "vermilion",
  style: "workshop",
};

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
