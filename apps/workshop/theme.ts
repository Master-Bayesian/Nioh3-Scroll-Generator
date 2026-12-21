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
