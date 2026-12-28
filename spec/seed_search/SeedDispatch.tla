------------------------- MODULE SeedDispatch --------------------------
EXTENDS Naturals
\* Small and large pages model dense and sparse prefixes. An incomplete
\* allocation is visible only within a single local allocation attempt.
CONSTANTS CachePartial, UnprobedProjection, ReuseOverflow, CrossJob
VARIABLES phase, cached, available, projected, width, pending, owner, estimateOwner

vars == <<phase, cached, available, projected, width, pending, owner, estimateOwner>>
Init ==
    /\ phase = "empty" /\ cached = "none" /\ available \in BOOLEAN
    /\ projected = FALSE /\ width \in 1..2 /\ pending = 0
    /\ owner = 0 /\ estimateOwner = 0

Allocate ==
    /\ phase = "empty"
    /\ phase' = "preparing"
    /\ UNCHANGED <<cached, available, projected, width, pending, owner, estimateOwner>>

AllocationFailure ==
    /\ phase = "preparing" /\ phase' = "empty"
    /\ cached' = IF CachePartial THEN "partial" ELSE "none"
    /\ UNCHANGED <<available, projected, width, pending, owner, estimateOwner>>

Ready ==
    /\ phase = "preparing" /\ phase' = "idle"
    /\ cached' = "ready" /\ projected' = (available \/ UnprobedProjection)
    /\ UNCHANGED <<available, width, pending, owner, estimateOwner>>

Select ==
    /\ phase = "idle" /\ phase' = "running" /\ pending' = width
    /\ UNCHANGED <<cached, available, projected, width, owner, estimateOwner>>

Split ==
    /\ phase = "running" /\ pending > 1 /\ phase' = "split"
    /\ pending' = IF ReuseOverflow THEN pending ELSE 1
    /\ UNCHANGED <<cached, available, projected, width, owner, estimateOwner>>

Abort ==
    /\ phase \in {"running", "split"} /\ phase' = "idle" /\ pending' = 0
    /\ UNCHANGED <<cached, available, projected, width, owner, estimateOwner>>

Publish ==
    /\ phase \in {"running", "split"} /\ phase' = "idle"
    /\ pending' = 0 /\ width' \in 1..2
    /\ UNCHANGED <<cached, available, projected, owner, estimateOwner>>

NewJob ==
    /\ owner = 0 /\ phase = "idle" /\ owner' = 1
    /\ estimateOwner' = IF CrossJob THEN estimateOwner ELSE 1
    /\ width' \in (IF CrossJob THEN {width} ELSE 1..2)
    /\ UNCHANGED <<phase, cached, available, projected, pending>>

Next == Allocate \/ AllocationFailure \/ Ready \/ Select \/ Split \/ Abort \/ Publish \/ NewJob
Spec == Init /\ [][Next]_vars
CompleteCache == IF phase \in {"empty","preparing"} THEN cached = "none" ELSE cached = "ready"
QualifiedProjection == projected => available
SmallerPrefix == phase = "split" => pending < width
LocalEstimate == owner = estimateOwner
=======================================================================
