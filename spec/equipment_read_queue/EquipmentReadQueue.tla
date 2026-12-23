---------------------- MODULE EquipmentReadQueue ----------------------
EXTENDS Naturals, FiniteSets
CONSTANTS AcceptStale, Demote
VARIABLES capability, owner, active, queued, retried, shown
vars == <<capability, owner, active, queued, retried, shown>>
Init == capability = "unknown" /\ owner = 1 /\ active = {} /\ queued = {1} /\ retried = {} /\ shown = 0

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
               /\ capability' = IF i = owner THEN "compact" ELSE capability
               /\ shown' = IF i = owner \/ AcceptStale THEN i ELSE shown
               /\ UNCHANGED <<owner, queued, retried>>
Fail(i) == /\ i \in active /\ active' = active \ {i}
           /\ UNCHANGED <<owner, queued, retried, shown>>
Unsupported(i) == /\ Fail(i)
                  /\ capability' = IF Demote \/ (i = owner /\ capability = "unknown")
                                    THEN "legacy" ELSE capability
Next == \/ ((ChangeSource \/ Start \/ Overload \/ (\E i \in active : Fail(i))) /\ UNCHANGED capability)
        \/ (\E i \in active : Complete(i) \/ Unsupported(i))
CompactEvidenceWins == shown = owner => capability = "compact"
Spec == Init /\ [][Next]_vars
OnlyCurrentReadCanApply == shown = 0 \/ shown = owner
Bounded == Cardinality(active) <= 2 /\ active \cap queued = {} /\ queued \subseteq {owner}
========================================================================
