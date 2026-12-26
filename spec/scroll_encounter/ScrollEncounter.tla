------------------------ MODULE ScrollEncounter ------------------------
EXTENDS Naturals

CONSTANTS CheckFresh, CheckTerrain, CheckSession, CheckMission, CheckTable,
          KeepOwner, KeepDuplicates

\* One attempted replacement. A good draft has 25 equal keys and 25 unique
\* tasks. Time between a status reply, stop and start is nondeterministic.
VARIABLES phase, input, fresh, owner, prior, pending, attempt, applied,
          matched, changedRank, rankScope, count, terrain, lost

vars == <<phase, input, fresh, owner, prior, pending, attempt, applied,
          matched, changedRank, rankScope, count, terrain, lost>>
Inputs == {"valid", "terrain", "unsupported", "mixed", "invalid"}
Phases == {"draft", "status", "stop", "ready", "install", "armed",
           "observed", "rejected", "recovery", "restored"}
priorStates == {"clear", "active", "unknown"}
session == <<owner, prior, pending>>
effect == <<applied, matched, changedRank, rankScope, count>>

Init ==
    /\ phase = "draft" /\ input \in Inputs /\ fresh = TRUE
    /\ prior \in priorStates /\ pending \in BOOLEAN
    /\ owner = (prior # "clear")
    /\ attempt = FALSE /\ terrain = FALSE /\ lost = FALSE
    /\ applied = FALSE /\ matched = FALSE /\ changedRank = FALSE
    /\ rankScope = FALSE /\ count = 0

Invalidate ==
    /\ phase \in {"draft","status","stop","ready"} /\ fresh
    /\ fresh' = FALSE
    /\ UNCHANGED <<phase, input, session, attempt, effect, terrain, lost>>

Preview ==
    /\ phase = "draft"
    /\ phase' = IF (fresh \/ ~CheckFresh) /\ (input = "valid" \/
                  (input = "terrain" /\ ~CheckTerrain)) THEN "status" ELSE "rejected"
    /\ UNCHANGED <<fresh, input, session, attempt, effect, terrain, lost>>

Status ==
    /\ phase = "status"
    /\ phase' = IF (CheckSession /\ (pending \/ prior = "unknown")) \/
                    (CheckFresh /\ ~fresh) THEN "rejected"
                ELSE IF prior = "active" THEN "stop" ELSE "ready"
    /\ UNCHANGED <<fresh, input, session, attempt, effect, terrain, lost>>

StopPrior(ok) ==
    /\ phase = "stop"
    /\ IF ok /\ (fresh \/ ~CheckFresh)
          THEN /\ phase' = "ready" /\ prior' = "clear" /\ owner' = FALSE
          ELSE /\ phase' = "rejected" /\ UNCHANGED <<prior, owner>>
    /\ UNCHANGED <<fresh, input, pending, attempt, effect, terrain, lost>>

Start ==
    /\ phase = "ready"
    /\ IF fresh \/ ~CheckFresh
          THEN /\ phase' = "install" /\ owner' = TRUE /\ attempt' = TRUE
               /\ terrain' = (input = "terrain")
          ELSE /\ phase' = "rejected" /\ UNCHANGED <<owner, attempt, terrain>>
    /\ UNCHANGED <<fresh, input, prior, pending, effect, lost>>

Armed ==
    /\ phase = "install" /\ phase' = "armed"
    /\ UNCHANGED <<fresh, input, session, attempt, effect, terrain, lost>>

\* Scope models the terminal pair, input rank, table identity and active manager.
Enter(hit, scope) ==
    /\ phase \in {"armed","observed"}
    /\ matched' = hit /\ applied' = (hit \/ ~CheckMission)
    /\ count' = IF applied' THEN IF KeepDuplicates THEN 25 ELSE 1 ELSE 0
    /\ rankScope' = scope
    /\ changedRank' = (applied' /\ (scope \/ ~CheckTable))
    /\ phase' = IF applied' THEN "observed" ELSE phase
    /\ UNCHANGED <<fresh, input, session, attempt, terrain, lost>>

\* Stop and failed grouped installation use the same reverse-order recovery.
Restore(confirmed) ==
    /\ phase \in {"install","armed","observed","recovery"}
    /\ phase' = IF confirmed THEN "restored" ELSE "recovery"
    /\ owner' = (~confirmed /\ KeepOwner)
    /\ lost' = (lost \/ (~confirmed /\ ~owner'))
    /\ UNCHANGED <<fresh, input, prior, pending, attempt, terrain, effect>>

Next ==
    \/ Preview \/ Invalidate \/ Status \/ Start \/ Armed
    \/ \E ok \in BOOLEAN : StopPrior(ok) \/ Restore(ok)
    \/ \E hit, scope \in BOOLEAN : Enter(hit, scope)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ phase \in Phases /\ input \in Inputs /\ prior \in priorStates
    /\ count \in {0,1,25}
    /\ {fresh, owner, pending, attempt, applied, matched, changedRank,
        rankScope, terrain, lost} \subseteq BOOLEAN
FreshAtStart == attempt => fresh
OriginalTerrain == ~terrain
ConfirmedStop == attempt => (prior = "clear" /\ ~pending)
NoCrossMissionEdit == applied => matched
OnlyScopedRank == changedRank => rankScope
NoLostOwner == ~lost /\ (phase = "recovery" => owner)
NoCollapsedRoster == applied => count = 25

=============================================================================
