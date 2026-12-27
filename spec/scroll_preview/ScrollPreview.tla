-------------------------- MODULE ScrollPreview ---------------------------
EXTENDS Naturals

CONSTANTS FilterBeforeFinish, PaintOriginal, InstallView, RerollRevealed

VARIABLES kind, query, star, phase, cleared, finished, painted,
          matched, visible, transfer, ordinary

vars == <<kind, query, star, phase, cleared, finished, painted,
          matched, visible, transfer, ordinary>>

Kinds == {"R3", "R4", "green", "R5"}
Queries == {"direct", "current", "target", "mixed", "revision"}
Views == {"first_clear", "finishing_touches", "revision"}
OrdinaryInput == IF kind \in {"R4", "green"} THEN "pair" ELSE "original"
Source == IF star THEN "revealed" ELSE "original"
MatchesTarget == kind = "green" /\ query \in {"target", "mixed"}
Allowed == CASE query = "target" -> kind = "green"
             [] query = "mixed" -> kind \in {"green", "R4"}
             [] query = "revision" -> kind = "R5"
             [] OTHER -> TRUE
Available == CASE kind = "green" -> Views
               [] kind = "R5" -> {"first_clear", "revision"}
               [] OTHER -> {"first_clear"}
Requested == CASE MatchesTarget -> "finishing_touches"
               [] kind = "R5" /\ query \in {"direct", "revision"} -> "revision"
               [] OTHER -> "first_clear"

Init ==
    /\ kind \in Kinds /\ query \in Queries /\ star \in BOOLEAN
    /\ phase = "pending"
    /\ cleared = "none" /\ finished = "none" /\ painted = "none"
    /\ matched = "none" /\ visible = "none"
    /\ transfer = "none" /\ ordinary = "none"

Project ==
    /\ phase = "pending"
    /\ phase' = "ready"
    /\ cleared' = Source
    /\ finished' = IF kind = "green" THEN "finished" ELSE "none"
    /\ painted' = CASE kind = "green" -> finished'
                    [] kind = "R5" -> IF PaintOriginal THEN "original" ELSE cleared'
                    [] OTHER -> "none"
    /\ ordinary' = IF RerollRevealed /\ star /\ kind = "R5"
                   THEN cleared' ELSE OrdinaryInput
    /\ UNCHANGED <<kind, query, star, matched, visible, transfer>>

Select ==
    /\ phase = "ready" /\ Allowed
    /\ phase' = "display"
    /\ matched' = IF FilterBeforeFinish /\ MatchesTarget THEN "first_clear" ELSE Requested
    /\ visible' = Requested
    /\ UNCHANGED <<kind, query, star, cleared, finished, painted, ordinary, transfer>>

Decline ==
    /\ phase = "ready" /\ ~Allowed
    /\ phase' = "rejected"
    /\ UNCHANGED <<kind, query, star, cleared, finished, painted, ordinary,
                   matched, visible, transfer>>

Toggle ==
    /\ phase = "display" /\ visible' \in Available
    /\ UNCHANGED <<kind, query, star, phase, cleared, finished, painted,
                   matched, transfer, ordinary>>

Add ==
    /\ phase = "display"
    /\ phase' = "installed"
    /\ transfer' = IF InstallView THEN visible ELSE "original"
    /\ UNCHANGED <<kind, query, star, cleared, finished, painted, ordinary,
                   matched, visible>>

Next == Project \/ Select \/ Decline \/ Toggle \/ Add
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ kind \in Kinds /\ query \in Queries /\ star \in BOOLEAN
    /\ phase \in {"pending","ready","display","rejected","installed"}
    /\ visible \in Views \cup {"none"} /\ matched \in Views \cup {"none"}
    /\ cleared \in {"none","original","revealed"} /\ finished \in {"none","finished"}
    /\ painted \in {"none","original","revealed","finished"}
    /\ transfer \in Views \cup {"none","original"}
    /\ ordinary \in {"none","original","pair","revealed"}

OnlyAvailable == IF phase \in {"display","installed"}
                 THEN Allowed /\ visible \in Available /\ matched \in Available
                 ELSE visible = "none" /\ matched = "none"
FilterUsesRequestedStage == phase \in {"display","installed"} => matched = Requested
RevisionUsesPriorStage ==
    phase # "pending" => CASE kind = "R5" -> painted = Source
                           [] kind = "green" -> painted = "finished"
                           [] OTHER -> painted = "none"
OrdinaryUsesPhysicalInput == phase # "pending" => ordinary = OrdinaryInput
InstallOriginal == IF phase = "installed" THEN transfer = "original" ELSE transfer = "none"
=============================================================================
