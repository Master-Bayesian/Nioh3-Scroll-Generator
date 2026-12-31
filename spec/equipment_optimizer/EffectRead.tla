------------------------- MODULE EffectRead ---------------------------
EXTENDS Naturals, Sequences
CONSTANTS FaultAbort, FaultDrop, FaultAlias, FaultSilent
VARIABLES phase, source, record, lines, notices, emitted
vars == <<phase,source,record,lines,notices,emitted>>
Cases == {"empty","disabled","zeroTail","wide","unmapped","invalidScore","known"}
Ignored == {"zeroTail","wide","unmapped","invalidScore"}
Init ==
  /\ phase = "read" /\ source \in Cases /\ record \in {"worn","spare"}
  /\ lines = <<1>> /\ notices = 0 /\ emitted = FALSE
Classify ==
  /\ phase = "read"
  /\ phase' = IF FaultAbort /\ source \in Ignored THEN "failed" ELSE "publish"
  /\ notices' = IF ~FaultSilent /\ source \in Ignored THEN 1 ELSE 0
  /\ lines' = IF source = "known" \/ (FaultAlias /\ source \in Ignored)
                 THEN Append(lines,2) ELSE lines
  /\ UNCHANGED <<record,source,emitted>>
Publish ==
  /\ phase = "publish"
  /\ phase' = "ready"
  /\ emitted' = ~(source \in Ignored /\ FaultDrop)
  /\ lines' = Append(lines,3)
  /\ UNCHANGED <<record,source,notices>>
Next == Classify \/ Publish \/ UNCHANGED vars
NeverRejectWholeOutfit == phase # "failed"
RetainEveryRecord == phase = "ready" => emitted
UseExactKeys == phase = "ready" => lines = IF source = "known" THEN <<1,2,3>> ELSE <<1,3>>
DiscloseOmissions == phase = "ready" => notices = IF source \in Ignored THEN 1 ELSE 0
=======================================================================
