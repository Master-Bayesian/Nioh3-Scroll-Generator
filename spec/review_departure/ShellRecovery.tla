------------------------ MODULE ShellRecovery ------------------------
EXTENDS Naturals
CONSTANTS OneLevel, ReturnFocus, KeepCaller, SameDecision, WaitForPrepare, KeepOnFailure, OfferRecovery
VARIABLES page, trigger, focus, dialog, draft, changed, preparing, action, unsafe, lost, catalog
vars == <<page, trigger, focus, dialog, draft, changed, preparing, action, unsafe, lost, catalog>>
Input == <<draft, changed, preparing, action, unsafe, lost, catalog>>
Menu == <<page,trigger,focus,dialog>>
Root == {"settings","language","details"}
Target == {"exit","reset","retry"}
Init ==
    /\ page = "closed" /\ trigger = "none" /\ focus = "none" /\ dialog = FALSE
    /\ draft = FALSE /\ changed = FALSE /\ preparing = FALSE /\ action = "idle"
    /\ unsafe = FALSE /\ lost = FALSE /\ catalog \in {"ready","recovery"}
Open(v) ==
    /\ page = "closed" /\ v \in Root /\ action = "idle"
    /\ page' = IF v = "details" THEN "game" ELSE v
    /\ trigger' = v /\ focus' = "panel"
    /\ UNCHANGED <<dialog,Input>>
Child(v) ==
    /\ page = "settings" /\ v \in {"game","about"} /\ ~dialog /\ action = "idle"
    /\ page' = v /\ focus' = "panel"
    /\ UNCHANGED <<trigger,dialog,Input>>
ShowDialog ==
    /\ ~dialog /\ page # "closed" /\ action = "idle"
    /\ dialog' = TRUE
    /\ UNCHANGED <<page,trigger,focus,Input>>
Back ==
    /\ page # "closed" /\ action = "idle"
    /\ LET nested == trigger = "settings" /\ page \in {"game","about"}
           hold == dialog /\ KeepCaller
       IN /\ page' = IF hold THEN page ELSE IF nested /\ OneLevel THEN "settings" ELSE "closed"
          /\ focus' = IF hold THEN focus ELSE IF ~ReturnFocus THEN "none"
                       ELSE IF nested THEN page ELSE trigger
          /\ lost' = (lost \/ (dialog /\ page' # page))
    /\ dialog' = FALSE
    /\ UNCHANGED <<trigger,draft,changed,preparing,action,unsafe,catalog>>
Edit ==
    /\ action = "idle" /\ ~preparing /\ draft' = TRUE
    /\ UNCHANGED <<Menu,changed,preparing,action,unsafe,lost,catalog>>
Request(v) ==
    /\ action = "idle" /\ v \in Target /\ ~preparing /\ ~dialog
    /\ (v = "retry" => catalog = "recovery")
    /\ action' = v /\ changed' = FALSE
    /\ UNCHANGED <<Menu,draft,preparing,unsafe,lost,catalog>>
Drift(v) ==
    /\ action \in Target /\ draft /\ v \in BOOLEAN
    /\ changed' = (changed \/ v) /\ preparing' = (preparing \/ ~v)
    /\ UNCHANGED <<Menu,draft,action,unsafe,lost,catalog>>
Decide(yes,success,loaded) ==
    /\ action \in Target /\ yes \in BOOLEAN /\ success \in BOOLEAN /\ loaded \in BOOLEAN
    /\ LET allow == (~draft \/ yes) /\ (~SameDecision \/ ~changed) /\ (~WaitForPrepare \/ ~preparing)
           leave == allow /\ success
       IN /\ unsafe' = (unsafe \/ (allow /\ (changed \/ preparing)))
          /\ lost' = (lost \/ (allow /\ ~success /\ draft /\ ~KeepOnFailure))
          /\ draft' = IF leave THEN FALSE ELSE draft
          /\ catalog' = IF leave /\ action = "retry"
                      THEN IF loaded THEN "ready" ELSE IF OfferRecovery THEN "recovery" ELSE "blank"
                      ELSE catalog
    /\ action' = "idle" /\ changed' = FALSE /\ preparing' = FALSE
    /\ UNCHANGED Menu
Next ==
    \/ \E v \in Root: Open(v)
    \/ \E v \in {"game","about"}: Child(v)
    \/ Back \/ ShowDialog \/ Edit
    \/ \E v \in Target: Request(v)
    \/ \E v \in BOOLEAN: Drift(v)
    \/ \E yes,success,loaded \in BOOLEAN: Decide(yes,success,loaded)
Spec == Init /\ [][Next]_vars
OneBack == focus \in {"game","about"} => page = "settings"
FocusRestored == page = "closed" => focus = trigger
CallerRetained == ~lost
CurrentDecision == ~unsafe
Actionable == catalog \in {"ready","recovery"}
=======================================================================
