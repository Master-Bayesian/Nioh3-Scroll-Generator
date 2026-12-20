----------------------------- MODULE SeedSearch -----------------------------
EXTENDS Naturals, FiniteSets
CONSTANTS ImplicitCpuFault, UncommittedCursorFault, OverflowCommitFault, RecoveryCommitFault
VARIABLES policy, preference, cuda, directcompute, backend, state,
          cursor, pending, checkpoint, published, publishCount, legacy
vars == <<policy, preference, cuda, directcompute, backend, state,
          cursor, pending, checkpoint, published, publishCount, legacy>>
Init == /\ policy \in {"strict", "allow"}
        /\ preference \in {"auto", "cuda", "directcompute"}
        /\ cuda \in BOOLEAN /\ directcompute \in BOOLEAN
        /\ backend = "none" /\ state = "ready"
        /\ cursor = 0 /\ pending = 0 /\ checkpoint = 0
        /\ published = {} /\ publishCount = 0 /\ legacy = FALSE
Selection == IF preference = "directcompute"
                THEN IF directcompute THEN "directcompute" ELSE "refused"
             ELSE IF cuda THEN "cuda"
             ELSE IF preference = "auto" /\ directcompute THEN "directcompute"
             ELSE IF policy = "allow" \/ ImplicitCpuFault THEN "cpu"
             ELSE "refused"
Select == /\ state = "ready" /\ backend' = Selection
          /\ state' = IF Selection = "refused" THEN "failed" ELSE "selected"
          /\ UNCHANGED <<policy, preference, cuda, directcompute,
                        cursor, pending, checkpoint, published, publishCount, legacy>>
Dispatch == /\ state = "selected" /\ state' = "running"
            /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                          cursor, pending, checkpoint, published, publishCount, legacy>>
Decide == /\ state = "running" /\ cursor < 3
          /\ pending' \in (cursor + 1)..3 /\ state' = "decided"
          /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                        cursor, checkpoint, published, publishCount, legacy>>
Publish == /\ state \in {"decided", "recovered"}
           /\ legacy' = (legacy \/ state = "recovered")
           /\ published' = published \cup ((cursor + 1)..pending)
           /\ publishCount' = publishCount + pending - cursor
           /\ cursor' = pending /\ checkpoint' = pending
           /\ state' = IF pending = 3 THEN "complete" ELSE "ready"
           /\ UNCHANGED <<policy, preference, cuda, directcompute, backend, pending>>
Cancel == /\ state \in {"running", "witness", "retrying", "decided", "recovered"} /\ state' = "cancelled"
          /\ cursor' = IF UncommittedCursorFault /\ cursor < 3
                         THEN cursor + 1 ELSE cursor
          /\ pending' = cursor'
          /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                        checkpoint, published, publishCount, legacy>>
Resume == /\ state = "cancelled" /\ state' = "ready" /\ backend' = "none"
          /\ UNCHANGED <<policy, preference, cuda, directcompute,
                        cursor, pending, checkpoint, published, publishCount, legacy>>
Failure == /\ state \in {"running", "witness", "retrying"} /\ state' = "failed" /\ pending' = cursor
           /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                         cursor, checkpoint, published, publishCount, legacy>>
\* Overflow discards the entire pending output and reselects the same prefix.
\* The injected defect advances the cursor using the discarded output.
Overflow == /\ state = "running" /\ cursor < 3
            /\ state' = "selected"
            /\ cursor' = IF OverflowCommitFault THEN cursor + 1 ELSE cursor
            /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                          pending, checkpoint, published, publishCount, legacy>>
\* This action represents a status-5 receipt with a valid trial and qualified
\* R4 primary pivot. Other faults take Failure.
EvaluationFault == /\ state = "running" /\ backend = "directcompute" /\ ~legacy
                   /\ state' = "witness"
                   /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                                  cursor, pending, checkpoint, published, publishCount, legacy>>
\* CPU witness success authorizes one re-dispatch of the undecided prefix.
RetryR4 == /\ state = "witness" /\ cursor < 3 /\ state' = "retrying"
           /\ cursor' = IF RecoveryCommitFault THEN cursor + 1 ELSE cursor
           /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                          pending, checkpoint, published, publishCount, legacy>>
DecideRetry == /\ state = "retrying" /\ cursor < 3
               /\ pending' \in (cursor + 1)..3 /\ state' = "recovered"
               /\ UNCHANGED <<policy, preference, cuda, directcompute, backend,
                              cursor, checkpoint, published, publishCount, legacy>>
Next == Select \/ Dispatch \/ Decide \/ Publish \/ Cancel \/ Resume \/ Failure \/ Overflow
        \/ EvaluationFault \/ RetryR4 \/ DecideRetry
Spec == Init /\ [][Next]_vars
TypeOK == /\ policy \in {"strict", "allow"}
          /\ preference \in {"auto", "cuda", "directcompute"}
          /\ backend \in {"none", "cuda", "directcompute", "cpu", "refused"}
          /\ state \in {"ready", "selected", "running", "witness", "retrying", "decided",
                        "recovered", "cancelled", "complete", "failed"} /\ legacy \in BOOLEAN
          /\ cursor \in 0..3 /\ checkpoint \in 0..3 /\ pending \in 0..3
          /\ published \subseteq 1..3 /\ publishCount \in 0..3
CpuRequiresOptIn == backend = "cpu" => policy = "allow"
CursorIsCommitted == cursor = checkpoint
PublishedPrefix == published = 1..checkpoint
PublishedOnce == publishCount = Cardinality(published)
GpuHasCapability == /\ (backend = "cuda" => cuda)
                    /\ (backend = "directcompute" => directcompute)
RecoveryUsesDirectCompute == (legacy \/ state \in {"witness", "retrying", "recovered"})
                             => directcompute /\ backend \in {"none", "directcompute"}
=============================================================================
