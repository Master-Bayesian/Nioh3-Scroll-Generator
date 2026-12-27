---- MODULE EquipmentAddEnhancedSkill ----
\* One durable insertion claim, an optional exclusive skill edit, and a
\* New Items correction owned solely by the original insertion caller.
EXTENDS Naturals

CONSTANT ReuseFieldClaim, IgnoreReadback,
         RemarkOnRecovery, RemarkAfterView, TrustChangedSlot, IgnoreMarkReadback

VARIABLES phase, insertions, writes, applied, observed, mark
vars == <<phase, insertions, writes, applied, observed, mark>>

Init ==
    /\ phase = "prepared"
    /\ insertions = 0
    /\ writes = 0
    /\ applied = FALSE
    /\ observed = FALSE
    /\ mark = [recovery |-> FALSE, evidence |-> "pending", attempts |-> 0,
               confirmed |-> FALSE, result |-> "pending"]

ClaimInsertion ==
    /\ phase = "prepared"
    /\ phase' = "insertion_claimed"
    /\ UNCHANGED <<insertions, writes, applied, observed, mark>>

VerifyInsertion ==
    /\ phase = "insertion_claimed"
    /\ insertions' = insertions + 1
    /\ applied' \in BOOLEAN
    /\ \E recover \in BOOLEAN, proof \in {"legacy", "marked", "cleared", "viewed", "changed"} :
        /\ mark' = [mark EXCEPT !.recovery = recover, !.evidence = proof]
        /\ phase' = IF proof = "changed" /\ ~TrustChangedSlot THEN "slot_unverified" ELSE "inserted"
    /\ UNCHANGED <<writes, observed>>

ClaimField ==
    /\ phase = "inserted"
    /\ ~applied
    /\ IF ReuseFieldClaim THEN TRUE ELSE writes = 0
    /\ phase' = "field_claimed"
    /\ UNCHANGED <<insertions, writes, applied, observed, mark>>

CompareAndWrite ==
    /\ phase = "field_claimed"
    /\ phase' = "field_attempted"
    /\ writes' = writes + 1
    /\ applied' \in BOOLEAN
    /\ UNCHANGED <<insertions, observed, mark>>

CrashAfterClaim ==
    /\ phase \in {"field_claimed", "field_attempted"}
    /\ phase' = IF ReuseFieldClaim THEN "inserted" ELSE "field_recovery"
    /\ mark' = [mark EXCEPT !.recovery = TRUE]
    /\ UNCHANGED <<insertions, writes, applied, observed>>

RecordReceipt ==
    /\ phase \in {"inserted", "field_attempted", "field_recovery"}
    /\ observed' = applied
    /\ phase' = IF applied \/ IgnoreReadback THEN "review_mark" ELSE "field_unconfirmed"
    /\ UNCHANGED <<insertions, writes, applied, mark>>

RestoreAllowed ==
    /\ (~mark.recovery \/ RemarkOnRecovery)
    /\ (mark.evidence = "cleared" \/ (RemarkAfterView /\ mark.evidence = "viewed"))

KeepNativeResult ==
    /\ phase = "review_mark"
    /\ ~RestoreAllowed
    /\ phase' = "verified"
    /\ mark' = [mark EXCEPT !.confirmed = (mark.evidence = "marked"),
                            !.result = CASE mark.evidence = "marked" -> "present"
                                      [] mark.evidence = "legacy" -> "native"
                                      [] OTHER -> "absent"]
    /\ UNCHANGED <<insertions, writes, applied, observed>>

AttemptMark ==
    /\ phase = "review_mark"
    /\ RestoreAllowed
    /\ phase' = "mark_attempted"
    /\ mark' = [mark EXCEPT !.attempts = @ + 1]
    /\ UNCHANGED <<insertions, writes, applied, observed>>

CrashBeforeMarkReceipt ==
    /\ phase = "mark_attempted"
    /\ phase' = "review_mark"
    /\ \E proof \in {"marked", "cleared"} :
        mark' = [mark EXCEPT !.recovery = TRUE, !.evidence = proof]
    /\ UNCHANGED <<insertions, writes, applied, observed>>

ReadBackMark ==
    /\ phase = "mark_attempted"
    /\ \E ok \in BOOLEAN :
        /\ phase' = IF ok \/ IgnoreMarkReadback THEN "verified" ELSE "mark_unconfirmed"
        /\ mark' = [mark EXCEPT !.confirmed = ok, !.result =
                      IF ok \/ IgnoreMarkReadback THEN "present" ELSE "unconfirmed"]
    /\ UNCHANGED <<insertions, writes, applied, observed>>

Next == ClaimInsertion \/ VerifyInsertion \/ ClaimField \/ CompareAndWrite
        \/ CrashAfterClaim \/ RecordReceipt \/ KeepNativeResult \/ AttemptMark
        \/ CrashBeforeMarkReceipt \/ ReadBackMark
Spec == Init /\ [][Next]_vars

AtMostOneInsertion == insertions <= 1
AtMostOneFieldWrite == writes <= 1
FieldAfterInsertion == writes > 0 => insertions = 1
VerifiedReadback == phase \in {"review_mark", "verified"} => insertions = 1 /\ observed
PartialInsertion == phase = "field_unconfirmed" => insertions = 1 /\ ~observed
ChangedSlotStopsEdits == mark.evidence = "changed" => phase = "slot_unverified"
FreshMarkOnly == phase = "mark_attempted" => ~mark.recovery /\ mark.evidence = "cleared"
AtMostOneMarkerWrite == mark.attempts <= 1
ConfirmedNewItem == mark.result = "present" => phase = "verified" /\ mark.confirmed
MarkerAfterSkill == mark.attempts > 0 => observed /\ applied /\ insertions = 1
PartialMark == phase = "mark_unconfirmed" => mark.result = "unconfirmed" /\ ~mark.confirmed
====
