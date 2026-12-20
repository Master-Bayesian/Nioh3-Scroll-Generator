---- MODULE SkillCapacityMarkers ----
EXTENDS Naturals
CONSTANT CheckOwnership, CheckUncertain
VARIABLES world, observed, slot, claimed, phase, fault, admitted
vars == <<world, observed, slot, claimed, phase, fault, admitted>>

Init ==
    /\ world = 0
    /\ observed = 2
    /\ slot = "Empty"
    /\ claimed = FALSE
    /\ phase = "Ready"
    /\ fault = FALSE
    /\ admitted = TRUE

Inspect ==
    /\ phase = "Ready"
    /\ observed' = world
    /\ claimed' = IF observed = world /\ slot = "Ours" THEN claimed ELSE FALSE
    /\ UNCHANGED <<world, slot, phase, fault, admitted>>

WorldChanged ==
    /\ phase = "Ready"
    /\ world' = 1 - world
    /\ slot' \in {"Empty", "Player"}
    /\ claimed' = FALSE
    /\ observed' = 2
    /\ UNCHANGED <<phase, fault, admitted>>

PlayerMarker ==
    /\ phase = "Ready"
    /\ slot' \in {"Player", "Empty"}
    /\ claimed' = FALSE
    /\ UNCHANGED <<world, observed, phase, fault, admitted>>

Place ==
    /\ phase = "Ready"
    /\ observed = world
    /\ slot = "Empty"
    /\ (~CheckUncertain \/ ~fault)
    /\ admitted' = ~fault
    /\ phase' = "Placing"
    /\ UNCHANGED <<world, observed, slot, claimed, fault>>

Clear ==
    /\ phase = "Ready"
    /\ observed = world
    /\ (~CheckOwnership \/ (claimed /\ slot = "Ours"))
    /\ (~CheckUncertain \/ ~fault)
    /\ admitted' = (~fault /\ claimed /\ slot = "Ours")
    /\ phase' = "Clearing"
    /\ UNCHANGED <<world, observed, slot, claimed, fault>>

Verify ==
    /\ phase \in {"Placing", "Clearing"}
    /\ slot' = IF phase = "Placing" THEN "Ours" ELSE "Empty"
    /\ claimed' = (phase = "Placing")
    /\ phase' = "Ready"
    /\ UNCHANGED <<world, observed, fault, admitted>>

BadReadback ==
    /\ phase \in {"Placing", "Clearing"}
    /\ fault' = TRUE
    /\ claimed' = FALSE
    /\ slot' \in {"Empty", "Player", "Ours"}
    /\ phase' = "Ready"
    /\ UNCHANGED <<world, observed, admitted>>

Next == Inspect \/ WorldChanged \/ PlayerMarker \/ Place \/ Clear \/ Verify \/ BadReadback
Spec == Init /\ [][Next]_vars

WritesRequireVerifiedOwnership == admitted
====
