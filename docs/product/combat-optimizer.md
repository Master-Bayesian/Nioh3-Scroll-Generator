# Equipment optimizer (Beta) · combat comparisons on an owned inventory

Read-only extension, marked Beta in the interface, of the independently repaired optimizer at ae43834c.
Empowered Summoning uses a one-based Yin source slot. Off requires no slot.
On requires an available slot in the immutable snapshot. A missing, duplicate-loser,
empty or locked source rejects the request. Menu, replay and bounds use the same
source projection. The first available source is preselected when enabled.
CombatCompare treats changes of source as distinct objectives under SameObjective.

For PC 3.1.1.0 the native selector at 1B3E2A2 matches the cast spell key before
comparing 71FDDC ranks, keeping the earliest tie. The selected A57B78 attack
feeds 1285. See [spell ordering](../knowledge/versions/pc-v3.01.01/shared-spells-and-slot-order.md).
The native oracle executes this selection on controlled equipped records. It
does not verify the player's live cast event. The menu and request validator
share one tier reader and require the exact threshold and enhancement pair.

Use the PC 3.01.01 [porting contract](../knowledge/versions/pc-v3.01.01/optimizer-port.md).
Preserve the original modifier search as a separate objective. Objective identity
includes style, family, action, row or phase, initial state and scoring scope.
Changing a weapon is a scenario choice. In a simulated baseline replace only the
held position (use an empty hand first), retaining even empty positions elsewhere.
Optimize a single contact or all contacts of a fixed, ordered sequence. Show
hit count, attack, maximum HP and defenses where reconstructed. Keep physical
records separate even when names coincide. All changes are advice only.

## State and transition

| Current state | Event | Guard | Next state | Outcome |
| --- | --- | --- | --- | --- |
| Closed | Open | Stable selected active save | Reading | Use existing snapshot-bound detail request |
| Reading | Valid menu, no weapons | Current owner | Unavailable | Do not construct a synthetic baseline |
| Reading | Valid menu and weapon | Current owner | Searching | Automatic first query using the current snapshot |
| Reading | Invalid menu or worker failure | Current owner | Failed | Typed diagnosis, no scores |
| Searching | Result | Snapshot, objective, membership, channel sums, hand, proof and winners validated | Ready | Result for this query only |
| Searching | Invalid result or failure | Current owner | Rejected | Retain query and menu, allow correction or retry |
| Ready, Editing, Rejected | Edit | Current owner | Editing | Discard all visible scores |
| Editing, Rejected | Run | Current owner | Searching | Serialize typed query, disable edits |
| Ready | Change goal or compare alternatives | Returned goal and index | Ready | Present another verified recipe without a new search |
| Any | Close or change snapshot | Always | Closed | Drop all calculated data and ignore late completion |
| Any | Other | No guard enabled | Same | No state change or write |

The result belongs only to the active snapshot. Rebuilding a different snapshot,
changing a constraint, or changing the action invalidates the previous display.
There is no new write operation, live session, update feed or mutable setting.

## Single source of truth

| Field and mode | Legal range | Engine-safe modded range | Storage ceiling | Source | Error | Consumers |
| --- | --- | --- | --- | --- | --- | --- |
| Save and physical pool | PC 3.1.1.0 revision 03010001, unique eligible identities | No change to edit modes | 2,500 held rows, 400 scroll rows, 4,000 optional storehouse rows and 30 loadout positions | [Inventory banks](../../crates/nioh3-domain/src/loadout.rs) and PC3 resources | LOADOUT_UNSUPPORTED | Projection and comparison |
| Weapon | Family 0..17 (16 armed + 2 bare-handed `0x3C2E`) and matching style, slot and token | No inferred conversions | Two melee hands per page | equipment_rules and PC3 item table | Unavailable | Baseline, eligibility and ranking |
| Core | Only Yang 22 and 23 may vary, no aliases; an incoming core never repeats a Yin core type | None | Six ordered Yin positions 24..29 immutable | Original identity and role | Invalid selection | Both styles |
| Character | Seven allocated attributes, verified stage, skills (including Versatility `0x8781` and Secret of Samurai `0xFA29`), spirits, title ranks, Shura Blood Jade (`0x6A7C`/`0x4BB6`, `count_b` tag `0x62918096` without write-editor held-stack cap), selected Clan benefits (`0x32AF52F6`), bare-handed level/upgrade, Mystic Arts | No editing | Read-only active snapshot | Existing save projection and PC 3.1.1.0 RE | Unsupported input | Offline reference |
| Damage | Nonnegative integer HP, sum of settled physical and elemental channels, explicit scenario & defense (`2636`/`2733`/`2773`/`4771`) | None | Checked arithmetic, 1 to 6 contacts | PC3 contact research | Incomplete trace | Each witness |
| Search | Never score a missing result as zero; cooperative cancel & work/node budget; default `LoadCap::NoOverload` (`<=100%`), optional `ToughnessCap` (`unlimited`/`grade_b`/`grade_a`/`grade_aa`), and up to 4 hard `locked_sets` | None | Checked u128 volume and five disjoint counts (`scored + equivalent + dominated + pruned + infeasible == volume`) | Slot cardinalities and native proof | LOADOUT_OPT_BUDGET / CANCELLED / INFEASIBLE | Comparison and ties |

