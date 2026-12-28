# How much of the prior optimizer can be carried forward?

PC 3.01.01, build 27649325 · [Reference](combat-research.md) · [Evidence](combat-evidence.json) · [Action catalog](action-catalog-and-collisions.md) · [Water Sword](water-sword.md)

## The baseline has three denominators

The expanded PC 2.02 package had 11,885 catalog entries. Only 52 were marked ready. Those entries linked to 153 distinct scenario IDs, of which 144 had an installed bundle. Nine missing IDs are listed under `historical_scenarios.controls.absent_ids`. A ready flag cannot certify that an individual request will run. The prior library is useful as a regression suite. It does not define the full DLC2 objective set.

| Layer | Count | Check |
| --- | ---: | --- |
| Installed scene descriptors | 144 | Verify the catalog, index, directory names, contract digest sequence and each referenced event-plan and bundle hash and length |
| Fixed sequences | 117 | 93 singles, 6 pairs, 6 triples, 12 four-row scenes. These contain 171 template occurrences |
| Sustained plans | 27 | 16 samurai Water Sword settings, 11 plans in eight other modes |
| All template occurrences | 591 | 575 prepared-actor rows, 12 owner-weapon projectile rows, 4 unimbued-owner projectile rows |
| Unique action keys | 110 | Match the old parameter digest within the resource, then require an unambiguous current action |
| Unique selected hits | 171 | Compare all 192 bytes at the bound hit position and rerun the target-type check |
| Explicit settlement checks | 100 | Both physical and elemental motion agree with the stored coefficients |

All 591 selected attack payloads match. That says very little about when they should be scored. There are 73 occurrences with changed action parameters and 575 with changed reference payloads. In 12 occurrences the full hit list changed outside the selected row. Counts overlap. The matching base debit, trigger and duration do not establish a matching final contact count.

## Version-sensitive records

The resource suffix is hexadecimal. The action ID and unsigned before/after words are decimal. The word offsets are hexadecimal. A comparison of two adjacent bytes does not prove they form one semantic field.

| Resource suffix and action | Changed word(s) |
| --- | --- |
| 0FD · 25047 | `40` 231→209, `46` 202→207 |
| 131 · 25294, 25276, 25558 | `EE` 65535→46, 100, 100 respectively |
| 19F · 25338 | `EE` 65535→45 |
| 0C5 · 25599, 25600 | `EE` 65535→70 on both |
| 184 · 25281 | `DC` 58867→23226 |
| 00D · 25102, 25040 | `40` 255→256 on both |

The ordinary end-of-action override tested for Water Sword reads `+EC`. Inferring a new forced duration from the neighboring `+EE` word would be unsafe. For each new action, preserve ordered references, alternate targets, unselected hits, the relevant trigger times and who owns each projectile. The generated local `scenario-index.json` is bound by size and SHA-256 from `scenario-summary.json`. Templates omit old memory addresses. The mapping is reviewable without treating an old object handle as current.

## What constitutes an optimizer test?

1. Bind a version, inventory, two physical pages, active hand, style, attributes and loadout constraints. Reject duplicate ownership before scoring. Preserve the occupied Yin identities when only the two Yang slots vary.
2. Rebuild each candidate, including unlocked effects, health, Ki, defense, agility and actual enabled sources. An identical effect name or an inactive item is insufficient.
3. Declare the target, initial conditions and objective. A quick attack, a fixed skill, a held attack to exhaustion and a peak setup have different input requirements. Keep diagnostic, held and theoretical-peak scenarios separate from the prior automatic Overall selector.
4. Validate packet ownership, contact order, active sources, costs and terminal state. Track setup events separately. A candidate whose objective cannot be evaluated is unavailable for that comparison. Filling its missing hit with zero can invert a ranking.
5. In the legacy single-objective path, accumulate hit scores in float32 order and enforce feasibility separately. In the comparison path the historical 1, 2 or 3 positive weights were 100, 60/40 or 45/35/20. Sum weighted raw scenario scores in float64. The comparison stage reranked a union of up to 128 candidates per positive-weight scene. Equal scores share a rank. The union may miss a compromise that is globally best. A proof of optimality needs an exhaustive finite space or an independent bound.

The selection and ordering rules describe historical product behavior, from `loadout-scene-selection.ts`, `damage.rs`, `sustained.rs`, `search.rs` and `loadout_comparison.rs`. They are separate from the game mechanics in the evidence. No production scorer, UI, support declaration or search policy changes here.
