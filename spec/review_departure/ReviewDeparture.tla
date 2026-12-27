------------------------ MODULE ReviewDeparture ------------------------
EXTENDS Naturals
CONSTANTS ResetConsent, ValidatePreview, SameOwner, ExactRelease, WithdrawConsent, RetainRetry, WaitForPreparation, ReviewAccessible, RespectChoice, FenceUnknown, ConsumeOnce

VARIABLES phase, owner, current, held, valid, matching, consent, release,
          draft, visible, choice, pending, committed, reused, lost
vars == <<phase, owner, current, held, valid, matching, consent, release,
          draft, visible, choice, pending, committed, reused, lost>>
Owners == {"character","backups","cart","scroll","loadout","jade"}
Leased == {"review","withdrawing"}
Init ==
    /\ phase = "clean" /\ owner \in Owners /\ current = 0 /\ held = 0
    /\ valid = FALSE /\ matching = FALSE /\ consent = FALSE /\ release = 0
    /\ draft = FALSE /\ visible = TRUE /\ choice = "none" /\ pending = 0
    /\ committed = FALSE /\ reused = FALSE /\ lost = FALSE

Edit ==
    /\ visible /\ phase \in {"clean","review"}
    /\ draft' = TRUE /\ matching' = FALSE
    /\ consent' = IF ResetConsent THEN FALSE ELSE consent
    /\ choice' = "none"
    /\ UNCHANGED <<phase,owner,current,held,valid,release,visible,pending,committed,reused,lost>>
Prepare ==
    /\ phase = "clean" /\ visible /\ current < 2
    /\ phase' = "preparing" /\ choice' = "none"
    /\ UNCHANGED <<owner,current,held,valid,matching,consent,release,draft,visible,pending,committed,reused,lost>>
Publish(ok) ==
    /\ phase = "preparing" /\ ok \in BOOLEAN
    /\ (ValidatePreview => ok)
    /\ phase' = "review" /\ current' = current + 1 /\ held' = current'
    /\ valid' = ok /\ consent' = FALSE /\ matching' = TRUE
    /\ UNCHANGED <<owner,release,draft,visible,choice,pending,committed,reused,lost>>
Refused ==
    /\ phase = "preparing" /\ phase' = "clean"
    /\ UNCHANGED <<owner,current,held,valid,matching,consent,release,draft,visible,choice,pending,committed,reused,lost>>
Replace(caller) ==
    /\ phase = "review" /\ current = 1 /\ caller \in Owners
    /\ (SameOwner => (caller = owner /\ owner = "character"))
    /\ current' = 2 /\ held' = IF caller = owner /\ owner = "character" THEN 2 ELSE held
    /\ consent' = FALSE /\ matching' = TRUE /\ choice' = "none"
    /\ UNCHANGED <<phase,owner,valid,release,draft,visible,pending,committed,reused,lost>>
Confirm ==
    /\ phase = "review" /\ visible /\ matching
    /\ consent' = TRUE
    /\ UNCHANGED <<phase,owner,current,held,valid,matching,release,draft,visible,choice,pending,committed,reused,lost>>
Withdraw(id) ==
    /\ phase = "review" /\ id \in 1..2 /\ (ExactRelease => id = held)
    /\ phase' = "withdrawing" /\ release' = id
    /\ consent' = IF WithdrawConsent THEN FALSE ELSE consent
    /\ UNCHANGED <<owner,current,held,valid,matching,draft,visible,choice,pending,committed,reused,lost>>
WithdrawReply(ok) ==
    /\ phase = "withdrawing" /\ ok \in BOOLEAN
    /\ phase' = IF ok THEN "clean" ELSE "withdrawing"
    /\ held' = IF ok THEN 0 ELSE held
    /\ release' = IF ok \/ ~RetainRetry THEN 0 ELSE release
    /\ UNCHANGED <<owner,current,valid,matching,consent,draft,visible,choice,pending,committed,reused,lost>>
Choose(result) ==
    /\ visible /\ result \in {"stay","discard"} /\ phase \in {"clean","review","uncertain"}
    /\ choice' = result
    /\ UNCHANGED <<phase,owner,current,held,valid,matching,consent,release,draft,visible,pending,committed,reused,lost>>
Leave ==
    /\ visible /\ (WaitForPreparation => phase # "preparing")
    /\ phase \notin {"withdrawing","submitted"}
    /\ (ReviewAccessible => (phase # "review" \/ owner = "scroll"))
    /\ (RespectChoice => (~draft \/ choice = "discard" \/ owner = "scroll"))
    /\ visible' = FALSE
    /\ lost' = (draft /\ choice # "discard" /\ owner # "scroll")
    /\ draft' = (draft /\ owner = "scroll")
    /\ UNCHANGED <<phase,owner,current,held,valid,matching,consent,release,choice,pending,committed,reused>>
Submit ==
    /\ visible /\ phase = "review" /\ consent
    /\ phase' = "submitted" /\ pending' = held /\ held' = 0
    /\ consent' = FALSE /\ draft' = FALSE /\ committed' = TRUE
    /\ UNCHANGED <<owner,current,valid,matching,release,visible,choice,reused,lost>>
Receive(known) ==
    /\ phase \in {"submitted","uncertain"} /\ known \in BOOLEAN
    /\ phase' = IF known THEN "settled" ELSE "uncertain"
    /\ pending' = IF known \/ ~FenceUnknown THEN 0 ELSE pending
    /\ UNCHANGED <<owner,current,held,valid,matching,consent,release,draft,visible,choice,committed,reused,lost>>
Replay ==
    /\ phase \in {"submitted","uncertain","settled"} /\ ~ConsumeOnce
    /\ reused' = TRUE
    /\ UNCHANGED <<phase,owner,current,held,valid,matching,consent,release,draft,visible,choice,pending,committed,lost>>
Next ==
    \/ Edit \/ Prepare \/ Refused \/ Confirm \/ Leave \/ Submit \/ Replay
    \/ \E ok \in BOOLEAN: Publish(ok) \/ WithdrawReply(ok) \/ Receive(ok)
    \/ \E caller \in Owners: Replace(caller)
    \/ \E id \in 1..2: Withdraw(id)
    \/ \E result \in {"stay","discard"}: Choose(result)
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ phase \in {"clean","preparing","review","withdrawing","submitted","uncertain","settled"}
    /\ owner \in Owners /\ current \in 0..2 /\ held \in 0..2 /\ release \in 0..2 /\ pending \in 0..2
    /\ choice \in {"stay","discard","none"}
    /\ {valid,matching,consent,draft,visible,committed,reused,lost} \subseteq BOOLEAN
CheckedPreview == phase \in Leased => valid
SingleOwner == phase \in Leased => held = current /\ held > 0
ExactWithdrawal == phase = "withdrawing" /\ release # 0 => release = held
KeepRetry == phase = "withdrawing" => release # 0
ConsentCurrent == consent => matching
NoWithdrawnCommit == phase = "withdrawing" => ~consent
ReviewReachable == phase \in Leased => visible \/ owner = "scroll"
PrepReachable == phase = "preparing" => visible
DraftProtected == ~lost
UnresolvedFence == phase \in {"submitted","uncertain"} => pending = current /\ pending > 0
ConsumptionFinal == committed => held = 0 /\ ~reused
=============================================================================
