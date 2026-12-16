# PC 3.00.01 save admission

This small model covers the new save profile up to handoff to the existing transaction core.

- `Init` represents the installation selected by the desktop binding, the executable and data digests verified in `Installed::open`, and the decrypted layout from `UserLayout::detect`. Unknown layouts fail before the operation can proceed.
- `Prepare` represents the capability list in `SaveSource::authorize_operation` followed by `layout_gate`, validation of any source backup, and the record-specific patch checks. The model groups character and scroll edits together. Deletion targets existing scroll or inventory records. The restore source must match its own backup manifest. A complete import or restore can replace an older character with a newer one or the reverse. Field edits remain bound to the selected format. Re-signing requires a native picker selection, a recognized older or current source format, valid checksum and eligible account. A cancelled picker consumes no write permission. The model groups all failed donor checks under mismatch.
- `Discard` consumes the prepared plan. `Confirm` maps the reviewed identity to the one-shot operation in `SaveApplication::commit`. The model samples the facts used at dispatch, including the result of rechecking the executable, title-screen confirmation and source identity.
- `Dispatch` represents admission to the write step. The unchanged-source comparison is also enforced by the transaction core. The UI asks the player to confirm the title screen. The worker rechecks the executable and the reviewed source without rejecting a running process.

`OnlyMatchingSave`, `OnlyMatchingDonor`, `ConfirmedAtTitle` and `ExistingRecordsOnly` each have a deliberate failing control. The existing SaveCommit and ScrollDraftOwner models cover outcome recovery and draft ownership. The native WebView2 acceptance uses an isolated profile, separate real-save copies and the selected or auto-detected game install.
