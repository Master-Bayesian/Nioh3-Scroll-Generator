# Character edit readback

The renderer keeps a single receipt for the last live edit on this page. It is not
a second native journal. The separate save workflow keeps its durable operation ID.
The UI must never infer completion from a refreshed value.

| Model | Production transition | Guard and outcome |
| --- | --- | --- |
| Issue, Reply | CharacterEditor.submit, liveEditReceipt | The operation controller handles the native job. An interrupted or mismatched response cannot report success. |
| Edit, Snapshot | planLiveRebase, rebaseCurrencies, adopt | Update a clean value or the unchanged submitted field. Keep other drafts. Reject a changed process, version or dirty record identity and require explicit review. |
| Fail, Retry | readLiveResult, retry-character-read | A failed reload locks the stale controls. Retry performs a snapshot request only. Leaving for a save uses the existing draft guard. |
| ReceiptIsAuthoritative, NoReplay | visible receipt and retry action | The accepted outcome survives read errors. Only Issue dispatches. |
| NoLostDraft, NeverReassign, NoStaleEdit | rebase and live authority | Unsubmitted or more recent input stays with its original owner. A failed or stale view cannot submit. |

Run `tools/check_models.ps1 -Model CharacterReadback` including the six negative
controls. See `apps/desktop/tests/live-character-receipt.test.ts` for the record
and field cases. The renderer receives a process ID and game version, not a process
creation timestamp. Native checks remain authoritative for executing the edit.
