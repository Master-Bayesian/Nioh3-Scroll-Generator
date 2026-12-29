# Studio 0.8.33 · combat comparisons on an owned inventory

Local read-only extension of the independently repaired optimizer at ae43834c.
Use the PC 3.01.01 [porting contract](../knowledge/versions/pc-v3.01.01/optimizer-port.md).
Preserve the original modifier search as a separate objective. Objective identity
includes style, family, action, row or phase, initial state and scoring scope.
Changing a weapon is a scenario choice. In a simulated baseline replace only the
held position (use an empty hand first), retaining even empty positions elsewhere.
Compare like-for-like prefix damage and the full paid route independently. Show
hit count, attack, maximum HP and defenses where reconstructed. Keep physical
records separate even when names coincide. All changes are advice only.

## State and transition

| Current state | Event | Guard | Next state | Outcome |
| --- | --- | --- | --- | --- |
| Closed | Open | Stable selected active save | Reading | Use existing snapshot-bound detail request |
| Reading | Valid menu, no weapons | Current owner | Unavailable | Do not construct a synthetic baseline |
| Reading | Valid menu and weapon | Current owner | Searching | Automatic first query using the current snapshot |
| Reading | Invalid menu or worker failure | Current owner | Failed | Typed diagnosis, no scores |
| Searching | Result | Snapshot, objective, membership, channel sums, limits and winners validated | Ready | Result for this query only |
| Searching | Invalid result or failure | Current owner | Rejected | Retain query and menu, allow correction or retry |
| Ready, Editing, Rejected | Edit | Current owner | Editing | Discard all visible scores |
| Editing, Rejected | Run | Current owner | Searching | Serialize typed query, disable edits |
| Ready | Change goal or compare alternatives | Returned goal and index | Ready | Present another verified recipe without a new search |
| Any | Close or change snapshot | Always | Closed | Drop all calculated data and ignore late completion |
| Any | Other | No guard enabled | Same | No state change or write |

The offline reference follows Read → Validate → Build both pages → Bind action →
Score ordered contacts → Verify cost, attribution and sums → Compare. A failed
prerequisite rejects that observation. A preview never commits a replacement.
No new game session, updater, mutable settings or live operation.

## Single source of truth

| Field and mode | Legal range | Engine-safe modded range | Storage ceiling | Source | Error | Consumers |
| --- | --- | --- | --- | --- | --- | --- |
| Save and physical pool | PC 3.1.1.0 revision 03010001, unique eligible identities | No change to edit modes | 8,192 rows and 30 slots | Existing snapshot and PC3 resources | LOADOUT_UNSUPPORTED | Projection and comparison |
| Weapon | Family 0..15 and matching style, slot and token | No inferred conversions | Two melee hands per page | equipment_rules and PC3 item table | Unavailable | Baseline, eligibility and ranking |
| Core | Only Yang 22 and 23 may vary, no aliases | None | Six ordered Yin positions 24..29 immutable | Original identity and role | Invalid selection | Both styles |
| Character | Seven allocated attributes, verified stage, skills, spirits, title ranks | No editing | Read-only active snapshot | Existing save projection and profile study | Unsupported input | Offline reference |
| Damage | Nonnegative integer HP, sum of settled physical and elemental channels, ordered | None | Checked arithmetic, bounded contact vector | PC3 contact research | Incomplete trace | Baseline, primary and prefix scores |
| Search | Never score a missing result as zero | None | Exhaustion explicit per eligible set | Evaluated candidate identity | Incomplete coverage | Comparison and ties |

## Evidence and unknowns

