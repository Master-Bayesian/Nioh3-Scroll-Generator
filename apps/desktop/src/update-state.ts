/** The host owns the selection and its generation, including any staged package. */
export type UpdateChannel = "stable" | "beta";
export type UpdateAction = "status" | "select" | "check" | "download" | "apply" | "retryStartup";
export interface UpdateCommand {
  action: UpdateAction;
  channel: UpdateChannel;
  generation?: number;
  version?: string;
}
export interface UpdateState {
  phase: "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "applying" | "failed";
  channel?: UpdateChannel;
  generation?: number;
  startup?: "development" | "starting" | "handshakeFailed" | "cleanupPending" | "acknowledged";
  canCheck?: boolean;
  canDownload?: boolean;
  canApply: boolean;
  legacyProfileHint?: boolean;
  version?: string;
  notes?: string;
  downloaded?: number;
  total?: number;
  error?: string;
}
