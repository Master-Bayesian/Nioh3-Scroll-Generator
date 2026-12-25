# PC 3.0.2.0 loadout protocol

This model covers one review and at most one save operation per cycle, including
Module A save-mode Shrine Battle Preparation preset writes (`save.prepare_loadout_preset`).
The source bit represents equality with the reviewed generation. A refresh starts
a new cycle. The model abstracts allocation, byte codecs and clock time.
Those are checked by the Rust tests. Desktop controls and game reload remain
outside this backend evidence. Direct active equip (Module B) remains deferred.

| Action | Implementation and guard | Invariant |
| --- | --- | --- |
| Read | `save.loadout_index` and `save.loadout_detail` inspect a validated container. `runtime.loadout_index` and `runtime.loadout_detail` compare two observations under the verified process and owner. Detail checks the opaque snapshot reference. | NoRuntimeMutation |
| Review | `save.loadout_review` accepts original JSON text. The worker rejects duplicate keys, oversized or deep input, unknown fields, invalid references and catalog conflicts, and computes `write_readiness`. A new review replaces the old one. | NoOpaqueImport |
| Deselect, Recheck | The reducer carries only still-eligible selected references. Switching family clears the subset and replaces the token. | NoSilentSelection |
| Prepare | The worker rejects unresolved actionable choices across both families (ResolvedBeforePrepare). `save.prepare_loadout_items` consumes the review once. The save worker checks expiry, recipient, digest and recovery, recomputes matches and validates the chosen subset. | SameReviewedSource |
| PreparePreset | `save.prepare_loadout_preset` consumes the review once, re-verifies target `source_sha256`, strictly all-zero `0x80D0` slot emptiness in `0x7D6AB068`, validated UTF-16LE name, local ownership/eligibility/slot/style/Magic/Storehouse-budget across all 30 positions, and `lock_referenced_items == true`. Synthesizes character profile strictly from the target save's own tags. | EmptySlotOnly, VerifiedLocalOwnership, NoForeignProfileLeak, SameReviewedSource |
| Discard | `save.discard` drops an uncommitted `prepared` plan (on tab switch, preset slot/name edit, or modal cancel) and clears `writeKind`, returning to `view` so a fresh `save.loadout_review` is required before preparing again. | SameReviewedSource, NoDuplicateCommit |
| Commit | Only the existing `save.commit` operation can commit the prepared plan. Equipment additions use `ProductPlanData::Character`, scroll additions use `ProductPlanData::InstallMany`, and Shrine preset writes use `ProductPlanData::LoadoutPresetWrite` (`PlanKind::Edit`) executing `0x7D6AB068[i]` write + `RECORD_LOCK_FLAG` updates + one checksum fold in one backup/replace transaction without touching `0xFB0387E4` or other preset slots. | UnchangedUnselected, NoDuplicateCommit, AtomicPresetCommit |
| Recover | `save.operation` reconciles the original operation ID. An unresolved target blocks new plans. Acknowledgement alone does not prove success. | RecoveryBlocksWrite |
| Refresh | Read the resulting save before reviewing remaining items or writing another preset. Discard, refusal or expiry requires another review. | SameReviewedSource |

Only the detail's `package` is portable. Private bindings, choices, preset names,
and plan metadata stay outside it. Active runtime configuration and shortcut
quantities are incomplete. Summary totals are conditional on pinned tables. An
unavailable total is null. Partial inventory cannot establish absence and blocks
preset writes (`LOADOUT_COVERAGE_INCOMPLETE`). Owned items in Storehouse remain
in Storehouse (locked in place for Shrine preset activation). A missing row is
selectable only when its construction round-trips exactly.

No runtime path mutates game memory or saves. No save path performs direct
active equip (Module B is deferred). Character progress, guardian selection,
clan benefits, and configuration are synthesized strictly from the target save;
foreign character progress is never imported.

Run `pwsh -NoProfile -File tools/check_models.ps1 -Model Loadout -Evidence <directory>`
to check the model and all twelve named fault controls. The protected loadout
tests use `NIOH3_PC30001_EXECUTABLE` for installed tables, plus optional
read-only `LOADOUT_COPY` and `LOADOUT_PRESET` inputs with pinned hashes for the
exact `32,948 / 32,976` golden parity check. Transaction tests create an
independent synthetic save in the configured test temp directory.
