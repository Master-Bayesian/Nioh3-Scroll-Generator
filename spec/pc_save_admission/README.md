# PC 3.00.01 save and live admission

This finite model ends at admission to the transaction or runtime core. The save and live branches share plan identity and freshness checks. Only saves require the title-screen acknowledgement. Live writes require the pending-risk review and a verified backup. Each run samples the relevant evidence once. A rejected attempt needs a new review.

## Actions and implementation

| Action | Implementation and scope |
| --- | --- |
| `Init` | Tauri `pc30001::Binding::for_install`, protected `Installed::open`, `UserLayout::detect` and `CompatibilitySession::report` establish the selected build, layout and process. The model samples replay, donor and consent outcomes separately for the applicable operation. |
| `Prepare` | `pc30001::allowed`, `Broker::dispatch`, `SaveSource::authorize_operation` and `SaveSource::layout_gate` restrict operations. `SaveApplication::prepare_edit`, `prepare_character_edit` (including additions), `prepare_delete`, `prepare_restore` and `prepare_resign` validate the relevant source. `prepare_install` and `prepare_install_many` use `Installed::install` for every transfer. `CompatibilitySession::prepare` creates the live plan. |
| `Discard` | `SaveApplication::discard` releases the plan. `CompatibilitySession::cancel` clears live consent and its plan. Neither branch dispatches. |
| `Confirm` | `Editor.applyReal`, `CharacterEditor.commitPlan`, `DesktopCartActions.execute`, `BackupManager.restore` and `BackupManager.commitResign` represent the title-screen review. `RuntimeCompatibility.action` and `CompatibilitySession::accept` bind live consent to the reviewed process, plan and backup. The model samples exact identity and freshness at this transition. |
| `Dispatch` | `SaveApplication::commit` checks expiry and source hash, calls `Installed::check_write` and hands the plan to the save host. `RuntimeApplication::admit_runtime_feature`, `CompatibilitySession::require_feature`, `require` and `recheck_backup` guard live admission. `RuntimeApplication::require_resolved_identity` checks the resolved target. |

## Invariants and fault controls

| Invariant | Concrete guard | Fault |
| --- | --- | --- |
| `OnlyMatchingSave` | `SaveSource::layout_gate` requires PC 3 for field writes. Whole-save restore and re-sign can target a recognized legacy layout. Live admission uses process identity. `SaveApplication::commit` checks the reviewed source. | `mixed-layout` |
| `OnlyMatchingDonor` | `SaveApplication::prepare_resign` and `resign_for_layout` check the picked donor against the selected game, checksum and account rules. Cancellation grants no plan. | `cross-layout-import` |
| `ConfirmedAtTitle` | Save UI confirmation guards above. This models the player's acknowledgement. The worker does not observe the title screen. | `confirmation-skipped` |
| `SupportedOperationsOnly` | `pc30001::allowed`, `Broker::dispatch`, `SaveSource::authorize_operation` and `compatibility::validate_feature` refuse unknown operations and the legacy native scan. Offline search remains available. | `unverified-operation` |
| `InstallReplayed` | `Installed::install` checks the context and compares required transfer fields with `Installed::preview` through `Engine::dispatch`. Missing or mismatched replay cannot reach review. | `install-unreplayed` |
| `LiveConsentRequired` | `compatibility::differences` reports `live_write_acceptance_pending` for unaccepted PC 3 builds (currently `3.0.1.0`; `3.0.2.0` has completed live-write and cold-reload acceptance and still fails closed on executable SHA-256 mismatches). `requiresReview`, `remembered` and `RuntimeCompatibility.quietAccept` block automatic approval whenever `3.0.1.0` or `live_write_acceptance_pending` is present. `CompatibilitySession::accept` requires both acknowledgements and verifies the backup. `require_feature` keeps unaccepted or mismatched PC 3 live additions inside this check. | `live-consent-skipped` |

Run `./tools/check_models.ps1 -Model PcSaveAdmission`. Each fault disables one guard and must produce exit 12 with the named violation. The valid model must exit 0. The model abstracts the UI and worker together. The worker receives confirmation flags and cannot independently observe a browser preference or a physical click. SaveCommit, ScrollDraftOwner and LiveAddOperation cover subsequent ownership and recovery.
