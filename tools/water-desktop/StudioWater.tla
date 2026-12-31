--------------------------- MODULE StudioWater ---------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, current, requested, result
vars == <<phase,current,requested,result>>
Init == phase = "closed" /\ current = 1 /\ requested = 0 /\ result = 0
Open == phase = "closed" /\ phase' = "reading" /\ requested' = current /\ UNCHANGED <<result,current>>
Read == phase = "reading" /\ requested = current /\ phase' = "searching" /\ UNCHANGED <<requested,result,current>>
Finish == phase = "searching" /\ phase' = "ready" /\ result' = requested /\ UNCHANGED <<requested,current>>
Lock == phase = "ready" /\ phase' = "searching" /\ result' = 0 /\ UNCHANGED <<requested,current>>
Error == phase \in {"reading","searching"} /\ phase' = "failed" /\ UNCHANGED <<requested,current,result>>
Close == phase' = "closed" /\ result' = 0 /\ requested' = 0 /\ UNCHANGED current
Invalidate == current' = 3 - current /\
  IF Fault THEN UNCHANGED <<phase,requested,result>>
  ELSE phase' = "closed" /\ requested' = 0 /\ result' = 0
Next == Open \/ Read \/ Finish \/ Error \/ Lock \/ Close \/ Invalidate \/ UNCHANGED vars
OnlyCurrentSave == IF phase = "ready" THEN result = current ELSE result = 0
=========================================================================
