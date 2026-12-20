/** Renderer authority for cached live snapshots and queued character writes. */
export class LiveCharacterAuthority {
  revision = 0;
  reviewRequired = false;

  invalidate(hasDirtyLiveDraft: boolean) {
    this.revision++;
    this.reviewRequired = hasDirtyLiveDraft;
  }

  permits(revision: number) {
    return !this.reviewRequired && revision === this.revision;
  }

  discardDraft() {
    this.invalidate(false);
  }
}
