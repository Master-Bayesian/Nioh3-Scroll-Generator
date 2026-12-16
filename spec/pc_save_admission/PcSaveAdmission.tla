------------------------ MODULE PcSaveAdmission ------------------------
\* The version-specific front of SaveCommit. Terminal receipts, source
\* replacement and recovery belong to SaveCommit and ScrollDraftOwner.
CONSTANTS CheckLayout, CheckConfirmation, CheckCapability, CheckDonor
VARIABLES layout, kind, binding, phase, confirmation, exact, unchanged, donor
vars == <<layout, kind, binding, phase, confirmation, exact, unchanged, donor>>
Supported == {"edit", "restore", "delete", "resign"}
Compatible == layout = "pc3" \/ (layout = "legacy" /\ kind \in {"restore","resign"})
Eligible == /\ (CheckLayout => Compatible)
            /\ binding = "verified"
            /\ (kind = "resign" => donor # "cancelled" /\ (CheckDonor => donor = "matched"))
            /\ (CheckCapability => kind \in Supported)
Init ==
    /\ layout \in {"legacy", "pc3", "unknown"}
    /\ kind \in Supported \cup {"live", "generation", "unverified"}
    /\ binding \in {"verified", "unsupported"}
    /\ donor \in IF kind = "resign" THEN {"cancelled", "mismatch", "matched"} ELSE {"none"}
    /\ phase = "open"
    /\ confirmation = "unchecked"
    /\ exact = FALSE
    /\ unchanged = FALSE
Prepare ==
    /\ phase = "open"
    /\ phase' = IF Eligible THEN "review" ELSE "refused"
    /\ UNCHANGED <<donor, layout, kind, binding, confirmation, exact, unchanged>>
Discard ==
    /\ phase = "review"
    /\ phase' = "discarded"
    /\ UNCHANGED <<donor, layout, kind, binding, confirmation, exact, unchanged>>
Confirm ==
    /\ phase = "review"
    /\ phase' = "claimed"
    /\ confirmation' \in {"confirmed", "missing"}
    /\ unchanged' \in BOOLEAN
    /\ exact' \in BOOLEAN
    /\ UNCHANGED <<donor, layout, kind, binding>>
Dispatch ==
    /\ phase = "claimed"
    /\ phase' = IF exact /\ unchanged /\ (CheckConfirmation => confirmation = "confirmed")
                THEN "core" ELSE "refused"
    /\ UNCHANGED <<donor, layout, kind, binding, confirmation, exact, unchanged>>
Next == Prepare \/ Discard \/ Confirm \/ Dispatch
Spec == Init /\ [][Next]_vars
OnlyMatchingSave == phase = "core" => Compatible /\ binding = "verified" /\ unchanged /\ exact
OnlyMatchingDonor == (kind = "resign" /\ phase \in {"review", "claimed", "core"}) => donor = "matched"
ConfirmedAtTitle == phase = "core" => confirmation = "confirmed"
ExistingRecordsOnly == phase = "core" => kind \in Supported
=======================================================================
