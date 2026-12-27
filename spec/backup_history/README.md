# Backup history ownership

| Transition | Implementation | Invariant |
| --- | --- | --- |
| Choose, ChangeOwner | `backupOwner` includes the selection epoch, account, slot, registered identity, data epoch, read revision, snapshot when present and pending operation. Invalidate the displayed rows, selection and outstanding read on change. | SameOwner |
| List | `BackupManager.load` requests metadata with only the registered identity. Interrupted reads may recover the observer without repeating a write. An outstanding submission remains owned by its original recovery path. | HistoryReachable |
| Complete, QueueDiscovery | Register the result waiter while submitting. Dispatch it before another subscriber advances the epoch. Failed history has a retry action and its own message. | FailureVisible, ExactDelivery |
| Prepare | Require a readable inventory, no uncertain operation, and exactly one ready row. The save session and worker still validate the reviewed generation. | RestoreReady |

The model covers browsing while the inventory is unavailable. It never authorizes an OS action. The separate SaveRecovery model and native validators own backup retention and restore proof.
