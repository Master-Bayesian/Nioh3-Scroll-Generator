# Equipment and title recovery ownership

The live equipment record and the Title Progress operation use distinct namespaces.
A local hint helps find an operation. It never proves dispatch or completion.

| Action and invariant | Implementation | Evidence |
| --- | --- | --- |
| Check, Remount, PassiveStatus | LiveEquipmentAdd requests status for the same ID. PrestigeEditor asks for global status before decoding a corrupt hint. PlayerEditor repeats the check after a tab or storage change. | verify-live-equipment-add and verify-prestige assert no automatic execution or recovery. |
| Check, NoHiddenPending | reconcileTitleHint saves unreadable text under a separate key only after an authoritative reply. It rechecks ownership before changing the active key. Storage errors stay blocked. | title-progress-model.test covers damaged data, conflicting writers and quota failures. |
| PreserveUuid, KeepValid | A valid local UUID remains pending even if the global query is empty. Only a matching terminal result, including explicit no-write proof, retires it. | verify-prestige exercises a lost response and the no-admission proof. |
| Recover | Explicit recovery is bound to an already displayed UUID. An ID found during an unbound check must first be displayed. | Existing TitleProgress model covers submission and the native receipt protocol. |
| Drop, NoSilentRelease | isSettledEquipmentAddResult controls the new-item button. An unverified dispatch, including an enhanced field, leaves status available. Only explicit confirmation drops the matching local record. | verify-live-equipment-add checks retention, remount, keep, and release. |

Run `tools/check_models.ps1 -Model PendingHint,TitleProgress` with negative controls.
The model covers renderer decisions, not the integrity of native journal files or
actual changes inside the game.

A player may explicitly dismiss record A and see a refusal when preparing B
in the same game session. Never offer B as a recovery handle for A. After
the precise previous-claim refusal, only B's matching no-dispatch status
with no registered process, plan or preview can restore the editable form.
Keep the equipment selection and seed. Retain the reference on failed or
ambiguous status. The worker's ownership check stays in force. See
[ReceiptRecheck](../batch_receipt/README.md#recheck-at-the-point-of-use).
