import { useSyncExternalStore } from "react";
import resources from "./ui-locales.json";
import newItemNames from "./item-names-v311.json";
import { archiveCopy, isInterfaceText, parseScrollCompletionError } from "./public-errors";
import { fillTemplateSlots, plainGameText as plainText, withoutTemplateArguments } from "./game-text";
export type UiLocale = "zh-CN" | "en-US" | "ja-JP";
function readStoredLocale(): UiLocale {
  try {
    if (typeof localStorage !== "undefined") {
      const saved = localStorage.getItem("nioh3-ui-locale") || "";
      if (["en-US", "ja-JP"].includes(saved)) return saved as UiLocale;
    }
  } catch {
    // Fall back to the default locale when storage access is blocked.
  }
  return "zh-CN";
}
let locale: UiLocale = readStoredLocale();
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};
export function loadoutDate(seconds: string) {
  const date = new Date(Number(seconds) * 1000);
  return Number(seconds) > 0 && Number.isFinite(date.getTime())
    ? new Intl.DateTimeFormat(locale, { dateStyle:"medium" }).format(date) : localize("日期未知");
}

export const currentLocale = () => locale;
/** Separator between names listed in one line: English does not use the ideographic comma. */
export const listSeparator = () => locale === "en-US" ? ", " : "、";
export function localizeFormat(
  message: string,
  values: Record<string, string | number>,
): string {
  const template = locale === "zh-CN" ? message :
    (resources.ui as Record<string, string[]>)[message]?.[locale === "en-US" ? 0 : 1] ?? message;
  return template.replace(/\{(\w+)\}/g, (placeholder, key: string) => {
    const value = values[key];
    return typeof value === "number" ? new Intl.NumberFormat(locale, {useGrouping: false}).format(value) : value ?? placeholder;
  });
}
export const useUiLocale = () => useSyncExternalStore(subscribe, currentLocale);
export function setUiLocale(value: UiLocale) {
  locale = value;
  try {
    localStorage.setItem("nioh3-ui-locale", value);
  } catch {
    // Keep the in-memory locale when storage writes are blocked.
  }
  if (typeof document !== "undefined") document.documentElement.lang = value;
  listeners.forEach((fn) => fn());
}
// Generic names for a template's unfilled buff/ailment argument, per locale.
const slotWord = (word: "增益效果" | "异常状态") =>
  locale === "zh-CN"
    ? word
    : (resources.ui as Record<string, string[]>)[word]?.[locale === "en-US" ? 0 : 1] ?? word;
const plainGameText = (text: string) =>
  fillTemplateSlots(plainText(text), slotWord("增益效果"), slotWord("异常状态"));
const maps = new Map<string, Record<string, string>>(),
  patterns = new Map<string, RegExp>();
/**
 * A whole game name in the current locale, or null when the locale has no
 * exact entry. Names must not be translated piecewise: a substring such as
 * 忍者 or 无 inside an item name is not the interface word.
 */
export function localizeName(text: string): string | null {
  if (locale === "zh-CN" || !text) return text;
  prepareTranslations(locale);
  const names = maps.get(locale);
  const exact = text.trim();
  const normalized = text.replace(/\s+/g, " ").trim();
  if (!names) return null;
  return Object.hasOwn(names, exact) ? names[exact] : Object.hasOwn(names, normalized) ? names[normalized] : null;
}
export function localizeTerrainGroup(name: string): string {
  if (locale === "zh-CN") return name;
  // Terrain labels use game text even when the same Chinese word is also UI terminology.
  const gameNames: Record<string, string> = resources.game[locale];
  return name.split(" + ").map(part => gameNames[part] ?? localize(part)).join(" + ");
}
function prepareTranslations(locale: Exclude<UiLocale, "zh-CN">) {
  if (!maps.has(locale)) {
    const entries = {
      ...Object.fromEntries(
        Object.values(newItemNames.items).map(([zh, en, ja]) => [zh, locale === "en-US" ? en : ja]),
      ),
      ...resources.game[locale],
      ...Object.fromEntries(
        Object.entries(resources.ui).map(([key, values]) => [
          key,
          values[locale === "en-US" ? 0 : 1],
        ]),
      ),
    };
    maps.set(locale, entries);
    patterns.set(
      locale,
      new RegExp(
        Object.keys(entries)
          // Attribute and polarity glyphs translate only as whole labels.
          .filter(key => !/^[体心刚武技智咒阳阴]$/.test(key))
          .sort((a, b) => b.length - a.length)
          .map((s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
          .join("|"),
        "g",
      ),
    );
  }
}

/** Whole filesystem values bypass whitespace, native template and substring substitutions. */
export function isFileLiteral(text: string): boolean {
  return /^(?:[a-z]:[\\/]|\\\\|\/|\.\.?[\\/])[^\r\n]+$/i.test(text) ||
    /^[^<>:"/\\|?*\r\n]+\.(?:addon(?:32|64)?|dll|exe|ini|json|bin|zip|log|txt|xml|bak|cfg)$/i.test(text);
}

/** Plain presentation never guesses an RPC failure from UI or game text. */
export function localize(text: string): string {
  if (!text) return text;
  const key = Object.hasOwn(resources.ui, text);
  if (!key && isFileLiteral(text)) return text;
  const archive = !key && text.includes("archive 03") && archiveCopy(text);
  if (archive) return localizeFormat(archive.template, { member: archive.member });
  if (!key && isInterfaceText(text)) return text;
  // Retain the old direct prediction API, scoped to complete slot sentences.
  if (/^(?:slot \d+: |empty scroll$|第 \d+ 槽位|这张绘卷没有有效词条)/i.test(text)) {
    const scrollErr = parseScrollCompletionError(text);
    if (scrollErr) return localizeFormat(scrollErr.template, scrollErr.values);
  }
  if (locale !== "zh-CN" && key) return localizeFormat(text, {});
  text = text.replace(/\s+/g, " ");
  if (locale === "zh-CN") return plainGameText(text);
  prepareTranslations(locale);
  const entries = maps.get(locale)!;
  // A whole game name, its arguments filled as the Chinese UI shows it
  // ("缝影的持有上限"), has the game's own name in this locale.
  const filled = fillTemplateSlots(plainText(text), "增益效果", "异常状态").trim();
  if (Object.hasOwn(entries, filled)) return plainGameText(text.replace(text.trim(), entries[filled]));
  // Otherwise resolved arguments are Chinese game names; drop them for the
  // generic wording.
  text = withoutTemplateArguments(text);
  if (Object.hasOwn(entries, text.trim()))
    return plainGameText(text.replace(text.trim(), entries[text.trim()]));
  const translated = text.replace(
    patterns.get(locale)!,
    (part) => entries[part],
  );
  return plainGameText(locale === "en-US"
    ? translated.replace(/(?<=[A-Za-z0-9])（/g, " (").replaceAll("（", "(").replaceAll("）", ")").replaceAll("、", ", ")
    : translated);
}
