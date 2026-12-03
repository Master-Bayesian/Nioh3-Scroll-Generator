# Equipment affix legality

This model covers PC v2.02 equipment placement for weapons, armor, accessories,
and soul cores. It checks finite transitions for slot admission, group and
mask exclusion, capacity, ordinary random-category fallback, runtime
environment, weight column, missing skill state, and the soul-core
replacement marker. Numeric formulas and RNG are verified against original
instructions and captured equipment. See the
[PC v2.02 equipment affix research](../../docs/knowledge/versions/pc-v2.02/equipment-affix-reachability.md)
for source fields, post-generation writers and remaining evidence gaps.

```mermaid
stateDiagram-v2
    [*] --> SelectRole
    SelectRole --> CheckPlacement: Resolve item and logical slot
    CheckPlacement --> RecordOccupancy: Fixed role or eligible draw
    CheckPlacement --> RetryCategory: Preferred random category has no candidate
    RetryCategory --> RecordOccupancy: Fallback candidate passes every static guard
    CheckPlacement --> Conflict: Standard route has a proven violation
    RetryCategory --> Conflict: No admissible draw
    CheckPlacement --> Pending: Alternate or unsupported context
    RecordOccupancy --> SelectRole: More slots remain
    RecordOccupancy --> ReplayAffixes: Complete layout
    ReplayAffixes --> Compatible: A bound native route reproduces the slots
    ReplayAffixes --> Pending: No route is proved by the saved inputs
    Compatible --> [*]
    Pending --> [*]
    Conflict --> [*]
```

The diagram collapses per-effect transitions into a placement decision and
omits terminal self-loops. A failed random draw leaves no generated item.
A conflicting edited record can still be reviewed under the existing save
protocol. The editor reports legality findings alongside the draft.

| Action or invariant | Implementation and regression |
| --- | --- |
| `SlotPlacementIsEligible` | `EquipmentRules::slot_roles` and `slot_eligibility` bind an effect to an innate, set, grace, hell, or random role. The data test injects a real foreign-pool effect in each of nine equipment columns and six rarities. |
| `Place`, `DrawnGroupsDoNotRepeat`, `DrawnMasksDoNotOverlap` | `AffixState::check` and `observe_group` track prior occupied groups and masks. Innate and drawn roles reserve the group and masks. Set and grace reserve only their masks. The unit test replays group equality and both mask words. |
| `RandomDrawsRespectCapacity`, `SpecialNeverConsumesCapacity` | `AffixState::consume_category` accounts for innate, hell, and random entries. Set and grace skip the category budget. Normal generation and record audit use the same checks. The matrix probes exact capacity and one over it. |
| `Fallback`, `PreferredDrawRespectsSlotCategory` | `PreparedItem::generate` applies `RandomDrawPhase::PreferredCategory` for ordinary draws, and moves to `Fallback` after an empty candidate list. The shared exclusion and capacity guards apply in both draws. |
| `Refuse`, `Finish`, `UncertainRecordIsNeverNatural` | `AuditRoute` and `RecordVerdict` distinguish proved conflicts, unsupported tables or alternate routes, and agreement with standard-route rules. The protected save path can report a separate positive exact-replay witness. The alternate-route fixture checks pending without a witness. |
| `WeightColumnMatchesSlot`, `MissingSkillStateIsNeverNatural` | The native marker selects the restricted column for one slot. An ordinary slot on the same item retains its template column. The injected fault applies skill weights to both random positions. The audit reports missing skill evidence for the affected slot and the seed generator refuses unsupported restricted pools. |
| `EnvironmentMatchesCandidate` | `EffectEnvironment::allows` chooses a single runtime lane. The audit intersects `PossibleEnvironments` across generated random and hell slots. |
| `ReplaceSoulAffix`, `ReplacementPreservesSlotMarker`, `ReplacementChangesGroup`, `ReplacementGroupIsUnlocked` | `soul_core_replacement_pool` removes the target before charging category budgets, excludes its old group, and checks each group's unlock. `StarPolicy` uses the persisted marker on soul-core random slots. The original guard, writer and normalizer exercise the corresponding boundaries. |
| `StartSoulOffers`, `DrawSoulOffer`, `FinishSoulOffers`, `SoulOfferGroupsAreUnique`, `SoulOffersRespectLimit` | `EquipmentGenerator::soul_core_replacement_offers` replays the original seed plus counter, removes the selected group after each draw, and stops at five offers or pool exhaustion. The model explores arbitrary draw order and empty, short, and longer pools. The resource-backed oracle compares effect IDs and rolls against the original instructions. The live fixture checks the five ordered pairs recorded in the game menu. |
| `ReviewStaticAffixes`, `StaticApprovalRequiresMatchingValue` | The inventory review accepts supported slot and coexistence constraints without requiring the acquisition seed. The saved value must be the normalized value for its saved roll. The model tests two valid roll/value pairs, a swapped pair, and a value inside the numerical range that neither roll can produce. |
| `ReplayAffixes`, `NaturalRequiresValidReview`, `SourceBonusRequiresDrop`, `DifficultyPromotionRequiresDrop` | Explicit generation replay checks the exact candidate and its context. Drop and conversion can use either or both low promotion bits. Faults try to approve a failed replay and apply the difficulty multiplier to an award. |
| `RefreshSoulOffers`, `SoulCounterTracksActions`, `RefreshKeepsAffix` | Native menu commands `0x20C926C` and `0x20C92B8` were run on the captured before-record under controlled currency and storage inputs. Refresh changes only the counter. Commit changes the target and advances the same counter. The deliberate fault writes an affix during refresh. |
| `ResolveDropGrace`, `GracePreferenceConsumesOneDraw` | `prepare_drop_with_grace_preference` and `choose_grace` keep the extra draw when the preferred row is eligible and the roll misses. The raw native preference gate and ten retained drops cover the eligible branches, while the deliberate model fault omits the draw on a miss. |
| `ScrollPreferenceRequiresEligibleDraw`, `UnboundOverrideIsPending` | Ordinary enemy replay checks the hash-verified same-class scroll rule table, the prepared grace-row weight and the complete draw result. The applied stat is version-bound, with the original additional draw on a miss. A forced threshold without a proven caller remains pending. Faults try accepting the scroll route without that draw and accepting the unbound override. |
| Editor projection | `runtime.equipment_rules` supplies the same item-specific capacity, role pools, and fixed-effect keys. The editor binds the ready rules to the current draft identity and displays conflicts and missing evidence as advisory findings. The browser test exercises a wrong-slot edit, conflicting groups, the draft verdict, dispatch through the existing write path, and revert. |

