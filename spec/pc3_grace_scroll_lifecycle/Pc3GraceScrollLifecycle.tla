----------------------- MODULE Pc3GraceScrollLifecycle -----------------------
EXTENDS Naturals

CONSTANTS
    DisableSevenSlotGuard,
    UnsyncedEditorPatch,
    AllowR4MergeGraceAppend

VARIABLES
    kind,
    grade,
    rev,
    markedGrace,
    unmarkedGrace,
    hasId1,
    defiled,
    inPenance,
    origGrade,
    origMarked,
    origUnmarked,
    migrationADone,
    entitlement9,
    slots

vars == <<
    kind, grade, rev, markedGrace, unmarkedGrace, hasId1,
    defiled, inPenance, origGrade, origMarked, origUnmarked,
    migrationADone, entitlement9, slots
>>

Init ==
    \/ /\ kind = "equipment"
       /\ grade \in {3, 4}
       /\ rev = 1
       /\ markedGrace \in (IF grade = 4 THEN {0, 1} ELSE {0})
       /\ unmarkedGrace = 0
       /\ hasId1 = FALSE
       /\ defiled = "none"
       /\ inPenance = FALSE
       /\ origGrade = 3
       /\ origMarked = 0
       /\ origUnmarked = 0
       /\ migrationADone = FALSE
       /\ entitlement9 = TRUE
       /\ slots = 5
    \/ /\ kind = "scroll"
       /\ grade = 4
       /\ rev \in {1, 2}
       /\ markedGrace = 0
       /\ unmarkedGrace = 0
       /\ hasId1 = TRUE
       /\ defiled = "none"
       /\ inPenance = FALSE
       /\ origGrade = 3
       /\ origMarked = 0
       /\ origUnmarked = 0
       /\ migrationADone = FALSE
       /\ entitlement9 = TRUE
       /\ slots \in {5, 6}

\* Equipment: 0x1EE44A0 (bits 10+30) and 0x2505AA8 / 0x34762C (bit 10 only).
ManualDefile ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ defiled = "none"
    /\ defiled' = "manual"
    /\ UNCHANGED <<kind, grade, rev, markedGrace, unmarkedGrace, hasId1, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

RandomDefile ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ defiled = "none"
    /\ defiled' = "random"
    /\ UNCHANGED <<kind, grade, rev, markedGrace, unmarkedGrace, hasId1, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Equipment: 0x1EE400C purify; 0x202846 checks all 7 slots for +0x0E & 0x02 before appending.
