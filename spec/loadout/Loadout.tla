----------------------------- MODULE Loadout -----------------------------
EXTENDS Naturals
CONSTANTS
    Pin, SaveOnly, Once, Decoded, Scope, Fence, ResolveChoices, RespectSelection,
    EmptyOnly, LocalOnly, TargetProfileOnly, SingleTx

VARIABLES
    phase, source, reviewed, live, opaque, commits, touched, bypass,
    ambiguous, optedOut, selected,
    writeKind, slotOccupied, allLocalOwned,
    wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx

vars == <<phase, source, reviewed, live, opaque, commits, touched, bypass,
          ambiguous, optedOut, selected,
          writeKind, slotOccupied, allLocalOwned,
          wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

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

\* Index/detail captures bind a generation. Review is a closed save-only import.
Read ==
    /\ phase = "idle"
    /\ phase' = "view"
    /\ live' \in BOOLEAN
    /\ UNCHANGED <<source, reviewed, opaque, commits, touched, bypass,
                   ambiguous, optedOut, selected,
                   writeKind, slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

Review ==
    /\ phase = "view"
    /\ (~live \/ ~SaveOnly)
    /\ opaque' \in BOOLEAN
    /\ (~opaque' \/ ~Decoded)
    /\ phase' = "review"
    /\ reviewed' = source
    /\ ambiguous' \in BOOLEAN
    /\ optedOut' = FALSE
    /\ selected' \in BOOLEAN
    /\ slotOccupied' \in BOOLEAN
    /\ allLocalOwned' \in BOOLEAN
    /\ writeKind' = "none"
    /\ UNCHANGED <<live, source, commits, touched, bypass,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

Deselect ==
    /\ phase = "review"
    /\ selected
    /\ selected' = FALSE
    /\ optedOut' = TRUE
    /\ UNCHANGED <<phase, source, reviewed, live, opaque, commits, touched, bypass,
                   ambiguous, writeKind, slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

Recheck ==
    /\ phase = "review"
    /\ ambiguous' \in BOOLEAN
    /\ (selected' = FALSE \/ selected' = selected \/ (~RespectSelection /\ selected' = TRUE))
    /\ UNCHANGED <<phase, source, reviewed, live, opaque, commits, touched, bypass,
                   optedOut, writeKind, slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

\* Only a revalidated subset reaches plan_character_edit or plan_install_many.
Prepare ==
    /\ phase = "review"
    /\ phase' = "prepared"
    /\ selected
    /\ (~ResolveChoices \/ ~ambiguous)
    /\ source' \in {0, 1}
    /\ (~Pin \/ source' = reviewed)
    /\ writeKind' = "items"
    /\ UNCHANGED <<reviewed, live, opaque, commits, touched, bypass,
                   ambiguous, optedOut, selected,
                   slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

\* Module A: Shrine Battle Preparation empty-slot write + lock (save.prepare_loadout_preset).
PreparePreset ==
    /\ phase = "review"
    /\ phase' = "prepared"
    /\ (~ResolveChoices \/ ~ambiguous)
    /\ (~EmptyOnly \/ ~slotOccupied)
    /\ (~LocalOnly \/ allLocalOwned)
    /\ source' \in {0, 1}
    /\ (~Pin \/ source' = reviewed)
    /\ writeKind' = "preset"
    /\ UNCHANGED <<reviewed, live, opaque, commits, touched, bypass,
                   ambiguous, optedOut, selected,
                   slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

\* Explicit plan discard (save.discard on tab/slot/name edit or modal cancel):
\* clears prepared state so a fresh review is required before preparing again.
Discard ==
    /\ phase = "prepared"
    /\ phase' = "view"
    /\ writeKind' = "none"
    /\ UNCHANGED <<source, reviewed, live, opaque, commits, touched, bypass,
                   ambiguous, optedOut, selected,
                   slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

\* Existing atomic SavePlan commit (save.commit), including the lost-response case.
Commit ==
    /\ (phase = "prepared" \/ (phase = "unknown" /\ ~Once))
    /\ commits < 2
    /\ commits' = commits + 1
    /\ phase' \in {"unknown", "done", "refused"}
    /\ touched' = (touched \/ ~Scope)
    /\ wroteOccupied' = (wroteOccupied \/ (writeKind = "preset" /\ slotOccupied))
    /\ wroteUnowned' = (wroteUnowned \/ (writeKind = "preset" /\ ~allLocalOwned))
    /\ leakedForeignProfile' = (leakedForeignProfile \/ (writeKind = "preset" /\ ~TargetProfileOnly))
    /\ splitTx' = (splitTx \/ (writeKind = "preset" /\ ~SingleTx))
    /\ UNCHANGED <<source, reviewed, live, opaque, bypass, ambiguous, optedOut, selected,
                   writeKind, slotOccupied, allLocalOwned>>

\* save.operation observes the same receipt. Acknowledgement requires refresh.
Recover ==
    /\ phase = "unknown"
    /\ phase' \in {"done", "refused", "unknown"}
    /\ UNCHANGED <<source, reviewed, live, opaque, commits, touched, bypass,
                   ambiguous, optedOut, selected,
                   writeKind, slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

Refresh ==
    /\ (phase \in {"done", "refused", "view", "review", "prepared"} \/ (phase = "unknown" /\ ~Fence))
    /\ bypass' = (bypass \/ phase = "unknown")
    /\ phase' = "idle"
    /\ source' = 1 - source
    /\ commits' = 0
    /\ writeKind' = "none"
    /\ UNCHANGED <<reviewed, live, opaque, touched, ambiguous, optedOut, selected,
                   slotOccupied, allLocalOwned,
                   wroteOccupied, wroteUnowned, leakedForeignProfile, splitTx>>

Next ==
    Read \/ Review \/ Deselect \/ Recheck
    \/ Prepare \/ PreparePreset \/ Discard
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
=============================================================================
