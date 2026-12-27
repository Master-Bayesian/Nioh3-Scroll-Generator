# Equipment insertion, Enhanced Martial Art and New Items

[LiveAddOperation](../live_add/README.md) covers submission and recovery. This model starts with the durable insertion claim and follows the final slot. Terminal states permit stuttering only.

| Model action | Production transition | Property |
| --- | --- | --- |
| ClaimInsertion, VerifyInsertion | `EquipmentAddition::execute`, `finish_insertion` and `settle_inserted_slot` verify dispatch, lifetime, owner and the slot. | AtMostOneInsertion, ChangedSlotStopsEdits |
| ClaimField, CompareAndWrite, CrashAfterClaim | The skill write has an exclusive claim. Recovery can observe a written skill but cannot reuse its claim. | AtMostOneFieldWrite, FieldAfterInsertion |
| RecordReceipt | An absent override or an already matching skill counts as applied. Failed skill confirmation ends the operation. | VerifiedReadback, PartialInsertion |
| KeepNativeResult, AttemptMark | `MarkReview::inspect` distinguishes old plans, a retained mark, a mark cleared by the player and an immediate native clear. Only the fresh caller can correct the last case. | FreshMarkOnly, MarkerAfterSkill |
| CrashBeforeMarkReceipt | Only recovery can read the surviving slot. Its mark may be present or cleared. | AtMostOneMarkerWrite |
| ReadBackMark | `MarkReview::finish` accepts only verified full-field readback. Otherwise the insertion remains acknowledged with an unconfirmed marker. | ConfirmedNewItem, PartialMark |

The slot proof abstracts exact source, acknowledgement, padding and full readback checks. The skill and marker are two distinct edits, so intervening bytes are never written. The model's marker decision is evaluated after the skill outcome, using evidence captured before the skill edit. In the implementation a cross-host file lock serializes completion, while only a successful fresh submission carries the permission to correct a mark.

Run `tools/check_models.ps1 -Model EquipmentAddEnhancedSkill,LiveAddOperation`. The negative controls deliberately reuse a skill claim, accept unconfirmed skills or marks, trust a changed slot, or attempt a marker update following recovery or viewing. Each must violate the declared invariant.
