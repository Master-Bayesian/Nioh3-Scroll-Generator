------------------------ MODULE SaveInventory ------------------------
EXTENDS Naturals
CONSTANTS CheckCore, CheckInverse, BothStyles, SeparateBanks, SwitchMelee, RetainSkill, SkipDangling, Unique, CheckReadback

\* One bank-local slot, two styles, one unrelated bank, two queued adds.
\* The occupied identity distinguishes the high word from the next low value.
VARIABLES phase, bank, old, inverse, shared, broken, current, other, clamped,
          bound, stale, high, suffix, occupied, issued, chosen, bad
vars == <<phase, bank, old, inverse, shared, broken, current, other, clamped,
          bound, stale, high, suffix, occupied, issued, chosen, bad>>

Init ==
    /\ phase = "review"
    /\ bank \in {"held","scroll","core"}
    /\ old \in SUBSET {1,2}
    /\ inverse \in BOOLEAN /\ shared \in BOOLEAN /\ broken \in BOOLEAN
    /\ current = old /\ other = TRUE /\ clamped = FALSE /\ bound = TRUE
    /\ stale \in BOOLEAN /\ high \in 0..1 /\ suffix \in 1..2
    /\ occupied = {<<high,suffix>>} /\ issued = 0 /\ chosen = 0 /\ bad = FALSE

Weapon == bank = "held" /\ old # {}
Refuse == (CheckCore /\ bank = "core" /\ old # {}) \/
          (CheckInverse /\ Weapon /\ ~inverse)
Remove ==
    /\ phase = "review"
    /\ phase' = IF Refuse THEN "blocked" ELSE "detached"
    /\ current' = IF Refuse THEN old ELSE IF BothStyles THEN {} ELSE old \ {1}
    /\ other' = IF Refuse THEN TRUE ELSE SeparateBanks
    /\ clamped' = (~Refuse /\ Weapon /\ 1 \in old /\ SwitchMelee)
    /\ bound' = (Refuse \/ ~Weapon \/ (shared /\ RetainSkill))
    /\ UNCHANGED <<bank,old,inverse,shared,broken,stale,high,suffix,occupied,issued,chosen,bad>>

\* Reserve from the immutable snapshot and all previously issued records.
\* The candidate writes a zero upper word. The checked range has a free value.
Reserve ==
    /\ phase \in {"detached","adding"} /\ issued < 2
    /\ LET free == {i \in 1..4 : <<0,i>> \notin occupied}
           low == IF Unique THEN CHOOSE n \in free : \A i \in free : n <= i ELSE 1
           id == <<0,low>>
       IN /\ occupied' = occupied \cup {id}
          /\ bad' = (bad \/ id \in occupied)
    /\ chosen' = IF stale /\ SkipDangling THEN 2 ELSE 1
    /\ issued' = issued + 1
    /\ phase' = IF issued = 1 THEN "reopen" ELSE "adding"
    /\ UNCHANGED <<bank,old,inverse,shared,broken,current,other,clamped,bound,stale,high,suffix>>
Reopen ==
    /\ phase = "reopen" /\ phase' = IF broken /\ CheckReadback THEN "refused" ELSE "committed"
    /\ UNCHANGED <<bank,old,inverse,shared,broken,current,other,clamped,bound,stale,high,suffix,occupied,issued,chosen,bad>>

Next == Remove \/ Reserve \/ Reopen
Spec == Init /\ [][Next]_vars
TypeOK == phase \in {"review","blocked","detached","adding","reopen","refused","committed"}
          /\ current \subseteq {1,2} /\ issued \in 0..2 /\ chosen \in 0..2
Accepted == phase \notin {"review","blocked"}
PreserveCore == (bank = "core" /\ old # {}) => ~Accepted
VerifyInverse == (Weapon /\ ~inverse) => ~Accepted
ClearBoth == Accepted => current = {}
PreserveOther == other
SwitchSelected == (Accepted /\ Weapon /\ 1 \in old) => clamped
LastUser == (Accepted /\ Weapon) => bound = shared
NoImplicitEquip == (stale /\ issued > 0) => chosen # 1
NoReuse == ~bad
Readback == phase = "committed" => ~broken
=============================================================================