## Evidence and unknowns

| Version | Field or range | Reference | Meaning | Unknown outcome |
| --- | --- | --- | --- | --- |
| 3.1.1.0 | Active positions, 232 byte item, 7 attributes, ordered cores, guardians and configured skills | [Snapshot](../knowledge/versions/pc-v3.01.01/snapshot-fields.md), existing owned reader | Physical equipment on the two pages | Reject unbound or duplicate identity |
| 3.1.1.0 | Item +06, +0A, +14, +18, +30..33, seven existing slots | [Combat values](../knowledge/versions/pc-v3.01.01/item-combat-values.md), [attributes](../knowledge/versions/pc-v3.01.01/weapon-attributes-and-allocation.md) | Weapon inputs and level curves | Decline unsupported coordinate |
| 3.1.1.0 | Archive 282 +58, +B0, 1178 +18..34, 455 +1A | weapon_pass.py, attributes.py and existing item eligibility | Weapon family, school, weights | Reject unmapped weapon |
| 3.1.1.0 | 351 +18, +1C, +AC, +B9 and 1094 | [Passive skills](../knowledge/versions/pc-v3.01.01/passive-skills-and-mystic-dyad.md) | Learned enabled ordinary sources by style | No automatic Mystic Art or peak claim |
| 3.1.1.0 | Action +0C, +DC, local hit ordinal, 192 byte row +10/+12, target branch | [Collision catalog](../knowledge/versions/pc-v3.01.01/action-catalog-and-collisions.md), [action inputs](../knowledge/versions/pc-v3.01.01/attack-inputs-and-style.md) | Keep reference order and target variants | Never add mutually exclusive rows |
| 3.1.1.0 | Packet +8, +190 and receiver +1C8 | [Attack correction](../knowledge/versions/pc-v3.01.01/attack-defense-and-motion.md), [contact](../knowledge/versions/pc-v3.01.01/full-contact-and-survival.md) | Ordered binary32 stages, settled integer channels | Refuse unavailable scope or channel |
| 3.1.1.0 | Energy +14/+18, charge and phase | [Held routes](../knowledge/versions/pc-v3.01.01/held-contacts.md), [Water Sword](../knowledge/versions/pc-v3.01.01/water-sword.md) | Sustained objectives deferred | Do not infer duration or DPS |

## Numeric stages (PC 3.1.1.0 only)

The equipment input and contact calculator are native Rust. The reference laboratory is a separate development tool. No capture, save, research machine path or interpreter is an input to the distributable executable.

