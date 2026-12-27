--------------------- MODULE LoadoutInventory ---------------------
EXTENDS Naturals

\* One requested record, with capacity, a reproducible recipe and all
\* unrelated guards satisfied. The existing Loadout model owns commits.
CONSTANTS Overblock, AssumeMissing, DuplicatePending, BindConflict,
          RewriteBrokenLinks, RepeatSupply

VARIABLES phase, coverage, local, kind, created, offer, preset, equip
vars == <<phase, coverage, local, kind, created, offer, preset, equip>>

CompleteScan == coverage # "partial"
ValidLinks == coverage \in {"complete", "identities"}
Unique == local = "unique"

Init ==
    /\ phase = "scan"
    /\ coverage \in {"complete", "identities", "links", "partial"}
    /\ local \in {"absent", "unique", "conflict", "pending"}
    /\ (local = "conflict" => coverage # "complete")
    /\ kind \in {"gear", "scroll"}
    /\ (local = "pending" => kind = "scroll")
    /\ created = 0
    /\ offer = FALSE /\ preset = FALSE /\ equip = FALSE

Review ==
    /\ phase = "scan"
    /\ phase' = "reviewed"
    /\ offer' = ((CompleteScan \/ AssumeMissing)
                 /\ (~Overblock \/ coverage = "complete")
                 /\ (local = "absent" \/ (DuplicatePending /\ local = "pending")
                     \/ (RepeatSupply /\ Unique /\ created > 0)))
    /\ preset' = (CompleteScan /\ (Unique \/ (BindConflict /\ local = "conflict")))
    /\ equip' = (preset' /\ (ValidLinks \/ RewriteBrokenLinks))
    /\ UNCHANGED <<coverage, local, kind, created>>

Supply ==
    /\ phase = "reviewed" /\ offer /\ created < 2
    /\ phase' = "scan"
    /\ created' = created + 1
    /\ local' = IF kind = "scroll" THEN "pending" ELSE "unique"
    /\ offer' = FALSE /\ preset' = FALSE /\ equip' = FALSE
    /\ UNCHANGED <<coverage, kind>>

Next == Review \/ Supply
Spec == Init /\ [][Next]_vars

SafeMissingOffered ==
    phase = "reviewed" /\ CompleteScan /\ local = "absent" => offer
NoAssumedAbsence == offer => CompleteScan
PendingReserved == local = "pending" => offer = FALSE
UniqueReferences == (preset \/ equip) => (CompleteScan /\ Unique)
OnlyVerifiedLinks == equip => ValidLinks
AtMostOnce == created <= 1
NoCollateralBlock ==
    phase = "reviewed" /\ CompleteScan /\ Unique => (preset /\ (ValidLinks => equip))
=====================================================================
