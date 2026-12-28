# What a point of weapon scaling buys · PC 3.01.01

[Combat reference](combat-research.md) · [Base values](item-combat-values.md) · [Set eligibility](equipment-group-and-set-pipeline.md) · [Evidence](combat-evidence.json)

**Decision.** Raising three scaling attributes equally can cost substantial weapon attack. On the level 200, rank 5, +30 美浓传打刀 (Mino Uchigatana, `9F24`) fixture, the two channels each reach **2,534** with 100/100/100 and **2,647** with 200/60/40. Both profiles spend 300 points on the same three attributes. This is a gain of 113 in the weapon collector. The percentage change in a particular hit needs its own defense, motion and passives.

## A reproducible comparison

Use the neutral fixture in [the item study](item-combat-values.md), mode 1, ratio 1, no familiarity or flat lines, stage 3 and four other attributes at five. A 300-point budget here **includes** the three starting values. Each chosen attribute is an integer from 5 through 200. The range is a comparison assumption. Save validity, character level, other attributes' benefits, skill requirements, and playstyle are outside this optimization.

| Three-stat budget | Sorted triples checked | Equal split | One maximum | Equal attack | Maximum attack | Tied maxima |
| ---: | ---: | --- | --- | ---: | ---: | ---: |
| 150 | 1,587 | 50/50/50 | 135/10/5 | 2,466 | 2,494 | 6 |
| 300 | 4,842 | 100/100/100 | 200/60/40 | 2,534 | 2,647 | 7 |
| 450 | 1,951 | 150/150/150 | 200/200/50 | 2,648 | 2,723 | 2 |

At budget 300, hold the largest at 200. The next-largest values giving 370 bonus are **60, 61, 62, 63, 64, 66 and 67**. The last point is the remainder. The gap at 65 is real. That combination gives `floor((648×45 + 291×20 + 201×10) / 100) = 369`. At 60 and 40, the transformed values 283 and 223 instead give 370. Ties are counted before permuting the chosen attributes. This leaves room to meet secondary needs at identical attack.

For a low-level counterexample, the same key at level 1, rank 0, +0 has a base of 43. Going from 100 each to 150 each moves its attack from 111 to 119. With a base of 2,277 the same change moves it from 2,534 to 2,648. The extra 114 raw points encounter different diminishing returns.

## How to compute a column

1. Read seven attributes in the order used by the [workshop](../../../../apps/workshop/LoadoutPanel.tsx), 体, 心, 刚, 武, 技, 智, 咒. `314F80` calls `315F24` seven times. The signed index is clamped to 1 through 999 and the value is `u16` at `+1A` of a 32-byte row. We bind archive 03 member 455 to manager `+90`. The 1,000-row shape, alignment, earlier index mapping and matched values support the assignment. Independent asset-loader tracing is still open. The column stays at 648 from 200 through 999. That plateau alone says nothing about the legal attribute cap.
2. Read the original item's class key at `+58` against member 1178, then try `+5C` against member 65 if needed. There are 23 and 7 nonzero keys. Helpers `311AD0` and `312D10` returned the original bytes for every one. The four fields from `+28` or `+1C` are three coefficients followed by a selection mask. All 638 resolved items have coefficients 45/20/10 and a three-bit mask, spanning 17 masks. The five category-1 entries `4897`, `6032`, `60A0`, `6662` and `B83F` have zero class keys and blank names here. They returned zero scaling.
3. `6B3D3C` uses a nonzero item byte at `+33` before the class mask. With the default `2A`, the Mino weapon selects 心, 武 and 智. `31341C` puts zero in the other positions, sorts and weights the three **largest transformed values**. The weights follow rank. Divide the integer sum by 100 and drop the remainder once. All 256 override bytes were exercised, including high bits and masks that no ordinary gear might roll.
4. Compute the two [per-piece bases](item-combat-values.md) separately. A ratio below 1 bypasses the seven-attribute predicate and suppresses the conditional flat line. At ratios at least 1 the predicate must pass for the line to count. Both base channels receive the same raw attribute contribution, attenuated separately by `314820`. Multiply each resulting sum by its binary32 ratio and truncate. The five inventory indices are 0, 1, 2, 3 and 13. The measured pairs start at STAT `+24` and repeat every 64 bytes. Additional contributions can follow.

| Input | 1 | 5 | 25 | 40 | 50 | 60 | 99 | 100 | 150 | 200 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Transformed | 4 | 29 | 151 | 223 | 252 | 283 | 342 | 343 | 495 | 648 |

**Diminishing returns.** Grant the raw contribution through half of the channel base. If the contribution is larger, retain the half and multiply the remaining excess by 0.8. Discard a remainder below one. Otherwise take up to 10% of the original base. If excess remains, apply 0.8 again before the next tranche. Carry fractional amounts with binary32 rounding throughout and truncate at the end. The 2,272 arithmetic controls include zero bases and large, artificial inputs.

## Borrowing the other weapon's mask

Two weapons can have the same base and different outcomes. For 100/25/50/200/130/1/82 the transformed vector is 343/151/252/648/434/4/319. On the matched fixture, the default Mino mask `2A` contributes 322, while 蜥蜴丸 (Tokagemaru, `39D9`) with `38` contributes 378. Enabling `D7BF` with a raw zero in bank 0 changes the first attack from 2,599 to 2,655. Enabling `CB4B` in bank 1 for the reverse arrangement changes 2,655 to 2,599. A transfer can lower attack.

- `6B3E10` reads bits 11 and 12 at original-row `+B0` in that order. The corresponding groups are `D7BF` and `CB4B`. `315E80` consults the active list selected by the owner's `+2C`. A missing entry returns −1. Zero is enough to pass.
- The cold path at `1BD76D2` looks up the **same slot** in the opposite family, then re-enters the local mask selector with no owner. Thus a partner override can transfer, but the procedure does not bounce back to the first weapon. The local class supplies coefficients. An empty opposite slot preserved the local result.
- The 480 isolated checks cover each direction, active and inactive list placement, a neighboring slot, missing and signed-negative controls. Another 80 complete collector checks exercise default and explicit masks. These are conditional effects. Equipping a weapon in another bank by itself does not grant either group.

A further 20,416 calls to `31341C` covered all 638 resolved weapons, both active sides, all four on/off combinations for the two groups and four partner occupancy patterns. Local mask 2 and partner masks 1 and 16 return three distinct scores. In the 327 items with only bit 11 and the 219 with only bit 12, only the matching gate worked. In the 83 with both bits, `6B3D3C` tries family 0 then 1, as in the pair at `3C97F58`. With both groups available, a present partner on side 1 wins. If that slot is empty, the lookup at `1BD76D2` continues and may use the side 0 item. The nine with neither bit keep the local mask. The borrowed lookup passes no actor, so it cannot bounce back.

## Coverage

`attributes.py` runs 1,005 signed index probes, all 643 category-1/2 rows, every override byte and both 5,040-permutation sweeps. Original vector growth, moves, sort and frees run against a two-buffer storage service. All 68,754 allocations in that run were released and boundary guards were intact. `weapon_pass.py` runs 476 complete weapon collectors, including 192 five-weapon comparisons. The empty-slot context fixes actor `+24` to one. `allocation.py` enumerates 1,274,196 unordered triples across 586 budgets and replays a maximizing split for every budget plus selected ties and controls. Its 749 collector calls include 663 grid checks, six permutations and 80 transfer cases. See `weapon-attributes.json`, `weapon-collector.json` and `allocation.json` in the local evidence bundle.
