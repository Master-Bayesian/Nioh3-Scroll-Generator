-------------------------- MODULE ReadScope ---------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, source, active, eligible, write
vars == <<phase,source,active,eligible,write>>
Cases == {"ordinary", "missingKey", "conflict", "stale", "yin", "mismatch", "partial"}
Blocked == {"mismatch", "partial"}
Init == phase = "reading" /\ source \in Cases /\ active = FALSE /\ eligible = FALSE /\ write = FALSE
Resolve ==
  /\ phase = "reading"
  /\ phase' = IF source \in Blocked /\ Fault # "bypass" THEN "failed" ELSE "project"
  /\ UNCHANGED <<source, active, eligible, write>>
Project ==
  /\ phase = "project"
  /\ active' = ~(source = "missingKey" /\ Fault = "drop")
  /\ eligible' = (source \notin {"yin", "conflict", "stale"} \/ Fault = "offer")
  /\ write' = (Fault = "grant")
  /\ phase' = "ready"
  /\ UNCHANGED source
Next == Resolve \/ Project \/ UNCHANGED vars
AllWornRetained == phase = "ready" => active
RejectBadLinks == phase \in {"project", "ready"} => source \notin Blocked
NoReservedCandidates == source \in {"yin", "conflict", "stale"} => ~eligible
NoWriteGrant == ~write
=======================================================================
