------------------------ MODULE SaveRecovery ------------------------
EXTENDS Naturals
CONSTANTS PinSource, PinCheckpoint, ReleasePins, CheckAgain, Preflight, RequireIdentity, RequireStable, RequireAllRoles, CheckUnknown, TreatSameAsBoth, HonorAbsence

VARIABLES main, companion, evidence, intent, status, pins, recycle
vars == <<main,companion,evidence,intent,status,pins,recycle>>

Digests == {"old","new","same","missing","external","unknown"}
Before(g) == g \in {"old","same","absent"}
After(g) == g \in {"new","same"}
Unresolved(s) == s \in {"pending","uncertain"}
Dependencies == {"source","checkpoint"}
EvidenceOK == evidence = "complete" /\ ~intent
AllOld == Before(main) /\ Before(companion)
AllNew == After(main) /\ After(companion)
Keep(s) == IF Unresolved(s)
           THEN (IF PinSource THEN {"source"} ELSE {}) \cup
                (IF PinCheckpoint THEN {"checkpoint"} ELSE {})
           ELSE IF ReleasePins THEN {} ELSE Dependencies
Init ==
  /\ main = "unknown" /\ companion = "unknown"
  /\ evidence = "incomplete" /\ intent = FALSE
  /\ status = "loading" /\ pins = {} /\ recycle = "none"
Observe ==
  /\ status = "loading"
  /\ main' \in Digests /\ companion' \in Digests \cup {"absent"}
  /\ evidence' \in {"complete","incomplete","otherTarget"}
  /\ intent' \in BOOLEAN
  /\ status' \in {"pending","uncertain"}
  /\ pins' = Keep(status')
  /\ UNCHANGED recycle

\* Neither incomplete identity nor a replacement intent permits automatic settlement.
\* A journal-authenticated absent role constrains only the before generation.
Consider(g, before) ==
  IF g = "same" THEN TreatSameAsBoth
  ELSE IF g = "absent" THEN before /\ HonorAbsence
  ELSE IF g = "unknown" THEN ~CheckUnknown
  ELSE IF before THEN g = "old" ELSE g = "new"
Agree(before) ==
  /\ (evidence = "complete" \/ ~RequireIdentity)
  /\ (~intent \/ ~RequireStable)
  /\ Consider(main,before)
  /\ (Consider(companion,before) \/ ~RequireAllRoles)
Decision == IF Agree(FALSE) THEN "installed"
            ELSE IF Agree(TRUE) THEN "unchanged"
            ELSE "review"
Settle ==
  /\ Unresolved(status)
  /\ status' = IF Decision = "review" THEN status ELSE Decision
  /\ pins' = Keep(status')
  /\ UNCHANGED <<main,companion,evidence,intent,recycle>>
Accept ==
  /\ Unresolved(status) /\ Decision = "review" /\ evidence # "otherTarget"
  /\ status' = "acknowledged" /\ pins' = Keep(status')
  /\ UNCHANGED <<main,companion,evidence,intent,recycle>>
\* The selected rows may have come from an earlier page. Check the whole
\* selection under serialization before moving even the first directory.
Recycle ==
  /\ recycle = "none"
  /\ \E item \in {"unrelated","source","checkpoint","mixed"} :
       LET blocked == IF item = "mixed" THEN pins # {} ELSE item \in pins
       IN recycle' = IF blocked /\ CheckAgain THEN
                       (IF item = "mixed" /\ ~Preflight THEN "partial" ELSE "refused")
                     ELSE item
  /\ UNCHANGED <<main,companion,evidence,intent,status,pins>>
Next == Observe \/ Settle \/ Accept \/ (status # "loading" /\ Recycle)
Spec == Init /\ [][Next]_vars
TypeOK ==
  /\ status \in {"loading","pending","uncertain","installed","unchanged","acknowledged"}
  /\ pins \subseteq Dependencies
  /\ recycle \in {"none","unrelated","source","checkpoint","mixed","refused","partial"}
KeepSource == Unresolved(status) => "source" \in pins
KeepCheckpoint == Unresolved(status) => "checkpoint" \in pins
TerminalReleases == ~Unresolved(status) => pins = {}
FreshAuthority == Unresolved(status) => recycle \notin {"mixed","source","checkpoint"}
WholeSelection == recycle # "partial"
ProvenOnly == (Decision # "review") => EvidenceOK
EveryRole == (Decision = "installed" => AllNew) /\ (Decision = "unchanged" => AllOld /\ ~AllNew)
CompleteEvidence == EvidenceOK /\ (AllOld \/ AllNew) => Decision # "review"
=============================================================================
