# Review ownership and leaving a view

The UI owns one unsubmitted save plan at a time. Its identity is the owner,
plan ID and inventory snapshot. The protected service remains authoritative
for expiry, submission and receipts. A component cannot withdraw a submitted
plan. An interrupted submission is a question for the operation journal.

| Action | Implementation | Invariant |
| --- | --- | --- |
| Prepare, Publish, Refused | SaveSession.prepare, explicit owner per preparation, restore backup ID, deletion set, loadout references and Jade preview validation before visibility | CheckedPreview, PrepReachable |
| Replace | A named CharacterEditor plan, re-review of the same field or additions to the staged gear set. A different view or target cannot replace it. Keep the prior plan on refusal. | SingleOwner |
| Edit, Confirm | CharacterEditor.planChanged, backup checkbox and plan IDs, the editor and cart selection snapshots. Confirmation is invalidated when reviewed values change. | ConsentCurrent |
| Withdraw, WithdrawReply | discardReviewed and discardIfOwned. Withdraw consent before transport. Preserve pendingDiscard on failure and show Retry. Closing a late cart response can withdraw only its own plan. | ExactWithdrawal, KeepRetry, NoWithdrawnCommit |
| Choose, Leave | requestDeparture, requestReplacement, useReviewDraft and the retained editor banner. The scroll editor stays mounted. Clean views leave immediately. Unmounting a review requires successful withdrawal. The native CloseReview covers system close. Exit or update consent does not clear work if the host refuses. | ReviewReachable, DraftProtected |
| Submit, Receive, Replay | SaveSession.commit consumes before transport. Only a matching receipt or a proven pre-intent refusal can settle the operation. Submitted work is outside all draft cleanup. | ConsumptionFinal, UnresolvedFence |

For equipment, staying on the current save preserves the form and queued additions.
After an approved save switch, CharacterEditor retires those edits when the
selected save ID changes. An explicitly confirmed manual refresh retires them
before the read. A failed read can display the cached snapshot, with search
disabled. Retry must not ask to discard the same work again. Natural slot
initialization alone leaves an addition clean. Explicit effect input and
queued requests participate in DraftProtected. The three-language equipment
seed scenario checks these boundaries, including a late reply.

The finite model uses two plan IDs and six owners. IDs stand for distinct
snapshot-bound leases. A retained scroll editor remains accessible. A cart
closed during an asynchronous prepare retains a cleanup owner until that
reply is withdrawn or exposed for retry. The model treats that interval as
a still-reachable owner. It does not model transport timing or native dialogs.

Run `tools/check_models.ps1 -Model ReviewDeparture` for the positive control
and eleven failed-invariant controls. See `save-session.test.ts`,
`loadout.test.ts`, `shura-jade-model.test.ts`, the system-close tests in
`close_review.rs` and `apps/workshop/verify-character-draft.mjs` for the
implementation checks. Exercise failed and delayed withdrawals, expiry,
focus restoration, update confirmation, and the receipt-only path together
with a clean navigation control. No synthetic receipt establishes game acceptance.

## Shell and session controls

| Model step | Product transition | Check |
| --- | --- | --- |
| Open, Child, Back, ShowDialog | `useShellMenu` owns a single Escape listener. A child opened from Settings returns to its command. Direct installation details return to the invoking button. Native dialogs take precedence. | OneBack, FocusRestored, CallerRetained |
| Edit, Request, Drift, Decide | `requestDeparture` rechecks pending preparation, owner, snapshot, plan, draft revisions and unsaved loadout identity. Compatibility exit and session reload participate. A declined host action retains the session. | CurrentDecision, CallerRetained |
| Decide on retry | `StartupRecovery` reloads the current selection. Failed catalog startup keeps details, backup access, local feedback export and retry available. No editor is mounted for missing resources. Installation changes take effect on restart. | Actionable |

`ShellRecovery` abstracts an identity change as drift. The model covers both an ordinary dialog and a refused host action. Use the positive configuration and seven fault controls with `tools/check_models.ps1 -Model ShellRecovery,ReviewDeparture`. Check actual menu focus, resize, the last command, startup retry and draft retention in an isolated desktop profile. A new installation selection never silently retargets an open editor.
