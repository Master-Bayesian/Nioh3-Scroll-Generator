# Title Progress editing contract

PC 3.0.2.0 and PC 3.1.1.0 (product version `0.8.28`, prepared for release). The released 0.8.21 viewer remains available.
The production adapter in [compatibility.rs](../../crates/nioh3-protected/src/compatibility.rs)
returns `WriterCapability::OrdinaryDefeatInsertionAndEvent` for PC 3.0.2.0 and
PC 3.1.1.0, and fails closed with `TITLE_PROGRESS_UNSUPPORTED` for PC 3.0.1.0,
PC 2.0.2.0 and unknown versions. This selects a review layout only. When the
program file differs from `V30002_SHA256` or `V30101_SHA256`, dispatch also
requires the process-bound compatibility consent and verified backup, and the
approved identity is checked again before the call. Code windows and tables are
verified in every case.
- Non-zero scene `selector` (`s + 0x28`, including Shura Battlefield `8915`) is
  evaluated against the native mode table `[manager + 0x00]` (`archive_03.bin`
  `ord 478`, stride `0x198`, `flags@+0x40` bit 2), opening `155/161` scenes
  while preserving the native block on the `6` `bit 2 = 1` scenes.
- Zero-count existing defeat rows (`kind == 2, count == 0`) are enabled (zero
  heap allocation and zero rehash for the existing counter cell itself; awarding
  an absent sibling claim during evaluation may still allocate and rehash the
  claim map).
- Event rows (`kind == 1`, all `30` titles, `threshold == 1`) are enabled via
  native `event_write_fn` (`3.0.2.0`: `0x735AFC`; `3.1.1.0`: `0x73659C`, writing
  `byte[body + 0x1c30 + key] = 1` and evaluating `eval_owner + 0x10` RB-tree).
- Eligible absent defeat rows (`kind == 2, availability == Absent`) support
  insertion with `delta = 1..=min(3, threshold)` and a private revision 3 receipt.
  The list keeps the missing-record indicator. Only an editable absent defeat
  with a null count uses zero for the range, shortcut and preview. The editor
  and confirmation explain that the first increase creates the record from zero.
  A refresh to present zero invalidates review because raw availability and
  count must still match. Locked rows retain their localized reasons.
- The eight Steam-trophy side-path keys (22 titles) remain read-only.
- Player resources (`runtime.player_resources`, `FB-20261225-001`) are decoupled
  into independent module slices (`ingot`, `fragments`, `glory`, `clans`) so a
  single unavailable module (e.g., clan mirror mismatch or missing clock) never
  blocks unrelated resources or title progress reads.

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
| Attempted | Cancellation arrives after admission | Preserve completion, marker and ownership. Recovery settles from the stopped result. |
| Pending | Use the stopped result after ownership cleanup | A verified receipt permits refresh. Uncertain dispatch, timeout, cleanup or mismatch keeps recovery visible. |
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

The stopped result is the authority. Every thread is frozen when the dispatch
returns, and `returned` is stored only if that read equals the full expected
image. `blocked` and `stale` markers end ahead of the first game write. Both
stay true while play continues, so neither settlement nor recovery compares the
whole image again. Ordinary kills change it forever. `DriftNeverLocks` states
this rule. `mixed` and unacknowledged attempts stay pending until the recorded
game process exits.

## Bounds and policy

| Field | Intended range | Safe modded range | Storage ceiling and authority | Error |
| --- | --- | --- | --- | --- |
| Ordinary | Existing catalog key below 900, increase up to highest sibling threshold | No widening | u64 cell, [policy](../../crates/nioh3-runtime/src/title_progress/policy.rs) | TITLE_PROGRESS_NOT_INCREASING or TITLE_PROGRESS_TARGET_LIMIT |
| Defeat | Existing defeat entry (`count >= 0`, `availability == Present`), at most three increments, capped by highest threshold and 999999999 | No insertion or widening | u32 count, same policy | TITLE_PROGRESS_READ_ONLY |
| Event | Existing event key below `0x200` (`kind == 1`, `current == 0 -> target == 1`, 30 titles) | No widening | Inline `0x200`-byte array at `body + 0x1c30`, `event_write_fn` (`0x735AFC` / `0x73659C`) | TITLE_PROGRESS_READ_ONLY |
| Eligibility | All awards through the target must have verified gates (including `ord 478` mode-table `flags@+0x40` bit 2 check for non-zero `selector`) | No override | At most four ordered siblings in one category | TITLE_PROGRESS_GATE_UNVERIFIED |
| Rewards | Fame through 1250, rank through 25, spent at most earned | No direct reward edits | u32 projections, [budget](../../crates/nioh3-runtime/src/title_progress/projection.rs) | TITLE_PROGRESS_REWARD_INVALID |
| Absent defeat | Worker-approved first increase from zero through `max_target` | No widening | Private revision 3 receipt | TITLE_PROGRESS_READ_ONLY |
| Side paths | Read only | None | 22 ordinary rows under eight Steam-trophy excluded keys | TITLE_PROGRESS_READ_ONLY |

The excluded keys are 189, 190, 193, 38, 68, 122, 196 and 132 (mapped to Steam
Trophy/Achievement IDs in `.rdata` `0x3c95900` / `0x3c9a900`).
Of 477 catalog rows, at most 311 ordinary, 30 event, and up to 114 existing or insertable
defeat rows can qualify under an enabled writer. The actual candidate count
depends on the snapshot. Unknown acquisition, unverified insertion, invalid
ranks, unsupported sites, and mode-table-blocked (`bit 2 = 1`) or unverified
world prerequisites fail closed.

