----------------------- MODULE CombatCompare ------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, valid, weapons, bound, immutable, checked, exhaustive, complete, shown
vars == <<phase,valid,weapons,bound,immutable,checked,exhaustive,complete,shown>>
Init ==
  /\ phase = "reading" /\ valid \in BOOLEAN /\ weapons \in BOOLEAN
  /\ exhaustive \in BOOLEAN /\ complete = FALSE /\ shown = FALSE
  /\ bound = TRUE /\ immutable = TRUE /\ checked = FALSE
Read ==
  /\ phase = "reading"
  /\ phase' = IF ~valid THEN "failed" ELSE IF weapons THEN "searching" ELSE "unavailable"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,exhaustive,complete,shown>>
Finish ==
  /\ phase = "searching"
  /\ checked' \in BOOLEAN
  /\ phase' = IF checked' \/ Fault = "skip" THEN "ready" ELSE "rejected"
  /\ shown' = (phase' = "ready")
  /\ complete' = (shown' /\ (exhaustive \/ Fault = "overclaim"))
  /\ immutable' = (Fault # "yin")
  /\ UNCHANGED <<valid,weapons,bound,exhaustive>>
Edit ==
  /\ phase \in {"ready","rejected","editing"}
  /\ phase' = "editing" /\ shown' = FALSE /\ checked' = FALSE /\ complete' = FALSE
  /\ UNCHANGED <<valid,weapons,bound,immutable,exhaustive>>
Run ==
  /\ phase \in {"editing","rejected"} /\ phase' = "searching"
  /\ UNCHANGED <<valid,weapons,bound,immutable,checked,exhaustive,complete,shown>>
Close ==
  /\ phase # "closed" /\ phase' = "closed" /\ bound' = FALSE
  /\ shown' = FALSE /\ complete' = FALSE
  /\ UNCHANGED <<valid,weapons,immutable,checked,exhaustive>>
Late ==
  /\ phase = "closed" /\ Fault = "late" /\ shown' = TRUE
  /\ UNCHANGED <<phase,valid,weapons,bound,immutable,checked,exhaustive,complete>>
Next == Read \/ Finish \/ Edit \/ Run \/ Close \/ Late \/ UNCHANGED vars
NoStale == shown => (bound /\ phase = "ready")
NoUnsupported == phase \in {"searching","editing","ready","rejected"} => (valid /\ weapons)
NoUnverified == (phase = "ready") => checked
NoOverclaim == complete => (shown /\ exhaustive)
FrozenSlots == immutable
=====================================================================
