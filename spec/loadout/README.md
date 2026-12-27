# Loadout review and save writes

This finite model covers item additions, Shrine Battle Preparation presets
(Module A), direct active equipment and scroll changes (Module B Scope 1),
and opt-in 30-slot Soul Core + Prepared Onmyo direct equip (Module B Scope 2)
on the supported PC 3.0.2.0 and 3.1.1.0 save paths. Runtime inspection and
export never authorize a review or write. Only the detail's package is
portable. Review tokens, choices, local identities and plans stay private.

## Abstractions

- One cycle owns one recipient and at most one commit dispatch. The generation
  bit abstracts source equality. A fresh review represents successful decoding,
  scope validation and a live token. Acknowledgement, TTL and preview validation
  are folded into the prepare and commit guards. Stuttering permits waiting.
- The preset flags cover all referenced positions. Equip uses one representative
  blocker from the active positions. An empty blocker set is `ready`. Any one
  blocker suffices to refuse. A missing preset-only Soul Core is independent of
  an active gear choice. Equipment must resolve to local Held records and
  scrolls to local ScrollMain records. Storage is never a direct-equip source.
- A partial inventory cannot establish absence. A preset can lock eligible
  Storehouse items in place. Character progress, guardian selection, clan
  benefits and configuration come from the recipient. Foreign progress is
  never imported. An item addition requires an exact construction round trip.
- `tx.changed` describes the possible difference from the preimage by region,
  not individual bytes. One backed-up `PlanKind::Edit` installs the prepared
  image. The regions cover the 22 active positions, related worn words, active
  melee selection, relevant Hell bindings and checksum. Soul Cores, Prepared
  Onmyo, presets and unrelated slots stay outside that set.
- `commits` counts dispatches, including a refusal. `tx.replacements` counts
  forward installations only. A refusal abstracts any unused checkpoint. A
  successful rollback leaves an empty difference set. A lost reply hides the
  outcome until receipt lookup. Indeterminate recovery may wait indefinitely.
  The model makes no liveness, native byte-parity or game reload claim.

## Source map

The tables use symbol names so edits to adjacent code do not move the references.
The [model](Loadout.tla) has one positive configuration and 36 named negative
controls, including 24 direct-equip faults (21 Scope 1 and 3 Scope 2).

| Name | File |
| --- | --- |
| Worker | [save_app/loadout.rs](../../crates/nioh3-protected/src/save_app/loadout.rs) |
| Projection | [protected loadout.rs](../../crates/nioh3-protected/src/loadout.rs) |
| Runtime | [runtime_app.rs](../../crates/nioh3-protected/src/runtime_app.rs) |
| Capture | [runtime loadout.rs](../../crates/nioh3-runtime/src/loadout.rs) |
| Host | [save_app.rs](../../crates/nioh3-protected/src/save_app.rs) |
| Codec | [save loadout.rs](../../crates/nioh3-save/src/loadout.rs) |
| Transaction | [transaction.rs](../../crates/nioh3-save/src/transaction.rs) |
| Panel | [LoadoutPanel.tsx](../../apps/workshop/LoadoutPanel.tsx) |
| Dialog | [LoadoutReview.tsx](../../apps/workshop/LoadoutReview.tsx) |
| Reducer | [loadout-model.ts](../../apps/workshop/loadout-model.ts) |
| Session | [save-session.ts](../../apps/desktop/src/save-session.ts) |
| Observer | [operation-controller.ts](../../apps/desktop/src/operation-controller.ts) |

### Actions

