# PC 3.0.2.0 loadout protocol

This model covers one review and at most one save operation per cycle. The
source bit represents equality with the reviewed generation. A refresh starts
a new cycle. The model abstracts allocation, byte codecs and clock time.
Those are checked by the Rust tests. Desktop controls and game reload remain
outside this backend evidence.

| Action | Implementation and guard | Invariant |
| --- | --- | --- |
| Read | `save.loadout_index` and `save.loadout_detail` inspect a validated container. `runtime.loadout_index` and `runtime.loadout_detail` compare two observations under the verified process and owner. Detail checks the opaque snapshot reference. | NoRuntimeMutation |
| Review | `save.loadout_review` accepts original JSON text. The worker rejects duplicate keys, oversized or deep input, unknown fields, invalid references and catalog conflicts. A new review replaces the old one. | NoOpaqueImport |
| Deselect, Recheck | The reducer carries only still-eligible selected references. Switching family clears the subset and replaces the token. | NoSilentSelection |
| Prepare | The worker rejects unresolved actionable choices across both families (ResolvedBeforePrepare). `save.prepare_loadout_items` consumes the review once. The save worker checks expiry, recipient, digest and recovery, recomputes matches and validates the chosen subset. | SameReviewedSource |
| Commit | Only the existing `save.commit` operation can commit the prepared plan. An equipment family uses character additions. A scroll family uses replayed InstallMany requests. | UnchangedUnselected, NoDuplicateCommit |
| Recover | `save.operation` reconciles the original operation ID. An unresolved target blocks new plans. Acknowledgement alone does not prove success. | RecoveryBlocksWrite |
| Refresh | Read the resulting save before reviewing remaining items. Discard, refusal or expiry requires another review. | SameReviewedSource |

Only the detail's `package` is portable. Private bindings, choices and plan
metadata stay outside it. Active runtime configuration and shortcut quantities
are incomplete. Summary totals are conditional on pinned tables. An unavailable
total is null. Partial inventory cannot establish absence. Owned items in storage
remain there. A matched review is a no-op. A missing row is selectable only
when its construction round-trips exactly. Manual equipment seeds depend on
the assigned serial, so changing a subset can invalidate that construction.

No path equips, withdraws, locks or applies a preset. Character progress,
guardian selection, clan and configuration are read-only in this protocol.
An unresolved or unsupported row cannot authorize an addition.

Run `pwsh -NoProfile -File tools/check_models.ps1 -Model Loadout -Evidence <directory>`
to check the model and the eight named fault controls. The protected loadout tests
use `NIOH3_PC30001_EXECUTABLE` for installed tables, plus optional read-only
`LOADOUT_COPY` and `LOADOUT_PRESET` inputs with pinned hashes. Transaction tests
create an independent synthetic save in the configured test temp directory.
