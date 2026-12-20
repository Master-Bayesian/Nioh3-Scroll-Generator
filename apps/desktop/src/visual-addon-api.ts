export interface VisualAddonSettings {
  version: 1;
  groups: boolean[];
  tone_map: number;
  emissive_red: number;
  perceptual_grain: boolean;
  values: number[];
}

interface OtherAddon {
  name: string;
  sha256: string;
}

export interface VisualAddonInspection {
  game_dir?: string | null;
  game_running: boolean;
  dxgi?: {status: "Missing"} | {status: "Reshade" | "UnknownNonReshade"; sha256: string};
  addon?: {status: "Missing"} | {status: "Installed"; sha256: string; managed: boolean}
    | {status: "Unrecognized"; sha256: string};
  other_addons?: OtherAddon[];
  active_backup?: string | null;
  pending_recovery?: boolean;
  settings_invalid?: boolean;
  settings?: VisualAddonSettings;
  live_sync?: "idle" | "saved_only" | "pending" | "acknowledged";
}

export type VisualAddonRequest =
  | {action: "inspect" | "uninstall" | "recover" | "live_status"}
  | {action: "save_settings"; settings: VisualAddonSettings}
  | {action: "apply_preset"; preset: "one" | "off"}
  | {action: "install" | "update"; import_reshade: boolean; import_addon: boolean;
     download?: {url: string; sha256: string}; confirm_replace_unknown_dxgi?: string;
     confirm_replace_unknown_addon?: string; move_other_addons: OtherAddon[]};
