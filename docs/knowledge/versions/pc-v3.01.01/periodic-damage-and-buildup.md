# Why 31 HP can separate two very different poison ticks · PC 3.01.01

[Combat reference](combat-research.md) · [Stone comparison](stone-and-enemy-vitals.md) · [Buildup and status identity](status-sources-and-suppression.md) · [HP and Ki debits](current-hp-and-ki.md) · [Evidence](combat-evidence.json)

**Record a complete interval.** In the same difficulty and at Stone +5, the two Mezuki placements have almost identical maximum HP. One poison tick costs **585 HP** in 恐惧城塞 and **451 HP** in 宿怨的尽头. Starting at full HP leaves 310,006 and 310,109 respectively. The enemy that started with less HP now has more.

| Location and Stone | HP limit | Fire | Poison | Inferno | Fire twice | Poison once |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 恐惧城塞 · 马头鬼 off | 155,218 | 325 | 698 | 999 | 650 | 698 |
| 恐惧城塞 · 马头鬼 +5 | 310,591 | 273 | 585 | 999 | 546 | 585 |
| 恐惧城塞 · 马头鬼 +9 | 344,739 | 97 | 207 | 415 | 194 | 207 |
| 宿怨的尽头 · 马头鬼 off | 161,426 | 338 | 726 | 999 | 676 | 726 |
| 宿怨的尽头 · 马头鬼 +5 | 310,560 | 210 | 451 | 902 | 420 | 451 |
| 宿怨的尽头 · 马头鬼 +9 | 337,878 | 46 | 98 | 197 | 92 | 98 |
| 空虚的学舍 · 夜刀神 off | 290,342 | 609 | 1,306 | 999 | 1,218 | 1,306 |
| 空虚的学舍 · 夜刀神 +5 | 558,573 | 378 | 811 | 999 | 756 | 811 |
| 空虚的学舍 · 夜刀神 +9 | 607,708 | 82 | 177 | 355 | 164 | 177 |

The last two columns compare equal **90-unit** windows if the schedules line up. Fire and Inferno each have a period of 45. Poison has a period of 90. A one-tick comparison exaggerates the difference. A large single time step can fire only once, so adding two ticks assumes two separate qualifying updates. These are native update units. A conversion to wall-clock seconds would require the scheduler and time scale.

## Which number changes?

1. Select the actual actor. This test uses [the same sites and fourth-difficulty defaults](stone-and-enemy-vitals.md) as the HP comparison. The three displayed placements have 30 at template `+37E`, a 0.30 factor. Other templates can differ.
2. Read the limit at `owner+50`. For each tick, evaluate `trunc((percent × 0.01 × HP) × (template × 0.01 × Stone))`. Keep parentheses and binary32 arithmetic. The three percentages are 0.7, 1.5 and 3.0. The Stone factor for this branch uses selector **7**. It is 1 off, 0.419 in the first mission at +5 and 0.323 in the second at +5. None of these is the HP multiplier.
3. Apply the remaining status and receiver modifiers to the **integer** from step 2 and truncate again. Apply a floor of 1. The upper bounds are 9,999, 9,999 and **999** respectively, before the HP protection checks. The first site's nominal Inferno tick at +5 is 1,171. It dispatches 999. The second site's nominal 902 survives.
4. Resolve any HP protection and available health. The fixture carried each neutral one-interval debit from `355B70` through the actual virtual and `2287BBC → B0A1B4 → A97698`. At full health, all 198 current HP differences agreed with the separate dispatch experiment. See [the 10 HP controls](current-hp-and-ki.md) for cases where an amount is reduced, blocked or lethal.

The fire callback reads the bank fields `+2A4` and `+2C8`. Poison reads `+2A0` and `+2C8` plus a separate check for entries 9 or 11. The latter list is empty here. Inferno reads `+2C8`. The common form on the empty-list path is `(1 − local) × (1 − common) × object[A8] × (1 + object[A4])`, omitting the local factor for Inferno. In a +5 Fortress control with local 0.25, common 0.20, object weight 1.5 and increment 0.15, the three first-stage integers 273, 585 and 1,171 become 282, 605 and 1,615 before clipping. These are controlled fields, without a proposed item combination.

**Absolute damage can rise while efficiency falls.** In the Fortress, Poison rises from 535 at +0 to 612 at +3. That is 0.261% of the HP limit at +0 and 0.217% at +3. At +9 it costs 207, just 0.060% of the new limit. Both the numerator and the denominator matter.

## Application and timing

| Effect | Channel | Source → status | Callback | Option keys for percent, lower, upper and period |
| --- | ---: | --- | --- | --- |
| 火 · Scorched | 0 | `27B → 39` | `231BFB0` | `7869, 7BEE, F99C, A3FB` |
| 毒 · Poisoned | 3 | `75 → 3C` | `231CDA4` | `2C5E, 5460, BD4C, 969E` |
| 焦热 · Inferno | 23 | `A9 → 370` | `231C608` | `220B, 433E, CF3D, A5EC` |

- From state −1, `1888CC` sees a positive fill value. It calls `2506D0 → 251108`. The 44-byte source row at ordinal 90 supplies the target descriptor. With an explicitly supplied 900-unit threshold, a fill of **899** put a matching object into the tree with its active bit clear. At **900**, `189304` accepted the threshold and `24FC24` set the bit at `24FCCB` and supplied the duration at `24FCD7`. Inspecting the tree alone cannot tell those cases apart.
- A separate replay begins after first activation. It binds the same vtable, interval, object coefficients and active bit, with the initialized bit explicitly set. First-activation notifications are outside this replay. `355CC3..355D19` clears the pending tick flag. Without the two suppression conditions it subtracts elapsed time from a positive-period clock. If the remaining value reaches zero or below it adds **one** period back and sets bit 3. Each callback checks that bit.
- For a fresh period of 45, a step of 44 leaves 1 and does not fire. A step of 1 then fires and leaves 45. A following step of 100 fires once and leaves −10. The next step of 1 fires again and leaves 34. The corresponding 90-unit controls use 89, 1, 190 and 1. Skipped updates and a continuous sequence of smaller steps can have different immediate outcomes.

## Resistance and buildup are separate from tick magnitude

The table-driven builder reports the six panel fields separately. `320754` takes an internal 32-byte vector, initializes a runtime record and can modify the first stat value. On the tested local branch it applies the preset and difficulty terms, then adds selector 5 divided by 100 to that value. Selector 6 affects the separate record at `+28`. Additional profile flags can introduce further terms.

For 夜刀神 at 1440/105 the fire panel value stays **500**. The internal first value moves from 25 to 65 with Stone +9. The record value stays 30. The poison panel stays 600 while its first value moves from 30 to 70. At 820/16 the corresponding fire values are 300 and 0 → 40. The exercise covers nine channels, six placements and eleven Stone states, 594 initializations. It does not assign a hit count to status application or equate 40 units to a 40% change in real proc rate.

## Reproduction

`tick_sources.py` records the two fill conditions. `periodic.py` compares all neutral rows, the timer sequences and 96 sets of modifier controls. `tick_spend.py` consumes both receipts and checks health writes. `resistance_setup.py` isolates the internal versus panel terms. The portable tables have the same names with hyphens, and the native range receipts use the `-native` suffix. The second location also has matching record 1186/219. The dummy site in the full matrix is a test control only.
