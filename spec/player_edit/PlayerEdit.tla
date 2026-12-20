----------------------------- MODULE PlayerEdit -----------------------------
EXTENDS TLC

CONSTANT RequireDurableIntent
VARIABLES receipt, owner, intent, attempted, observed
vars == <<receipt, owner, intent, attempted, observed>>

Init ==
    /\ receipt = "none"
    /\ owner = FALSE
    /\ intent = FALSE
    /\ attempted = FALSE
    /\ observed = "before"

\* The worker takes the shared admission lock and persists the uncertain receipt.
RecordIntent ==
    /\ receipt = "none"
    /\ ~owner
    /\ receipt' = "uncertain"
    /\ owner' = TRUE
    /\ intent' = TRUE
    /\ UNCHANGED <<attempted, observed>>

\* The write may fail before changing data, stop halfway, or land completely.
Dispatch ==
    /\ ~attempted
    /\ IF RequireDurableIntent THEN owner /\ intent ELSE receipt \in {"none", "uncertain"}
    /\ attempted' = TRUE
    /\ observed' \in {"before", "partial", "after"}
    /\ UNCHANGED <<receipt, owner, intent>>

RejectBeforeDispatch ==
    /\ owner /\ ~attempted
    /\ receipt' = "rejected"
    /\ owner' = FALSE
    /\ UNCHANGED <<intent, attempted, observed>>

\* Verified is published only after the full snapshot matches.
Verify ==
    /\ owner /\ attempted /\ observed = "after"
    /\ receipt' = "verified"
    /\ owner' = FALSE
    /\ UNCHANGED <<intent, attempted, observed>>

ReleaseUncertain ==
    /\ owner
    /\ owner' = FALSE
    /\ UNCHANGED <<receipt, intent, attempted, observed>>

Recover ==
    /\ receipt = "uncertain" /\ ~owner
    /\ receipt' = CASE observed = "after" -> "verified"
                    [] observed = "before" -> "not_applied"
                    [] OTHER -> "uncertain"
    /\ UNCHANGED <<owner, intent, attempted, observed>>

Expire ==
    /\ receipt = "uncertain" /\ ~owner
    /\ receipt' = "expired"
    /\ UNCHANGED <<owner, intent, attempted, observed>>

Next == RecordIntent \/ Dispatch \/ RejectBeforeDispatch \/ Verify \/ ReleaseUncertain \/ Recover \/ Expire
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ receipt \in {"none", "uncertain", "verified", "rejected", "not_applied", "expired"}
    /\ owner \in BOOLEAN
    /\ intent \in BOOLEAN
    /\ attempted \in BOOLEAN
    /\ observed \in {"before", "partial", "after"}

WriteHasDurableIntent == attempted => intent
VerifiedMatchesReview == receipt = "verified" => observed = "after"
MixedWriteStaysFenced == observed = "partial" => receipt \in {"uncertain", "expired"}
=============================================================================