| Model | State and guard | Rust | TypeScript |
| --- | --- | --- | --- |
| `Init`, `Next`, `Spec` | Begin without a plan. Dispatch only enabled transitions. | Worker `SaveApplication::loadout`, Host `commit` | Reducer `State`, `reduceLoadout` |
| `Read` | Bind to a snapshot. Compare two observations for runtime. | Worker and Runtime `loadout`, Capture `capture`, Projection `project_for_build` | Panel `LoadoutPanel`, `readDetail` |
| `Review` | Replace the review token and compute save-only readiness. | Projection `parse`, Worker `review_with_readiness` | Dialog `check`, Reducer `reviewParams` |
| `Deselect`, `Recheck` | Retain only eligible selections and replace a review after changing choices. | Worker `review_with_readiness`, `admit_review` | Dialog `choose`, `recheck`, Reducer `reduceLoadout` |
| `Stage` | Consume the matching unexpired review and pin the recipient and source. | Worker `loadout` takes `loadout_review` | Session `prepare`, Dialog `freshReviewForPrepare` |
| `Prepare` | Require a nonempty resolved subset of one item family. | Worker `admit_review`, `loadout` | Reducer `canPrepare`, Dialog `prepareItems`, Session `prepareLoadoutItems` |
| `PreparePreset` | Require an empty slot, valid name, local references, capacity, lock consent and target profile. | Worker `compute_write_readiness`, Codec `prepare_loadout_preset` | Reducer `canPreparePreset`, Dialog `preparePreset`, Session `prepareLoadoutPreset` |
| `PrepareEquip`, `RejectEquip`, `Admitted` | Recompute the active subset. A blocker spends the token without issuing a plan. Only an edit with a matching preview and untouched cores is admitted. | Worker `compute_write_readiness`, `loadout`, Codec `prepare_loadout_equip` | Panel `openReviewForFile`, Reducer `canPrepareEquip`, Dialog `prepareEquip`, Session `prepareLoadoutEquip` |
| `DropPlan`, `Discard` | Cancel or close discards the owned plan. | Host and Transaction `discard` | Dialog `cancel`, `discardInBackground`, Session `discardPlan` |
| `SwitchMode` | Clear the plan. A consumed review needs another worker token. | Host `discard`, Worker `loadout` | Dialog `switchMode`, `freshReviewForPrepare`, Reducer `reduceLoadout` |
| `Commit`, `FinishEquip` | Consume the acknowledged plan. Checkpoint, replace, verify and settle or restore owned bytes. A correlated pre-intent refusal ends the attempt without replay. | Host `commit`, Transaction `commit`, `verify_installed`, `recover_install` | Dialog `submit`, Session `commit`, `isSavePreIntentRefusal`, Observer `waitForResult` |
| `Recover` | Inspect the original operation ID. Unresolved receipts remain fenced. | Host `operation`, `settle`, `project_core_authority` | Dialog `submit`, Session `recoverReceipt`, `acceptReceipt` |
| `Refresh` | Reread the save and require a new review for a follow-up. | Worker `loadout`, Host `current_inventory` | Session `refresh`, `matchesInstalledSave`, Dialog `chainRefresh` |

### Invariants and deliberate faults

Each case is a name from [Loadout.negative.json](Loadout.negative.json).
The correct [configuration](Loadout.cfg) enables the shared guards and disables
every `AllowEquip*` fault. The runtime equip case disables `SaveOnly` as well
to reach the second, independent capability check.

| Invariant | Negative case | Rust guard | TypeScript guard or observation |
| --- | --- | --- | --- |
| `ResolvedBeforePrepare` | `ignore-choices`, `equip-ambiguous` | Worker `admit_review`, `compute_write_readiness` | Reducer `canPrepare`, `canPrepareEquip` |
| `NoSilentSelection` | `reselect` | Worker `loadout` validates selected references | Reducer `reduceLoadout` retains explicit selections |
| `SameReviewedSource` | `drop-Pin` | Worker `loadout` checks the token and digest | Dialog `check`, Session `prepare` |
| `NoRuntimeMutation` | `drop-SaveOnly` | Runtime rejects review and prepare methods | Panel `canReview`, Reducer `reviewParams` |
| `NoDuplicateCommit` | `drop-Once`, `equip-replay` | Host `commit`, Transaction `commit` | Session `commit` consumes the plan before dispatch |
| `NoOpaqueImport` | `drop-Decoded` | Projection `parse`, `validate_refs` | Reducer `parseLoadoutPackage`, Dialog `check` |
| `UnchangedUnselected` | `drop-Scope` | Worker `loadout` checks subset and family | Dialog `prepareItems` validates the echoed selection |
| `RecoveryBlocksWrite` | `drop-Fence` | Worker `loadout`, Transaction `require_no_unresolved_operation` | Session `requireReviewedOutcome`, `loadInventory`, `acceptReceipt` |
| `EmptySlotOnly` | `drop-EmptyOnly` | Codec `empty_preset_slots`, `apply_loadout_preset` | Reducer `canPreparePreset` |
| `VerifiedLocalOwnership` | `drop-LocalOnly` | Worker `compute_write_readiness`, Codec `apply_loadout_preset` | Dialog `preparePreset` |
| `NoForeignProfileLeak` | `drop-TargetProfileOnly` | Codec `synthesize_preset_slot` | Session `prepareLoadoutPreset` validates the target profile |
| `AtomicPresetCommit` | `drop-SingleTx` | Transaction `plan_loadout_preset`, `commit` | Session `prepareLoadoutPreset`, `commit` |
| `ReviewConsumedOnce` | `equip-reuse-review` | Worker `loadout` takes the review | Reducer `reduceLoadout`, Dialog `freshReviewForPrepare` |
| `DiscardClearsPlan` | `equip-discard-leak`, `equip-mode-leak` | Host `discard` | Dialog `discard`, `switchMode`, Session `discardPlan` |
| `EquipSaveOnly` | `equip-runtime` | Projection `project_for_build`, Runtime `loadout` | Panel `openReviewForFile`, Dialog `prepareEquip` |
| `EquipHeldOnly` | `equip-storage` | Worker `compute_write_readiness`, Codec `build_equip_output` | Reducer `equipBlockerText`, `canPrepareEquip` |
| `EquipHasChanges` | `equip-no-op` | Worker `compute_write_readiness`, Codec `build_equip_output` | Session `prepareLoadoutEquip` checks change counts |
| `EquipReady` | `equip-incomplete`, `equip-missing`, `equip-ineligible`, `equip-incompatible`, `equip-unsupported` | Worker `compute_write_readiness`, `loadout`, Codec `prepare_loadout_equip` | Reducer `canPrepareEquip`, Dialog `prepareEquip` |
| `EquipEditPlan` | `equip-wrong-kind` | Transaction `plan_loadout_equip` | Session `prepare` checks the expected kind before retention |
| `EquipBackedUp` | `equip-no-backup` | Transaction `commit`, `write_backup` | Session `matchesInstalledSave` requires backup evidence for chaining |
| `AtomicEquipCommit` | `equip-split-tx` | Transaction `plan_loadout_equip`, `commit` | Session `commit` dispatches once |
| `EquipPreservesCores` | `equip-core-clobber` | Codec `build_equip_output` | Session `prepareLoadoutEquip` checks the preview assertion |
| `EquipPreservesOnmyo` | `equip-onmyo-clobber` | Codec `build_equip_output` | Reducer `equipPrepareParams` sends no Onmyo data |
| `EquipScopeOnly` | `equip-other-slot`, `equip-all-serial-leak` | Codec `build_equip_output` | Reducer `directEquipCounts`, Session `prepareLoadoutEquip` |
| `EquipAllRequiresOptIn` | `equip-all-without-optin` | Worker `admit_equip`, Codec `equip_scope` | Dialog explicit 30-slot opt-in checkbox (`equipment_scrolls_and_cores`) |
| `EquipReady` | `equip-incomplete`, `equip-missing`, `equip-ineligible`, `equip-incompatible`, `equip-unsupported`, `equip-all-core-blocked` | Worker `compute_write_readiness`, `loadout`, Codec `prepare_loadout_equip` | Reducer `canPrepareEquip`, Dialog `prepareEquip` |
| `EquipRestoreExact` | `equip-restore-drift` | Transaction `recover_install`, `target_matches_checkpoint` | Session `acceptReceipt` observes settlement. Rust verifies the bytes. |
| `EquipReceiptMatches` | `equip-false-recovery` | Host `operation`, `settle`, `project_core_authority` | Session `acceptReceipt`, `saveReceiptFacts`, Dialog `submit` |

