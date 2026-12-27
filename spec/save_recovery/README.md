# Interrupted restore evidence

A selected source (A) and the rollback checkpoint (B) serve different purposes. The receipt records A. The writer gives B the operation suffix. Never substitute one for the other.

| Transition | Implementation | Safety check |
| --- | --- | --- |
| Observe | `transaction/restore_evidence.rs` binds the receipt to the target, A manifest, journal and B manifest. If a journal was never found, only authenticated A and verified B may supply facts. A present but invalid journal cannot be bypassed. | Missing or duplicate roles, unknown preimages and conflicting identities cannot shrink a restore to the main save. A verified B with coherent paths may still rule out an unrelated save. |
| Settle | Compare every role in A. A matching preimage and postimage belongs to both generations. A missing file belongs to the old generation only when its prior absence was positively recorded. Only a consistent reviewed main role and no outstanding replacement may establish a result. | ProvenOnly, EveryRole, CompleteEvidence. All old yields not committed. All new yields committed. If identical, report that the output is present and replacement history is unknown. Mixed or unknown needs review. A lost private receipt with a checkpoint cannot be settled from the main file alone. |
| Accept | Explicit acknowledgement records the user's decision separately when proof was insufficient. | No silent acknowledgement. A known operation for another target is out of scope. |
| Recycle | `transaction/retention.rs` reads unresolved core claims from the desktop and command line. An interrupted outer restore can retain its source when the private record disappeared. A projection cannot overrule a core receipt. The save directory and the shared backup root serialize writers in that order. | KeepSource, KeepCheckpoint, FreshAuthority, WholeSelection, TerminalReleases. Re-evaluate membership, retention, and directories for the entire selection before the first OS call. Never infer dependency from page order. A later OS failure may still leave a partial move. |

Backup jobs extend the frozen base schema through both validators. Each row requires `recycle_status` in `ready`, `required`, `unverified`. Only ready rows offer selection. The service independently checks the selection. `SAVE_BACKUP_REQUIRED` reports a retained dependency or an unverifiable claim. No account, receipt or path is added to the row.

The model abstracts the two possible companion roles as one variable. Rust tests cover actual role lists, independent evidence, directory coordination and retained unrelated backups. A mock recycle callback avoids operating on the OS Recycle Bin.
