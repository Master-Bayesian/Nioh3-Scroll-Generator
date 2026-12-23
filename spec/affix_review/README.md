# Cross-item seed review and save-following defaults

This companion to equipment_seed_selection and live_equipment_seed_review models safety for one owner, three distinct epochs and one write. It does not prove seed generation, inclusion in a particular enemy drop, liveness, or actual game behavior. The epoch abstracts all form fields, the registered save and snapshot, version, route, context, and query revision. A new Start replaces the read ticket only after the previous owner is terminal. A stale completion may be delivered but cannot be adopted. Failure, unsupported routes and rejected commands stutter or discard the draft's results.

## State and transitions

| Current state | Event | Guard | Next state and outcome |
|---|---|---|---|
| Draft or terminal read | Start | Valid policy, matching inventory, idle save observer | UniversalEquipmentSearch.submit starts one read. Invalid input is rejected. |
| Starting | Ack | Matching save job kind and ID | Running, or cancelling the acknowledged ID when Cancel arrived first |
| Starting, running, results or adopted | ChangeSource | Selection, snapshot or query changed | Invalidate the read epoch and detach. Review mode alone detaches active work and preserves settled rows, scroll offset and cursor. The model permits the old job to finish late. No stale result becomes a selection. |
| Pending read | Cancel | Own ticket only | Cancel pending or cancelling. A competing completion is discarded. |
| Running | Complete | Matching epoch, job and query | Catalog, bounded results, blocked coverage, cancellation or failure. Only the current cursor may continue. |
| Interrupted | Explicit retry | Recover the original observer once and recheck owner and idle state | New read or AFFIX_BUSY. Recovery never replays a command. |
| Results | Auto | Matching owner, cursor, advanced pass and fewer than eight automatic passes | Continue or stop with a localized reason. Manual continuation remains available. |
| Results | Adopt | Fresh verification job, exact digest, candidate, progress and target | Atomically select a legal draft. No queue or preview is requested. |
| Adopted | Prepare | Separate user action | Save queue and existing plan review, or live checkpoint and preview bound to UUID and plan digest |
| Queued | Plan | Match save ID, source, snapshot, context and version | Existing plan or SOURCE_STALE. Stale entries must be removed and reverified. |
| Prepared | LoseReview | Universal UUID survives separately | Status and cancellation remain available. Invalid reviews cannot confirm. |
| Prepared | Confirm | Explicit confirmation and matching projection | Existing execution path, verified or uncertain. Corrupt or missing comparison disables confirmation. |
| Uncertain | Recover | Original UUID | Status or recovery only. No replay. |
| Any | Edit, Follow, Reset | Follow requires pristine ownership. Reset clears manual intent. | Manual values stay sticky. Restored queries use the same exclusion. Incompatible filters wait for explicit application. |

OnlyCurrentJobCanAdopt maps to the owner epoch, observer and verification checks. NoExecutionWithoutMatchingPreview maps to LiveEquipmentAdd.previewMatches and the existing regenerated save request. NoWriteFromSearch counts only Confirm as a write. ManualDefaultsAreSticky maps to shouldFollow and the grouped manual owner. Queue and Plan model the universal owner guard before CharacterEditor copies requests. LoseReview models a missing or corrupt versioned review under a retained operation UUID. AutoRequiresProgress models the per-pass advancement flag and the eight-continuation limit. Start resets the counter. Negative controls remove each guard separately, including a search that writes without confirmation. Follow includes the one-time no-evidence fallback on an unreadable new selection. Same-save refresh does not advance the epoch.

The worker keeps scope IDs, resolved exclusions, projected tables, a rotating preparation frontier and per-item coverage under a single five-minute cursor. Only a newly classified item, evaluation or delivered row advances a pass. Pending counts unique unresolved IDs. A budget shorter than source validation can produce a zero-progress pass. The UI stops automatic submission in that case. The explicit retry path still validates token expiry, source and query.

## Bounds

| Field and mode | Legal range | Modded range | Storage ceiling | Authority and consumers | Failure |
|---|---|---|---|---|---|
| Seeded search | Up to seven groups, one to sixteen alternatives, Grace counts once | None | u16 seeds and known effect IDs | equipment-affix-extension.json, Policy, prepare_with_skills, decoder | AFFIX_QUERY_INVALID |
| PC 3.0.2.0 | Difficulty 1–5 as played, R0–5, level 1–200, plus 0 below R3 or 0–120, mask 1/2/4 | None | Per existing record codec | pc30001.validate and projection_key, both forms | AFFIX_BOUNDS, UNSUPPORTED_ROUTE |
| PC 2.0.2.0 | As prepared, level 1–180, no mask or Set+ predicate | None | u16 plus | equipment_generation and legacy tables | UNSUPPORTED_ROUTE |
| Per pass | Default 4096 seeds/item, 500000 evaluations, 5000 ms, 40 items | None | 65536 seeds/item, 2000000 evaluations, 15000 ms, 100 items, 3 alternatives/item, 512 KiB | Worker Policy, schema, TS guard | INVALID_BUDGET, CURSOR_STALE |
| Prestige | Safe nonnegative remaining budget | None | Snapshot cap | remainingBudget and runtime snapshot | Review unavailable |

## Evidence

| Version | Field | Source | Meaning and unknown handling |
|---|---|---|---|
| Both | Current difficulty and three counters | nioh3-save character.generation_progress | Highest current or positively played journey. No unlock or depth inference. Missing data blocks seed search. |
| PC 3 | Ordinal 282, 416-byte rows | catalog.rs and equipment-taxonomy.json | +0x152 item, +0x154 set, +0x182 mode, +0x58/5c/60 subtype, +0xb0 school, +0x180 core. Exclude placeholders and unclassified modes. |
| PC 2 | Bundled localized IDs | item-names.json and generator.item_facets | Intersect named entries and the supported native roster. Do not infer equip permission. |
| Both | Stored header and slots | equipment_seeds.comparison and equipment_fields | Item +0, level +6, plus +10, flags +0x18, seed +0x22, rarity +0x30. Seven 24-byte entries at +0x34 preserve index, ID +4, value +8, roll +12, marker +13 and flags +14. No record bytes in the comparison. |
| Both | Prepared support | PreparedItem.possible_effects and possible_graces | Conservative union over fixed and random sources. Overlapping groups may share a slot. Ambiguous collisions stay in enumeration. Stored effects are rechecked after normalization. |

## Player experience

| Scenario | Visible outcome | Evidence |
|---|---|---|
| Owner-approved feature, no community PR | Specified search stays default. Universal search supports a separate seeded form, grouped matches, continuation, cancellation and selection. | Run verify-character-draft.mjs with --affix and the isolated PC 3 verification with --affix --played 4. Three UI locales use ui-translations.tsv. |
| Existing writes | Backup, explicit review, cancellation and recovery remain separate. | verify-live-equipment-add.mjs, verify-add-layout.mjs and verify.mjs exercise independent fixtures. No live-game acceptance. |

For the two PC 2 synthetic WebView2 harnesses use isolated debug Studio with NIOH3_SYNTHETIC_PC2=1 and both development worker version selectors set to 2.0.2.0. This debug-only selection is ignored with a package override or a selected installation. Use optimized workers to keep encrypted fixture writes within the unchanged harness timeouts. The PC 3 job test emits the independent synthetic fixture path when NIOH3_PC30001_EXECUTABLE names the installed 3.0.2.0 image.