## Inventory classification

[LoadoutInventory.tla](LoadoutInventory.tla) refines the scan guard for one
requested recipe with adequate headroom. Run both models with
`tools/check_models.ps1 -Model @("Loadout","LoadoutInventory")` in PowerShell.
The second model has six independent negative controls in
[LoadoutInventory.negative.json](LoadoutInventory.negative.json).

| Action or invariant | Code | Fault |
| --- | --- | --- |
| Init, CompleteScan, ValidLinks | Save `inspect`, domain `resolve_active`, `Coverage` | The input covers unrelated identity conflicts, invalid active links and missing banks independently |
| Review, SafeMissingOffered | Worker `review` and `can_add` | block-unrelated |
| NoAssumedAbsence | `Coverage::all_banks_read` plus recipe absence | assume-missing |
| PendingReserved | Worker unrevealed scroll reservation, UI `inventoryNotes` | use-pending |
| UniqueReferences, NoCollateralBlock | `owns_unique_identity` at review and in both writers | bind-conflict |
| OnlyVerifiedLinks | `initial_equip_blockers`, save `build_equip_output` | rewrite-links |
| Supply, AtMostOnce | Receipt, fresh scan, exact matching and pending reservation | repeat-supply |

The [installed-catalog test](../../crates/nioh3-protected/src/save_app/loadout/tests/inventory_coverage.rs)
uses the current game file only for read-only table lookup. Set
`NIOH3_PC30001_EXECUTABLE` to exercise it, and optionally set
`NIOH3_LOADOUT_COVERAGE_ARTIFACTS` to a new evidence directory. It reopens
the encrypted recipient after every backed-up commit. A separate synthetic
recipient with revealed scrolls exercises the preset and both equip scopes.
A skipped catalog test does not count as a replay.

## Reproduction

Run `pwsh -NoProfile -File tools/check_models.ps1 -Model Loadout -Evidence <directory>`
with Java on PATH or pass `-Java <java.exe>`. The correct model must terminate
with no invariant violation. Each of the 36 faulty variants must exit 12 with
the exact named violation recorded in `model-controls.json`. A tool error is
not a counterexample.

The [protected worker tests](../../crates/nioh3-protected/src/save_app/loadout/tests.rs)
exercise dispatch and token replay. The [save tests](../../crates/nioh3-save/src/loadout.rs)
cover direct-equip scope, refusal and transactional application. The
[desktop tests](../../apps/desktop/tests/loadout.test.ts) and
[synthetic browser scenarios](../../apps/workshop/verify-loadout.mjs) exercise
the consumer boundary. These checks are separate from the TLC result.

The protected tests use `NIOH3_PC30001_EXECUTABLE` for installed tables.
The optional preset golden test (`loadout_golden_preset5_exact_32948_of_32976_parity`)
also requires pinned read-only `LOADOUT_COPY` and `LOADOUT_PRESET` inputs
and expects 32,948 of 32,976 bytes to match. Transaction tests use an
independent synthetic save in the configured test directory.
