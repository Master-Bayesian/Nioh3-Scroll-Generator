----------------------- MODULE CombatCompare ------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, valid, weapons, bound, immutable, checked, allKnown, complete, shown,
          request, reply, avoid, duplicate, evidence, held
Kinds == {"one A", "one B", "fixed A", "fixed B"}
selection == <<request,reply,avoid,duplicate,held>>
vars == <<phase,valid,weapons,bound,immutable,checked,allKnown,complete,shown,selection,evidence>>
ProofOK == evidence = "complete"
Init ==
  /\ phase = "reading" /\ valid \in BOOLEAN /\ weapons \in BOOLEAN
  /\ allKnown \in BOOLEAN /\ complete = FALSE /\ shown = FALSE
  /\ bound = TRUE /\ immutable = TRUE /\ checked = FALSE
  /\ request \in Kinds /\ reply = "none" /\ avoid \in BOOLEAN /\ duplicate = FALSE
  /\ evidence = "none" /\ held = "none"
Read ==
  /\ phase = "reading"
  /\ phase' = IF ~valid THEN "failed" ELSE IF weapons THEN "searching" ELSE "unavailable"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,allKnown,complete,shown,selection,evidence>>
Finish ==
  /\ phase = "searching"
  /\ checked' \in BOOLEAN /\ reply' \in Kinds \cup {"paid"} /\ duplicate' \in BOOLEAN
  /\ evidence' \in {"incomplete","complete","duplicate","unproved"}
  /\ held' \in {"reference","switched","empty","different weapon","violated lock"}
  /\ phase' = IF (checked' \/ Fault = "skip")
                  /\ (request = reply' \/ Fault = "route")
                  /\ (reply' \in Kinds)
                  /\ (held' \in {"reference","switched"} \/ Fault = "weapon")
                  /\ (evidence' = "complete" \/ Fault = "proof")
                  /\ (~avoid \/ ~duplicate' \/ Fault = "repeat")
              THEN "ready" ELSE "rejected"
  /\ shown' = (phase' = "ready")
  /\ complete' = (shown' /\ (allKnown \/ Fault = "overclaim"))
  /\ immutable' = (Fault # "yin")
  /\ UNCHANGED <<valid,weapons,bound,allKnown,request,avoid>>
Edit ==
  /\ phase \in {"ready","rejected","editing"}
  /\ phase' = "editing" /\ shown' = FALSE /\ checked' = FALSE /\ complete' = FALSE
  /\ request' \in Kinds /\ reply' = "none" /\ avoid' \in BOOLEAN /\ duplicate' = FALSE
  /\ evidence' = "none" /\ held' = "none"
  /\ UNCHANGED <<valid,weapons,bound,immutable,allKnown>>
Run ==
  /\ phase \in {"editing","rejected"} /\ phase' = "searching"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,allKnown,complete,shown,selection,evidence>>
Close ==
  /\ phase # "closed" /\ phase' = "closed" /\ bound' = FALSE
  /\ shown' = FALSE /\ complete' = FALSE
  /\ UNCHANGED <<valid,weapons,immutable,checked,allKnown,selection,evidence>>
Late ==
  /\ phase = "closed" /\ Fault = "late" /\ shown' = TRUE
  /\ UNCHANGED <<phase,valid,weapons,bound,immutable,checked,allKnown,complete,selection,evidence>>
Next == Read \/ Finish \/ Edit \/ Run \/ Close \/ Late \/ UNCHANGED vars
NoStale == shown => (bound /\ phase = "ready")
NoUnsupported == phase \in {"searching","editing","ready","rejected"} => (valid /\ weapons)
NoUnverified == (phase = "ready") => checked
NoOverclaim == complete => (shown /\ allKnown /\ ProofOK)
NoMissingProof == shown => ProofOK
AttackingHand == shown => held \in {"reference","switched"}
FrozenSlots == immutable
SameObjective == shown => request = reply
DistinctIncoming == (shown /\ avoid) => ~duplicate
=====================================================================
