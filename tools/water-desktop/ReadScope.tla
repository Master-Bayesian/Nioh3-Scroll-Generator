-------------------------- MODULE ReadScope ---------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, source, active, eligible, staleNotice, write
vars == <<phase,source,active,eligible,staleNotice,write>>
Cases == {"ordinary", "missingKey", "conflict", "stale", "filtered", "legacyStale", "yin", "mismatch", "partial"}
Blocked == {"mismatch", "partial"}
Init == phase = "reading" /\ source \in Cases /\ active = FALSE /\ eligible = FALSE /\ staleNotice = FALSE /\ write = FALSE
Resolve ==
  /\ phase = "reading"
  /\ phase' = IF source \in Blocked /\ Fault # "bypass" THEN "failed" ELSE "project"
  /\ UNCHANGED <<source, active, eligible, staleNotice, write>>
Project ==
  /\ phase = "project"
  /\ active' = ~(source = "missingKey" /\ Fault = "drop")
  /\ eligible' = (source \notin {"yin", "conflict", "filtered", "legacyStale"} \/ Fault = "offer")
  /\ staleNotice' = ((source = "stale" /\ Fault # "silent_stale") \/ (source = "filtered" /\ Fault = "false_stale"))
  /\ write' = (Fault = "grant")
  /\ phase' = "ready"
  /\ UNCHANGED source
Next == Resolve \/ Project \/ UNCHANGED vars
AllWornRetained == phase = "ready" => active
RejectBadLinks == phase \in {"project", "ready"} => source \notin Blocked
NoReservedCandidates == source \in {"yin", "conflict", "filtered", "legacyStale"} => ~eligible
StaleDisclosed == (phase = "ready" /\ source = "stale") => staleNotice
OnlyAdmitted == staleNotice => (eligible /\ source = "stale")
NoWriteGrant == ~write
=======================================================================
