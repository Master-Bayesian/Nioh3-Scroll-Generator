/**
 * Dark mode is temporarily disabled while the light-mode UI stabilizes.
 * Force `data-theme="light"` on startup and ignore any stale `"dark"` or
 * `"system"` value stored in `localStorage` or the OS color scheme.
 * `dark-theme.mjs` and the `[data-theme="dark"]` stylesheet rules remain
 * dormant so Dark Mode can be re-enabled later without rebuilding them.
 */
export type Theme = "light";
const STORAGE = "nioh3-theme";

export function applyLightThemeOnly(): Theme {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = "light";
    try {
      const savedScale = localStorage.getItem("nioh3-font-scale");
      const parsed = savedScale ? Number(savedScale) : 100;
      const clamped = Number.isFinite(parsed)
        ? Math.round(Math.min(150, Math.max(80, parsed)) / 5) * 5
        : 100;
      document.documentElement.style?.setProperty("--ui-font-scale", String(clamped / 100));
      document.documentElement.dataset.fontScale = String(clamped);
    } catch {
      document.documentElement.style?.setProperty("--ui-font-scale", "1");
      document.documentElement.dataset.fontScale = "100";
    }
    try {
      const savedColors = localStorage.getItem("nioh3-native-affix-colors");
      document.documentElement.dataset.affixRarityColors = savedColors === "off" || savedColors === "false" ? "off" : "on";
    } catch {
      document.documentElement.dataset.affixRarityColors = "on";
    }
  }
  return "light";
}

/** Resolve the effective theme, ignoring stale `"dark"` / `"system"` entries. */
export function resolveActiveTheme(_storedValue?: string | null): Theme {
  return "light";
}

applyLightThemeOnly();

export function readStoredTheme(): Theme {
  try {
    return resolveActiveTheme(localStorage.getItem(STORAGE));
  } catch {
    return "light";
  }
}
