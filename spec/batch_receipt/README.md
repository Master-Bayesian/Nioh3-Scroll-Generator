# Live scroll batch outcome and recovery

The native journal is the source of truth. A claim identifies the beginning of an
operation. It does not prove that the game received any scroll. A batch executes in
order and stops at the first child that did not verify. The reduced public reply
includes an optional `item_states` array in request order. Its closed vocabulary is
shared by the worker and shell in `packages/contracts/live-add-outcomes.json`.

| Model action | Implementation and invariant |
| --- | --- |
| Submit | CartActions.execute calls retainBatch before beginExecution. DurableBeforeDispatch keeps an unrecorded live submission out of the worker. |
| Journal | LiveAddBatch::status_from_operations checks plan, claim, sequence and terminal evidence. account_items classifies each index, including a terminal suffix that was never started. A missing final receipt with no proof of a stop leaves the unobserved suffix unresolved. |
| Inspect | BatchReminderBanner is independent of the cart and search page. useBatchReview reads status. NeverReplay excludes automatic cancellation, recovery and dispatch. batch_history::claims returns only local IDs and claim times. RequireIdentity prevents a historical candidate from consuming a damaged reminder. |
| Inspect, Offer | batchReport validates count, identity and the verified prefix. ExactAccounting and RetrySelection prevent resubmitting a verified, rejected or unresolved item by selecting remaining items. The button only changes selection. |
| CloseBeforeReceipt | useBatchReview.visible checks the owning dialog before consuming a result. ClosedRetains keeps a reply received after the dialog closed, including the gap before React unmounts it. |
| Offer | KeepPending preserves unresolved reminders. Explicit dismissal, explicit cancellation of an unexecuted preview and explicit correlated recovery remain separate user choices outside automatic Offer. |

The model uses three indices to cover the empty prefix, boundaries and a stopped
middle. Rust tests cover every cancellation boundary up to 200 records. Legacy
responses without per-item data use their verified prefix and conservatively
leave missing outcomes unresolved. A legacy local marker may lack display keys.
An exact UUID and plan digest still allow inspection, never inferred cart mapping.

Run `tools/check_models.ps1 -Model BatchReceipt,LiveBatchReview` including fault
checks. The desktop receipt tests cover storage denial, late replacement,
malformed hints and incorrect response shape. Synthetic worker evidence is not
live-game acceptance.

## Recheck at the point of use

`ReceiptRecheck` models the last unresolved recorded child. A sequential journal
has at most one such child. Inspect reads only that ID, without recovering it.
Only an uncertain claim offers recovery. A sent but unverified scroll needs
manual inventory confirmation. Missing and conflicting replies retain the
reminder and permit a fresh inspection. Explicit recovery rechecks the exact
reminder, batch, digest and child before requesting recovery.

| Model step | Implementation | Invariant |
| --- | --- | --- |
| Inspect | `pendingChild`, `readChild` and `childCheck` | UncertainOnly |
| Settle, Recheck | `useBatchReview.inspect` checks the open view, marker and current state on both sides of each read | OnlyCorrelated, NoStaleRecovery |
| RefuseB, ResolveB | `LiveEquipmentAdd.request` separates a dismissed request from the next unregistered attempt | ProvenUnused, SeparateRequests |

Run `tools/check_models.ps1 -Model ReceiptRecheck` with all five fault controls.
See `live-batch-receipt.test.ts` and `verify-live-equipment-add.mjs` for the
corresponding UI and receipt checks.
