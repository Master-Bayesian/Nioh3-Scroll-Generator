# Blood Jade intent persistence

In `crates/nioh3-runtime/src/shura_jade.rs`, `apply_with_progress` compares the entire reviewed plan both before and after persisting the attempted prefix. The latter comparison covers changes that occur while recording intent.

| Model | Runtime behavior |
| --- | --- |
| RecordAttempt | The first comparison passed. Persist Attempting for the next field. Drift may occur during this callback. |
| CheckAndDispatch | Recheck process, owner, ledger, stack and planned bytes. On a mismatch, reject before dispatch or report uncertainty after any prior write. Otherwise dispatch and confirm after readback. |
| NoStaleDispatch | An observed change during logging prevents dispatch. The negative control omits the second check. |
| AccuratePrefix | Attempted is a conservative upper bound. Confirmed advances only after successful readback. |

This model isolates the callback interval of a five-field gain. The separate [gain model](../shura_jade_gain/ShuraJadeGain.tla) covers interference after the last comparison and recovery. The process write is still non-atomic. The runtime test `gain_preserves_each_field_changed_during_intent_persistence` injects drift at each position on both supported PC 3.x fixtures.