| Stage | Admission | Operation | Refusal |
| --- | --- | --- | --- |
| Catalog | Same verified game and parameter identity as the snapshot | Read installed tables and preserve keyed lookups | Suppress the unavailable calculation, keep ordinary detail available |
| Item | Supported rarity, role and growth coordinates | Level clamp, familiarity, rarity, reinforcement, requirements, mask, top-three weights and diminishing returns | A missing table or arithmetic out of range never produces a zero estimate |
| Loadout | Held weapon and matching style, current opposite page, Yang choices, fixed Yin | Rebuild additive sources and gated contributions for this exact set | Do not use a different weapon as its baseline |
| Contact | Bound family, action, local row, motion, attack and defense | Interpolate at attack, apply the signed contracting defense correction, then the ordered multiplier pools | No inferred hits for mutually exclusive rows |
| Channels | Independent physical and elemental values, explicit minimum flags | Truncate each positive component separately, using the channel minimum when allowed, then sum the integers | Unknown or non-finite inputs are unavailable |
| Comparison | Same inputs other than eligible equipment, same objective | Bind the chosen contact or fixed sequence | A missing contact is never replaced with another motion or a zero-padded prefix |

References: [growth](../knowledge/versions/pc-v3.01.01/item-combat-values.md), [equipment order](../knowledge/versions/pc-v3.01.01/equipment-assembly-and-scrolls.md), [spirit](../knowledge/versions/pc-v3.01.01/guardian-spirit-contributions.md), [cores](../knowledge/versions/pc-v3.01.01/soul-core-contributions.md), [attack](../knowledge/versions/pc-v3.01.01/attack-inputs-and-style.md), [correction](../knowledge/versions/pc-v3.01.01/attack-defense-and-motion.md), [channels](../knowledge/versions/pc-v3.01.01/martial-arts-and-hit-channels.md). Keep the canonical neutral defender at 2636 separate from any named enemy. A controlled isolated contact does not establish a timed combo, skill availability, peak buffs, frame windows or live parity.

## Implementation and limits

The opt-in `combat` member of active `save.loadout_detail` has two modes. A
menu projects owned weapons, action contacts and read coverage. A search
reconstructs these inputs from the same file revision and installed game,
without trusting client data for a single stat. Existing ordinary reads
and the earlier modifier objective remain available. The latter has its own
explicit entry and is never interpreted as a damage score.

| Input | Scope | Rule | Failure |
| --- | --- | --- | --- |
| Family and attack | Family 0 to 15, one local contact or one of five authored fixed sequences | Validate archive, family, contact ownership and route acquisition. A hypothetical single contact can be marked unavailable in the live skill layout | LOADOUT_OPT_ACTION or unavailable |
| Prior distinct arts | Integer 0 to 9, 0 only on neutral sequences | Count previous distinct, different arts still in effect. Start at zero by default. Grant no stacks to an unqualified build | Reject invalid count |
| Slots | Active style, two Yang, immutable other style and six Yin | Resolve physical bag rows. Pin a selected weapon, preserve already occupied equipment or Yang on request. A new reinforcement limit does not remove the baseline | Reject illegal references and unbound active rows |
| Set and Grace | Independent per page including the active scroll | Count unique named members and qualifying upgraded members. The reduction is a presence flag per page, never a sum. Drop one reward at a time and rebuild its entire plan to show conditional impact | No invented contribution when a recomputation fails |
| Coverage | Exact or restricted | Exact requires a verified proof and no ambiguous or excluded items. Restricted covers only the recognized rows | Incomplete proof refuses the result |

For the reduction, use the installed PC 3.01.01 effect mapping for alias
0x53D4 and group 0x38BA and the page-local rule in the set projection.
The qualifying seven-piece source 0xE2CD is conditional on versatility,
not a flat increase at zero stacks. The first contact is settled before
its own trigger. The fixed scenario assumes full HP and Ki, no outside
boosts, no recovery, no prior guard or evasive reactions and no target
ailments. Timed buff uptime and damage per second are outside the scope.
A mixed set can win. Do not assign a score to an item merely for completing a tier.

## Domain and scoring

- Build the comparison from the selected style. Prefer the equipped member of
  the requested class. If absent, use an empty weapon position first, otherwise
  the second position. For an automatic substitution, higher reinforcement
  precedes level, then the earlier physical row. Keep all other references intact.
  The comparison is a reference, not a filter on the optimizer's weapon choices.
- The search uses equipable owned inventory and wearable scrolls, with optional
  opt-in Storehouse inclusion (`include_storage`, off by default). Unpermitted
  items remain legal candidates contributing base attack/defense/weight only
  (zero affixes, zero set membership, zero `0xDA05`, matching native `0x314F80`/`0x316354`).
  Generated rows and allocation, reforging or skill edits are outside this domain.
  A missing active row is an error. A row that cannot be assigned safely restricts
  coverage. The read count is the number recognized, before request filters.
