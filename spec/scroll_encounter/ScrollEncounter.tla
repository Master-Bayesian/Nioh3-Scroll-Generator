------------------------ MODULE ScrollEncounter ------------------------
EXTENDS Naturals

CONSTANTS CheckFresh, CheckTerrain, CheckSession, CheckMission, CheckTable,
          KeepOwner, KeepDuplicates, ClearBinding, CheckActor, CheckGrowth, DisarmFirst,
          GroupRollback

\* One attempted replacement. A good draft has 25 equal keys and 25 unique
\* tasks. Time between a status reply, stop and start is nondeterministic.
VARIABLES phase, input, fresh, owner, prior, pending, attempt, applied,
          matched, changedRank, rankScope, count, terrain, lost, bound, actorScope, changedActor,
          enabled, growthScope, changedGrowth

vars == <<phase, input, fresh, owner, prior, pending, attempt, applied,
          matched, changedRank, rankScope, count, terrain, lost, bound, actorScope, changedActor,
          enabled, growthScope, changedGrowth>>
Inputs == {"valid", "terrain", "unsupported", "mixed", "invalid"}
Phases == {"draft", "status", "stop", "ready", "install", "verifying",
           "rollback", "armed",
           "observed", "rejected", "detaching", "recovery", "restored"}
priorStates == {"clear", "active", "unknown"}
session == <<owner, prior, pending>>
mission == <<applied, matched, changedRank, rankScope, count>>
growth == <<growthScope, changedGrowth>>
entry == <<mission, bound, actorScope, changedActor, growth>>
effect == <<entry, enabled>>

Init ==
    /\ phase = "draft" /\ input \in Inputs /\ fresh = TRUE
    /\ prior \in priorStates /\ pending \in BOOLEAN
    /\ owner = (prior # "clear")
    /\ attempt = FALSE /\ terrain = FALSE /\ lost = FALSE
    /\ applied = FALSE /\ matched = FALSE /\ changedRank = FALSE
    /\ rankScope = FALSE /\ count = 0
    /\ bound = FALSE /\ actorScope = FALSE /\ changedActor = FALSE
    /\ enabled = FALSE /\ growthScope = FALSE /\ changedGrowth = FALSE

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

\* A code write can reach the target before the host confirms its readback.
\* After switch activation, a failed readback must use the group close path.
InstallReaders ==
    /\ phase = "install" /\ phase' = "verifying" /\ enabled' = TRUE
    /\ UNCHANGED <<fresh, input, session, attempt, entry, terrain, lost>>

Readback(ok) ==
    /\ phase = "verifying"
    /\ phase' = IF ok THEN "armed" ELSE IF GroupRollback THEN "rollback" ELSE "detaching"
    /\ UNCHANGED <<fresh, input, session, attempt, effect, terrain, lost>>

\* Scope models the terminal pair, input rank, table identity and active manager.
Enter(hit, scope) ==
    /\ phase \in {"armed","observed"}
    /\ matched' = hit /\ applied' = (hit \/ ~CheckMission)
    /\ count' = IF applied' THEN IF KeepDuplicates THEN 25 ELSE 1 ELSE 0
    /\ rankScope' = scope
    /\ bound' = (hit \/ (bound /\ ~ClearBinding))
    /\ actorScope' = FALSE /\ changedActor' = FALSE
    /\ growthScope' = FALSE /\ changedGrowth' = FALSE /\ UNCHANGED enabled
    /\ changedRank' = (applied' /\ (scope \/ ~CheckTable))
    /\ phase' = IF applied' THEN "observed" ELSE phase
    /\ UNCHANGED <<fresh, input, session, attempt, terrain, lost>>

\* For a requested enemy-only level, registration binds the copied vector
\* after the original call. A miss clears it, including on vector reuse.
\* Scope includes current vector, mission, task ID and actor identity.
Spawn(scope) ==
    /\ phase \in {"armed", "observed", "detaching", "recovery"}
    /\ actorScope' = scope
    /\ changedActor' = (enabled /\ bound /\ (scope \/ ~CheckActor))
    /\ growthScope' = FALSE /\ changedGrowth' = FALSE
    /\ UNCHANGED <<phase, input, fresh, session, attempt, mission, bound, terrain, lost, enabled>>

\* One high-level occurrence in full mode. Scope includes table, column,
\* nested caller, vector identity, registered actor and the exact rank.
Rebuild(scope) ==
    /\ phase \in {"armed", "observed", "detaching", "recovery"}
    /\ growthScope' = scope
    /\ changedGrowth' = (enabled /\ changedActor /\ (scope \/ ~CheckGrowth))
    /\ UNCHANGED <<phase, input, fresh, session, attempt, mission, bound,
                    actorScope, changedActor, terrain, lost, enabled>>

\* Retain the copied vector as a worst-case stale reference. Closing the
\* independent switch prevents subsequent reads from using that reference.
\* A failed close retains every owner until the next explicit stop.
Close(ok) ==
    /\ phase \in {"install", "rollback", "armed", "observed", "recovery"}
    /\ phase' = IF ok THEN "detaching" ELSE "recovery"
    /\ enabled' = (enabled /\ (~ok \/ ~DisarmFirst))
    /\ changedActor' = FALSE /\ changedGrowth' = FALSE
    /\ UNCHANGED <<input, fresh, session, attempt, mission, bound,
                    actorScope, growthScope, terrain, lost>>

\* Stop and failed grouped installation use the same reverse-order recovery.
Restore(confirmed) ==
    /\ phase = "detaching"
    /\ phase' = IF confirmed THEN "restored" ELSE "recovery"
    /\ owner' = (~confirmed /\ KeepOwner)
    /\ lost' = (lost \/ (~confirmed /\ ~owner'))
    /\ UNCHANGED <<fresh, input, prior, pending, attempt, terrain, effect>>

Next ==
    \/ Preview \/ Invalidate \/ Status \/ Start \/ InstallReaders
    \/ \E ok \in BOOLEAN : StopPrior(ok) \/ Readback(ok) \/ Close(ok) \/ Restore(ok)
    \/ \E hit, scope \in BOOLEAN : Enter(hit, scope)
    \/ \E scope \in BOOLEAN : Spawn(scope) \/ Rebuild(scope)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ phase \in Phases /\ input \in Inputs /\ prior \in priorStates
    /\ count \in {0,1,25}
    /\ {fresh, owner, pending, attempt, applied, matched, changedRank,
        rankScope, terrain, lost, bound, actorScope, changedActor,
        enabled, growthScope, changedGrowth} \subseteq BOOLEAN
FreshAtStart == attempt => fresh
OriginalTerrain == ~terrain
ConfirmedStop == attempt => (prior = "clear" /\ ~pending)
NoCrossMissionEdit == applied => matched
OnlyScopedRank == changedRank => rankScope
NoStaleBinding == bound => matched
OnlyScopedActor == changedActor => (enabled /\ bound /\ actorScope)
OnlyScopedGrowth == changedGrowth => (enabled /\ changedActor /\ growthScope)
ClosedBeforeDetach == (phase \in {"detaching", "restored"}) => ~enabled
NoLostOwner == ~lost /\ (phase \in {"install", "verifying", "rollback", "recovery"} => owner)
NoCollapsedRoster == applied => count = 25

=============================================================================
