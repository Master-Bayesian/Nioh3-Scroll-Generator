# Live equipment dispatch evidence

The coordinator owns the operation ID. Only its successful exclusive claim permits a COMMIT. Restart and recovery inspect the durable evidence and never submit another COMMIT.

| Model action | Runtime boundary | Result |
| --- | --- | --- |
| Claim | Exclusive claim after validating the checkpoint and the game process lifetime | A single caller may enter the executor |
| Refuse | The current invocation returned NotSubmitted before receipt persistence, with no conflicting receipt | Persist rejected_before_dispatch with zero redirects |
| Dispatch | Start of native receipt persistence or later | CheckReceipt, including errors after this point |
| Crash and Recover | Previous claim, missing proof, unreadable evidence or a conflicting receipt | Keep the unresolved operation until existing evidence proves the outcome |
| Finish | Confirmed result and cleanup | Return the receipt without repeating work |

RefusalTruthful requires zero dispatches for every rejected_before_dispatch receipt. The mark-submitted-as-refused negative model deliberately permits a refusal after a dispatch. The other negative runs cover exclusive claim and recovery evidence. The Windows helper test in crates/nioh3-runtime/tests/equipment_add_dispatch_helper.rs holds admission after prepare and verifies that refusal survives coordinator restart. A historical claim without a receipt alone supplies no evidence of refusal.

Diagnostic fields are restricted to known method, phase, state and code values. The application must return the original result even when diagnostic recording fails. No player-provided text or process data is part of this contract.
