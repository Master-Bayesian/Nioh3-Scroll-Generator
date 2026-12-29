# Studio 0.8.33 Water Sword · native search and kernel experiment

Target the read-only modifier contract introduced by 33f37b89. The optimizer ranks a limited set of equipment modifiers. A second experiment tests whether an inexpensive kernel can order expensive held-route evaluations. Its labels, learned coefficients and anonymized cases never enter the application.

## State and transition

| Current state | Event | Guard | Next state | Terminal outcome or error |
| --- | --- | --- | --- | --- |
| Closed | Open existing action | Synchronized selected save and supported version | Reading | Existing worker generation |
| Reading | Project | Active snapshot still valid, inventory unique | Solving | Errors use existing LOADOUT_UNSUPPORTED or LOADOUT_STALE |
| Solving | Build valid slot bundles | Eligible physical rows, six fixed Yin | Reduce | Missing dual uses the existing no-weapon outcome |
| Reduce | Exhaust all states | Proof-preserving merges and valid item witnesses | Complete | Winners for the stated modifier formula only |
| Reduce | Work guard reached | Cannot certify entire domain | Bounded | Explicit fallback, never certify |
| Complete or bounded | Render or lock a sword | Same snapshot and eligible hand | Ready | Recheck the selected physical rows with the existing UI scorer |
| Any | Dismiss or invalidate | Always | Closed | Ignore late results, no write |
| Any | Other | No enabled transition | Same | No effect |

These are pure evaluation phases within the existing snapshot-bound read. No job queue, file picker, save mutation, persistent settings or new command.

## Bounds

| Field and mode | Legal range | Engine-safe modded range | Storage ceiling | Source | Error | Consumers |
| --- | --- | --- | --- | --- | --- | --- |
| Held row | Existing anonymous index or null for an empty position | No new edit mode | 8192 rows, 30 positions, 13 changing positions | loadout-extension.json | LOADOUT_UNSUPPORTED | Rust and UI |
| Fixed slots | 11 to 21 and 24 to 29 unchanged | None | Existing snapshot | loadout-studio-trial.md | LOADOUT_UNSUPPORTED | Projection and solver |
| Modifier | Nine existing gear groups in raw per-thousand units | No additional acceptance | Checked sums and original f32 order | water-search.ts and skill-ki-cost.md | Invalid input is not a zero score | Search and independent evaluation |
| Candidate | One eligible physical row per filled slot, no alias within the same page or eight cores | None | 13 picks | Typed recommendations | Reject inconsistent witness | Display |
| Kernel prediction | Training partition only | None | Finite f64 | Offline program only | Reject malformed data, residual failure or repeated cases | Ranking audit only |

## Evidence

| Version | Field and byte or bit range | Reference | Meaning | Unknown outcome |
| --- | --- | --- | --- | --- |
| 3.1.1.0 | No new save offsets | Existing worker water.rs, energy and equipment references in loadout-studio-trial.md | Same eligible positions, per-line and equipment guards | Existing read rejection |
| 3.1.1.0 | Derived group and set fields | Existing item-sets.json, set-bonuses.json and loadout-model.ts | Prefix membership, physical identity, requirement reduction, tier and level | Reject inconsistent supplied data, omit unmodeled effects |
| 3.1.1.0 | Held damage vector | Previous offline experiment and public optimizer-answers.csv | Costly reference observations for a controlled receiver, no live damage claim | Reject invalid sums or missing labels |

## Player parity

| Scenario | Intended control | Integrated result | Locale and evidence |
| --- | --- | --- | --- |
| No community PR | Existing Studio optimizer, current save, all three goals, weapon lock | Preserve read-only behavior and fixed slots. Distinguish the limited objective from actual damage. | Simplified Chinese trial, repeat isolated outer EXE acceptance |

## Blind evaluation protocol

