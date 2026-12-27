------------------------ MODULE ShuraJadeIntent ------------------------
EXTENDS Naturals
CONSTANTS Revalidate
VARIABLES phase, attempted, confirmed, drift, staleDispatch
vars == <<phase, attempted, confirmed, drift, staleDispatch>>

Init ==
    /\ phase = "ready"
    /\ attempted = 0 /\ confirmed = 0
    /\ drift = FALSE /\ staleDispatch = FALSE

RecordAttempt ==
    /\ phase = "ready" /\ confirmed < 5
    /\ phase' = "logged"
    /\ attempted' = confirmed + 1
    /\ drift' \in BOOLEAN
    /\ UNCHANGED <<confirmed, staleDispatch>>

CheckAndDispatch ==
    /\ phase = "logged"
    /\ IF Revalidate /\ drift
       THEN /\ phase' = IF confirmed = 0 THEN "rejected" ELSE "uncertain"
            /\ UNCHANGED <<confirmed, staleDispatch>>
       ELSE /\ phase' = IF attempted = 5 THEN "complete" ELSE "ready"
            /\ confirmed' = attempted
            /\ staleDispatch' = (staleDispatch \/ drift)
    /\ UNCHANGED <<attempted, drift>>

Next == RecordAttempt \/ CheckAndDispatch
Spec == Init /\ [][Next]_vars
TypeOK ==
    /\ phase \in {"ready", "logged", "complete", "rejected", "uncertain"}
    /\ attempted \in 0..5 /\ confirmed \in 0..5
    /\ drift \in BOOLEAN /\ staleDispatch \in BOOLEAN
NoStaleDispatch == ~staleDispatch
AccuratePrefix ==
    /\ confirmed <= attempted /\ attempted <= confirmed + 1
    /\ (phase = "rejected" => confirmed = 0)
    /\ (phase = "uncertain" => confirmed > 0)
    /\ (phase \in {"rejected", "uncertain"} => attempted = confirmed + 1)
    /\ (phase = "complete" => confirmed = 5)
=============================================================================
