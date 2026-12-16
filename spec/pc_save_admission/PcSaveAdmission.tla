------------------------ MODULE PcSaveAdmission ------------------------
\* The version-specific front of SaveCommit. Terminal receipts, source
\* replacement and recovery belong to SaveCommit and ScrollDraftOwner.
CONSTANTS CheckLayout, CheckGame, CheckCapability
VARIABLES layout, kind, binding, phase, process, exact, unchanged
vars == <<layout, kind, binding, phase, process, exact, unchanged>>
Supported == {"edit", "restore", "delete"}
Eligible == /\ (CheckLayout => layout = "pc3")
            /\ binding = "verified"
            /\ (CheckCapability => kind \in Supported)
Init ==
    /\ layout \in {"legacy", "pc3", "unknown"}
    /\ kind \in Supported \cup {"live", "generation", "resign"}
    /\ binding \in {"verified", "unsupported"}
    /\ phase = "open"
    /\ process = "unchecked"
    /\ exact = FALSE
    /\ unchanged = FALSE
Prepare ==
    /\ phase = "open"
    /\ phase' = IF Eligible THEN "review" ELSE "refused"
    /\ UNCHANGED <<layout, kind, binding, process, exact, unchanged>>
Discard ==
    /\ phase = "review"
    /\ phase' = "discarded"
    /\ UNCHANGED <<layout, kind, binding, process, exact, unchanged>>
Confirm ==
    /\ phase = "review"
    /\ phase' = "claimed"
    /\ process' \in {"closed", "running", "unknown"}
    /\ unchanged' \in BOOLEAN
    /\ exact' \in BOOLEAN
    /\ UNCHANGED <<layout, kind, binding>>
Dispatch ==
    /\ phase = "claimed"
    /\ phase' = IF exact /\ unchanged /\ (CheckGame => process = "closed")
                THEN "core" ELSE "refused"
    /\ UNCHANGED <<layout, kind, binding, process, exact, unchanged>>
Next == Prepare \/ Discard \/ Confirm \/ Dispatch
Spec == Init /\ [][Next]_vars
OnlyMatchingSave == phase = "core" => layout = "pc3" /\ binding = "verified" /\ unchanged /\ exact
OnlyClosedGame == phase = "core" => process = "closed"
ExistingRecordsOnly == phase = "core" => kind \in Supported
=======================================================================
