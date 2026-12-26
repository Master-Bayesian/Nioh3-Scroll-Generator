------------------------ MODULE LiveBatchReview ------------------------
EXTENDS Naturals
CONSTANTS GuardExpiry, GuardRefresh, GuardDispatch, GuardNext

\* Two items and one possible refresh. Each read may observe a new process
\* lifetime, process owner or target. Changes can be transient.
VARIABLES phase, captured, expiredOwner, refreshedOwner, target, bad, sent
vars == <<phase, captured, expiredOwner, refreshedOwner, target, bad, sent>>

Init ==
    /\ phase = "reviewed" /\ captured = 0 /\ target = 0
    /\ expiredOwner = 0 /\ refreshedOwner = 0 /\ bad = FALSE /\ sent = 0

\* LiveAddApplication.execute_owned checks the expiring observation.
Inspect(p, drift) ==
    /\ phase = "reviewed" /\ expiredOwner' = p
    /\ phase' = IF p # captured /\ GuardExpiry THEN "blocked"
                ELSE IF drift \/ p # captured THEN "refresh" ELSE "prepared"
    /\ UNCHANGED <<captured, refreshedOwner, target, bad, sent>>

\* refresh_batch_first cancels the exclusive original claim. prepare_owned
\* binds the replacement before accepting a new preview.
Refresh(p) ==
    /\ phase = "refresh" /\ refreshedOwner' = p
    /\ phase' = IF GuardRefresh /\ p # captured THEN "blocked" ELSE "prepared"
    /\ target' = p
    /\ UNCHANGED <<captured, expiredOwner, bad, sent>>

Continue(p) ==
    /\ phase = "verified" /\ target' = p
    /\ phase' = IF GuardNext /\ p # captured THEN "blocked" ELSE "prepared"
    /\ UNCHANGED <<captured, expiredOwner, refreshedOwner, bad, sent>>

Dispatch(p) ==
    /\ phase = "prepared"
    /\ LET allowed == p = target \/ ~GuardDispatch IN
       /\ phase' = IF ~allowed THEN "blocked" ELSE IF sent = 0 THEN "verified" ELSE "done"
       /\ sent' = IF allowed THEN sent + 1 ELSE sent
       /\ bad' = (bad \/ (allowed /\ (p # captured \/ expiredOwner # captured \/
                  refreshedOwner # captured \/ target # captured)))
    /\ UNCHANGED <<captured, expiredOwner, refreshedOwner, target>>

Next == \E p \in 0..1 : (\E d \in BOOLEAN : Inspect(p,d)) \/ Refresh(p) \/ Dispatch(p) \/ Continue(p)
Spec == Init /\ [][Next]_vars
TypeOK == phase \in {"reviewed","refresh","prepared","blocked","verified","done"} /\
          {captured, expiredOwner, refreshedOwner, target} \subseteq 0..1 /\ sent \in 0..2 /\ bad \in BOOLEAN
OnlyReviewedLifetime == ~bad
=============================================================================
