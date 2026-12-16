# PC 3.00.01 save admission

This small model covers the new save profile up to handoff to the existing transaction core.

- `Init` represents the installation selected by the desktop binding, the executable and data digests verified in `Installed::open`, and the decrypted layout from `UserLayout::detect`. Unknown layouts fail before the operation can proceed.
- `Prepare` represents the capability list in `SaveSource::authorize_operation` followed by `layout_gate`, validation of any source backup, and the record-specific patch checks. The model groups character and scroll edits together. Deletion targets existing scroll or inventory records. The restore source has the same versioned schema. Re-signing requires a native picker selection, matching source layout, valid checksum and eligible account. A cancelled picker consumes no write permission. The model groups all failed donor checks under mismatch.
- `Discard` consumes the prepared plan. `Confirm` maps the reviewed identity to the one-shot operation in `SaveApplication::commit`. The model samples the facts used at dispatch, including the result of rechecking the executable, process state and source identity.
- `Dispatch` represents admission to the write step. The unchanged-source comparison is also enforced by the transaction core. A running game or process discovery failure rejects the request before replacement. This is a point-in-time check. It cannot prevent the user from launching the game during a write.

`OnlyMatchingSave`, `OnlyMatchingDonor`, `OnlyClosedGame` and `ExistingRecordsOnly` each have a deliberate failing control. The existing SaveCommit and ScrollDraftOwner models cover outcome recovery and draft ownership. The native WebView2 acceptance uses an isolated profile, separate real-save copies and the selected or auto-detected game install.
