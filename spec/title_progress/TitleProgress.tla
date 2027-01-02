-------------------------- MODULE TitleProgress --------------------------
EXTENDS Naturals, FiniteSets
(*
  Prepare/Attempt -> title_progress::prepare and Hooks::persist (sync and readback).
  Redirect/Write/Evaluate/Ack -> Flight::step latch, image guard, decode, Hooks::observe.
  Lose -> pending receipt on job loss. Quiesce/Release -> Flight::release and retire.
  Resolve/Expire -> execute and reconcile; recovery never constructs a Flight.
  NoDuplicate/WriteAuthorized check the one-shot latch and guard. NoBypass checks
  player admission. Drift is ordinary gameplay changing unrelated counters after
  the stop. DriftNeverLocks checks StopProof: a proven result always settles.
  CleanShutdown checks physical ownership independently of the durable fence. ExactSettlement requires full sibling and budget image evidence.
*)
CONSTANTS RequireGuard, RequireFence, RequireOnce, RequireClean, RequireCancel, RequireSeal, RequireInsertProof, RequireStopProof
Ids == {1,2}
Pending == {"prepared","attempted","uncertain"}
VARIABLES rec, active, owner, stopped, safe, crossedFence
v == <<rec,active,owner,stopped,safe,crossedFence>>
Empty == [s |-> "none", confirmed |-> FALSE, fresh |-> FALSE,
          guard |-> FALSE, intent |-> FALSE, redirects |-> 0,
          writes |-> 0, image |-> "before", ack |-> FALSE,
          cancel |-> "none", result |-> "none",
          absent |-> FALSE, insertProof |-> FALSE, insertedNode |-> FALSE,
          drift |-> FALSE]
Init == /\ rec = [i \in Ids |-> Empty]
        /\ active = 0 /\ owner = 0 /\ stopped = FALSE /\ safe = TRUE /\ crossedFence = FALSE
Blocked == \E j \in Ids : rec[j].s \in Pending
Seal(i) ==
  /\ active = 0 /\ owner = 0 /\ (rec[i].s = "none" \/ ~RequireSeal)
  /\ rec' = [rec EXCEPT ![i].s = "not_admitted", ![i].result = "not_applied"]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
Cancel(i) ==
  /\ active = i /\ rec[i].cancel = "none"
  /\ rec' = [rec EXCEPT ![i].cancel = IF rec[i].intent THEN "late" ELSE "early"]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
Prepare(i,c,f,ab) ==
  /\ rec[i].s = "none" /\ active = 0 /\ owner = 0
  /\ (~RequireFence \/ ~Blocked)
  /\ c /\ f
  /\ rec' = [rec EXCEPT ![i].s = "prepared", ![i].confirmed = c, ![i].fresh = f, ![i].absent = ab]
  /\ active' = i /\ owner' = i /\ stopped' = TRUE /\ safe' = FALSE
  /\ crossedFence' = (crossedFence \/ Blocked)
