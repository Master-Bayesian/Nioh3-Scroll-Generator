------------------------- MODULE ScrollForecast -------------------------
EXTENDS Naturals
\* Three rows and two choices suffice to witness rebranching and lookahead.
CONSTANTS Parallel, Recurse, Leak, StaleSuffix, AutoFill, Install, DropPrefix, ResetOnBusy
VARIABLES scope, phase, owner, rowCount, choice, suffix, extra, pending,
          inspected, wrote, kept

vars == <<scope, phase, owner, rowCount, choice, suffix, extra, pending,
          inspected, wrote, kept>>
Depth == 3
Breadth == 2
Batch == IF Parallel THEN 2 ELSE 1
Active == phase \in {"reading", "comparing"}

Init ==
    /\ scope = 0 /\ owner = 0 /\ phase = "idle" /\ rowCount = 0
    /\ choice = 0 /\ suffix = 0 /\ extra = FALSE /\ pending = 0
    /\ inspected = 0 /\ wrote = FALSE /\ kept = TRUE

Read ==
    /\ phase = "idle" /\ rowCount < Depth
    /\ (rowCount = 0 \/ extra \/ AutoFill)
    /\ phase' = "reading" /\ pending' = Batch /\ owner' = scope
    /\ UNCHANGED <<scope, rowCount, choice, suffix, extra, inspected, wrote, kept>>

AllowExtra ==
    /\ phase = "idle" /\ rowCount = 1 /\ ~extra
    /\ extra' = TRUE
    /\ UNCHANGED <<scope, phase, owner, rowCount, choice, suffix, pending, inspected, wrote, kept>>

Finish ==
    /\ phase = "reading" /\ rowCount' = rowCount + 1
    /\ phase' = "idle" /\ pending' = 0 /\ suffix' = choice
    /\ wrote' = Install
    /\ UNCHANGED <<scope, owner, choice, extra, inspected, kept>>

Choose ==
    /\ phase = "idle" /\ rowCount >= 1
    /\ choice' = 1 - choice /\ rowCount' = IF StaleSuffix THEN rowCount ELSE 1
    /\ inspected' = 0
    /\ UNCHANGED <<scope, phase, owner, suffix, extra, pending, wrote, kept>>

Compare ==
    /\ phase = "idle" /\ rowCount >= 1 /\ extra
    /\ phase' = "comparing" /\ pending' = Batch /\ inspected' = 0
    /\ UNCHANGED <<scope, owner, rowCount, choice, suffix, extra, wrote, kept>>

NextChild ==
    /\ phase = "comparing" /\ inspected' = inspected + 1
    /\ LET more == inspected' < Breadth \/ Recurse
       IN /\ phase' = IF more THEN "comparing" ELSE "idle"
          /\ pending' = IF more THEN Batch ELSE 0
    /\ UNCHANGED <<scope, owner, rowCount, choice, suffix, extra, wrote, kept>>

FailOrStop ==
    /\ Active
    /\ kept' = ~(DropPrefix /\ rowCount > 0)
    /\ rowCount' = IF DropPrefix THEN 0 ELSE rowCount
    /\ phase' = "idle" /\ pending' = 0
    /\ UNCHANGED <<scope, owner, choice, suffix, extra, inspected, wrote>>

WorkerBusy ==
    /\ phase = "idle" /\ rowCount > 0
    /\ rowCount' = IF ResetOnBusy THEN 0 ELSE rowCount
    /\ kept' = ~ResetOnBusy
    /\ UNCHANGED <<scope, phase, owner, choice, suffix, extra, pending, inspected, wrote>>

Switch ==
    /\ Active /\ scope = 0 /\ scope' = 1
    /\ phase' = "drain" /\ rowCount' = 0 /\ inspected' = 0
    /\ choice' = 0 /\ suffix' = 0 /\ extra' = FALSE
    /\ UNCHANGED <<owner, pending, wrote, kept>>

LateReply ==
    /\ phase = "drain" /\ pending' = 0 /\ phase' = "idle"
    /\ rowCount' = IF Leak THEN 1 ELSE 0
    /\ UNCHANGED <<scope, owner, choice, suffix, extra, inspected, wrote, kept>>

Next == Read \/ AllowExtra \/ Finish \/ Choose \/ Compare \/ NextChild
        \/ FailOrStop \/ WorkerBusy \/ Switch \/ LateReply
Spec == Init /\ [][Next]_vars
SingleRead == pending <= 1
ImmediateAlternatives == inspected <= Breadth
VisibleOwner == rowCount > 0 => owner = scope
ExactBranch == rowCount > 1 => choice = suffix
ExplicitExtra == rowCount > 1 => extra
ReadOnly == ~wrote
PrefixKept == kept
DepthBound == rowCount <= Depth
========================================================================
