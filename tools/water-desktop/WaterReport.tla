-------------------------- MODULE WaterReport ---------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, outcome, covered, verified, shown
vars == <<phase, outcome, covered, verified, shown>>

Init == phase = "reading" /\ outcome = "pending"
        /\ covered = FALSE /\ verified = FALSE /\ shown = "none"
Solve == phase = "reading" /\ phase' = "checking"
         /\ outcome' \in {"complete", "bounded", "no_dual", "error"}
         /\ covered' = (outcome' = "complete")
         /\ UNCHANGED <<verified, shown>>
Present == phase = "checking" /\ outcome \in {"complete", "bounded"}
           /\ phase' = "ready"
           /\ verified' = (outcome = "complete")
           /\ shown' = (IF Fault = "partial" THEN "complete" ELSE outcome)
           /\ UNCHANGED <<outcome, covered>>
Mismatch == phase = "checking" /\ outcome = "complete"
            /\ phase' = (IF Fault = "mismatch" THEN "ready" ELSE "failed")
            /\ shown' = (IF Fault = "mismatch" THEN "complete" ELSE "none")
            /\ UNCHANGED <<outcome, covered, verified>>
Refuse == phase = "checking" /\ outcome \in {"no_dual", "error"}
          /\ phase' = "failed" /\ UNCHANGED <<outcome, covered, verified, shown>>
Lock == phase = "ready" /\ phase' = "checking" /\ shown' = "none"
        /\ verified' = FALSE /\ UNCHANGED <<outcome, covered>>
Dismiss == phase' = "closed" /\ shown' = "none" /\ verified' = FALSE
           /\ UNCHANGED <<outcome, covered>>
Next == Solve \/ Present \/ Mismatch \/ Refuse \/ Lock \/ Dismiss \/ UNCHANGED vars
NoPartialCertificate == (shown = "complete" =>
    (outcome = "complete" /\ covered /\ verified /\ phase = "ready"))
OnlyReadyVisible == (shown # "none") <=> (phase = "ready")
=========================================================================
