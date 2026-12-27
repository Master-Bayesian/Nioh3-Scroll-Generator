import type { UpdateChannel, UpdateState } from "../desktop/src/update-state";

export type UpdateResult = UpdateState;
export type UpdateRequest = (params: {
  action: "status" | "check";
  channel: UpdateChannel;
  generation?: number;
}) => Promise<UpdateResult>;

/** Polling does not select a channel or acknowledge game readiness. */
export class StartupUpdateCheck {
  private checkRequested = false;
  private promptedVersion = "";
  private pending: Promise<UpdateResult> | null = null;
  private selection: UpdateChannel | null = null;
  private revision = 0;

  constructor(
    private readonly request: UpdateRequest,
    private readonly onAvailable: () => void,
  ) {}

  poll(channel: UpdateChannel): Promise<UpdateResult> {
    if (channel !== this.selection) {
      this.selection = channel;
      this.revision++;
      this.checkRequested = false;
      this.promptedVersion = "";
      this.pending = null;
    }
    if (this.pending) return this.pending;
    const revision = this.revision;
    this.pending = this.pollOnce(channel, revision).finally(() => {
      if (revision === this.revision) this.pending = null;
    });
    return this.pending;
  }

  private async pollOnce(channel: UpdateChannel, revision: number) {
    let state = await this.request({ action: "status", channel });
    const current = () => revision === this.revision && (!state.channel || state.channel === channel);
    if (
      current() &&
      !this.checkRequested &&
      state.startup !== "development" &&
      (state.canCheck ?? state.canApply) &&
      state.phase === "idle"
    ) {
      state = await this.request({ action: "check", channel, generation: state.generation });
      if (current()) this.checkRequested = true;
    }
    if (current() && ["available", "ready"].includes(state.phase)) {
      const version = state.version || state.phase;
      if (this.promptedVersion !== version) {
        this.promptedVersion = version;
        this.onAvailable();
      }
    }
    return state;
  }
}
