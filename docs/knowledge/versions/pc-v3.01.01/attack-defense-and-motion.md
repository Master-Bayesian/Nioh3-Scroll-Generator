# Attack, defense and motion · PC 3.01.01

[Combat reference](combat-research.md) · [Action rows](action-catalog-and-collisions.md) · [Direction and ownership](direction-and-attack-ownership.md) · [First hit packet](martial-arts-and-hit-channels.md) · [Evidence index](combat-evidence.json)

## What does 100 more attack buy?

It depends on the action **and** the gap to the target's defense. The ordinary branch uses attack both to interpolate the multiplier and to compare against defense. At attack 2,632 and defense 2,636, an ordinary physical motion of 26 yields 130 before the lookup. The factor at 2,632 is 4.432, giving 576.160034. The gap subtracts 4, leaving **572.160034** before later stages. The result can still change substantially through status, equipment, receiver and per-packet terms.

These three operations do not commute. Holding the value **after** the lookup fixed at 500 isolates the correction. The two sides are asymmetric.

| Absolute gap | Attack higher | Defense higher |
| ---: | ---: | ---: |
| 20 | 520.000 | 480.000 |
| 120 | 599.800 | 422.165 |
| 300 | 672.880 | 373.108 |
| 999 | 790.320 | 297.380 |
| 12,000 | 1,061.372 | 126.551 |

These are controlled arithmetic examples. Do not read the table as a character's gain for adding that amount of attack. In a loadout comparison the base also changes.

### A current action, with the old rows as controls

For **鬼神陀螺 / Deadly Spiral** in resource `0x600000158`, action 25296, feed the old and current rows to the **same current code**. Fix the ordinary branch, attack 2,632, defense 2,636 and neutral initial factors. The physical output here is the float just before `0x69BEE8`.

| Direct reference in file order | PC 2.02 motion | Current motion | Old row under current code | Current row under current code |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 11 | 16 | 239.76 | 350.56 |
| 1 | 12 | 18 | 261.92 | 394.88 |
| 2 | 13 | 20 | 284.08 | 439.20 |
| 3 | 14 | 22 | 306.24 | 483.52 |
| 4 | 100 | 100 | 2,212.00 | 2,212.00 |

Two rows lack a normal start marker. No five-hit total follows from this table. It isolates the **row change**. The older installed build's full damage path was not executed. See the [action comparison](action-catalog-and-collisions.md) for resource identity and scheduling.

## Where the physical input comes from

At `0x69ABAA`, the ordinary type-0 source takes unsigned attack from packet `+8`. If packet `+0x289` is set and the local exclusion flag is clear, the tested non-unit actor factor at `+0x2DD0` affects that attack. The other source class at `0x69ABD0` has its own path. Defense comes from the receiving stat block `+0x1C8`, using the selected state at actor `+0x2D90` or the embedded state at `+0x25A8`.

* For neutral opposing adjustment, defense modifier `u = actor[+0x2DD4]`. If `actor[+0x2DD8] > 1`, the code first subtracts that entire second field from `u`. This is an operand rule. Valid gameplay ranges for unusual combinations are unresolved.
* When `u = 1` retain the stat. Otherwise compute `(u − 1) × defense`, add 30 from `0x62D5` if `u > 1`, cap **the change** at 400 from `0x2B7C`, and add it back. For defense 2,636, factors 0.75, 1.00, 1.05 and 1.40 under neutral adjustment yield 1,977, 2,636, 2,797.8 and 3,036. A cap on the entire defense stat would give a very different result.
* With packet `+0x298` active and a source state present, attack also gets the source stat `+0x1B8` scaled by option `0x0347`. The curve input then switches to unsigned packet `+0x168` with key `0xD6A4`. The adjusted attack and defense still enter the signed correction.

### Motion, secondary rate and Ki

The 192-byte damage row is selected through packet `+0x190`. Under neutral flags `p = s16[+0x10] × 0.01` and `e = s16[+0x12] × 0.01`. Ordinary initial values are `p × 500` and `e × 500`. Packet `+0x13C` bits 24 and 28 can redirect the second input. An initial secondary rate does not establish an active element.

