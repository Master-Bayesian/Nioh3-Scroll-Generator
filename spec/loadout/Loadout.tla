----------------------------- MODULE Loadout -----------------------------
EXTENDS Naturals
CONSTANTS
    Pin, SaveOnly, Once, Decoded, Scope, Fence, ResolveChoices, RespectSelection,
    EmptyOnly, LocalOnly, TargetProfileOnly, SingleTx,
    AllowEquipOnRuntime, AllowEquipOnStorage, AllowEquipIncomplete,
    AllowEquipMissing, AllowEquipIneligible, AllowEquipAmbiguous,
    AllowEquipIncompatible, AllowEquipUnsupported, AllowEquipNoOpCommit,
    AllowEquipReviewReuse, AllowEquipDiscardLeak, AllowEquipWrongKind,
    AllowEquipWithoutBackup, AllowEquipSplitTx, AllowEquipDoubleCommit,
    AllowEquipCoreClobber, AllowEquipOnmyoClobber, AllowEquipOtherSlot,
    AllowEquipRestoreDrift, AllowEquipSwitchLeak, AllowEquipFalseRecovery,
    AllowEquipAllCoreBlocked, AllowEquipAllWithoutOptIn, AllowEquipAllSerialLeak

VARIABLES
    phase, source, reviewed, live, opaque, commits, touched, bypass,
    ambiguous, optedOut, selected, writeKind, slotOccupied, allLocalOwned,
    wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx,
    token, equipReason, equipScope, equipOptIn, tx

choices == <<ambiguous, optedOut, selected, slotOccupied, allLocalOwned>>
effects == <<touched, wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>
vars == <<phase, source, reviewed, live, opaque, commits, bypass,
          choices, effects, writeKind, token, equipReason, equipScope, equipOptIn, tx>>

\* Abstract transaction for one owned plan. "changed" is the set of regions
\* different from its preimage. "outcome" is hidden until receipt recovery.
NoTx == [kind |-> "none", backups |-> 0, replacements |-> 0,
         changed |-> {}, outcome |-> "none"]
EquipScope == {"activeGearAndScrolls", "heldWorn", "meleeClamp", "hellBindings", "checksum"}
EquipCoreScope == {"soulCores", "preparedOnmyo", "coreSerials", "seenItems"}
EquipAllScope == EquipScope \cup EquipCoreScope
EquipChanges == (IF equipScope = "all" THEN EquipAllScope ELSE EquipScope)
    \cup (IF AllowEquipCoreClobber THEN {"soulCores"} ELSE {})
    \cup (IF AllowEquipOnmyoClobber THEN {"preparedOnmyo"} ELSE {})
    \cup (IF AllowEquipAllSerialLeak THEN {"coreSerials", "seenItems"} ELSE {})
    \cup (IF AllowEquipOtherSlot THEN {"otherSlot"} ELSE {})

Init ==
    /\ phase = "idle"
    /\ source = 0
    /\ reviewed = 0
    /\ live = FALSE
    /\ opaque = FALSE
    /\ commits = 0
    /\ touched = FALSE
    /\ bypass = FALSE
    /\ ambiguous = FALSE
    /\ optedOut = FALSE
    /\ selected = FALSE
    /\ writeKind = "none"
    /\ slotOccupied = FALSE
    /\ allLocalOwned = FALSE
    /\ wroteOccupied = FALSE
    /\ wroteUnowned = FALSE
    /\ leakedForeignProfile = FALSE
    /\ splitTx = FALSE
    /\ token = "none"
    /\ equipReason = "none"
    /\ equipScope = "none"
    /\ equipOptIn = FALSE
    /\ tx = NoTx

Read ==
    /\ phase = "idle"
    /\ phase' = "view"
    /\ live' \in BOOLEAN
    /\ UNCHANGED <<source, reviewed, opaque, commits, bypass, choices, effects,
                   writeKind, token, equipReason, equipScope, equipOptIn, tx>>

