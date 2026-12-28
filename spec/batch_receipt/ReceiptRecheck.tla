------------------------ MODULE ReceiptRecheck ------------------------
EXTENDS Naturals
CONSTANTS ExactOwner, FreshRead, RequireClaim, ProveNoDispatch, KeepFirst
VARIABLES phase, view, observed, live, owner, receipt, restored, touchedA, recovered
vars == <<phase, view, observed, live, owner, receipt, restored, touchedA, recovered>>
Child == {"uncertain","sent","changed","noID","unreadable"}
Receipts == {"unregistered","registered","unknown","failed","otherId"}
Init ==
  /\ phase = "start" /\ view \in {"batch","equipment"}
  /\ observed = "noID" /\ live = "noID" /\ owner = "ours" /\ receipt = "unknown"
  /\ restored = FALSE /\ touchedA = FALSE /\ recovered = FALSE
Inspect ==
  /\ phase = "start" /\ view = "batch"
  /\ observed' \in Child /\ live' = observed' /\ phase' = "inspected"
  /\ UNCHANGED <<view,owner,receipt,restored,touchedA,recovered>>
Settle ==
  /\ phase = "inspected" /\ live' \in Child /\ owner' \in {"ours","changed","closed"}
  /\ phase' = "clicked"
  /\ UNCHANGED <<view,observed,receipt,restored,touchedA,recovered>>
Recheck ==
  /\ phase = "clicked"
  /\ recovered' = ((~ExactOwner \/ owner = "ours") /\ (~RequireClaim \/ observed = "uncertain")
                     /\ (~FreshRead \/ live = "uncertain"))
  /\ phase' = "done"
  /\ UNCHANGED <<view,observed,live,owner,receipt,restored,touchedA>>
RefuseB ==
  /\ phase = "start" /\ view = "equipment"
  /\ receipt' \in Receipts /\ owner' \in {"ours","changed","closed"}
  /\ phase' = "refused"
  /\ UNCHANGED <<view,observed,live,restored,touchedA,recovered>>
ResolveB ==
  /\ phase = "refused"
  /\ restored' = ((~ProveNoDispatch \/ receipt = "unregistered") /\ owner = "ours")
  /\ touchedA' = ~KeepFirst /\ phase' = "done"
  /\ UNCHANGED <<view,observed,live,owner,receipt,recovered>>
Next == Inspect \/ Settle \/ Recheck \/ RefuseB \/ ResolveB
Spec == Init /\ [][Next]_vars
OnlyCorrelated == recovered => owner = "ours"
UncertainOnly == recovered => observed = "uncertain"
NoStaleRecovery == recovered => live = "uncertain"
ProvenUnused == restored => receipt = "unregistered" /\ owner = "ours"
SeparateRequests == ~touchedA
======================================================================
