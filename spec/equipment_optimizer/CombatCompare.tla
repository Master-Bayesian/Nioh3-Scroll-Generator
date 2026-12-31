----------------------- MODULE CombatCompare ------------------------
EXTENDS Naturals
CONSTANTS FaultLate, FaultSkip, FaultOverclaim, FaultYin, FaultRoute, FaultRepeat, FaultProof, FaultWeapon, FaultOverload, FaultCancelShow
VARIABLES phase, valid, weapons, bound, immutable, checked, allKnown, complete, shown,
          request, reply, duplicate, evidence, held, loadCap, loadOk, cancelled
\* Distinct cast slots are distinct requests. SameObjective covers stale source echoes.
Kinds == {"one A Yin1", "one A Yin2", "one A", "one B", "fixed A", "fixed B"}
selection == <<request,reply,duplicate,held,loadCap,loadOk,cancelled>>
vars == <<phase,valid,weapons,bound,immutable,checked,allKnown,complete,shown,selection,evidence>>
ProofOK == evidence = "complete"
Init ==
  /\ phase = "reading" /\ valid \in BOOLEAN /\ weapons \in BOOLEAN
  /\ allKnown \in BOOLEAN /\ complete = FALSE /\ shown = FALSE
  /\ bound = TRUE /\ immutable = TRUE /\ checked = FALSE
  /\ request \in Kinds /\ reply = "none" /\ duplicate = FALSE
  /\ evidence = "none" /\ held = "none"
  /\ loadCap \in BOOLEAN /\ loadOk = TRUE /\ cancelled = FALSE
Read ==
  /\ phase = "reading"
  /\ phase' = IF ~valid THEN "failed" ELSE IF weapons THEN "searching" ELSE "unavailable"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,allKnown,complete,shown,selection,evidence>>
Finish ==
  /\ phase = "searching"
  /\ checked' \in BOOLEAN /\ reply' \in Kinds \cup {"paid"} /\ duplicate' \in BOOLEAN
  /\ loadOk' \in BOOLEAN
  /\ evidence' \in {"incomplete","complete","duplicate","unproved"}
  /\ held' \in {"reference","switched","empty","different weapon","violated lock"}
  /\ phase' = IF (checked' \/ FaultSkip)
                  /\ (request = reply' \/ FaultRoute)
                  /\ (reply' \in Kinds)
                  /\ (held' \in {"reference","switched"} \/ FaultWeapon)
                  /\ (evidence' = "complete" \/ FaultProof)
                  /\ (~duplicate' \/ FaultRepeat)
                  /\ (~loadCap \/ loadOk' \/ FaultOverload)
              THEN "ready" ELSE "rejected"
  /\ shown' = (phase' = "ready")
  /\ complete' = (shown' /\ (allKnown \/ FaultOverclaim))
  /\ immutable' = (~FaultYin)
  /\ cancelled' = FALSE
  /\ UNCHANGED <<valid,weapons,bound,allKnown,request,loadCap>>
Cancel ==
  /\ phase = "searching"
  /\ cancelled' = TRUE
  /\ IF FaultCancelShow
     THEN /\ phase' = "ready" /\ shown' = TRUE /\ checked' = TRUE /\ complete' = FALSE
          /\ reply' = request /\ duplicate' = FALSE /\ evidence' = "complete" /\ held' = "reference"
          /\ loadOk' = TRUE
     ELSE /\ phase' = "editing" /\ shown' = FALSE /\ checked' = FALSE /\ complete' = FALSE
          /\ reply' = "none" /\ duplicate' = FALSE /\ evidence' = "none" /\ held' = "none"
          /\ loadOk' = TRUE
  /\ UNCHANGED <<valid,weapons,bound,immutable,allKnown,request,loadCap>>
Edit ==
  /\ phase \in {"ready","rejected","editing"}
  /\ phase' = "editing" /\ shown' = FALSE /\ checked' = FALSE /\ complete' = FALSE
  /\ request' \in Kinds /\ reply' = "none" /\ duplicate' = FALSE
  /\ loadCap' \in BOOLEAN /\ loadOk' = TRUE /\ cancelled' = FALSE
  /\ evidence' = "none" /\ held' = "none"
  /\ UNCHANGED <<valid,weapons,bound,immutable,allKnown>>
Run ==
  /\ phase \in {"editing","rejected"} /\ phase' = "searching" /\ cancelled' = FALSE
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,allKnown,complete,shown,request,reply,duplicate,held,loadCap,loadOk,evidence>>
Close ==
  /\ phase # "closed" /\ phase' = "closed" /\ bound' = FALSE
  /\ shown' = FALSE /\ complete' = FALSE
  /\ UNCHANGED <<valid,weapons,immutable,checked,allKnown,selection,evidence>>
Late ==
  /\ phase = "closed" /\ FaultLate /\ shown' = TRUE
  /\ UNCHANGED <<phase,valid,weapons,bound,immutable,checked,allKnown,complete,selection,evidence>>
Next == Read \/ Finish \/ Cancel \/ Edit \/ Run \/ Close \/ Late \/ UNCHANGED vars
NoStale == shown => (bound /\ phase = "ready")
NoUnsupported == phase \in {"searching","editing","ready","rejected"} => (valid /\ weapons)
NoUnverified == (phase = "ready") => checked
NoOverclaim == complete => (shown /\ allKnown /\ ProofOK)
NoMissingProof == shown => ProofOK
AttackingHand == shown => held \in {"reference","switched"}
FrozenSlots == immutable
SameObjective == shown => request = reply
\* duplicate: an incoming Yang core has the kind of a fixed Yin core.
DistinctIncoming == shown => ~duplicate
LoadCapLegal == (shown /\ loadCap) => loadOk
NoCancelShow == cancelled => ~shown
=====================================================================
