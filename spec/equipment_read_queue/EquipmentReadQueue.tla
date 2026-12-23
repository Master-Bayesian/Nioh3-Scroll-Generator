---------------------- MODULE EquipmentReadQueue ----------------------
EXTENDS Naturals, FiniteSets
CONSTANT AcceptStale
VARIABLES owner, active, queued, retried, shown
vars == <<owner, active, queued, retried, shown>>
Init == owner = 1 /\ active = {} /\ queued = {1} /\ retried = {} /\ shown = 0

\* A selection or resource change supersedes queued work. Running requests finish.
ChangeSource == /\ owner < 4
                /\ owner' = owner + 1 /\ queued' = {owner + 1} /\ shown' = 0
                /\ UNCHANGED <<active, retried>>
Start == /\ owner \in queued /\ Cardinality(active) < 2
         /\ (owner \in retried => active = {})
         /\ active' = active \cup {owner} /\ queued' = {}
         /\ UNCHANGED <<owner, retried, shown>>
Overload == /\ owner \in active /\ owner \notin retried
            /\ active' = active \ {owner} /\ retried' = retried \cup {owner}
            /\ queued' = {owner} /\ UNCHANGED <<owner, shown>>
Complete(i) == /\ i \in active /\ active' = active \ {i}
               /\ shown' = IF i = owner \/ AcceptStale THEN i ELSE shown
               /\ UNCHANGED <<owner, queued, retried>>
Fail(i) == /\ i \in active /\ active' = active \ {i}
           /\ UNCHANGED <<owner, queued, retried, shown>>
Next == ChangeSource \/ Start \/ Overload \/ (\E i \in active : Complete(i) \/ Fail(i))
Spec == Init /\ [][Next]_vars
OnlyCurrentReadCanApply == shown = 0 \/ shown = owner
Bounded == Cardinality(active) <= 2 /\ active \cap queued = {} /\ queued \subseteq {owner}
========================================================================
