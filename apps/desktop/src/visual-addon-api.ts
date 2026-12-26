export interface VisualAddonSettings {
  version: 1;
  groups: boolean[];
  tone_map: number;
  emissive_red: number;
  perceptual_grain: boolean;
  values: number[];
}

export interface OtherAddon {
  name: string;
  sha256: string;
}

export type HdrState = "enabled" | "disabled" | "unknown";

export interface VisualAddonHdrStatus {
  windows: HdrState;
  game: HdrState;
  active_displays: number;
  queried_displays: number;
  indeterminate_displays: number;
  hdr_displays: number;
  config_path?: string | null;
}

export type DxgiStatus =
  | { status: "Missing" }
  | { status: "ReshadeAddon"; sha256: string; version?: string | null }
  | { status: "ReshadeStandard"; sha256: string; version?: string | null }
  | { status: "ReshadeUnknownFlavor"; sha256: string; version?: string | null }
  | { status: "UnknownNonReshade"; sha256: string };

export interface VisualAddonManifests {
  reshade: { version: string; file_version: string; dll_sha256: string; license: string };
  renodx: { tag: string; sha256: string; license: string };
}

export interface VisualAddonInspection {
  /** Live status and settings receipts can be partial. Only a full scan establishes the target. */
  inspection_token?: string;
  game_dir?: string | null;
  loader_conflict?: "custom_path" | "disabled" | "invalid_config" | null;
  loader_conflict_setting?: "base_path" | "base_path_override" | "addon_path" | "disabled_addons" | "reshade_ini" | null;
  recovery_only?: boolean;
  recovery_blocked_files?: string[];
  settings_reset_supported?: boolean;
  legacy_pending_unbound?: boolean;
  addon_path?: string | null;
  managed_missing?: string[];
  managed_modified?: string[];
  settings_status?: "missing" | "valid" | "invalid" | "oversized" | "unreadable";
  settings_pending?: boolean;
  inspection_pending?: boolean;
  outcome?: "committed" | "committed_settings_pending" | "committed_inspection_pending";
  game_running: boolean;
  dxgi?: DxgiStatus;
  addon?:
    | { status: "Missing" }
    | { status: "Installed"; sha256: string; managed: boolean }
    | { status: "Unrecognized"; sha256: string };
  other_addons?: OtherAddon[];
  active_backup?: string | null;
  pending_recovery?: boolean;
  settings_invalid?: boolean;
  settings?: VisualAddonSettings;
  live_sync?: "idle" | "saved_only" | "pending" | "acknowledged";
  hdr?: VisualAddonHdrStatus;
  manifests?: VisualAddonManifests;
}

type VisualAddonMutation =
  | { action: "uninstall" }
  | { action: "save_settings"; settings: VisualAddonSettings }
  | { action: "apply_preset"; preset: "one" | "off" }
  | {
      action: "quick_install";
      force_update_reshade?: boolean;
      force_update_addon?: boolean;
      confirm_replace_unknown_dxgi?: string;
      confirm_replace_unknown_addon?: string;
      move_other_addons: OtherAddon[];
    }
  | {
      action: "install" | "update";
      import_reshade: boolean;
      import_addon: boolean;
      download?: { url: string; sha256: string };
      confirm_replace_unknown_dxgi?: string;
      confirm_replace_unknown_addon?: string;
      move_other_addons: OtherAddon[];
    };

export type VisualAddonRequest =
  | { action: "inspect" | "recover" | "live_status"; inspection_token?: string }
  | (VisualAddonMutation & { inspection_token: string });
