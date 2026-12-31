-------------------------- MODULE WaterPreview --------------------------
EXTENDS Naturals
CONSTANT Fault
VARIABLES phase, view, origin, picks
vars == <<phase,view,origin,picks>>
Base == <<1,2,3,4>>
Candidates(i) == CASE i=1 -> {1,8}
                  [] i=2 -> {2,6,7}
                  [] OTHER -> {3,4,5,9}
Init == /\ phase = "original" /\ view = 1 /\ origin = 0 /\ picks = Base
Inspect == /\ phase = "original" /\ phase' = "comparing" /\ origin' = view
           /\ UNCHANGED <<view,picks>>
Choose == /\ phase = "comparing"
          /\ \E i \in 1..4 : \E id \in Candidates(i):
                /\ id # picks[i]
                /\ (i # 1 \/ Fault = "hand")
                /\ (id # 9 \/ Fault = "yin")
                /\ (id # 7 \/ Fault = "score")
                /\ ((\A j \in 1..4 : picks[j] # id) \/ Fault = "occupied")
                /\ picks' = [picks EXCEPT ![i] = id]
          /\ UNCHANGED <<phase,view,origin>>
Reset == /\ phase = "comparing" /\ picks' = Base
         /\ UNCHANGED <<phase,view,origin>>
Stop == /\ phase' = "original" /\ origin' = 0 /\ picks' = Base
        /\ UNCHANGED view
ChangeView == /\ view' = 3-view
              /\ (IF Fault = "stale" THEN UNCHANGED <<phase,origin,picks>>
                  ELSE phase' = "original" /\ origin' = 0 /\ picks' = Base)
Next == Inspect \/ Choose \/ Reset \/ Stop \/ ChangeView \/ UNCHANGED vars
BoundToOrigin == IF phase = "comparing" THEN view = origin ELSE origin = 0 /\ picks = Base
HandFixed == picks[1] = Base[1]
YinFixed == picks[3] # 9 /\ picks[4] # 9
UniqueItems == picks[3] # picks[4]
SameModifiers == picks[2] # 7
=========================================================================