ShuraPurify ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ defiled # "none"
    /\ \E nextGrade \in grade..5 :
        /\ grade' = nextGrade
        /\ defiled' = "none"
        /\ (
            \/ (nextGrade > grade /\ nextGrade >= 4 /\ (DisableSevenSlotGuard \/ markedGrace = 0) /\ markedGrace < 2 /\ markedGrace' = markedGrace + 1)
            \/ markedGrace' = markedGrace
           )
    /\ UNCHANGED <<kind, rev, unmarkedGrace, hasId1, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Equipment: 0x1EE43EC cleanup clears defilement bits.
ShuraCleanup ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ defiled # "none"
    /\ defiled' = "none"
    /\ UNCHANGED <<kind, grade, rev, markedGrace, unmarkedGrace, hasId1, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Equipment: 0x241FA60 / 0x240FCAC / 0x23F9800 Stone of Penance escrow (`E & 0x6F` preserves roles).
PenanceDeposit ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ defiled = "none"
    /\ origGrade' = grade
    /\ origMarked' = markedGrace
    /\ origUnmarked' = unmarkedGrace
    /\ inPenance' = TRUE
    /\ \E nextGrade \in grade..5 :
        /\ grade' = nextGrade
        /\ (
            \/ (nextGrade >= 4 /\ (nextGrade > grade \/ grade = 5) /\ (DisableSevenSlotGuard \/ markedGrace = 0) /\ markedGrace < 2 /\ markedGrace' = markedGrace + 1)
            \/ markedGrace' = markedGrace
           )
    /\ UNCHANGED <<kind, rev, unmarkedGrace, hasId1, defiled, migrationADone, entitlement9, slots>>

PenanceStageUp ==
    /\ kind = "equipment"
    /\ inPenance
    /\ \E nextGrade \in origGrade..5 :
        /\ grade' = nextGrade
        /\ (
            \/ (nextGrade >= 4 /\ (nextGrade > origGrade \/ origGrade = 5) /\ (DisableSevenSlotGuard \/ origMarked = 0) /\ origMarked < 2 /\ markedGrace' = origMarked + 1)
            \/ markedGrace' = origMarked
           )
    /\ UNCHANGED <<kind, rev, unmarkedGrace, hasId1, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

PenanceClaim ==
    /\ kind = "equipment"
    /\ inPenance
    /\ inPenance' = FALSE
    /\ origGrade' = 3
    /\ origMarked' = 0
    /\ origUnmarked' = 0
    /\ UNCHANGED <<kind, grade, rev, markedGrace, unmarkedGrace, hasId1, defiled, migrationADone, entitlement9, slots>>

PenanceCancel ==
    /\ kind = "equipment"
    /\ inPenance
    /\ grade' = origGrade
    /\ markedGrace' = origMarked
    /\ unmarkedGrace' = origUnmarked
    /\ inPenance' = FALSE
    /\ origGrade' = 3
    /\ origMarked' = 0
    /\ origUnmarked' = 0
    /\ UNCHANGED <<kind, rev, hasId1, defiled, migrationADone, entitlement9, slots>>

\* Equipment: Blacksmith temper preserves role bits; modeled editor patch checks `+0x0E & 0x02` sync.
BlacksmithTemper ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ UNCHANGED vars

EditorPatchGrace ==
    /\ kind = "equipment"
    /\ ~inPenance
    /\ unmarkedGrace = 0
    /\ IF UnsyncedEditorPatch
       THEN /\ unmarkedGrace' = 1
            /\ UNCHANGED markedGrace
       ELSE /\ markedGrace' = IF markedGrace = 0 THEN 1 ELSE markedGrace
            /\ UNCHANGED unmarkedGrace
    /\ UNCHANGED <<kind, grade, rev, hasId1, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Scroll: 0x236F2F4 -> 0x25013A4. `0x25014B7` guards Grace replacement to `old == 3`;
\* R4 -> R5 skips replacing ID 1 (leaving STUCK state). Fault flag simulates entering `0x25014ED`.
ScrollMergeR4ToR5 ==
    /\ kind = "scroll"
    /\ grade = 4
    /\ grade' = 5
    /\ IF AllowR4MergeGraceAppend /\ markedGrace < 2
       THEN markedGrace' = markedGrace + 1
       ELSE UNCHANGED markedGrace
    /\ UNCHANGED <<kind, rev, unmarkedGrace, hasId1, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Scroll: 0x236F0D8 -> 0x250062C Finishing Touches (empty-pool R5 writeback & rev1 R5->R4 clamp).
ScrollEye ==
    /\ kind = "scroll"
    /\ hasId1
    /\ (
        \/ (grade = 4 /\ rev = 2 /\ grade' = 5 /\ UNCHANGED <<hasId1, markedGrace>>)
        \/ (grade \in {4, 5} /\ grade' = (IF rev = 2 THEN 5 ELSE 4) /\ hasId1' = FALSE /\ markedGrace' = (IF markedGrace < 2 THEN markedGrace + 1 ELSE markedGrace))
       )
    /\ UNCHANGED <<kind, rev, unmarkedGrace, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9, slots>>

\* Scroll: 0x236F064 -> 0x2500430 Revision adds one slot up to capacity (R4=6, R5=7).
ScrollAddRevision ==
    /\ kind = "scroll"
    /\ ((grade = 4 /\ slots < 6) \/ (grade = 5 /\ slots < 7))
    /\ slots' = slots + 1
    /\ UNCHANGED <<kind, grade, rev, markedGrace, unmarkedGrace, hasId1, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, entitlement9>>

\* Scroll: 0x23E9E64 -> 0x250000C clamps R5 -> R4 when 0x58129C(9) is false without removing slots.
ScrollLoadNormalizeFalse ==
    /\ kind = "scroll"
    /\ grade = 5
    /\ grade' = 4
    /\ entitlement9' = FALSE
    /\ UNCHANGED <<kind, rev, markedGrace, unmarkedGrace, hasId1, defiled, inPenance, origGrade, origMarked, origUnmarked, migrationADone, slots>>

\* Scroll: 0x1148120 one-shot MigrationA converts R4 ID 1 into one marked Grace.
ScrollMigrationA ==
    /\ kind = "scroll"
    /\ grade = 4
    /\ hasId1
    /\ ~migrationADone
    /\ hasId1' = FALSE
    /\ migrationADone' = TRUE
    /\ markedGrace' = IF markedGrace < 2 THEN markedGrace + 1 ELSE markedGrace
    /\ UNCHANGED <<kind, grade, rev, unmarkedGrace, defiled, inPenance, origGrade, origMarked, origUnmarked, entitlement9, slots>>

Done == UNCHANGED vars

Next ==
    \/ ManualDefile
    \/ RandomDefile
    \/ ShuraPurify
    \/ ShuraCleanup
    \/ PenanceDeposit
    \/ PenanceStageUp
    \/ PenanceClaim
    \/ PenanceCancel
    \/ BlacksmithTemper
    \/ EditorPatchGrace
    \/ ScrollMergeR4ToR5
    \/ ScrollEye
    \/ ScrollAddRevision
    \/ ScrollLoadNormalizeFalse
    \/ ScrollMigrationA
    \/ Done

NoUnmarkedGrace == unmarkedGrace = 0
NoDoubleGrace == markedGrace + unmarkedGrace <= 1
NoGraceAndId1 == ~(kind = "scroll" /\ (markedGrace + unmarkedGrace) > 0 /\ hasId1)
==============================================================================