1. Validate the completed records of the retained stages in order: single replacements, GPU proposals, local mutations, crossed builds. A retried evaluation is one sample. Reject any uncorrected failure, duplicate complete layout, changed fixed position or inconsistent contact sum. Export only stage, ordinal categorical features and target. No raw items, serials, names, paths or save data.
2. For each of the three later stages, train only on earlier stages. Never use attack, contacts, costs, stats, within-batch outcomes, future labels or end-of-run winners as predictors. Prior candidate selection was adaptive. This evaluates conditional reranking, not a prospective search or an independent-player generalization study.
3. Use an additive categorical ridge, a two-way interaction kernel and a discrete Gaussian kernel. Fix regularization and bandwidth before comparison. Report top-1/8/32 held-out regret, ranks and inference timing. Include a deterministic item-gain comparator for the owned inventory. Never label a prediction as damage. Independently group the public 384-case main and control rosters by armor mask to avoid splitting repeated selector families.
4. Compare shipped and replacement search on the same anonymized projection. Only identical scoring expressions qualify for comparisons. A faster proposal pass and a slower exact evaluation are not a speed ratio. Check witness quality before timing. Keep raw private data out of version control.


## What is certified

The worker accepts one read-only projection. Use the current character's eligible held gear, main scrolls and non-reserved cores. The 13 variable positions are 0 through 10 and 22 through 23. Keep positions 11 through 21 and 24 through 29 fixed. Physical row identity is distinct from a catalog item ID. The held hand must be a Samurai dual sword. Both accessory and Yang positions take distinct eligible rows. Leave a slot blank only when there is no unused eligible item. Deliberately unequipping an available item is outside this domain.

For a fixed hand, there are max(1, M-1) choices for the other melee position, where M includes the selected hand. Multiply by max(1, n) for each of the seven independent positions and by P(a) P(y) for accessories and Yang cores. P(0) = 1, P(1) = 2, P(n) = n(n-1) otherwise. All eligible hands are also counted separately. Products and partial path counts use checked u128. Counts on the wire are decimal strings. Every compressed state retains the original path multiplicity apart from its list of candidate representatives. Summing the counts is a coverage check. The score proof additionally needs the dominance argument below.

Write b for the raw sum of the two included damage bonuses. The ordered raw cost coordinates c1 through c7 correspond to 30a6, be59, 0fb2, 0bf9, 5592, 4298 and e947 (hexadecimal). Divide each by 1000 in f64 and convert to f32. The gear factor starts at 1 - (v1 + v2). Multiply in order by 1 - v3, 1 - v4, 1 + v5, 1 - v6, 1 - v7. Each operation rounds to f32. Clamp the final product below at f32(0.1). The primary keys to maximize are (1000+b)/factor, b and -factor respectively. Compare the ratio in f64, followed by held plus and level, fewer changes, and larger sum of levels and plus values. Inside a fixed hand a final stable tie prefers the lexicographically smaller one-based indices with zero for an empty slot. Across equal hands the UI retains the first equal-scoring witness. No claim about total damage follows from this ranking. Base attack, actual actor stats, defenses, agility, weight, conditions, hit probability and time can reverse it.

## Elimination and dominance

