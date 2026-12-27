------------------------ MODULE BackupHistory ------------------------
EXTENDS Naturals
CONSTANTS AllowRetry, Independent, DeliverFirst, ScopeOwner, RequireInventory, RequireSettled, ReportFailure

VARIABLES inventory, receipt, owner, read, delivered, nextRead, mutation
vars == <<inventory,receipt,owner,read,delivered,nextRead,mutation>>
Init ==
  /\ inventory = "unreadable" /\ receipt = "settled"
  /\ owner = "none" /\ read = "idle" /\ delivered = "none"
  /\ nextRead = FALSE /\ mutation = "none"
Choose ==
  /\ owner = "none"
  /\ inventory' \in {"loaded","unreadable"}
  /\ receipt' \in {"settled","uncertain"}
  /\ owner' = "chosen"
  /\ UNCHANGED <<read,delivered,nextRead,mutation>>
Startable == read \in {"idle","failed"} \/ (AllowRetry /\ read = "interrupted")
CanList == owner = "chosen" /\ (Independent \/ inventory = "loaded") /\ Startable
List ==
  /\ CanList /\ read' = "submitting"
  /\ delivered' = "none"
  /\ UNCHANGED <<inventory,receipt,owner,nextRead,mutation>>
Complete ==
  /\ read = "submitting"
  /\ read' \in {"rows","empty","failed","interrupted"}
  /\ delivered' = IF read' = "failed" /\ ~ReportFailure THEN "empty" ELSE read'
  /\ UNCHANGED <<inventory,receipt,owner,nextRead,mutation>>
QueueDiscovery ==
  /\ read \in {"rows","empty"} /\ ~nextRead
  /\ nextRead' = TRUE
  /\ delivered' = IF DeliverFirst THEN delivered ELSE "lost"
  /\ UNCHANGED <<inventory,receipt,owner,read,mutation>>
ChangeOwner ==
  /\ owner = "chosen" /\ mutation = "none"
  /\ owner' = "different"
  /\ read' = IF ScopeOwner THEN "idle" ELSE read
  /\ delivered' = IF ScopeOwner THEN "none" ELSE delivered
  /\ UNCHANGED <<inventory,receipt,nextRead,mutation>>
Prepare ==
  /\ read = "rows" /\ owner = "chosen"
  /\ (inventory = "loaded" \/ ~RequireInventory)
  /\ (receipt = "settled" \/ ~RequireSettled)
  /\ mutation' = "prepare"
  /\ UNCHANGED <<inventory,receipt,owner,read,delivered,nextRead>>
Next == Choose \/ List \/ Complete \/ QueueDiscovery \/ ChangeOwner \/ Prepare
Spec == Init /\ [][Next]_vars
TypeOK == read \in {"idle","submitting","rows","empty","failed","interrupted"}
HistoryReachable == owner = "chosen" /\ read \in {"idle","interrupted","failed"} => CanList
SameOwner == owner = "different" => (read = "idle" /\ delivered = "none")
FailureVisible == read = "failed" => delivered = "failed"
ExactDelivery == read \in {"rows","empty"} => delivered = read
RestoreReady == mutation = "prepare" => (inventory = "loaded" /\ receipt = "settled")
=============================================================================