| Version | Field or range | Reference | Meaning | Unknown outcome |
| --- | --- | --- | --- | --- |
| 3.1.1.0 | Active positions, 232 byte item, 7 attributes, ordered cores, guardians and configured skills | [Snapshot](../knowledge/versions/pc-v3.01.01/snapshot-fields.md), existing owned reader | Physical equipment on the two pages | Reject unbound or duplicate identity |
| 3.1.1.0 | Item +06, +0A, +14, +18, +30..33, seven existing slots | [Combat values](../knowledge/versions/pc-v3.01.01/item-combat-values.md), [attributes](../knowledge/versions/pc-v3.01.01/weapon-attributes-and-allocation.md) | Weapon inputs and level curves | Decline unsupported coordinate |
| 3.1.1.0 | Archive 282 +58, +B0, 1178 +18..34, 455 +1A | weapon_pass.py, attributes.py and existing item eligibility | Weapon family, school, weights | Reject unmapped weapon |
| 3.1.1.0 | 351 +18, +1C, +AC, +B9 and 1094 | [Passive skills](../knowledge/versions/pc-v3.01.01/passive-skills-and-mystic-dyad.md) | Learned enabled ordinary sources by style | No automatic Mystic Art or peak claim |
| 3.1.1.0 | Action +0C, +DC, local hit ordinal, 192 byte row +10/+12, target branch | [Collision catalog](../knowledge/versions/pc-v3.01.01/action-catalog-and-collisions.md), [action inputs](../knowledge/versions/pc-v3.01.01/attack-inputs-and-style.md) | Keep reference order and target variants | Never add mutually exclusive rows |
| 3.1.1.0 | Packet +8, +190 and receiver +1C8 | [Attack correction](../knowledge/versions/pc-v3.01.01/attack-defense-and-motion.md), [contact](../knowledge/versions/pc-v3.01.01/full-contact-and-survival.md) | Ordered binary32 stages, settled integer channels | Refuse unavailable scope or channel |
| 3.1.1.0 | Energy +14/+18, charge and phase | [Held routes](../knowledge/versions/pc-v3.01.01/held-contacts.md), [Water Sword](../knowledge/versions/pc-v3.01.01/water-sword.md) | Start at full Ki, no recovery, all selected contacts land | Do not infer duration or DPS |

## Player experience

| Scenario | Intended outcome | Integrated result | Locale and evidence |
| --- | --- | --- | --- |
| Local change, no community PR | Existing Loadouts entry, automatic save, choose a weapon and move, keep old search | Review scope and current or simulated baseline before equipping anything | Chinese first, test real outer EXE and an unmatched snapshot |

Acceptance requires native controls, independent sum and ordering checks, valid
equipment witnesses, action and family coverage counts, current-version packaged
read and save-switch checks, a hash comparison before and after, and explicit
limitations. Keep private materials, binaries and saves outside the repository.

## Numeric stages (PC 3.1.1.0 only)

The equipment input and contact calculator are native Rust. The reference laboratory is a separate development tool. No capture, save, research machine path or interpreter is an input to the distributable executable.

| Stage | Admission | Operation | Refusal |
| --- | --- | --- | --- |
| Catalog | Same verified game and parameter identity as the snapshot | Read installed tables and preserve keyed lookups | Suppress the unavailable calculation, keep ordinary detail available |
| Item | Supported rarity, role and growth coordinates | Level clamp, familiarity, rarity, reinforcement, requirements, mask, top-three weights and diminishing returns | A missing table or arithmetic out of range never produces a zero estimate |
| Loadout | Held weapon and matching style, current opposite page, Yang choices, fixed Yin | Rebuild additive sources and gated contributions for this exact set | Do not use a different weapon as its baseline |
| Contact | Bound family, action, local row, motion, attack and defense | Interpolate at attack, apply the signed contracting defense correction, then the ordered multiplier pools | No inferred hits for mutually exclusive rows |
| Channels | Independent physical and elemental values, explicit minimum flags | Truncate each positive component separately, using the channel minimum when allowed, then sum the integers | Unknown or non-finite inputs are unavailable |
| Comparison | Same inputs other than eligible equipment, same objective | Keep separate per-contact, fixed-template and Ki-paid outcomes | A missing contact is never replaced with another motion or a zero-padded prefix |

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
| Family and attack | Family 0 to 15, one local action and contact, Water Sword or an authored sequence | Validate archive, family, contact ownership and route acquisition. A hypothetical single contact can be marked unavailable in the live skill layout | LOADOUT_OPT_ACTION or unavailable |
| Prior distinct arts | Integer 0 to 9, 0 only on neutral sequences | Count previous distinct, different arts still in effect. Start at zero by default. Grant no stacks to an unqualified build | Reject invalid count |
| Slots | Active style, two Yang, immutable other style and six Yin | Resolve physical bag rows. Pin a selected weapon, preserve already occupied equipment or Yang on request. A new reinforcement limit does not remove the baseline | Reject illegal references and unbound active rows |
| Set and Grace | Independent per page including the active scroll | Count unique named members and qualifying upgraded members. The reduction is a presence flag per page, never a sum. Drop one reward at a time and rebuild its entire plan to show conditional impact | No invented contribution when a recomputation fails |
| Coverage | Exact, partial or bounded | Exact requires all feasible plans scored. Partial retains unscorable counts, bounded has no proof of global optimality | Never turn an unknown or a short route into an estimated complete route |