1. A row belongs to its first recognized valid marker, or its neutral family. The marker capacity bound relaxes physical conflicts and counts distinct enhanced catalog members for plus-only rewards. Dropping a marker is safe only if no included tier can be reached, even with the hypothesized requirement reduction. Enumerate both discount hypotheses when possible. Forbid the reducing row in the false branch and require a selected reducing row in the true branch. This produces disjoint leaves.
2. A physical row occurs in just one component. Exclude duplicate physical IDs locally and intersect occupancy masks on every join. For a non-paired slot, prune within identical reward classes. Keep the catalog ID, capped level and enhancement on fixed sets even for constant rewards, since a duplicate may only update enhancement at a strictly higher level. A Grace whose rewards are level independent, or whose candidates have a common effective level, needs only the filled count, slot mask and reduction flag. Close the remaining marker rewards in slot order using the original duplicate and seven-member rules. Retain physical multiplicities independently of the representatives. Only Yang forms the independent tail. A scroll can complete an equipment Grace. Preserve the eleven occupied bits and a distinct discount bit in every bound, witness and path-count key. This follows the [PC3 direct scroll controls](../knowledge/versions/pc-v3.01.01/ng4-equipped-loadouts.md). Counting the tier does not imply the associated condition has been met.
3. Yang identity affects only occupancy and secondary tie keys. Within each raw-vector class retain two best representatives per position. One competing position can disqualify at most one of them. For a pair of equal classes of size m count m(m-1) paths, for distinct classes count mn. Revisit this proof if any new effect depends on core identity, defense or attack.
4. Compare states only with equal component history, occupied mask, applicable discount bit and locked hand. A common completion adds identical raw values, identical slot coverage, equal level contribution and equal change deltas. It preserves the lexicographic order because both partial states have the same empty positions. Keep the better tie for equal vectors. If at most one decreasing factor can reach zero, increasing reductions and decreasing the surcharge can only lower or preserve the clamped cost. A negative product clamps to the same floor. Two potentially negative factors disable this monotonicity shortcut. At the floor a strict raw improvement can still tie, so retain the better secondary key unless b strictly improves or strict separation is proved.
5. A safe fast path uses conservative upper bounds. The sum of decreasing terms is at most 1.2, each term is at most 0.8 and the surcharge at most 1. Moving mass from a smaller term into a larger one until either hits a bound minimizes the product, since (1-a-t)(1-b+t) - (1-a)(1-b) = t(b-a)-t² for a >= b. The product is at least 0.2 times 0.6, or 0.12. A raw unit changes one factor by at least 0.001 in exact real arithmetic. Its relative effect is at least 0.001/2, so the real products differ by at least 0.00006. The seven individually rounded operands have absolute error at most 2^-24 each. The first combined factor has absolute error below 4 times 2^-24, the four other decreasing factors below 2 times 2^-24 each, and the surcharge factor below 3 times 2^-24. The other factors multiply these errors by at most 2. Five f32 product roundings, each at most 2^-23 with later amplification at most 2, add at most 10 times 2^-23. Hence the final error is less than 0.000004 per product. This leaves a strict margin and stays above the floor. Float comparisons are always evaluated in the original order. The upper bound of 1,000,000 per raw coordinate also keeps positive factors finite and separates a one-unit increase in b in f64.
6. Each complete greedy seed contributes to all three incumbents without adding to the physical count. The search partitions weapon components recursively, uses conservative suffix bounds to exclude strictly worse prefixes and may propagate only the number of paths. Both greedy and final calls to the full objective count toward evaluated and the optional audit trace. Repeated layouts can occur. The peak counter describes a single reduced frontier, not memory usage.
7. Work accounting caps charged operations at 120 million and accepted frontier insertions at 700,000. A layer can also stage at most 700,000 states across all buckets before reduction. Charge a product before enumerating it. For an unfiltered product, check the full size before allocation. For a filtered product, charge each survivor before enqueueing it. More than 512 hands, excessive coordinates, arithmetic overflow or exhausted work return the bounded outcome. No unfinished prefix is certified. The prior neighborhood search supplies the explicitly labeled fallback. Unknown projection semantics, catalog failure or incomplete multiplicity reject the response. The prior response without a native field retains its original fallback. A no-dual response has no recommendation.

## Verification map