## Versioned evidence

| PC 3.0.2.0 site | Grade and observation | Boundary |
| --- | --- | --- |
| 0x581910 and 0x5810E8 | Observed guard and key 805 crossing. The acquired map at owner +0x5E90 retained the award on a decrease and recross. | No product decrease path. |
| 0xAE78E0 and 0xA7F834 | Observed three increments on existing key 38347, then evaluation and repeat. | No first kill, map insertion, or general event proof. |
| Category map at owner +0x5ED0 | Observed fame, rank and earned changes for two categories across a cold restart. | No arbitrary rank, sibling or cleanup proof. |

The [E3 capture summary](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md)
separates native observations from policy and synthetic verification. The initial
research sequence used eleven separate calls including the guard, and one capture
reported 328 armed threads and 327 restored. Subsequent v0.8.23 hardening closed
that `NtContinue` DR7 resurrection leak with bounded post-resume verification,
explicit `ThreadRestoreAccounting`, real Win32 `apc-waiter` resurrection proof
(`runtime_owner_helper::apc_ntcontinue_dr7_resurrection_is_detected_and_cleared_before_detach`),
and real Win32 handle-observation failure tests (`observation_failure_helper`).
Controlled PC 3.0.2.0 live and reload verification confirmed:
- Stage 1B + Stage 3A cold reload: single-sibling ordinary case `4A` (kind `0`,
  key `809`, `12 -> 30`, title `61116` acquired, category `50326` fame `1250`,
  rank `25`, earned `1500`).
- Post-fix Stage 1B + Stage 3B Shrine-save/Title/Continue reload: multi-sibling
  ordinary case `4B` (kind `0`, key `803`, `1 -> 50`, title `52888` acquired,
  siblings `18316` and `10206` absent, category `50152` fame `1140`, rank `22`,
  earned `1200`, available `26`) and existing-defeat non-crossing `4C` (`6 -> 9`)
  plus crossing `4D` (`9 -> 10`, kind `2`, key `61450`, title `17017` acquired,
  category `29207` fame `1178`, rank `23`, earned `1300`, available `126`), with
  `DR7: 0/329` after each live write and `DR7: 0/327` after Stage 3B reload.
  These reload results are historical **PC 3.0.2.0** observations for cases
  `4A`/`4B`/`4C`/`4D` (not live write acceptance for PC `3.1.1.0` or absent
  award-claim allocation/rehash paths).

- Packaged outer-EXE live WebView2 walkthrough & worker smoke on PC 3.0.2.0:
  33 screenshots across `zh-CN`, `en-US`, and `ja-JP` (native maximize/restore,
  constrained `820x850 @ 150%`, live enabled Title Progress UI and inline editor
  open/cancel, `0` horizontal overflow, `0` console/page errors, `0` save drift),
  plus final packaged worker live `title_progress_edit` smoke (`DR7: 0/N`).
  Routine player-editor snapshot reads (`title_progress_snapshot`,
  `prestige_snapshot`, `player_resources`, `shura_jade_snapshot`) emit bounded
  single-line diagnostic summaries on both host (`apps/tauri/src-tauri/src/broker.rs`)
  and client (`apps/desktop/src/invoke-with-diagnostics.ts`), keeping `desktop.log`
  strictly within line-length bounds with zero `part=` chunk splits.
  This outer-EXE walkthrough is historical **PC 3.0.2.0** evidence. On **PC 3.1.1.0**,
  live read/preview (`477` titles, `11` editable) and a controlled live ordinary title
  write (`id = 18316`, `kind = 0`, `key = 803`, `51 -> 52`, `11/11` checks, prestige
  unchanged) succeeded on signed `v0.8.27` worker `b0132832...`. Absent enemy-defeat
  insertion (`TitleCall::AbsentDefeat`, `TitleProgress.tla` `1+7` incl.
  `InsertProofRequired`, `144` Unicorn cases) passed offline verification; live
  absent-defeat probes checked Lv.1 `SAVEDATA03` (`absent = 111`, intentionally
  gated on unallocated `0`-fame prestige category nodes) and Lv.450 `SAVEDATA01`
  (`absent = 0` across all `477` titles), so live absent-defeat insertion write
  remains pending a mid-progress save with both allocated category nodes and an
  unbeaten enemy. See `CURRENT_HANDOFF.md` and release records.

## Player experience parity

| Scenario | Intended behavior | Evidence |
| --- | --- | --- |
| No community PR. Existing nine-category viewer | Keep localized titles, conditions and read-only availability. Separate points and progress. | [Model tests](../../apps/desktop/tests/title-progress-model.test.ts) and [scripted UI](../../apps/workshop/verify-prestige.mjs) |
| Enabled PC 3.0.2.0 writer | One reviewed increase and explicit award consent in all three locales | Enabled strictly for verified PC 3.0.2.0 (`WriterCapability::OrdinaryAndExistingDefeat`); Stage 3A/3B worker live + reload (`4A`/`4B`/`4C`/`4D`), packaged outer-EXE live WebView2 walkthrough (33 screenshots across 3 locales, live enabled Title Progress UI & inline editor, 0 overflow, 0 errors, 0 save drift), packaged worker live `title_progress_edit` smoke (`DR7: 0/N`), and bounded host/client snapshot diagnostic traces verified on PC 3.0.2.0. |
