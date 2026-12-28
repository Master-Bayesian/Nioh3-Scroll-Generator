------------------------- MODULE ForecastPlanning -------------------------
EXTENDS Naturals
\* Two records, a bounded frontier, and a representative Shrine / Scroll request.
CONSTANTS LatePublish, SkipPaint, Overfill, IgnoreGrade, AcceptInnate, SeedAsWrite
VARIABLES scope, owner, phase, mode, counts, row, published, altered

vars == <<scope, owner, phase, mode, counts, row, published, altered>>
Limit == 3
Search == {"scroll", "core"}
Result == {"none", "found", "bounded"}
Init ==
    /\ scope = 0 /\ owner = 0 /\ phase = "idle" /\ mode = "scroll"
    /\ counts = 0 /\ row = [goal |-> FALSE, paint |-> FALSE, grade |-> 0,
                            stars |-> 0, slot |-> 2]
    /\ published = "none" /\ altered = FALSE

Begin ==
    /\ phase = "idle" /\ mode' \in Search /\ phase' = "running"
    /\ owner' = scope /\ counts' = 1 /\ published' = "none"
    /\ altered' = (mode' = "scroll" /\ SeedAsWrite)
    /\ row' = [goal |-> FALSE, paint |-> FALSE, grade |-> 0, stars |-> 0, slot |-> 2]
    /\ UNCHANGED scope

Enqueue ==
    /\ phase = "running" /\ (counts < Limit \/ Overfill)
    /\ counts' = counts + 1
    /\ IF mode = "scroll"
       THEN /\ row' \in [goal : BOOLEAN, paint : BOOLEAN, grade : {0}, stars : {0}, slot : {2}]
       ELSE /\ row' \in [goal : BOOLEAN, paint : {FALSE}, grade : 0..3, stars : 1..2, slot : 0..3]
            /\ (row'.slot >= 2 \/ AcceptInnate)
    /\ UNCHANGED <<scope, owner, phase, mode, published, altered>>

Cap == IF row.grade < 2 THEN 0 ELSE IF row.grade = 2 THEN 1 ELSE 2
Match == row.goal /\ IF mode = "scroll" THEN (row.paint \/ SkipPaint)
                    ELSE (row.stars <= Cap \/ IgnoreGrade)
Complete ==
    /\ phase = "running" /\ phase' = "idle"
    /\ published' = IF Match THEN "found" ELSE "bounded"
    /\ UNCHANGED <<scope, owner, mode, counts, row, altered>>

SwitchOrCancel ==
    /\ phase = "running" /\ phase' = "draining"
    /\ scope' = 1 - scope
    /\ UNCHANGED <<owner, mode, counts, row, published, altered>>

Release ==
    /\ phase = "draining" /\ phase' = "idle"
    /\ published' = IF LatePublish THEN "bounded" ELSE "none"
    /\ UNCHANGED <<scope, owner, mode, counts, row, altered>>

Next == Begin \/ Enqueue \/ Complete \/ SwitchOrCancel \/ Release
Spec == Init /\ [][Next]_vars
CurrentRequest == published \in Result /\ (published # "none" => owner = scope)
PaintedWhenLocked == (mode = "scroll" /\ published = "found") => (row.goal /\ row.paint)
FrontierBound == counts <= Limit
GradeLimit == (mode = "core" /\ published = "found") => (row.goal /\ row.stars <= Cap)
InnatesKept == mode = "core" => row.slot >= 2
SeedIsPreview == ~altered
=============================================================================