- Default legality enforces `load_cap = "no_overload"` (`weight <= capacity`,
  `agility >= 20`). Users may also choose
  `agility_b` (score at least 50), `agility_a` (score at least 80), or `unlimited`.
  Both agility options require weight within capacity and use the final
  [agility score](../knowledge/versions/pc-v3.01.01/agility-and-red-armor.md),
  including integer truncation and any active Crimson Zephyr bonus.
  Users can set a minimum toughness grade `toughness_cap` (`unlimited`, `grade_b >= 130`,
  `grade_a >= 260`, `grade_aa >= 320` requiring `0x4329` Ultimate Stamina per
  native `STAT+0x218` / `0xA76FB4` / `0x1C50D1E`), and up to 4 hard-required
  `locked_sets` (`{ marker, pieces: 2..=7, plus }`) so utility Sets and Graces
  such as Unmatched Warrior (`0xB2C1`) or Gozu Tenno (`0x796E`) are enforced
  without arbitrary heuristic weights. When the baseline violates any active
  constraint, `base_feasible` is `false` and alternatives whose restricted
  subset contains no feasible loadout return `null`.
- Ninja actions (`style == 1`) and airborne actions always evaluate with
  `Stance::None`; only grounded Samurai actions evaluate `High`/`Mid`/`Low` stance.
  `0xCD4E` evaluates to `0` at full Ki (`low_ki = false`), and `0x8039`
  (Unscathed Enemy) deactivates after the first damaging hit of a multi-hit sequence.
  Verified PC 3.1.1.0 multipliers (`0x8A17`, 16-family `0x1DF9`, Ii `0xE63F`/`0xCBEE`,
  Scroll Path `0x8048`, Shinsengumi `0xE890`, Critical `0x3864`, elemental ailments
  & receiver vulnerabilities, Gozu Tenno 5pc `0x3268` vs Faint Infernal Glow `0x12E`,
  Death Dancer `0x5E16`, Rock Solid `0xDD84`, Empowered Onmyo Magic `0x8505` via
  curve `0xDCF1` + `0x9BEC`, Empowered Summoning Seal `0xA180` via curve `0x1285` +
  native `0xA57B78` Yin Soul Core attack, Kuroda `0xF2CA` positive status count,
  and Arts Proficiency `0xEACD`+`0x62C5`+history) are modeled explicitly under
  the selected scenario. Non-damage utility effects (status duration extension,
  ailment accumulation, Ki damage, and runtime buff-slot triggers such as Gozu
  7pc `0xC82F`) remain 0 in single-hit HP damage and are supported as hard
  constraints via `locked_sets`.
- Local factor compilation uses exact slot-by-slot DP with local Pareto dominance,
  class-compressed accessory/Yang pairing, 24-state homomorphic cardinality pre-pruning,
  and deterministic greedy incumbent seeding under bounded work/memory limits and
  cooperative cancellation (`save.loadout_detail`).
- Search both attacking positions. The active hand must hold the requested family
  and the explicitly chosen physical weapon if any. Never reuse a physical row in
  one page or across core seats. Permit removal in unlocked positions. Keep-worn
  locks occupied positions of the reference page. Freeze-cores locks both Yang
  even when empty. A cap on incoming reinforcement never removes a reference item
  from its current position. Both Yang seats may hold
  separate cores of one type. An incoming Yang core never repeats a Yin core type.
- Each valid (13 physical positions, attacking hand) is one assignment. Changing
  the active hand with unchanged rows costs zero replacements. Adding, removing
  or substituting one physical row costs one. The other 17 references are fixed.
  Affix legality on natural drops remains unverified. The core rule comes from an
  experienced player's report and matches game-written saves: Shrine presets in three
  of them repeat a type in Yang. No read loadout repeats one in Yin or across.
