# The 999 to 1,000 step · PC 3.01.01

[Combat reference](combat-research.md) · [Where the level comes from](enemy-placement-and-levels.md) · [Stone and placement](stone-and-enemy-vitals.md) · [Evidence](combat-evidence.json)

A Jailer Oni (狱卒鬼) in 比冥海更深的地狱 starts one level below the mission. Using +1 instead of +0 raises its base attack by **390**, while the next point raises it by **3**. Its Ki stays at 1,950. This is a good place to demonstrate a level breakpoint. A 390-point change in the attack input does not specify how much HP a particular attack will cost.

| Selected increase | Level | Base HP | Base Ki | Attack input | Defense input |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 999 | 7,757 | 1,950 | 6,350 | 4,576 |
| 1 | 1,000 | 7,760 | 1,950 | 6,740 | 4,726 |
| 2 | 1,001 | 7,764 | 1,950 | 6,743 | 4,727 |
| 25 | 1,024 | 7,844 | 1,950 | 6,802 | 4,762 |
| 1,600 | 2,599 | 12,398 | 1,950 | 10,897 | 7,124 |

This case uses mission 79, resource 34 row 9, placement 9088264 and template 259 / 945986. The four starting levels are 249, 399, 619 and 999. **Keep these IDs together** if reproducing the comparison. The tests use the ordinary builder with neutral role inputs. An individual spawn's flags, Stone state, active effects and hit channels enter at later or separate steps.

## Why one point can matter

The level table `03/294` has 3,534 records of 16 words. Use the integer level directly as the zero-based row. Columns 3 and 4 make a discontinuous step at 1,000. The two Ki curves have already flattened by 950.

| Level | HP curve · 2 | Attack · 3 | Defense · 4 | Ki · 10 | Ki · 11 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 949 | 10,832 | 4,583 | 4,306 | 1,850 | 1,550 |
| 950 | 10,837 | 4,588 | 4,310 | 1,950 | 1,650 |
| 999 | 11,082 | 4,808 | 4,506 | 1,950 | 1,650 |
| 1,000 | 11,087 | 5,108 | 4,656 | 1,950 | 1,650 |
| 1,001 | 11,092 | 5,110 | 4,657 | 1,950 | 1,650 |
| 2,664 | 17,972 | 8,436 | 7,452 | 1,950 | 1,650 |

For the neutral case, multiply the column value by 0.001, then by the template's growth value, using single precision after each operation. Truncate toward zero. The builder adds the appropriate base. Floating-point rounding can change a displayed integer by one.

| Value | Growth field on `03/1155` | Base and selection |
| --- | --- | --- |
| HP | `+18` | Add `+14`. The neutral result is at least 1 |
| Ki | `+110` | Use column 10 for nonzero `+80`, otherwise column 11 |
| Attack | `+20` | Add signed `+1C`. Floor at zero |
| Defense | `+2C` | Add signed `+28`. Floor at zero |

These are distinct from the strings on a piece of equipment and from the attacker's motion coefficient. See [how attack and defense reach a hit](attack-defense-and-motion.md).

## How common is the jump?

Among the 7,848 adjustable records that use this builder, 335 start at 999, 82 at 998, one at 997 and six at 996. When the corresponding increment carries those 424 records across 1,000, the **single step** changes attack on 410 and defense on 400. Attack changes by 390 on 396 records, 300 on five, 60 on nine and zero on fourteen. Only 102 of the 424 are under missions with both localized names. The count measures records, not enemies fought per run.

All 7,848 begin in 996–1,064 on the fourth difficulty. With the maximum increment, the highest becomes 2,664. The neutral Ki lookup is constant throughout this interval in both columns. This says nothing about current Ki loss, Ki recovery speed, the effect of a Stone, or transitions to a different difficulty.

| Increase from each starting level | HP changed | Ki changed | Attack changed | Defense changed |
| ---: | ---: | ---: | ---: | ---: |
| +1 | 7,840 | 0 | 7,681 | 7,449 |
| +4 | 7,848 | 0 | 7,691 | 7,449 |
| +25 | 7,848 | 0 | 7,691 | 7,449 |
| +1,600 | 7,848 | 0 | 7,691 | 7,665 |

Zero growth explains 157 attack and 183 defense cases. A flat integer over a short interval can also result from rounding or a floor. Do not turn the in-game help's broad description into a claim that every stat rises at every step.

## Resistance is a separate lookup

At level 400 under the same neutral conditions, the six raw panel channels are as follows. The numbers are stored inputs. They are **neither damage percentages nor ailment thresholds**.

| Template | HP | Ki | Attack | Defense | Fire | Water | Lightning | Wind | Poison | Paralysis |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 夜刀神 · 63 | 142,020 | 2,480 | 2,910 | 2,235 | 500 | 900 | 0 | 300 | 600 | 500 |
| 马头鬼 · 34 | 99,414 | 2,480 | 2,910 | 2,251 | 300 | 300 | 300 | 300 | 200 | 500 |
| 狱卒鬼 · 259 | 4,970 | 1,550 | 2,910 | 2,126 | −250 | 500 | 0 | 0 | 200 | 100 |

The 12 four-byte keys starting at template `+E0` reference `03/1435`. Key 0 sets a separate base at `STAT+21C`. For the 21 vectors at `STAT+224`, use keys 1–8 for slots 0–7, key 9 for slot 9, key 10 for slot 17 and key 11 everywhere else. Each vector has eight fields. The separate panel uses the first six rows and their difficulty-specific `+78` values. Raw channel types 0, 1, 2, 22, 3 and 4 map to fire, water, lightning, wind, poison and paralysis at `STAT+4C4`. The mapping is tested independently in `ACE8F4` and `320578`.

## Verification scope

* `315C90` matched all 56,544 stored words and 64 extrapolation controls at 3,534, 3,535, 4,000 and 65,535. Those controls check the final difference rule. They do not imply playable levels.
* `315898` was exercised on 1,158 templates with four paired level and difficulty inputs. All six outputs were compared with an independent model, as were 97,272 eight-field resistance vectors. The two boss templates also received a crossed set of 80 level and difficulty controls. Five alternate templates set bit 1 at `+68`. They are excluded. Among the 8,658 resolved placements, this removes only the Revenant at 136/25.
* `level_breaks.py` covers 8,657 placements, including 809 whose levels stay fixed under the increment. It tested 17,111 distinct template, level and difficulty combinations and reused exact matches for 65,453 additional case references. The direct four-level template check and the placement sweep overlap. Do not add them as independent sample populations.
* Local outputs include `enemy-builder.json`, `enemy-rows.json`, `level-breaks.json`, `encounter-stats.json` and both native execution receipts. All arithmetic and channel identities here belong to the pinned PC version.