For the reduction, use the installed PC 3.01.01 effect mapping for alias
0x53D4 and group 0x38BA and the page-local rule in the set projection.
The qualifying seven-piece source 0xE2CD is conditional on versatility,
not a flat increase at zero stacks. The first contact is settled before
its own trigger. The fixed scenario assumes full HP and Ki, no outside
boosts, no recovery, no prior guard or evasive reactions and no target
ailments. Timed buff uptime and damage per second are outside the scope.
A mixed set can win. Do not assign a score to an item merely for completing a tier.

Each goal retains a highest scorer, a minimum-change option reaching 99%
of that value, a fixed-equipment option, a fixed-Yang option and a plan
retaining every active set reward on the baseline page. The last option
requires the same set, threshold and grade even when an item or the
requirement reduction changes. Reward magnitudes are recalculated at the
actual levels. A separate counterfactual removes the single requirement
credit on this page and rebuilds both eligibility and level-based values.
Neither it nor the single-reward deltas are summed. One-contact
goals compare that contact. The Samurai Water Sword goals compare the first six contacts, the
same prefix length as the baseline (requires reaching it), and total damage
through the finishing phase. Retain hit counts when comparing totals.

The native CPU solver exhausts small domains (at most 80,000), then uses
a budget of up to 420,000 scored plans for large domains. It constructs
set-count proposals including pairs, discounts and upgraded thresholds,
checks alternatives in each slot and refines promising complete plans by
exchanges. It scores the actual assembled loadout for every retained candidate.
The proposal ordering and any completed set are never a substitute for that
score. The bounded search has no global optimality certificate.

## Lifecycle checks

`tools/water-desktop/CombatCompare.tla` abstracts one mounted owner.
Read maps to validation of the menu and selection of the initial query.
Edit and Run correspond to the reducer and the disabled form. Finish
requires the validator in combat-model.ts. Close is the unmount of the
snapshot-keyed dialog. A late promise sees a disposed owner. NoStale
protects that binding, NoUnsupported covers absent or invalid input,
NoUnverified excludes invalid previews, NoOverclaim protects coverage
and FrozenSlots protects immutable references. SameObjective separates two distinct held routes, a fixed sequence,
a single contact and the original Water Sword. DistinctIncoming applies
only to changed Yang choices with the filter enabled. A reply with the
wrong objective or a conflicting incoming type cannot enter Ready. The
model does not verify numeric formulas. Run `tools/water-desktop/check-combat.ps1` with a local
Java runtime and TLC archive to exercise the good model and the deliberate
late, skip, overclaim, yin, route and repeat faults. Use the packaged acceptance script
with a disposable copy for actual UI and worker coverage.

## Acceptance and reproduction

| Existing workflow | Trial behavior | Status |
| --- | --- | --- |
| Select a save and the active character in Studio | Reuse the existing automatic profile and installation selection | Preserved |
| Compare modifiers and switch among equivalent candidates | Use the legacy modifier button and return to damage comparison | Preserved |
| First optimizer view | Compare settled damage and show activation sources before the modifier view | Changed for this local Chinese test |
| Edit, save, publish or apply a build | No new write, update, automatic upload or live operation | Preserved |
| Unsupported timings, projectile releases and enemy response | Do not infer them from a contact label | Deferred |

1. Use a private fixture with a PC 3.1.1.0 snapshot and its editor-bound
   inventory projection. Compile the `bag_compare` example in the normal
   external project build root. Its positional arguments are the installed
   game executable, private projection, JSON array of cases and a new JSON
   file. The first case must be `{"family":2}` for the following two
   retained controls. The harness accepts an optional reinforcement cap,
   pinned weapon, distinct previous art count and alignment controls.
2. Independently verify the physical rows, paid route and each ordered
   physical and elemental channel, using the research controls for the same
   build. A private input or raw witness must never be included in a package.
3. Run `node apps/tauri/verify-studio-combat.mjs EXE COPY NEW_DIRECTORY PROFILE WITNESS --all`.
   PROFILE is 537 or 639. WITNESS is the private result from step one.
   Use isolated output paths on the external build volume. This check
   creates both slots, strips the development environment, loads the
   outer executable, observes its normal worker replies, verifies the
   selected placements and totals, and compares both slot hashes.