- Rank by settled integer damage, breaking ties by fewer changes. Any remaining
  tie is an equivalent winner. The five outputs are the unconstrained maximum,
  the fewest changes attaining at least 99 percent (then greatest damage),
  the original equipment and hand with Yang free, fixed Yang with equipment free,
  and retention of every eligible original active tier. A retained tier preserves
  marker, threshold and enhanced gate. Recompute amounts at the new levels.
  Compare the threshold using integer cross-products, with no rounded percentage.
- Rebuild each marginal once with the specified reward omitted, retaining
  other sources of its group. Removing the requirement credit instead rebuilds
  the page, including threshold-dependent level averages. Do not sum these deltas.
  A tier may confer defense, require a missing trigger or have no implemented
  effect in this scenario. A zero delta alone does not identify its cause.
- Single contacts are independent simulations. Zero to nine prior different arts
  can activate qualifying gear. Five fixed sequences use the declared order,
  zero prior layers and no subsequent transient gains. Neither the menu nor the
  native exact solver accepts Ki-paid or duration objectives in this trial.
  The isolated earlier modifier comparison is not a damage result and cannot
  fall back to a local search. Offline cost and trace research stays available.

## Exact search argument

1. **Partition.** The repaired `nioh3-water` mask join and group representation
   are shared with the combat solver. `combat/search.rs` binds an immutable
   data set. For each eligible attacking row and hand, partition by the actual
   presence of the single page-local requirement credit. A fixed source forces
   the positive case. A potential source needs a witness on its path.
2. **Local factors.** `parts.rs` assigns every member of a relevant named set
   or Grace to a single factor, including the weapon in reserve and the scroll.
   Rebuild membership in position order before merging candidates. Preserve
   named-member identity, duplicate resolution, upgrade state, levels whenever
   needed, occupancy mask, reduction bit, change count and original-tier loss.
   Independent rows enter neutral factors. Both accessory positions are closed
   before discarding identity. Yang choices are checked against the fixed Yin
   and each other before projection. A second guardian unlocked by group 8508
   is included once before the cores, including a present zero-valued reward.
3. **Shared suffix.** `nioh3-water/src/exact.rs` builds a layered diagram keyed
   by the next factor, occupied 11-bit mask and credit. Edges join only disjoint
   masks. Only a complete mask and the required credit reach the terminal.
   Bucket multiplicities count physical rows even when their projected state
   agrees. Since every row belongs to one factor, each eligible assignment
   has exactly one decomposition. No global Cartesian list is constructed.
4. **Equivalence and dominance.** `partition.rs` keeps all selected contact
   operands, including trigger presence, additive raw totals, rank maximum
   plus multiplicity, weight and flat attack. `dominance.rs` compares only
   prefixes at a common suffix in the same weapon and credit partition.
   Require no more changes or lost requirements and equality on uncertain
   axes. Use a directional comparison for a grade only after checking all
   rank columns and integer inputs through its last knot. Beyond that the
   table clamps. Attack ordering requires both channels of every contact
   to be nondecreasing over the entire attainable power interval. A full
   memo stops caching additional prefixes, never their exploration.
5. **Envelopes.** `curves.rs` takes nonnegative prefix maxima over integer
   knots and grades. Rank zero and absence differ. On each attribute curve
   let U be the upward-rounded prefix maximum and let M(d) be the largest
   U(i+d)-U(i) over starting indices, with clamping. Adding a factor can
   advance by at most its local maximum raw plus source count. The telescoping
   sum is therefore bounded by the initial value plus the sum of M for its
   factors. The minimum of that support and the independent interval maximum
   is still an upper bound. Additive credits use units of 1/100000 and round
   upward. Unrepresentable coordinates fail or saturate to an infinite bound.
6. **Packets.** `packets.rs` takes independent physical and elemental prefix
   maxima of the actual attack correction at every reachable integer power.
   This allows decreases and differing maximizers. Each dynamic positive term
   is included at most once in a given outgoing pool for each contact. A possible
   new penalty is relaxed to neutral. Fixed penalties only reduce variable
   increases. The direct evaluator's nonnegative channel operations are
   monotone after the raw correction. Per-pool binary32 widening is
   (1 + sum) × 512 × EPSILON. This supplies 1024 unit roundoffs for the two
   evaluations and unit conversion. Each side has fewer than 128 scalar
   operations, with at most one subtraction of a unit from each additive
   factor. The extra unit covers rounding near a neutral factor. For a
   positive sum the relative accumulation bound for 256 operations is
   256u/(1-256u), with u = 2^-24. The enlarged pools are used only for
   rejection. The original binary32 evaluator settles each surviving contact
   and truncates the channels independently.
