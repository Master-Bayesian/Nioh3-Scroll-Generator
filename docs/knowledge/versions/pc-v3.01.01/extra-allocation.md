# PC 3.01.01 | How much do the four extra point pools buy?

The four assignments at player `+5E80` through `+5E8C` spend a common, separately purchased total at `+5E90`. Their cost and effect are independent of the [ordinary seven attributes](allocation-budgets.md). Include the four values in the stat cache identity even when an optimizer is keeping them fixed.

## Budget and conversion

Menu state 6 uses `1FD853C` to subtract the four tentative amounts from the stored total. The branch at `1FF9EC6` clips an increase to the available amount and the per-axis limit of 1,000. `23FE53C` prices the first, second, third and fourth thousand at 3, 6, 9 and 12 billion Amrita per point respectively. Index 1,000 is the final point in the first price band. Beyond 4,000 there is no further purchase in this calculation.

`319261..319369` converts each positive assignment with a binary64 product followed by truncation. Only nonzero results reach `317F58`. A direct sweep checked both styles at each integer from zero through 1,000. Each column in the table below was also isolated during a full stat rebuild.

| Player field | Group | Contribution in the tested range | At 1,000 |
| --- | --- | --- | ---: |
| +5E80 | 0860 | floor(points / 2) to the HP input | 500 |
| +5E84 | 6A7C | floor(points / 5) to the extra attack term in each of six records | 200 |
| +5E88 | B148 | floor(points / 10) to the recovery calculation | 100 |
| +5E8C | EA06 | floor(points / 10) to Luck | 100 |

The attack term at `STAT+2C+40*i` stacks with the corresponding weapon value. A reader that stops at `STAT+24+40*i` misses it. `1BE317B` adjusts the recovery term at `STAT+7A4` with two options and a factor of 60. `A864C8` updates `STAT+7A8`. In the tested context 1,000 points raised the latter by about 1.66667. This is an internal rate. Recovery during a hold requires a separate timeline. The Luck getter `599700` combines bank `+224`, `STAT+794` and a conditional term.

## The last five points can move a total by two or by zero

Both level-750 examples use a stage input of 4, the recorded 武 minimum of 6, the same 31/1 armor and Yang branch, a fixed partner spirit, a neutral receiver, 56 accepted Water Sword contacts and no recovery. The seven inputs are in 体, 心, 刚, 武, 技, 智, 咒 order. Each vector was reconstructed through the full reset arithmetic. The extra allocations are controlled inputs.

| Attribute vector | Weapon before separate attack | No extras | 995 or 999 in attack | 1,000 in attack | All four at 1,000 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 155 / 110 / 70 / 200 / 150 / 40 / 60 | 3,365 | 45,193 | 48,197 | 48,199 | 48,199 |
| 155 / 140 / 70 / 170 / 150 / 40 / 60 | 3,340 | 44,798 | 47,827 | 47,827 | 47,827 |

The final change from 199 to 200 extra attack reached the packet in both cases. Integer contact outcomes changed only in the first vector. The first six hits stayed at 4,703 for that vector. Its two points of extra damage appeared later. The same marginal attack cannot be priced using one opener.

The two fully funded cases had 6,043 HP and the same 1,354 or 1,366 Ki as their respective controls. The HP-only, recovery-only and Luck-only cases kept their entire no-recovery hit totals. This is a statement about those endpoints. It gives no farming rate, regeneration policy, encounter duration or progression unlock.

`point-budget.json` has 40 price groups and 240 assignment cases. `extra-points.json` has the per-style sweep and the isolated 577-level arithmetic control. `endgame-points.json` holds the level-750 examples. The underlying scripts are `point_budget.py`, `extra_points.py` and `endgame_points.py`.
