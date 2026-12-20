---- MODULE EquipmentAddEnhancedSkill ----
\* Native insertion uses the existing dispatch claim. The field claim is
\* exclusive and survives process exit. Receipt settlement owns recovery
\* until there is a matching readback or a terminal partial result.
EXTENDS Naturals

CONSTANT ReuseFieldClaim, IgnoreReadback

VARIABLES phase, insertions, writes, applied, observed
vars == <<phase, insertions, writes, applied, observed>>

Init ==
    /\ phase = "prepared"
    /\ insertions = 0
    /\ writes = 0
    /\ applied = FALSE
    /\ observed = FALSE

ClaimInsertion ==
    /\ phase = "prepared"
    /\ phase' = "insertion_claimed"
    /\ UNCHANGED <<insertions, writes, applied, observed>>

VerifyInsertion ==
    /\ phase = "insertion_claimed"
    /\ phase' = "inserted"
    /\ insertions' = insertions + 1
    /\ applied' \in BOOLEAN
    /\ UNCHANGED <<writes, observed>>

ClaimField ==
    /\ phase = "inserted"
    /\ ~applied
    /\ IF ReuseFieldClaim THEN TRUE ELSE writes = 0
    /\ phase' = "field_claimed"
    /\ UNCHANGED <<insertions, writes, applied, observed>>

CompareAndWrite ==
    /\ phase = "field_claimed"
    /\ phase' = "field_attempted"
    /\ writes' = writes + 1
    /\ applied' \in BOOLEAN
    /\ UNCHANGED <<insertions, observed>>

CrashAfterClaim ==
    /\ phase \in {"field_claimed", "field_attempted"}
    /\ phase' = IF ReuseFieldClaim THEN "inserted" ELSE "field_recovery"
    /\ UNCHANGED <<insertions, writes, applied, observed>>

RecordReceipt ==
    /\ phase \in {"inserted", "field_attempted", "field_recovery"}
    /\ observed' = applied
    /\ phase' = IF applied \/ IgnoreReadback THEN "verified" ELSE "field_unconfirmed"
    /\ UNCHANGED <<insertions, writes, applied>>

Next == ClaimInsertion \/ VerifyInsertion \/ ClaimField \/ CompareAndWrite \/ CrashAfterClaim \/ RecordReceipt
Spec == Init /\ [][Next]_vars

AtMostOneInsertion == insertions <= 1
AtMostOneFieldWrite == writes <= 1
FieldAfterInsertion == writes > 0 => insertions = 1
VerifiedReadback == phase = "verified" => insertions = 1 /\ observed
PartialInsertion == phase = "field_unconfirmed" => insertions = 1 /\ ~observed
====
