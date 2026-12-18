import type {
  GameInstallationInspection,
  TelemetryApi,
  TelemetryStatus,
} from "../desktop/src/review-api";
import type { UiLocale } from "./presentation";

export interface TelemetryPingPayload {
  channel: "stable" | "beta";
  locale: UiLocale;
  game_version: string;
}

export function resolveUpdateChannel(): "stable" | "beta" {
  try {
    return localStorage.getItem("nioh3-update-channel") === "beta"
      ? "beta"
      : "stable";
  } catch {
    return "stable";
  }
}

export function resolveTelemetryGameVersion(
  info: GameInstallationInspection | null | undefined,
): string {
  const version = info?.file_version?.trim() || info?.compatibility?.display_version?.trim();
  return version || "unknown";
}

export async function loadTelemetryStatus(
  api: TelemetryApi | undefined,
): Promise<TelemetryStatus | null> {
  if (!api) return null;
  try {
    return await api.status();
  } catch {
    return null;
  }
}

export async function updateTelemetryEnabled(
  api: TelemetryApi | undefined,
  enabled: boolean,
): Promise<TelemetryStatus | null> {
  if (!api) return null;
  try {
    return await api.setEnabled(enabled);
  } catch {
    return null;
  }
}

export async function sendStartupTelemetry(
  api: TelemetryApi | undefined,
  payload: TelemetryPingPayload,
): Promise<boolean> {
  if (!api) return false;
  try {
    const result = await api.ping(payload);
    return Boolean(result?.queued);
  } catch {
    return false;
  }
}