7. **Five objectives.** `solver.rs` maintains incumbents for every change
   budget, the two lock cases and retained tiers. Discard a branch only if
   its upper bound cannot improve any eligible incumbent or tie with fewer
   changes. The 99 percent threshold only rises. For that objective a branch
   below the current threshold or unable to beat an existing score at its
   minimum change count cannot improve the final choice. Sorting and parallel
   scheduling do not authorize a discard. A width-16 beam and greedy
   reversions can seed feasible incumbents before the exact traversal.
   Dropping a candidate from the beam does not justify pruning its branch.
   Exceeding a search budget returns an error without a partial solution.
8. **Accounting and replay.** The independent volume multiplies valid ordered
   weapon/hand placements, accessory pairs, Yang pairs and singleton counts.
   The five disjoint categories are scored leaves, merged equivalents,
   dominated assignments, bound rejections and infeasible assignments.
   The scored count excludes incumbent probes and replay. It can be zero
   when the initial solutions suffice to prune the search at the root.
   The solver compares the sum with the independent volume using checked
   128-bit arithmetic. The UI verifies the decimal counts and their sum
   with BigInt. The solver re-evaluates the baseline and every selected plan
   against the original physical rows. A conflict, arithmetic refusal, unsupported
   layout or unknown variable coating cannot produce an exact result. Counts
   alone cannot validate the scoring model or a numerical inequality.

## Lifecycle checks

`spec/equipment_optimizer/CombatCompare.tla` abstracts one mounted owner.
Read maps to validation of the menu and selection of the initial query.
Edit and Run correspond to the reducer and the disabled form. Finish
requires the validator in combat-model.ts. Close is the unmount of the
snapshot-keyed dialog. A late promise sees a disposed owner. NoStale
protects that binding, NoUnsupported covers absent or invalid input,
NoUnverified excludes invalid previews, NoOverclaim protects coverage
and FrozenSlots protects immutable references. SameObjective requires the selected single or
fixed attack, DistinctIncoming applies to replacement cores, AttackingHand
rejects empty, wrong-family and locked-out weapons, and NoMissingProof
requires complete accounting even for restricted coverage. The model
checks state transitions only. Run
`tools/check_models.ps1 -Model CombatCompare`; CI runs it with the other models. The good model must pass,
and each deliberate late, skip, overclaim, yin, route, repeat, proof or
weapon fault must fail its named invariant.

## Reproduction

Use disposable, hash-checked copies on a verified PC 3.1.1.0 installation.
Keep raw references and arithmetic vectors outside the deliverable.

1. Run the focused Rust suites and the Studio type, lint and test gates.
   Build the `contact_checks` and `bag_compare` examples of `nioh3-pc30001`
   with the project build root. Supply the game, an owned review fixture,
   a control file, and a private output path, in that order.
2. `contact_checks` accepts the archived contact JSONL oracle. In
   `bag_compare`, a JSON array with one `family` and `action` pair per
   case selects whole domains. Pair [65535,65535] selects the first contact
   in table order. Use `route` instead for fixed sequences. Adding `subset`
   limits only the validation example to two rows per position. Its independent
   small truth table checks all five objectives, changes and counts. An empty
   array tests every contact on a rotating six-position slice. Pass
   `--spirit-controls` in place of the control file to test zero-valued
   guardian activation on synthetic membership in memory.
3. Freeze the source and package the matching desktop and workers. Check the
   embedded schema via `tools/water-desktop/verify-read-contract.mjs` and run
   `node apps/tauri/verify-studio-combat.mjs OUTER_EXE COPY DIRECTORY LEVEL CONTROLS --all`
   for each copy. Compare all physical positions, attacking hand, split channels,
   alternative scores, tier omissions and proof counts. Verify original hashes.
   This does not establish in-game parity for any specific enemy.
