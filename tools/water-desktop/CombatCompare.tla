----------------------- MODULE CombatCompare ------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, valid, weapons, bound, immutable, checked, exhaustive, complete, shown,
          request, reply, avoid, duplicate
Kinds == {"one", "water", "held A", "held B", "fixed"}
selection == <<request,reply,avoid,duplicate>>
vars == <<phase,valid,weapons,bound,immutable,checked,exhaustive,complete,shown,selection>>
Init ==
  /\ phase = "reading" /\ valid \in BOOLEAN /\ weapons \in BOOLEAN
  /\ exhaustive \in BOOLEAN /\ complete = FALSE /\ shown = FALSE
  /\ bound = TRUE /\ immutable = TRUE /\ checked = FALSE
  /\ request \in Kinds /\ reply = "none" /\ avoid \in BOOLEAN /\ duplicate = FALSE
Read ==
  /\ phase = "reading"
  /\ phase' = IF ~valid THEN "failed" ELSE IF weapons THEN "searching" ELSE "unavailable"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,exhaustive,complete,shown,selection>>
Finish ==
  /\ phase = "searching"
  /\ checked' \in BOOLEAN /\ reply' \in Kinds /\ duplicate' \in BOOLEAN
  /\ phase' = IF (checked' \/ Fault = "skip")
                  /\ (request = reply' \/ Fault = "route")
                  /\ (~avoid \/ ~duplicate' \/ Fault = "repeat")
              THEN "ready" ELSE "rejected"
  /\ shown' = (phase' = "ready")
  /\ complete' = (shown' /\ (exhaustive \/ Fault = "overclaim"))
  /\ immutable' = (Fault # "yin")
  /\ UNCHANGED <<valid,weapons,bound,exhaustive,request,avoid>>
Edit ==
  /\ phase \in {"ready","rejected","editing"}
  /\ phase' = "editing" /\ shown' = FALSE /\ checked' = FALSE /\ complete' = FALSE
  /\ request' \in Kinds /\ reply' = "none" /\ avoid' \in BOOLEAN /\ duplicate' = FALSE
  /\ UNCHANGED <<valid,weapons,bound,immutable,exhaustive>>
Run ==
  /\ phase \in {"editing","rejected"} /\ phase' = "searching"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,exhaustive,complete,shown,selection>>
Close ==
  /\ phase # "closed" /\ phase' = "closed" /\ bound' = FALSE
  /\ shown' = FALSE /\ complete' = FALSE
  /\ UNCHANGED <<valid,weapons,immutable,checked,exhaustive,selection>>
Late ==
  /\ phase = "closed" /\ Fault = "late" /\ shown' = TRUE
  /\ UNCHANGED <<phase,valid,weapons,bound,immutable,checked,exhaustive,complete,selection>>
Next == Read \/ Finish \/ Edit \/ Run \/ Close \/ Late \/ UNCHANGED vars
NoStale == shown => (bound /\ phase = "ready")
NoUnsupported == phase \in {"searching","editing","ready","rejected"} => (valid /\ weapons)
NoUnverified == (phase = "ready") => checked
NoOverclaim == complete => (shown /\ exhaustive)
FrozenSlots == immutable
SameObjective == shown => request = reply
DistinctIncoming == (shown /\ avoid) => ~duplicate
=====================================================================