The model uses one logical sequence with a fixed special slot, a hell slot,
an innate slot, and two draws. Its synthetic effect names and slot constraints
exercise the guard structure. Native positions depend on item columns, slot
role, rarity, progression, promotion, and route. Records may store slots in
a different physical order. The legality scanner recovers content-based
roles before applying the native placement order.

The standard audit aggregates reachable progression. Forge uses the default
lottery on the supported item modes. Enemy replay takes explicit area,
environment, promotion, and an optional preferred-grace input. A saved item
omits those source inputs. The unchanged default entry still reproduces the
standard-route corpus.
Records requiring a restricted skill pool need the player's eligible skill
state. Soul-core replacement has a separate candidate transition using the
remaining groups and capacity, a per-group unlock, and the original slot
marker. Committed replacement records and preview draws have separate evidence.
The seeded offline oracle executes the original seed, RNG, selection, roll and
append instructions with controlled pools and the 24-row resource-backed
fixture pool. The PC v2.02 menu capture records the prior item, third physical
slot, progression, runtime flags, group unlocks and five ordered offers for one
preview. `live_soul_core_offers_replay_in_original_draw_order` in the
`equipment_legality` test target replays that capture from
`crates/nioh3-data/tests/fixtures/soul_core_offers_v202.json`.

The inventory compares every bit owned by the original initializer in all
seven physical slots, and checks the full stored seed. Uninitialized
padding is masked. Ordinary and mode-3 sources, reachable scroll rule
combinations, equipped item discovery and character content grants enter
the same replay. The two secondary enemy reward thresholds require the
correct kind of independently spawned enemy and a positive-weight
candidate in its original item pool. The region check on a hell conversion
and the separate reward eligibility guards are both explicit.

`PostRequiresVerifiedTransition` binds a reproduced predecessor, writable
slot, actual offer and writer counter. The regular smith list picks a
group winner without using the initial rarity weight. Grace tempering
uses a separate scoped draw and the saved grace-access tier. Tempering
keeps the counter. A paid soul refresh keeps the slots and advances the
counter. Committing changes one offered slot and advances the counter.
Stored soul histories can be replayed over multiple commits. A search
miss keeps a compatible final item pending. The encrypted endpoint is
covered for the acquired/unacquired and content-granted/ungranted states,
as well as original ordinary, grace and soul-core writer outputs.
The retained historical soul fixture also has two distinct operation
sequences that produce the same final 240 bytes.

## Verification

Run the model and its declared faults with the repository runner.

```powershell
pwsh -NoProfile -File tools/check_models.ps1 -Model EquipmentAffixLegality -Java 'D:/Nioh3_v080_deliverables/tools/java/jdk-21.0.13+9-jre/bin/java.exe' -Evidence 'D:/Nioh3_v080_deliverables/deliverables/equipment-route-live-pc202-20261129/drop-call-graph/audit-model-repeat'
```

The saved campaign and both regular/forced reward streams share
`PickOrdinaryScroll`, `MergeToChallenge` and `AdmitMissionEnemy`.
`SavedRankControlsReinforcement` binds the two progress rolls to
the character high-water rank and the original +3 branch.
`StartCampaignCore` and `IssueCampaignCore` require the preceding
slots and the final collection-group grade. The provisional rarity
still determines the core's generated level. `CoreMenusRequireCumulativeFunds`
charges each refresh and commit against what remains in the wallet.
The Rust replay and the original traces use the actual monetary values.

The current normal run reached 1,759,686 distinct states at depth 20. Each of the
61 controls produced its named invariant violation. The capacity counterexample placed a
set, a hell effect, and an innate effect, then accepted a draw in an already
spent category. The canonical configuration and the traces are in the
retained model receipts. `ConstructorOnlyIsPending` rejects an explicit replay
verdict when only the item builder matches. `StaticApprovalRequiresMatchingValue`
rejects a value that cannot come from the stored roll.

The Rust matrix reads 165,240 native capacity cells across 1,620 item IDs
and six rarities, checks 54 foreign-pool placements, and requires the
18,408 nonempty records in its supported generation sample to pass. It also checks 1,048
at-capacity and 1,048 one-over-capacity records, along with the captured
natural record fixture in the same test target. The protected worker has a
synthetic-save write and reload test. The three-language browser flow uses
the production frontend bundle and a scripted bridge. Live editing and saving
through the editor and packaged acceptance remain open.
