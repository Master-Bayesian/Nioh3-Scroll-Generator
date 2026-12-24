# Title Progress editing contract

PC 3.0.2.0 only. The released 0.8.21 viewer remains available.
The production adapter in [compatibility.rs](../../crates/nioh3-protected/src/compatibility.rs)
returns `WriterCapability::Unavailable` even after version validation.
The observed native calls do not authorize enabling this path.

## State and transitions

| State | Event and guard | Next state or terminal outcome |
| --- | --- | --- |
| Viewer | Read paired progress and prestige for the same owner | Legacy, unsupported, save and writer-unavailable snapshots stay read-only. |
| Eligible | Select one title with a verified counter, sibling order, gates and rank budget | Draft one increase. Close a points draft before editing progress. |
| Draft | Project all siblings and capped fame, rank, earned, spent and available points | Review only within worker limit. Reject stale or invalid projections. |
| Review | Consent to every projected award and confirm once | Bind one operation ID and the reviewed generation. No background retry. |
| Retained UUID | Empty status or transport failure | Keep the UUID through remount. Only explicit recovery may request a no-write proof. |
| Recovering | Exclusive job slot, owner retired, admission locked and no receipt at that UUID | Durably seal the UUID as not_admitted / not_applied. Refuse late submissions and clear only matching local retention. |
| Prepared | Cancellation wins the final atomic decision after the stopped review | No attempt. Reject once released. |
| Attempted | Cancellation arrives after admission | Preserve completion, marker and ownership. Require reconciliation with exact readback. |
| Pending | Compare readback and ownership cleanup | A verified receipt permits refresh. Uncertain dispatch, timeout, cleanup or mismatch keeps recovery visible. |
| Recovery | Status or recover by original ID | No replay. Block competing writes across player, prestige, jade and title namespaces until reconciled. |
| Any | Unknown state, owner change or failed guard | Refuse or retain pending ownership. Never infer success from a missing reply. |

The Seal action in TitleProgress corresponds to the recovery job under
player admission. SealedBeforeAdmission prevents replacing any prior receipt.
An ordinary status lookup never creates proof. Cancel and Attempt correspond
to the per-job shared cancellation flag and the final sequentially consistent
decision immediately before persisting the attempt. CancellationWins forbids
an early cancellation followed by an attempt. Late cancellation is recorded
separately and cannot erase an acknowledged return. ExactSettlement still
requires release, the original acknowledgement and the full expected image.
A partial execution remains uncertain.

## Bounds and policy

| Field | Intended range | Safe modded range | Storage ceiling and authority | Error |
| --- | --- | --- | --- | --- |
| Ordinary | Existing catalog key below 900, increase up to highest sibling threshold | No widening | u64 cell, [policy](../../crates/nioh3-runtime/src/title_progress/policy.rs) | TITLE_PROGRESS_NOT_INCREASING or TITLE_PROGRESS_TARGET_LIMIT |
| Defeat | Existing positive count, at most three increments, capped by highest threshold and 999999999 | No insertion or widening | u32 count, same policy | TITLE_PROGRESS_READ_ONLY |
| Eligibility | All awards through the target must have verified gates | No override | At most four ordered siblings in one category | TITLE_PROGRESS_GATE_UNVERIFIED |
| Rewards | Fame through 1250, rank through 25, spent at most earned | No direct reward edits | u32 projections, [budget](../../crates/nioh3-runtime/src/title_progress/projection.rs) | TITLE_PROGRESS_REWARD_INVALID |
| Event and side paths | Read only | None | 30 event rows and 22 ordinary rows under eight excluded keys | TITLE_PROGRESS_READ_ONLY |

The excluded keys are 189, 190, 193, 38, 68, 122, 196 and 132.
Of 477 catalog rows, at most 311 ordinary and 64 defeat rows could qualify
under an enabled writer. The actual candidate count depends on the snapshot.
Unknown acquisition, absent or zero defeat counts, invalid ranks, unsupported
sites and unverified world prerequisites fail closed.

## Versioned evidence

| PC 3.0.2.0 site | Grade and observation | Boundary |
| --- | --- | --- |
| 0x581910 and 0x5810E8 | Observed guard and key 805 crossing. The acquired map at owner +0x5E90 retained the award on a decrease and recross. | No product decrease path. |
| 0xAE78E0 and 0xA7F834 | Observed three increments on existing key 38347, then evaluation and repeat. | No first kill, map insertion, or general event proof. |
| Category map at owner +0x5ED0 | Observed fame, rank and earned changes for two categories across a cold restart. | No arbitrary rank, sibling or cleanup proof. |

The [E3 capture summary](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md)
separates native observations from policy and synthetic verification. The research
sequence used eleven separate calls including the guard. One capture reported
328 armed threads and 327 restored. Final enablement requires accounting for
each exit or restoration, bounded dispatch, exact projection and readback,
durable recovery, and independent acceptance of the integrated worker and UI.

## Player experience parity

| Scenario | Intended behavior | Evidence |
| --- | --- | --- |
| No community PR. Existing nine-category viewer | Keep localized titles, conditions and read-only availability. Separate points and progress. | [Model tests](../../apps/desktop/tests/title-progress-model.test.ts) and [scripted UI](../../apps/workshop/verify-prestige.mjs) |
| Future enabled writer | One reviewed increase and explicit award consent in all three locales | Deferred pending the writer gate, matching package and live save/reload acceptance. |
