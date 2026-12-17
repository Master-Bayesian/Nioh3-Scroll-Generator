------------------------ MODULE PcSaveAdmission ------------------------
\* The version-specific front of SaveCommit. Terminal receipts, source
\* replacement and recovery belong to SaveCommit and ScrollDraftOwner.
CONSTANTS CheckLayout, CheckConfirmation, CheckCapability, CheckDonor, CheckReplay, CheckLiveConsent
VARIABLES layout, kind, binding, phase, confirmation, exact, unchanged, donor, replay, live_consent, backup
vars == <<layout, kind, binding, phase, confirmation, exact, unchanged, donor, replay, live_consent, backup>>
SupportedSave == {"edit", "install", "add", "delete", "restore", "resign"}
SupportedOps == SupportedSave \cup {"live"}
RefusedOps == {"native_scan", "unverified"}
Compatible == (kind = "live") \/ (layout = "pc3") \/ (layout = "legacy" /\ kind \in {"restore","resign"})
Eligible == /\ (CheckLayout => Compatible)
            /\ binding = "verified"
            /\ (kind = "resign" => donor # "cancelled" /\ (CheckDonor => donor = "matched"))
            /\ (CheckCapability => kind \in SupportedOps)
            /\ (kind = "install" /\ CheckReplay => replay = "matched")
Init ==
    /\ layout \in {"legacy", "pc3", "unknown"}
    /\ kind \in SupportedOps \cup RefusedOps
    /\ replay \in IF kind = "install" THEN {"matched", "mismatch", "none"} ELSE {"none"}
    /\ live_consent \in IF kind = "live" THEN {"unreviewed", "remembered_skip", "accepted"} ELSE {"unreviewed"}
    /\ backup \in IF kind = "live" THEN {"verified", "unverified", "none"} ELSE {"none"}
    /\ binding \in {"verified", "unsupported"}
    /\ donor \in IF kind = "resign" THEN {"cancelled", "mismatch", "matched"} ELSE {"none"}
    /\ phase = "open"
    /\ confirmation = "unchecked"
    /\ exact = FALSE
    /\ unchanged = FALSE
Prepare ==
    /\ phase = "open"
    /\ phase' = IF Eligible THEN "review" ELSE "refused"
    /\ UNCHANGED <<donor, replay, live_consent, backup, layout, kind, binding, confirmation, exact, unchanged>>
Discard ==
    /\ phase = "review"
    /\ phase' = "discarded"
    /\ UNCHANGED <<donor, replay, live_consent, backup, layout, kind, binding, confirmation, exact, unchanged>>
Confirm ==
    /\ phase = "review"
    /\ phase' = "claimed"
    /\ confirmation' \in IF kind = "live" THEN {"unchecked"} ELSE {"confirmed", "missing"}
    /\ unchanged' \in BOOLEAN
    /\ exact' \in BOOLEAN
    /\ UNCHANGED <<donor, replay, live_consent, backup, layout, kind, binding>>
Dispatch ==
    /\ phase = "claimed"
    /\ phase' = IF exact /\ unchanged
                   /\ (kind # "live" /\ CheckConfirmation => confirmation = "confirmed")
                   /\ (kind = "live" /\ CheckLiveConsent => live_consent = "accepted" /\ backup = "verified")
                THEN "core" ELSE "refused"
    /\ UNCHANGED <<donor, replay, live_consent, backup, layout, kind, binding, confirmation, exact, unchanged>>
Next == Prepare \/ Discard \/ Confirm \/ Dispatch
Spec == Init /\ [][Next]_vars
OnlyMatchingSave == phase = "core" => Compatible /\ binding = "verified" /\ unchanged /\ exact
OnlyMatchingDonor == (kind = "resign" /\ phase \in {"review", "claimed", "core"}) => donor = "matched"
ConfirmedAtTitle == (phase = "core" /\ kind # "live") => confirmation = "confirmed"
SupportedOperationsOnly == phase = "core" => kind \in SupportedOps
InstallReplayed == (kind = "install" /\ phase \in {"review", "claimed", "core"}) => replay = "matched"
LiveConsentRequired == (kind = "live" /\ phase = "core") => live_consent = "accepted" /\ backup = "verified"
=======================================================================
