---------------------- MODULE VisualAddonTransaction ------------------------
EXTENDS TLC

CONSTANT CheckFileIdentity

Files == {"proxy", "addon"}
Contents == {"absent", "original", "installed", "external"}
Transactions == {"install", "uninstall"}
Idle == "idle"
Baseline == [proxy |-> "original", addon |-> "absent"]
Installed == [f \in Files |-> "installed"]

VARIABLES disk, active, transaction, before, after, running, clobbered
vars == <<disk, active, transaction, before, after, running, clobbered>>

Init ==
    /\ disk = Baseline
    /\ active = FALSE
    /\ transaction = Idle
    /\ before = Baseline
    /\ after = Baseline
    /\ running = FALSE
    /\ clobbered = FALSE

\* Store::apply verifies the expected snapshot and commits the pending journal.
Prepare ==
    /\ transaction = Idle /\ ~running
    /\ disk = IF active THEN Installed ELSE Baseline
    /\ transaction' = IF active THEN "uninstall" ELSE "install"
    /\ before' = disk
    /\ after' = IF active THEN Baseline ELSE Installed
    /\ UNCHANGED <<disk, active, running, clobbered>>

\* Store::replace requires the expected SHA and a stopped game for either direction.
Replace(f, source, destination) ==
    /\ transaction \in Transactions /\ ~running
    /\ disk[f] # destination[f]
    /\ ~CheckFileIdentity \/ disk[f] = source[f]
    /\ disk' = [disk EXCEPT ![f] = destination[f]]
    /\ clobbered' = (clobbered \/ disk[f] # source[f])
    /\ UNCHANGED <<active, transaction, before, after, running>>

\* Commit swaps the active backup reference and clears the pending journal.
Commit ==
    /\ transaction \in Transactions /\ disk = after
    /\ active' = (transaction = "install")
    /\ transaction' = Idle
    /\ UNCHANGED <<disk, before, after, running, clobbered>>

\* Store::recover replays the pending log backwards and then clears it.
RollbackComplete ==
    /\ transaction \in Transactions /\ ~running /\ disk = before
    /\ transaction' = Idle
    /\ UNCHANGED <<disk, active, before, after, running, clobbered>>

ChangeOutsideStudio ==
    \E f \in Files:
        /\ disk' = [disk EXCEPT ![f] = "external"]
        /\ UNCHANGED <<active, transaction, before, after, running, clobbered>>

GameTransition ==
    /\ running' = ~running
    /\ UNCHANGED <<disk, active, transaction, before, after, clobbered>>

Next ==
    \/ Prepare \/ Commit \/ RollbackComplete \/ ChangeOutsideStudio \/ GameTransition
    \/ \E f \in Files: Replace(f, before, after) \/ Replace(f, after, before)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ disk \in [Files -> Contents]
    /\ before \in [Files -> Contents] /\ after \in [Files -> Contents]
    /\ active \in BOOLEAN /\ running \in BOOLEAN /\ clobbered \in BOOLEAN
    /\ transaction \in Transactions \cup {Idle}

NoUnownedOverwrite == ~clobbered
=============================================================================