Attempt(i) ==
  /\ active = i /\ owner = i /\ rec[i].s = "prepared" /\ stopped
  /\ (~RequireCancel \/ rec[i].cancel # "early")
  /\ rec' = [rec EXCEPT ![i].s = "attempted", ![i].intent = TRUE]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
Redirect(i,g,ip) ==
  /\ active = i /\ owner = i /\ rec[i].s = "attempted"
  /\ rec[i].redirects < 2 /\ (~RequireOnce \/ rec[i].redirects = 0)
  /\ rec' = [rec EXCEPT ![i].redirects = @+1, ![i].guard = g, ![i].insertProof = (~rec[i].absent \/ ip)]
  /\ stopped' = FALSE /\ UNCHANGED <<active,owner,safe,crossedFence>>
Write(i) ==
  /\ active = i /\ owner = i /\ rec[i].s = "attempted"
  /\ rec[i].redirects = 1 /\ ~stopped /\ rec[i].image = "before"
  /\ (~RequireGuard \/ rec[i].guard)
  /\ (~RequireInsertProof \/ rec[i].insertProof)
  /\ rec' = [rec EXCEPT ![i].image = "partial", ![i].writes = @+1, ![i].insertedNode = rec[i].absent]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
Evaluate(i) ==
  /\ active = i /\ rec[i].image = "partial" /\ ~stopped
  /\ (~rec[i].absent \/ rec[i].insertedNode)
  /\ rec' = [rec EXCEPT ![i].image = "full"]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
Ack(i) ==
  /\ active = i /\ owner = i /\ ~stopped
  /\ (rec[i].image = "full" \/ ((~rec[i].guard \/ ~rec[i].insertProof) /\ rec[i].image = "before"))
  /\ rec' = [rec EXCEPT ![i].ack = TRUE]
  /\ stopped' = TRUE /\ UNCHANGED <<active,owner,safe,crossedFence>>
Lose(i) ==
  /\ active = i /\ rec[i].s \in Pending
  /\ rec' = [rec EXCEPT ![i].s = "uncertain"]
  /\ active' = 0 /\ UNCHANGED <<owner,stopped,safe,crossedFence>>
Quiesce(i) ==
  /\ owner = i /\ active = 0 /\ ~stopped
  /\ stopped' = TRUE
  /\ UNCHANGED <<rec,active,owner,safe,crossedFence>>
Release(i) ==
  /\ owner = i /\ stopped
  /\ (active = 0 \/ rec[i].ack \/ rec[i].redirects = 0)
  /\ owner' = 0 /\ stopped' = FALSE /\ safe' = TRUE
  /\ UNCHANGED <<rec,active,crossedFence>>
Drift(i) ==
  /\ rec[i].s \in Pending /\ ~stopped /\ ~rec[i].drift
  /\ rec' = [rec EXCEPT ![i].drift = TRUE]
  /\ UNCHANGED <<active,owner,stopped,safe,crossedFence>>
StopProven(i) == (rec[i].ack \/ rec[i].redirects = 0) /\ (RequireStopProof \/ ~rec[i].drift)
Resolve(i) ==
  /\ rec[i].s \in Pending /\ owner = 0 /\ active \in {0,i}
  /\ StopProven(i)
  /\ rec[i].image \in {"before","full"}
  /\ LET ok == rec[i].image = "full"
         terminal == IF active = 0 THEN "recovered"
                     ELSE IF ok THEN "verified" ELSE "rejected"
     IN rec' = [rec EXCEPT ![i].s = terminal,
                ![i].result = IF ok THEN "applied" ELSE "not_applied"]
  /\ active' = 0 /\ UNCHANGED <<owner,stopped,safe,crossedFence>>
Expire(i) ==
  /\ rec[i].s \in Pending /\ owner \in {0,i} /\ active \in {0,i}
  /\ rec' = [rec EXCEPT ![i].s = "expired", ![i].result = "unknown"]
  /\ owner' = 0 /\ active' = 0 /\ stopped' = FALSE /\ safe' = TRUE
  /\ UNCHANGED crossedFence
DirtyShutdown ==
  /\ ~RequireClean /\ owner # 0 /\ ~safe
  /\ safe' = TRUE /\ UNCHANGED <<rec,active,owner,stopped,crossedFence>>
Next == DirtyShutdown \/ \E i \in Ids :
  \/ \E c,f,ab \in BOOLEAN : Prepare(i,c,f,ab)
  \/ Cancel(i) \/ Seal(i) \/ Attempt(i) \/ (\E g \in BOOLEAN : \E ip \in (IF rec[i].absent THEN BOOLEAN ELSE {TRUE}) : Redirect(i,g,ip))
  \/ Write(i) \/ Evaluate(i) \/ Ack(i) \/ Lose(i)
  \/ Drift(i) \/ Quiesce(i) \/ Release(i) \/ Resolve(i) \/ Expire(i)
Spec == Init /\ [][Next]_v
CancellationWins == \A i \in Ids : rec[i].cancel = "early" => ~rec[i].intent
SealedBeforeAdmission == \A i \in Ids : rec[i].s = "not_admitted" => ~rec[i].confirmed
NoDuplicate == \A i \in Ids : rec[i].redirects <= 1 /\ rec[i].writes <= 1
WriteAuthorized == \A i \in Ids : rec[i].writes > 0 =>
  (rec[i].intent /\ rec[i].confirmed /\ rec[i].fresh /\ rec[i].guard)
InsertProofRequired == \A i \in Ids : (rec[i].absent /\ rec[i].writes > 0) => rec[i].insertProof
NoBypass == ~crossedFence
CleanShutdown == safe => (owner = 0 /\ ~stopped)
DriftNeverLocks == \A i \in Ids :
  (rec[i].s \in Pending /\ owner = 0 /\ active = 0 /\ rec[i].ack
    /\ rec[i].image \in {"before","full"}) => ENABLED Resolve(i)
ExactSettlement == \A i \in Ids :
  /\ (rec[i].result = "applied" => (rec[i].ack /\ rec[i].image = "full"))
  /\ (rec[i].result = "not_applied" => rec[i].image = "before")
  /\ (rec[i].image = "partial" => rec[i].s \in Pending \cup {"expired"})
=============================================================================