Review ==
    /\ phase \in {"view", "recheck"}
    /\ (~live \/ ~SaveOnly)
    /\ opaque' \in BOOLEAN
    /\ (~opaque' \/ ~Decoded)
    /\ phase' = "review"
    /\ token' = "fresh"
    /\ reviewed' = source
    /\ ambiguous' \in BOOLEAN
    /\ optedOut' = FALSE
    /\ selected' \in BOOLEAN
    /\ slotOccupied' \in BOOLEAN
    /\ allLocalOwned' \in BOOLEAN
    /\ UNCHANGED <<live, source, commits, bypass, effects, writeKind, equipReason, equipScope, equipOptIn, tx>>

Deselect ==
    /\ phase = "review"
    /\ selected
    /\ selected' = FALSE
    /\ optedOut' = TRUE
    /\ UNCHANGED <<phase, source, reviewed, live, opaque, commits, bypass,
                   ambiguous, writeKind, slotOccupied, allLocalOwned,
                   effects, token, equipReason, equipScope, equipOptIn, tx>>

Recheck ==
    /\ phase = "review"
    /\ ambiguous' \in BOOLEAN
    /\ (selected' = FALSE \/ selected' = selected \/ (~RespectSelection /\ selected' = TRUE))
    /\ UNCHANGED <<phase, source, reviewed, live, opaque, commits, bypass,
                   optedOut, writeKind, slotOccupied, allLocalOwned,
                   effects, token, equipReason, equipScope, equipOptIn, tx>>

\* A replacement review supersedes the prior token. Prepare takes that token
\* before revalidating the generation and issuing a single owned plan.
Stage(kind) ==
    /\ phase = "review"
    /\ token = "fresh"
    /\ source' \in {0, 1}
    /\ (~Pin \/ source' = reviewed)
    /\ phase' = "prepared"
    /\ writeKind' = kind
    /\ token' = IF kind = "equip" /\ AllowEquipReviewReuse THEN "fresh" ELSE "spent"
    /\ UNCHANGED <<reviewed, live, opaque, commits, bypass, choices, effects>>

Prepare ==
    /\ selected
    /\ (~ResolveChoices \/ ~ambiguous)
    /\ Stage("items")
    /\ UNCHANGED <<equipReason, equipScope, equipOptIn, tx>>

PreparePreset ==
    /\ (~ResolveChoices \/ ~ambiguous)
    /\ (~EmptyOnly \/ ~slotOccupied)
    /\ (~LocalOnly \/ allLocalOwned)
    /\ Stage("preset")
    /\ UNCHANGED <<equipReason, equipScope, equipOptIn, tx>>

\* A representative first blocker suffices because readiness requires an
\* empty blocker set. Only active positions are relevant, unlike a preset.
EquipReasons ==
    IF ambiguous THEN {"ambiguous_matches"}
    ELSE {"ready", "items_in_storage", "coverage_incomplete", "missing_items",
          "ineligible_items", "equip_incompatible", "no_changes", "unsupported_feature"}

EquipAllReasons ==
    IF ambiguous THEN {"ambiguous_matches"}
    ELSE EquipReasons \cup {"core_blocked"}

Admitted(reason) ==
    CASE reason = "ready"               -> TRUE
      [] reason = "items_in_storage"    -> AllowEquipOnStorage
      [] reason = "coverage_incomplete" -> AllowEquipIncomplete
      [] reason = "missing_items"       -> AllowEquipMissing
      [] reason = "ineligible_items"    -> AllowEquipIneligible
      [] reason = "ambiguous_matches"   -> AllowEquipAmbiguous
      [] reason = "equip_incompatible"  -> AllowEquipIncompatible
      [] reason = "no_changes"          -> AllowEquipNoOpCommit
      [] reason = "unsupported_feature" -> AllowEquipUnsupported
      [] reason = "core_blocked"        -> AllowEquipAllCoreBlocked
      [] OTHER                          -> FALSE

PrepareEquip ==
    /\ (~live \/ AllowEquipOnRuntime)
    /\ Stage("equip")
    /\ \E sc \in {"gear", "all"} :
         /\ equipScope' = sc
         /\ IF sc = "all"
            THEN /\ equipOptIn' \in BOOLEAN
                 /\ (equipOptIn' \/ AllowEquipAllWithoutOptIn)
                 /\ equipReason' \in EquipAllReasons
            ELSE /\ equipOptIn' = FALSE
                 /\ equipReason' \in EquipReasons
         /\ Admitted(equipReason')
    /\ tx' = [NoTx EXCEPT !.kind = IF AllowEquipWrongKind THEN "install" ELSE "edit"]

RejectEquip ==
    /\ phase = "review" /\ token = "fresh" /\ ~live
    /\ equipReason' \in EquipAllReasons
    /\ ~Admitted(equipReason')
    /\ phase' = "refused"
    /\ token' = "spent"
    /\ UNCHANGED <<source, reviewed, live, opaque, commits, bypass, choices,
                   effects, writeKind, equipScope, equipOptIn, tx>>

\* Closing a review or changing mode invalidates the old plan. A retained
\* on-screen review must obtain a new worker token before another prepare.
DropPlan(nextPhase, leak) ==
    /\ phase = "prepared"
    /\ phase' = nextPhase
    /\ writeKind' = IF writeKind = "equip" /\ leak THEN "equip" ELSE "none"
    /\ equipScope' = "none"
    /\ equipOptIn' = FALSE
    /\ tx' = NoTx
    /\ equipReason' = "none"
    /\ UNCHANGED <<source, reviewed, live, opaque, commits, bypass, choices, effects, token>>

Discard    == DropPlan("view", AllowEquipDiscardLeak)
SwitchMode == DropPlan("recheck", AllowEquipSwitchLeak)

\* One edit backed by its checkpoint, one replacement, optional rollback
\* of our own installed bytes. A pre-install refusal performs no replacement.
FinishEquip(result) ==
    IF result = "refused"
    THEN [tx EXCEPT !.outcome = result]
    ELSE [tx EXCEPT !.outcome = result,
                    !.backups = IF AllowEquipWithoutBackup THEN 0 ELSE 1,
                    !.replacements = IF AllowEquipSplitTx THEN 2 ELSE 1,
                    !.changed = IF result = "restored" /\ ~AllowEquipRestoreDrift
                                THEN {} ELSE EquipChanges]

Commit ==
    /\ (phase = "prepared" \/
        (phase = "unknown" /\ (~Once \/ (writeKind = "equip" /\ AllowEquipDoubleCommit))))
    /\ commits < 2
    /\ commits' = commits + 1
    /\ \E result \in (IF writeKind = "equip" THEN {"done", "refused", "restored"}
                       ELSE {"done", "refused"}) :
          /\ phase' \in {"unknown", result}
          /\ tx' = IF writeKind = "equip" THEN FinishEquip(result)
                   ELSE [tx EXCEPT !.outcome = result]
    /\ touched' = (touched \/ ~Scope)
    /\ wroteOccupied' = (wroteOccupied \/ (writeKind = "preset" /\ slotOccupied))
    /\ wroteUnowned' = (wroteUnowned \/ (writeKind = "preset" /\ ~allLocalOwned))
    /\ leakedForeignProfile' = (leakedForeignProfile \/ (writeKind = "preset" /\ ~TargetProfileOnly))
    /\ splitTx' = (splitTx \/ (writeKind = "preset" /\ ~SingleTx))
    /\ UNCHANGED <<source, reviewed, live, opaque, bypass, choices, writeKind, token, equipReason, equipScope, equipOptIn>>

\* save.operation can keep waiting or reveal only this operation's outcome.
Recover ==
    /\ phase = "unknown"
    /\ phase' \in (IF writeKind = "equip" /\ AllowEquipFalseRecovery
                  THEN {tx.outcome, "unknown", "done"} ELSE {tx.outcome, "unknown"})
    /\ UNCHANGED <<source, reviewed, live, opaque, commits, bypass, choices,
                   effects, writeKind, token, equipReason, equipScope, equipOptIn, tx>>

Refresh ==
    /\ (phase \in {"done", "refused", "restored", "view", "review", "recheck", "prepared"}
        \/ (phase = "unknown" /\ ~Fence))
    /\ bypass' = (bypass \/ phase = "unknown")
    /\ phase' = "idle"
    /\ source' = 1 - source
    /\ commits' = 0
    /\ writeKind' = "none"
    /\ token' = "none"
    /\ tx' = NoTx
    /\ equipReason' = "none"
    /\ equipScope' = "none"
    /\ equipOptIn' = FALSE
    /\ UNCHANGED <<reviewed, live, opaque, choices, effects>>

Next ==
    Read \/ Review \/ Deselect \/ Recheck
    \/ Prepare \/ PreparePreset \/ PrepareEquip \/ RejectEquip \/ Discard \/ SwitchMode
    \/ Commit \/ Recover \/ Refresh

Spec == Init /\ [][Next]_vars

ResolvedBeforePrepare  == phase = "prepared" => ~ambiguous
NoSilentSelection      == optedOut => ~selected
SameReviewedSource     == phase = "prepared" => source = reviewed
NoRuntimeMutation      == live => commits = 0
NoDuplicateCommit      == commits <= 1
NoOpaqueImport         == ~opaque
UnchangedUnselected    == ~touched
RecoveryBlocksWrite    == ~bypass
EmptySlotOnly          == ~wroteOccupied
VerifiedLocalOwnership == ~wroteUnowned
NoForeignProfileLeak   == ~leakedForeignProfile
AtomicPresetCommit     == ~splitTx

ReviewConsumedOnce     == (token = "fresh") <=> (phase = "review")
DiscardClearsPlan      == phase \in {"view", "recheck"} => writeKind = "none" /\ equipScope = "none" /\ ~equipOptIn /\ tx = NoTx
EquipSaveOnly          == writeKind = "equip" => ~live
EquipHeldOnly          == writeKind = "equip" => equipReason # "items_in_storage"
EquipHasChanges        == writeKind = "equip" => equipReason # "no_changes"
EquipReady             == writeKind = "equip" => equipReason = "ready"
EquipEditPlan          == writeKind = "equip" => tx.kind = "edit"
EquipBackedUp          == tx.replacements > 0 => tx.backups = 1
AtomicEquipCommit      == writeKind = "equip" =>
    IF tx.outcome \in {"done", "restored"} THEN tx.replacements = 1
    ELSE tx.replacements = 0 /\ tx.changed = {}
EquipPreservesCores    == equipScope # "all" => "soulCores" \notin tx.changed
EquipPreservesOnmyo    == equipScope # "all" => "preparedOnmyo" \notin tx.changed
EquipScopeOnly         == tx.changed \subseteq (IF equipScope = "all" THEN EquipAllScope ELSE EquipScope)
EquipAllRequiresOptIn  == equipScope = "all" => equipOptIn
EquipRestoreExact      == tx.outcome = "restored" => tx.changed = {}
EquipReceiptMatches    == writeKind = "equip" /\ phase \in {"done", "restored", "refused"}
                          => phase = tx.outcome
=============================================================================
