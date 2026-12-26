# Loadout review and save writes

This finite model covers item additions, Shrine Battle Preparation presets
(Module A) and direct active equipment and scroll changes (Module B Scope 1)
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

Line ranges below use these files in the v0.8.27 working tree.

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

### Actions

| Model | State and guard | Rust | TypeScript |
| --- | --- | --- | --- |
| `Init`, `Next`, `Spec` | No plan or token initially. Dispatch only enabled transitions. | Worker 946–973, Host 2085–2092, 2341–2359 | Reducer 336–365, 410–444, 493–576 |
| `Read` | Bind a view to a snapshot. Compare two observations for runtime. | Worker 946–972, Runtime 1807–1835, Capture 154–172, Projection 403–421 | Panel 110–118, 369–383 |
| `Review` | A save-only review replaces the old token and computes readiness. | Projection 551–587, Worker 467–526, 973–1013 | Dialog 113–149, Reducer 441–469 |
| `Deselect`, `Recheck` | Retain only eligible selections and replace the review after a choice change. | Worker 467–526, 1217–1248 | Dialog 169–180, Reducer 443–451, 493–497 |
| `Stage` | Consume the matching unexpired token once. Pin the recipient and source. | Worker 973–989, 1014–1022 | Session 145–158, Dialog 223–235 |
| `Prepare` | Require a nonempty resolved subset of one item family. | Worker 199–220, 1217–1287 | Reducer 367–383, Dialog 237–273 |
| `PreparePreset` | Require empty slot, validated name, local references, capacity, lock consent and target profile. | Worker 1023–1120, Codec 647–702, 799–867 | Reducer 384–392, Dialog 277–317, Session 200–223 |
| `PrepareEquip`, `RejectEquip`, `Admitted` | Recompute the active subset. Refuse a blocker without issuing a plan or retaining its token. Only the edit preview with untouched cores is accepted. | Worker 721–759, 800–821, 877–925, 1121–1216, Codec 1103–1138, 1432–1441 | Panel 591–605, Reducer 119–149, 393–396, Dialog 321–351, Session 224–248 |
| `DropPlan`, `Discard` | Cancel or close discards the owned plan before returning to the view. | Host 2085–2090, Transaction 1950–1962 | Dialog 72–86, 105–111, 160–166, Session 107–110, 339 |
| `SwitchMode` | Drop the old plan. A visible review marked consumed needs a fresh worker review before another preparation. | Host 2085–2090, Worker 973–989, 998–1022 | Dialog 88–102, 182–189, 216–235, 327–336, Reducer 470–490 |
| `Commit`, `FinishEquip` | Acknowledge and consume the prepared plan. Checkpoint, record intent, replace, verify and settle or restore owned bytes. | Host 2341–2400, Transaction 1964–2063, 2090–2111, 2800–2801, 2895–2974 | Reducer 526–538, Dialog 355–374, Session 281–310 |
| `Recover` | Inspect the original operation ID, never resubmit it. An unresolved receipt stays fenced. | Host 2092–2129, 2175–2293, 2341–2352 | Dialog 355–380, Session 306–336, Reducer 539–575 |
| `Refresh` | Release stale state and reread the save. A new review is required for a follow-up. | Worker 956–987, Host 2295–2339 | Session 111–145, Dialog 375–405 |

### Invariants and deliberate faults

Each case is a name from [Loadout.negative.json](Loadout.negative.json).
The correct [configuration](Loadout.cfg) enables the shared guards and disables
every `AllowEquip*` fault. The runtime equip case disables `SaveOnly` as well
to reach the second, independent capability check.