4. Re-run the older modifier checks through the legacy control. A zero
   test failure count is bounded evidence. The production tag, update feed
   and public release are unchanged. The PC 2.02 retained scoreboard
   requires separate historical artifacts and cannot attest to this formula.

## Additional routes and the incoming core constraint

The optional `different_cores` request flag defaults to false for earlier
callers. When enabled it excludes a replacement Yang row if another seat
in the proposed eight has the same item type. It neither edits the six
occupied Yin positions nor suppresses an existing reference. The original
Yang pair remains eligible even when its two types already coincide.
The ordered domain volume removes duplicate types by histogram, restoring
the unchanged reference only when the histogram removed it. Empty positions
do not occupy a type. The physical identity rule always applies.

| Feature or transition | Guard and range | Source | Outcome on failure |
| --- | --- | --- | --- |
| Menu route | A family in 0..15, primary action number in 0..65535, one occurrence per referenced phase | PC 3.01.01 local bank, the 16 audited entries in series.rs | No synthetic fallback |
| Search with attack kind series | Enabled route in the selected family, prior zero, start number from the menu | Current binding and equipped skill projection | LOADOUT_OPT_ACTION |
| Ordered contacts | One to 2,048 per result, no inferred branch union | [Neutral controls](../knowledge/versions/pc-v3.01.01/held-contacts.md) | Reject a missing template, invalid count or mismatching sum |
| Cost and transition | Signed trigger, duration and cost at bytes 18, 20 and 22. At most 2,048 visits and 20,000 debit ticks | [Ki controls](../knowledge/versions/pc-v3.01.01/skill-ki-cost.md), sustain_runs.py | Stop an unsupported charge or nondecreasing debit without scoring it |
| Series result | Echo the start and family. Each paid phase has 0..4 contacts, 1..20,000 ticks and 0..2 carried ticks | Native trial, ordered split and phases | Reject inconsistent lengths, totals, route or carry |
| Incoming core filter | Boolean, default false. New Yang rows in slots 22..23 cannot match any other occupied type in 22..29 | Verified physical row, immutable Yin | Reject a duplicate on receipt. No assertion of general drop legality |

The clock, entry order, accepted commands and all landed hits are declared
inputs to a neutral control. Reaper, Ninja Water Sword and its Water variant,
Moushin, Gouatsu, both Mad Spinner branches, both Ranretsu branches, Uzushio
and Soryu pay through the end of their bound schedule. A scheduled end may
precede exhaustion. The goals are the reference hit count and complete route
damage. Five fixed templates compare the sum of two to four contacts without
a fabricated Ki cost. They use the opening channel with the full template
length. The five are Katana Crescent Moon, dual swords mid quick, Wild Wolves
II, Rising Frenzy and Spiral Thrust. Local projectile paths stay separate.

The native cost sequence latches before carried ticks from the previous
phase. Debit the current rate one binary32 operation at a time. A continuous
rate remains active for the supplied tick count. A finite debit uses any
remaining fraction on its last tick. A required finisher can enter with a
negative balance. Neither an animation index nor a translated name grants
new status events. These extra routes start and stay at zero Versatility
stacks. Only the earlier Samurai Water Sword path models the checked
mid-sequence acquisition events. A neutral ranking cannot predict the
ordering under guard, movement, temporary elements, peak buffs or PvP.

### Reproduction

- Compile `series_controls` alongside `bag_compare`. Its four arguments are
  the game executable, private inventory projection, JSON lines of controls
  and a fresh difference report. Each control contains f, name, refs, hand,
  start, hits and phases. A phase is [offset, ticks, before bits, latched
  bits, ending bits, contact count, carry, positive tick magnitude bits].
  All bit columns store the unsigned bit pattern of a binary32 value.
- Rebuild the full 16-route input with an array of objects containing
  family and route. The latter is the primary action number in ROUTES. Run
  the independent ordered score and editor review on each distinct proposed
  placement. Keep the private controls outside the distribution.
- Add `--series ADDITIONAL_WITNESS` after `--all` in the outer EXE check.
  The additional witness is the resulting bag_compare file. Select the
  feature through the real controls. Compare all five alternatives per
  goal, including physical positions, channels, phase payments and totals.
  Check the exact type-filtered Yang domain on the 537 copy.
