---- MODULE ShuraJadeGain ----
EXTENDS Integers, Sequences

CONSTANTS RequireIntent, RequireOrder, RequireFullReadback, ReadOnlyRecovery, FenceStaleCompare
VARIABLES phase, intent, birth, before, actual, writes, compared, staleWrite, seen, changed, recoveryWrites

vars == <<phase, intent, birth, before, actual, writes, compared, staleWrite, seen, changed, recoveryWrites>>
Delta == 2
Order == IF before[5] = 0 THEN <<1, 2, 3, 4, 5>> ELSE <<1, 2, 3, 4>>
After == <<before[1] + Delta, before[2] + Delta, before[3] + Delta, before[4] + Delta, 1>>
Expected(n) == [i \in 1..5 |-> IF i <= n THEN After[i] ELSE before[i]]

Init ==
    /\ phase = "idle"
    /\ intent = FALSE
    /\ birth = 1
    /\ before \in {<<3, 10, 15, 20, 0>>, <<3, 10, 15, 20, 1>>}
    /\ actual = before
    /\ writes = <<>>
    /\ compared = 0
    /\ staleWrite = FALSE
    /\ seen = before
    /\ changed = FALSE
    /\ recoveryWrites = 0

RecordIntent ==
    /\ phase = "idle"
    /\ compared = 0
    /\ phase' = "dispatch"
    /\ intent' = TRUE
    /\ UNCHANGED <<birth, before, actual, writes, compared, staleWrite, seen, changed, recoveryWrites>>

CompareNext ==
    /\ phase = "dispatch" \/ (~RequireIntent /\ phase = "idle")
    /\ (RequireIntent => intent)
    /\ birth = 1
    /\ compared = 0
    /\ Len(writes) < Len(Order)
    /\ actual = Expected(Len(writes))
    /\ compared' \in IF RequireOrder THEN {Order[Len(writes) + 1]} ELSE 1..Len(Order)
    /\ UNCHANGED <<phase, intent, birth, before, actual, writes, staleWrite, seen, changed, recoveryWrites>>

\* The native comparison and write are separate. Interfere can change the
\* prefix or suffix after CompareNext, including the field about to be written.
\* Immediate field readback may succeed even when the image is now mixed.
\* The next guard or final post-write Verify must fence a mixed image as
\* uncertain. Verification requires the complete observed image to equal After.
WriteNext ==
    /\ compared # 0
    /\ birth = 1
    /\ actual' = [actual EXCEPT ![compared] = After[compared]]
    /\ writes' = Append(writes, [field |-> compared, process |-> birth])
    /\ compared' = 0
    /\ staleWrite' = (staleWrite \/ (actual # Expected(Len(writes))))
    /\ UNCHANGED <<phase, intent, birth, before, seen, changed, recoveryWrites>>

\* An attempted write or immediate readback can fail. A later comparison can
\* also fail after a prefix was already written.
StopUncertain ==
    /\ phase = "dispatch"
    /\ phase' = "uncertain"
    /\ compared' = 0
    /\ seen' = actual
    /\ UNCHANGED <<intent, birth, before, actual, writes, staleWrite, changed, recoveryWrites>>

RejectBeforeDispatch ==
    /\ phase = "dispatch" /\ compared = 0 /\ Len(writes) = 0
    /\ birth # 1 \/ actual # before
    /\ phase' = "rejected"
    /\ UNCHANGED <<intent, birth, before, actual, writes, compared, staleWrite, seen, changed, recoveryWrites>>

ReplaceProcess ==
    /\ birth = 1
    /\ birth' = 2
    /\ UNCHANGED <<phase, intent, before, actual, writes, compared, staleWrite, seen, changed, recoveryWrites>>

Interfere ==
    /\ ~changed
    /\ changed' = TRUE
    /\ \/ actual' = [actual EXCEPT ![2] = @ + 1]
       \/ actual[5] = 1 /\ actual' = [actual EXCEPT ![5] = 0]
    /\ UNCHANGED <<phase, intent, birth, before, writes, compared, staleWrite, seen, recoveryWrites>>

Verify ==
    /\ phase = "dispatch" /\ birth = 1
    /\ compared = 0
    /\ IF RequireFullReadback THEN Len(writes) = Len(Order) ELSE Len(writes) > 0
    /\ phase' = IF actual = After \/ ~RequireFullReadback \/ (~FenceStaleCompare /\ staleWrite)
                THEN "verified" ELSE "uncertain"
    /\ seen' = actual
    /\ UNCHANGED <<intent, birth, before, actual, writes, compared, staleWrite, changed, recoveryWrites>>

Recover ==
    /\ phase = "uncertain"
    /\ phase' = IF birth # 1 THEN "expired"
                 ELSE IF actual = After THEN "verified"
                 ELSE IF actual = before THEN "not_applied"
                 ELSE "uncertain"
    /\ seen' = actual
    /\ IF ReadOnlyRecovery THEN UNCHANGED <<actual, recoveryWrites>>
       ELSE /\ actual' = [actual EXCEPT ![1] = After[1]]
            /\ recoveryWrites' = recoveryWrites + 1
    /\ UNCHANGED <<intent, birth, before, writes, compared, staleWrite, changed>>

Next == RecordIntent \/ CompareNext \/ WriteNext \/ StopUncertain \/ RejectBeforeDispatch
        \/ ReplaceProcess \/ Interfere \/ Verify \/ Recover
Spec == Init /\ [][Next]_vars

WriteHasDurableIntent == Len(writes) > 0 => intent
StaleCompareMixedWriteStaysFenced ==
    (staleWrite /\ seen # before /\ seen # After) => phase \in {"uncertain", "expired"}
VerifiedMatchesReview == phase = "verified" => seen = After
MixedWriteStaysFenced ==
    /\ (phase = "not_applied" => seen = before)
    /\ (seen # before /\ seen # After => phase \in {"uncertain", "expired"})
OrderedPrefixWrite == \A i \in 1..Len(writes): writes[i].field = Order[i]
SameProcessWrites == \A i \in 1..Len(writes): writes[i].process = 1
NoRecoveryWrites == recoveryWrites = 0
EqualDeltaVerified == phase = "verified" => \A i \in 1..4: seen[i] - before[i] = Delta
====