- The response has a closed optional native branch with complete, bounded or no_dual. Complete carries the decimal count, counters and three scored witnesses per hand. The UI checks the domain size, hand order, occupancy, availability, damage bonus and raw bits of each selected cost. It binds results to the existing snapshot. The on-screen contact count is a fixed-budget illustration and is excluded from the objective.
- StudioWater.tla checks OnlyCurrentSave with normal and faulty invalidation. WaterReport.tla maps Solve to attach_search, Present and Mismatch to checkedChoices, Refuse to the no-weapon or failed-read paths, and Lock and Dismiss to the dialog controls. Run Fault = "none", "partial", "mismatch". The last two must violate NoPartialCertificate. These finite models cover publication of results only. They cannot prove the arithmetic or the game mechanics.
- Build the batch example with the project Cargo target. Run tools/water-native/parity.ts with the project tsx runner, the batch executable and a fresh JSON output path. This directly enumerates small synthetic pools and independently evaluates every physical layout via the original UI collectors. Run the Rust tests for aliasing, partial results, floor ties, negative products, sparse positions, reduction and large equivalence classes. Exercise the packaged executable with verify-studio-water.mjs and verify-studio-water-switch.mjs in disposable profiles. Set NIOH3_AUDIT_REPORT only in the harness to compare every packaged witness with a local reference.
- For the controlled timing, enable the optional audit feature in the standalone crate only. The operator example writes the eight final raw coordinates and two expected bit patterns for each complete evaluation including greedy seeds. Compare the single-threaded host and CUDA paths of tools/water-native/score.cu using the same buffers. Report resident and round-trip timings separately. No learned model, CUDA toolkit or private lab is part of the Studio package.
- The optional fifth fold uses the previously unseen one-item replacements of the highest previously replayed retained recommendation. Freeze predictions with dummy labels before measurement. Verify feature order, predictions, ranks, label sums and model residuals independently. The historical batches are adaptive and the prospective fold is conditional on this one inventory. Do not infer generalization to another player. Exclude unmodeled event tails from recommendations and separately report ranking sensitivity to them.

## Offline ranking checks

Break ties in compact feature weights by the lexicographic list of supporting rows, including at the preconditioner cutoff. Repeated and masked runs must yield identical per-row predictions and order on the same binary. Leave performance metrics against hidden labels blank. Compare model revisions by sample ID, actual best rank and top-1/8/32 losses separately from the full permutation.

The separate CUDA comparison times warm solves. It records joint setup separately. The mixed solve includes a new factorization and checks its device status before refinement. The categorical lookup grows with observed features. Predictions, residual verification and the experiment itself remain outside Studio.

## Same-score substitutions

The optional local preview remains bound to the current hand, recommendation and snapshot. It does not issue a new command, replace the solver result or transmit inventory rows. The original automatic selection, goal order, complete or bounded status and coverage count are unchanged. A count of alternatives refers to single-slot actions, not to distinct items across the page. Closing or resetting a preview never changes the save.

| Action in WaterPreview.tla | Implementation | Guard and outcome |
| --- | --- | --- |
| Inspect | Report and substitutionOptions | Opt in from an existing result. Start at the original recommendation. |
| Choose | select(slot,id) and score | Require a non-empty mutable slot other than held hand, an eligible row, no physical reuse within this page, no fixed Yin conflict, and exact equality of arts, melee and f32 cost. Full set collection runs on each candidate. Rebuild the list after every change. Unknown or stale selections have no effect. |
| Reset | Restore recommendation | Retain the open comparison with zero differences. |
| Stop | End comparison or dismiss | Return to the original or destroy the component. |
| ChangeView | Keyed Report and origin identity | New goal, lock, snapshot or active save cannot inherit substitutions. |

The abstraction distinguishes two glove choices with equal modifiers, a third with changed modifiers, a second weapon, interchangeable Yang cores and a reserved Yin core. Run Fault=none and inject hand, yin, score, occupied and stale separately. They must violate HandFixed, YinFixed, SameModifiers, UniqueItems and BoundToOrigin respectively. The finite model checks transition guards. Unit and packaged tests exercise the physical masks and scoring code.

A repeated selection of the same held weapon is a no-op, modeled by the unchanged action. It cannot move Ready back to Searching because neither dependency of the existing search effect changes.

A substitute can lose the secondary equipment-level or change-count tie-break. The panel claims equality only of the three visible modifier values. It makes no assertion about panel attack, health, active conditions or total damage. Some combinations can tie only after simultaneous changes. This control lists one-step substitutions, not every layout with that score.
