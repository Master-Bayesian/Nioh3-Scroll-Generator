------------------------- MODULE Pc3EquipmentLifecycle -------------------------
EXTENDS Naturals, FiniteSets

CONSTANT AllowMixedLanes
VARIABLES input, verdict

Lanes == {"birth", "renormalized"}
Inputs ==
    [identity : {"valid", "unresolved", "contradiction"},
     lane1 : SUBSET Lanes, lane2 : SUBSET Lanes,
     stars : 0..3, eligible : BOOLEAN, advanced : BOOLEAN,
     count : {"fresh", "append", "invalid"}]

Coherent == input.lane1 \cap input.lane2 # {}
Mixed == input.lane1 # {} /\ input.lane2 # {}
HardViolation ==
    \/ input.identity = "contradiction"
    \/ ~(Coherent \/ (AllowMixedLanes /\ Mixed))
    \/ input.stars > 2
    \/ input.stars > 0 /\ ~input.eligible
    \/ input.count = "invalid"
OpenRoute ==
    \/ input.identity = "unresolved"
    \/ input.count = "append"
    \/ input.stars = 2 /\ ~input.advanced

Init == \E facts \in Inputs : input = facts /\ verdict = "unchecked"
Adjudicate ==
    /\ verdict = "unchecked"
    /\ UNCHANGED input
    /\ verdict' = IF HardViolation THEN "unnatural"
                  ELSE IF OpenRoute THEN "unverified"
                  ELSE "natural"
Done == verdict # "unchecked" /\ UNCHANGED <<input, verdict>>
Next == Adjudicate \/ Done

IdentityContradictionIsTerminal ==
    input.identity = "contradiction" => verdict \in {"unchecked", "unnatural"}
NaturalRequiresWholeRecordLane == verdict = "natural" => Coherent
NaturalRequiresClosedCount == verdict = "natural" => input.count = "fresh"
NaturalDualStarRequiresShrineEvidence ==
    verdict = "natural" /\ input.stars = 2 => input.eligible /\ input.advanced
=============================================================================
