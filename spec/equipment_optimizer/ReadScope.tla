-------------------------- MODULE ReadScope ---------------------------
EXTENDS Naturals
CONSTANTS FaultDrop, FaultBypass, FaultOffer, FaultSilentStale, FaultFalseStale, FaultGrant
VARIABLES phase, source, active, eligible, staleNotice, write
vars == <<phase,source,active,eligible,staleNotice,write>>
Cases == {"ordinary", "missingKey", "conflict", "stale", "filtered", "legacyStale", "yin", "mismatch", "partial"}
Blocked == {"mismatch", "partial"}
Init == phase = "reading" /\ source \in Cases /\ active = FALSE /\ eligible = FALSE /\ staleNotice = FALSE /\ write = FALSE
Resolve ==
  /\ phase = "reading"
  /\ phase' = IF source \in Blocked /\ ~FaultBypass THEN "failed" ELSE "project"
  /\ UNCHANGED <<source, active, eligible, staleNotice, write>>
Project ==
  /\ phase = "project"
  /\ active' = ~(source = "missingKey" /\ FaultDrop)
  /\ eligible' = (source \notin {"yin", "conflict", "filtered", "legacyStale"} \/ FaultOffer)
  /\ staleNotice' = ((source = "stale" /\ ~FaultSilentStale) \/ (source = "filtered" /\ FaultFalseStale))
  /\ write' = (FaultGrant)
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
