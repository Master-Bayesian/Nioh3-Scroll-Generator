-------------------------- MODULE EquipmentBatch --------------------------
EXTENDS Naturals, FiniteSets
CONSTANTS Compare, Scope, Stop, Complete, Mask
VARIABLES phase, written, checked, stale, overflow, resumed
vars == <<phase, written, checked, stale, overflow, resumed>>
Eligible == {1, 2}
Excluded == {3, 4}
Init == /\ phase = "Browsing"
        /\ written = {} /\ checked = {}
        /\ stale = FALSE /\ overflow = FALSE /\ resumed = FALSE
Move(p) == /\ phase' = p
           /\ UNCHANGED <<written, checked, stale, overflow, resumed>>
Write(i, same) ==
    /\ same \/ ~Compare
    /\ stale' = ~same
    /\ overflow' = ~Mask
    /\ written' = written \cup {i}
    /\ UNCHANGED <<checked, resumed>>
    /\ phase' = "Readback"
Next ==
    \/ phase = "Browsing" /\ Move("Reviewed")
    \/ phase = "Reviewed" /\ (Move("SavePrepared") \/ Move("LiveAdmitted"))
    \/ phase \in {"SavePrepared", "LiveAdmitted"} /\ Move("Dispatching")
    \/ phase \in {"Browsing","Reviewed","LiveAdmitted","SavePrepared","Dispatching"}
       /\ Move(IF written = {} THEN "Rejected" ELSE "Uncertain")
    \/ phase = "Dispatching"
       /\ (\/ (checked = Eligible \/ ~Complete) /\ Move("Verified")
           \/ \E i \in ((IF Scope THEN Eligible ELSE Eligible \cup Excluded) \ written):
                \E same \in BOOLEAN: Write(i, same))
    \/ phase = "Readback"
       /\ (\/ Move("Uncertain")
           \/ /\ checked' = written
              /\ phase' = "Dispatching"
              /\ UNCHANGED <<written, stale, overflow, resumed>>)
    \/ phase = "Uncertain" /\ ~Stop
       /\ resumed' = TRUE /\ phase' = "Dispatching"
       /\ UNCHANGED <<written, checked, stale, overflow>>
Spec == Init /\ [][Next]_vars
ReviewBoundToSnapshot == ~stale
NoOutOfScopeWrites == written \subseteq Eligible
MaskedFootprintOnly == ~overflow
StopOnUncertainty == ~resumed
VerifiedMatchesAllTargets == phase = "Verified" => checked = Eligible
=============================================================================