| Invariant | Negative case | Rust guard | TypeScript guard or observation |
| --- | --- | --- | --- |
| `ResolvedBeforePrepare` | `ignore-choices`, `equip-ambiguous` | Worker 199–220, 1048–1053, 1133–1138 | Reducer 132–135, 380–395 |
| `NoSilentSelection` | `reselect` | Worker 1227–1247 | Reducer 443–451, 493–497 |
| `SameReviewedSource` | `drop-Pin` | Worker 973–989, 1014–1022, 1121–1126 | Dialog 127–136, Session 145–158 |
| `NoRuntimeMutation` | `drop-SaveOnly` | Runtime 3833–3837 | Panel 591–605, Reducer 320–325 |
| `NoDuplicateCommit` | `drop-Once`, `equip-replay` | Host 2341–2359, Transaction 1969–1977 | Session 281–292, 312–319 |
| `NoOpaqueImport` | `drop-Decoded` | Projection 551–587, Worker 998–1001 | Dialog 132–141 |
| `UnchangedUnselected` | `drop-Scope` | Worker 1227–1287 | Dialog 252–265 |
| `RecoveryBlocksWrite` | `drop-Fence` | Worker 979–987, Transaction 1982–1986 | Session 104–106, 116–126, 306–319 |
| `EmptySlotOnly` | `drop-EmptyOnly` | Worker 1054–1062, Codec 681–693 | Reducer 384–391 |
| `VerifiedLocalOwnership` | `drop-LocalOnly` | Worker 1063–1083, Codec 702–797 | Dialog 279–296 |
| `NoForeignProfileLeak` | `drop-TargetProfileOnly` | Codec 423–452, 856–864, 956 | Dialog 299–308, Session 210–220 |
| `AtomicPresetCommit` | `drop-SingleTx` | Transaction 1875–1887, 2002–2044, 2800, Codec 821–867 | Session 200–223, 281–292 |
| `ReviewConsumedOnce` | `equip-reuse-review` | Worker 973, 1014–1022 | Reducer 475–477, Dialog 327–336 |
| `DiscardClearsPlan` | `equip-discard-leak`, `equip-mode-leak` | Host 2085–2090 | Dialog 72–111, 182–189, Session 107–110 |
| `EquipSaveOnly` | `equip-runtime` | Projection 407–414, Runtime 3833–3837 | Panel 591–605, Dialog 321–324 |
| `EquipHeldOnly` | `equip-storage` | Worker 1139–1144, Codec 1179–1183, 1208–1233 | Reducer 140–141, 393–395 |
| `EquipHasChanges` | `equip-no-op` | Worker 885–895, 1160–1162, Codec 1237–1253 | Reducer 144–145, 393–395 |
| `EquipReady` | `equip-incomplete`, `equip-missing`, `equip-ineligible`, `equip-incompatible`, `equip-unsupported` | Worker 721–759, 925, 1127–1165, Codec 1136–1138, 1179–1233 | Reducer 130–149, 393–395, Dialog 327–335 |
| `EquipEditPlan` | `equip-wrong-kind` | Worker 1192–1216, Transaction 1890–1902 | Session 234–246, Dialog 339–342 |
| `EquipBackedUp` | `equip-no-backup` | Transaction 2002–2025 | Session 281–292, Dialog 373–397 observe the receipt |
| `AtomicEquipCommit` | `equip-split-tx` | Transaction 1890–1902, 2002–2044, 2801 | Session 281–292 |
| `EquipPreservesCores` | `equip-core-clobber` | Codec 1373–1399 | Session 234–246, Dialog 339–342 |
| `EquipPreservesOnmyo` | `equip-onmyo-clobber` | Codec 1101–1103, 1373–1391 | Reducer 298–304 sends no Onmyo data. Byte containment is enforced in Rust. |
| `EquipScopeOnly` | `equip-other-slot` | Worker 1167–1197, Codec 1256–1391, 1395–1413 | Reducer 269–304, Session 234–246 |
| `EquipRestoreExact` | `equip-restore-drift` | Transaction 2090–2111, 2895–2974 | Session 306–319, Dialog 373–397 observe settlement. Restore verification stays in Rust. |
| `EquipReceiptMatches` | `equip-false-recovery` | Host 2092–2129, 2175–2293, 2341–2352 | Session 306–319, Dialog 373–397 |

## Reproduction

Run `pwsh -NoProfile -File tools/check_models.ps1 -Model Loadout -Evidence <directory>`
with Java on PATH or pass `-Java <java.exe>`. The correct model must terminate
with no invariant violation. Each of the 33 faulty variants must exit 12 with
the exact named violation recorded in `model-controls.json`. A tool error is
not a counterexample.

The [protected worker tests](../../crates/nioh3-protected/src/save_app/loadout/tests.rs)
exercise dispatch and token replay. The [save tests](../../crates/nioh3-save/src/loadout.rs)
cover direct-equip scope, refusal and transactional application. The
[desktop tests](../../apps/desktop/tests/loadout.test.ts) and
[synthetic browser scenarios](../../apps/workshop/verify-loadout.mjs) exercise
the consumer boundary. These checks are separate from the TLC result.

The protected tests use `NIOH3_PC30001_EXECUTABLE` for installed tables.
The optional preset golden test (protected worker tests, lines 1230–1269)
also requires pinned read-only `LOADOUT_COPY` and `LOADOUT_PRESET` inputs
and expects 32,948 of 32,976 bytes to match. Transaction tests use an
independent synthetic save in the configured test directory.
