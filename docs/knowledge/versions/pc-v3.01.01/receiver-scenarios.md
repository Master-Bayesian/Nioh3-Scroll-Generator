# PC 3.01.01 | Rebuilding the receiver between hits

A score depends on the initial **current** resources, the placed variant and the level rule. Reusing the first packet or refilling the target between hits changes the answer. Reusing an old benchmark's defense changes it again.

## Two reproducible calibration points

The training mission (25) has two useful rows. Use [placement and level resolution](enemy-placement-and-levels.md), [vitals](stone-and-enemy-vitals.md) and a **forced level of 565** with difficulty-four resistances for the comparison below. The unforced local context returned 1 for each. There is no evidence that entering the mission selects 565.

| Placement / descriptor | HP construction | Max Ki | Attack | Old defense | Current defense | Old current HP / Ki |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 741/4 · 601 | 12,523 × 6 | 1,350 | 3,650 | 2,636 | 2,733 | 75,138 / 219.195 |
| 741/0 · 257 | 27,638 × 3 | 1,860 | 3,650 | 2,676 | 2,773 | 82,045 / 1,317.614 |

The 45 PC 2.02 `N3FOE001` benchmark files are byte-identical. The second reference comes from the held Reaper capture. The retained role byte, HP, Ki, attack and resistance fields support the pairing. Only one of 168 resistance fields on each side differs at this level, slot 5 offset 8 (`0.7` to `0.277`). The previous benchmark lacks a complete placement identifier. Treat the association as a calibration hypothesis. A difference of 97 in these two cases gives no general defense adjustment rule.

The old packaged actor uses rebased pointers. Join its embedded stats by the retained field ranges in `training_targets.legacy`. Three comparison records match those ranges. `STAT+20h` is 1,350 in the package and zero in all three records. Keep the current pool, max pool, attack and defense distinct. The harness checks 564, 565, 566, clears the override and reapplies it. The old bytes never enter a current native function.

## When one missing HP matters

A fixed synthetic [Water Sword build](water-sword-loadouts.md) uses allocation 1, armor mask 31 and ordered Yang pair 1 from the owned inventory fixture with neutral guardians. Each contact rebuilds the source and response, applies the selected resources on a separate owner and dispatches history. Hits are assumed. No recovery occurs.

| Target | Six hits at current defense | Damage | Changing only defense to the historical value | Loss at current defense |
| --- | --- | ---: | ---: | ---: |
| 741/4 | 839, 758, 516, 516, 566, 566 | 3,761 | 3,852 | 91 |
| 741/0 | 830, 749, 511, 511, 560, 560 | 3,721 | 3,816 | 95 |

The damage difference survives the first hit. The Ki costs on the receiver side do not change with this defense perturbation. Starting one HP short changes the first two hits to **753, 758** and **745, 749**. Removing one Ki alone keeps the full-HP result. Removing both matches the HP test. Using the historical current pools with today's defense gives **839, 758** and **745, 749**. This isolates a full-health condition in this build. No universal free multiplier is implied.

After six hits the first target has 71,377 HP, 1,077.626709 Ki and zero max-Ki depletion. The other has 79,193 HP, 1,587.626709 Ki and 49.027199 max-Ki depletion. A second visit to each baseline after swapped inputs reproduces every resource delta. The signed player Ki and the target's remaining Ki live on different objects.

## Two enemies with the same four base stats

The two placements 146/50 and 34/40 report the same base HP (39,913), Ki (2,340), attack (6,740) and defense (4,771). In an independent four-spell test on the mapped profiles, the water and wind damage pairs are **681 / 68** and **68 / 681** respectively. The same spell packet setup on 688/34 and 688/35 gives fire 1,570, water zero. The zero-damage hit still carries 141.438492 Ki damage and zero buildup. Preserve the row and its separate outputs. Matching by name or by four stats would collapse distinct targets. The tests use [projectile construction](projectile-programs.md), no active shared spells and a controlled neutral caster.

## Scope of the application

- Rebuild the placement independently. Transfer the descriptor, base scalars, defense, resistances, owner group and scaling inputs into a separate receiver. Retain neutral modifiers and facing. Reject any unresolved site-effect list.
- For the ordinary surviving path, `932AF2..932B6E` selects final damage, the float32 sum of Ki and guard damage, and maximum-Ki depletion. `934114` through the call into `6F9088` debits health. `934733..9347D4` updates current Ki and the reduction of its ceiling. Require a positive surviving pool before every debit. Reuse the resulting owner on the next contact.
- These are bounded original windows. Shield, redirection, lethal overrides, revival, Ki break, new ailment activation, knockback and whether hits actually land are outside this proof. Pass a separate target profile to any scorer that assumes them. Stop when the contract is violated.
- `training-targets.json` seals the reference inputs and level ladder. `received.json` carries all 32 spell results. `settlement.json` carries the selected channels and before/after pools. Each has a separate native receipt. See [resource application](current-hp-and-ki.md) and [the catalog of historical scenarios](optimizer-scene-index.md).
