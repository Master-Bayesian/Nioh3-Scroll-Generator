------------------------ MODULE BatchReceipt ------------------------
EXTENDS Naturals
CONSTANTS Persist, Passive, PreserveHoles, KeepSuffix, MatchOwner, OnlyUntouched, KeepReminder, VisibleOnly

VARIABLES phase, marker, writes, prefix, tail, final, items, selected, owned
vars == <<phase, marker, writes, prefix, tail, final, items, selected, owned>>
Index == 1..3
Outcomes == {"verified","rejected","not_started","unresolved"}
Empty == [i \in Index |-> "unresolved"]
Init == /\ phase = "review" /\ marker = "absent" /\ writes = 0
        /\ prefix = 0 /\ tail = "none" /\ final = FALSE /\ items = Empty
        /\ selected = {} /\ owned = FALSE
Submit == /\ phase = "review"
          /\ \E canStore \in BOOLEAN :
             /\ marker' = IF canStore THEN "exact" ELSE "denied"
             /\ phase' = IF canStore THEN "submitted" ELSE "blocked"
             /\ writes' = IF canStore \/ ~Persist THEN 1 ELSE 0
          /\ UNCHANGED <<prefix, tail, final, items, selected, owned>>
Journal == /\ phase = "submitted"
           /\ prefix' \in 0..3 /\ tail' \in {"none","rejected","unresolved"}
           /\ (prefix' = 3 => tail' = "none")
           /\ final' \in BOOLEAN
           /\ marker' \in {"exact","damaged","foreign"}
           /\ phase' = "reopen"
           /\ UNCHANGED <<writes, items, selected, owned>>
Fact(i) == IF i <= prefix THEN "verified"
           ELSE IF i = prefix + 1 /\ tail # "none" THEN tail
           ELSE IF final \/ tail = "rejected" THEN "not_started" ELSE "unresolved"
Display(i) == IF ~PreserveHoles /\ Fact(i) = "unresolved" THEN "not_started"
              ELSE IF ~KeepSuffix /\ Fact(i) = "not_started" THEN "verified"
              ELSE Fact(i)
Inspect == /\ phase = "reopen"
           /\ phase' = "checked"
           /\ items' = [i \in Index |-> Display(i)]
           /\ owned' = (marker = "exact" \/ ~MatchOwner)
           /\ writes' = IF Passive THEN writes ELSE writes+1
           /\ UNCHANGED <<prefix,tail,final,marker,selected>>
Unconfirmed == \E i \in Index : items[i] = "unresolved"
Offer == /\ phase = "checked"
         /\ selected' = IF owned /\ ~Unconfirmed
                         THEN {i \in Index : items[i] = "not_started" \/ ~OnlyUntouched} ELSE {}
         /\ marker' = IF owned /\ (~Unconfirmed \/ ~KeepReminder) THEN "absent" ELSE marker
         /\ phase' = "done"
         /\ UNCHANGED <<prefix,tail,final,writes,items,owned>>
CloseBeforeReceipt == /\ phase = "reopen"
                      /\ phase' = "closed"
                      /\ marker' = IF VisibleOnly THEN marker ELSE "absent"
                      /\ UNCHANGED <<prefix,tail,final,writes,items,selected,owned>>
Next == Submit \/ Journal \/ Inspect \/ Offer \/ CloseBeforeReceipt
Spec == Init /\ [][Next]_vars
TypeOK == /\ phase \in {"review","submitted","blocked","reopen","checked","done","closed"}
          /\ marker \in {"absent","denied","exact","damaged","foreign"}
          /\ writes \in 0..2 /\ prefix \in 0..3 /\ selected \subseteq Index
          /\ items \in [Index -> Outcomes] /\ final \in BOOLEAN /\ owned \in BOOLEAN
          /\ tail \in {"none","rejected","unresolved"}
DurableBeforeDispatch == marker = "denied" => writes = 0
NeverReplay == writes <= 1
ExactAccounting == phase \in {"checked","done"} => \A i \in Index : items[i] = Fact(i)
RequireIdentity == phase = "checked" /\ owned => marker = "exact"
ClosedRetains == phase = "closed" => marker # "absent"
KeepPending == phase = "done" /\ Unconfirmed => marker # "absent"
RetrySelection == \A i \in selected : owned /\ Fact(i) = "not_started"
=============================================================================