* If packet `+0x287` is set and signed row `+0x56` is **nonnegative**, `0x69AEA2` tests its sign and uses `p × 500` as the shared initial scale. It reads the motion itself from `+0x10`. At resource `0x6000000FD`, action 6395, reference 0, the two fields are 66 and 78. Turning the condition on changes 330 to 217.8, consistent with applying 0.66 twice. Reference 2 uses 115 and 76, changing 575 to 661.25. No claim that this source/target condition is a player choice follows from the counterfactual.
* Raw Ki at `0x69B6B2` comes from unsigned `+0x1E`. With `+0x287` set, a nonnegative signed `+0x5A` **supplies its own value**. The signs at `+0x56` and `+0x5A` are independent. Among 12,505 direct references 111 qualify for both, 267 for the first only and four for the second only. Of 378 with the first sign, 369 change the initial physical value in the neutral control. For the 877 global rows the corresponding counts are 47, three, zero and 49 changed.
* `0x69B002..0x69B4C1` accumulates excess over 1 additively and reductions multiplicatively before the lookup. In the test with both requisite target classifications and descriptor bit 82 enabled, motion 26 / 14 gives 130 / 70. Row bit 28 or 29 alone yields 6.5 / 3.5. Bit 30 alone gives 195 / 70. Bit 31 alone gives 18.2 / 9.8. These are effect-isolation controls. The relevant option keys are `6BD8`, `3ECD`, `3A67` and `715A` respectively. Clearing the corresponding target condition can bypass a bit.

## The two numerical readers

**1. Scale.** `0x109A530` uses the contiguous range of 12-byte rows in manager `+0x720`. `0xDCF200` finds the equal-key range. For `0x7982` the factor is 1 at 100, 4.1 at 2,300, 4.8 at 3,000, 5.9 at 4,100, 9.6 at 7,800 and 11 at 11,000. The last listed point here is **not a cap**. At 12,500 the interpolated factor is about 12.503. A missing key gives zero in the tested reader.

Archive 03 member 228 is not already in the needed key order. Rebuild the contiguous span ordered by unsigned key at `+8` and signed abscissa at `+0`. The sorted span yields 4.432 and 3.4 for `0x7982` at 2,632 and `0xD6A4` at 145 respectively. The two identical calls on the untreated archive span both give zero. The separate pointer index at `+0x18` used by other curve readers cannot fix those calls. The harness establishes the reader contract. The retail table-loading sequence was not replayed.

**2. Compress the gap.** `0x109A5F0..0x109A710` crosses three adjacent unwind records. Let `B` be the scaled value and `r = abs(attack − defense)`. Initialize correction to zero. While `r ≥ 1`, take at most the current block from the remainder and accumulate it. If `r` fits, stop. Otherwise replace `r` by `(r − block) × retention` and use the repeat block next time. Discard any sub-unit remainder at the next loop test. The caller adds the correction for the attack side and subtracts it for the defense side. The helper returns only the unsigned magnitude in the nonnegative test domain.

| Side | First block | Repeat block | Retention | Option keys, in order |
| --- | ---: | ---: | ---: | --- |
| Attack greater | 0.10 B | 0.05 B | 0.80 | `FC65 B6E6 206E` |
| Attack at most defense | 0.05 B | 0.05 B | 0.70 | `0411 1822 FF18` |

For example, at B = 500 and a 120 point advantage the first 50 leaves 70. The next remainder is 56 after retention. Taking 25 leaves 31, which becomes 24.8 and fits the next block. Correction totals 99.8. The original instructions use float32, including the option's signed integer times its float scale. The stored 5% term evaluates to about 0.049999997. Replacing the product with a rounded decimal literal can change a boundary.

## Verification

`attack_defense.py` checks 154 input positions and one missing key, 572 residual cases with both sides and loop boundaries, 4,928 three-output comparisons at the caller and 612 earlier combinations. `contacts.py full` runs the contiguous range `0x69ABAA..0x69BEE8` for **12,505 direct references plus 877 global rows**, each twice, then replays five earlier rows through the same code. The type-0 fixtures are neutral in the earlier pools and do not enable a live elemental payload. The paired flag was injected independently here. Its production is a separate check in the [packet study](direction-and-attack-ownership.md). Neither the initial scale nor the corrected scalar is the final applied loss.
