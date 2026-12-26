------------------------ MODULE ScrollReview ------------------------
EXTENDS Naturals
CONSTANTS BindConsent, BindReply, KeepReview, RouteByReview, ScopeDiscard, KeepStop, WithdrawFirst

\* Editor.prepareDelete maps to Warn, Acknowledge and Receive. The checkbox
\* and source handlers implement Select. Inspect only affects the Notice.
\* Editor.applyReal is Confirm. SaveSession.discardIfOwned implements Discard,
\* FailedDiscard and RetryDiscard. The empty editor handles LoseInventory.
\* Each selection represents a full inventory generation, selected records and
\* locked subset. Epoch 2 can have the same displayed slots as epoch 0.
VARIABLES phase, epoch, warned, requested, description, route, owner, live,
          inventory, recovery, cleanup
vars == <<phase, epoch, warned, requested, description, route, owner, live,
          inventory, recovery, cleanup>>

Init ==
    /\ phase = "idle" /\ epoch = 0 /\ warned = 3 /\ requested = 3
    /\ description = "none" /\ route = "none" /\ owner = "none"
    /\ live \in BOOLEAN /\ inventory = TRUE /\ recovery = TRUE /\ cleanup = FALSE

Warn ==
    /\ phase = "idle" /\ inventory
    /\ phase' = "warning" /\ warned' = epoch
    /\ UNCHANGED <<epoch, requested, description, route, owner, live, inventory, recovery, cleanup>>

Acknowledge ==
    /\ phase = "warning"
    /\ phase' = "checking" /\ requested' = epoch
    /\ UNCHANGED <<epoch, warned, description, route, owner, live, inventory, recovery, cleanup>>

Select ==
    /\ phase \in {"warning","checking","review"} /\ epoch < 2
    /\ epoch' = epoch + 1
    /\ phase' = IF phase = "checking" \/ (phase = "warning" /\ ~BindConsent)
                  THEN phase ELSE "idle"
    /\ owner' = IF phase = "review" THEN "none" ELSE owner
    /\ UNCHANGED <<warned, requested, description, route, live, inventory, recovery, cleanup>>

Receive ==
    /\ phase = "checking"
    /\ phase' = IF BindReply /\ requested # epoch THEN "idle" ELSE "review"
    /\ owner' = IF phase' = "review" THEN "delete" ELSE "none"
    /\ description' = "delete"
    /\ UNCHANGED <<epoch, warned, requested, route, live, inventory, recovery, cleanup>>

Inspect ==
    /\ phase = "review"
    /\ description' = IF KeepReview THEN description ELSE "status"
    /\ UNCHANGED <<phase, epoch, warned, requested, route, owner, live, inventory, recovery, cleanup>>

Confirm ==
    /\ phase = "review" /\ owner = "delete"
    /\ phase' = "sent" /\ route' = IF live /\ ~RouteByReview THEN "live" ELSE "delete"
    /\ owner' = "none"
    /\ UNCHANGED <<epoch, warned, requested, description, live, inventory, recovery, cleanup>>

ReplaceOwner ==
    /\ phase = "review"
    /\ phase' = "obsolete" /\ owner' = "other"
    /\ UNCHANGED <<epoch, warned, requested, description, route, live, inventory, recovery, cleanup>>

FailedDiscard ==
    /\ phase = "review"
    /\ phase' = "retry"
    /\ route' = IF WithdrawFirst THEN "none" ELSE "delete"
    /\ UNCHANGED <<epoch, warned, requested, description, owner, live, inventory, recovery, cleanup>>

RetryDiscard ==
    /\ phase = "retry"
    /\ phase' = "idle" /\ owner' = "none"
    /\ UNCHANGED <<epoch, warned, requested, description, route, live, inventory, recovery, cleanup>>

Discard ==
    /\ phase = "obsolete" /\ ~cleanup
    /\ owner' = IF ScopeDiscard THEN owner ELSE "none"
    /\ cleanup' = TRUE
    /\ UNCHANGED <<phase, epoch, warned, requested, description, route, live, inventory, recovery>>

LoseInventory ==
    /\ inventory /\ phase # "sent"
    /\ inventory' = FALSE /\ recovery' = KeepStop
    /\ phase' = "empty" /\ owner' = IF owner = "delete" THEN "none" ELSE owner
    /\ UNCHANGED <<epoch, warned, requested, description, route, live, cleanup>>

Next == Warn \/ Acknowledge \/ Select \/ Receive \/ Inspect \/ Confirm \/ ReplaceOwner \/ Discard \/ FailedDiscard \/ RetryDiscard \/ LoseInventory
Spec == Init /\ [][Next]_vars
TypeOK == phase \in {"idle","warning","checking","review","sent","obsolete","empty","retry"} /\
          epoch \in 0..2 /\ warned \in 0..3 /\ requested \in 0..3 /\
          description \in {"none","status","delete"} /\ route \in {"none","delete","live"} /\
          owner \in {"none","other","delete"} /\ {live,inventory,recovery,cleanup} \subseteq BOOLEAN
SameConsent == phase = "checking" => requested = warned
SameSelection == phase \in {"review","sent"} => requested = epoch
AccurateReview == phase = "review" => description = "delete"
ReviewedRoute == phase = "sent" => route = "delete"
OtherOwnerSurvives == cleanup => owner = "other"
CanStop == ~inventory => recovery
NoSubmissionAfterDiscard == phase = "retry" => route = "none"
=============================================================================
