# PC 3.01.01 | Which attribute vectors can the player reach?

For a full redistribution start with the character's seven recorded minima, add one point per level above one, then limit each attribute. Keep the four extra allocations separate. A proposal that scores well can still require too many points.

## Menu limits

The stage selector is the byte at `[[4EB9D50]+8]+45`. The two lookup functions `118240C` and `1182430` and the level writer `2414460` agree on the following boundaries. The last row is a defensive observation. Do not synthesize a stage to obtain a higher budget.

| Stage input | Highest level | Highest individual attribute |
| --- | ---: | ---: |
| 0, 1 or 2 | 250 | 99 |
| 3 | 450 | 150 |
| 4 or 5 | 750 | 200 |
| Other byte | 250 | 150 |

The search needs the effective stage, current level, current values, minima and its permitted operation. If a required input is missing, keep the recorded values fixed and distinguish an unavailable redistribution from a failed search. The [weapon curve](weapon-attributes-and-allocation.md) has a data plateau independent of these menu checks.

## Where the extra starting point goes

The reset route at `240CD08` starts at level one, copies seven fives from `3F05070` to both the current and base vectors and clears the one-time marker. `23EB43C` then consults the stored spirit ID at player `+D4`. If that field is empty, the tested lookup tries `+100` and `+104` in that order, retaining the first nonzero key. The nearby weapon keys go into `+CC` and `+D0`.

When `+D8` is clear the routine marks it before lookup. A hit in spirit table 574 with bit zero of `+FC` set adds one to 武 in both vectors. A hit with that bit clear adds one to 技. Among 58 data rows, 32 choose 武 and 26 choose 技. This is a table census. It does not establish availability at character creation. Unknown key 65535 consumed the one-time attempt without a point. Supplying a known ID afterwards did not change that state.

| Stored ID | Equipped slots supplied | Retained key | Fourth and fifth minima |
| ---: | --- | ---: | --- |
| 0 | 3, 465 | 3 | 6, 5 |
| 0 | 0, 465 | 465 | 5, 6 |
| 3 | 465, 3 | 3 | 6, 5 |
| 465 | 3, 465 | 465 | 5, 6 |

A guardian optimizer must keep the original floor vector fixed as it evaluates replacements. An unknown floor is a real constraint on redistribution. Inferring it from the prospective loadout can move a point the player must retain.

## Three distinct operations

1. **Reset the draft.** `1FB61E4` copies seven words from player `+B0` into menu `+3EC`, initializes menu `+3E8` to one, clears selected expense and computes the refund. This path enters state 8. The following editing operations were exercised in their own bounded windows.
2. **Redistribute in state 9.** `1FF6900` reads the corresponding recorded minimum. `1FF6981` clamps the decrement and applies the same difference to level. `1FF9D46` limits the increment by the original level, stage and attribute cap. The full allocation has `sum(base) + level - 1` points. The 36-point start gives 612 at level 577 and 785 at 750. A preserved total from the input should agree when it represents a fully allocated character. Otherwise retain the discrepancy for review.
3. **Level up in state 2.** `1FF6B39` uses the player's current attribute as the undo floor. `1FFA008` also requires enough Amrita for the staged purchases and a cumulative expense of at most 9,999,999,999,999. From draft value 7, a redistribution decrement of 10 can stop at 5 or 6 depending on origin. An unchanged current value of 7 cannot be undone to 6 in the ordinary purchase branch.

The fee chain goes from `1DEAA98` through `1D51378`, resource `345C`, archive 03 member 1048 and manager `+98` to `1E59B4`. The table holds 1,001 eight-byte entries indexed by the current level. Row 749 charges 10,550,000,000 for the last normal increment. The sum from level 1 through level 750 is 1,108,347,262,400. Data above the menu limit does not authorize extra levels.

## Execution evidence

`point_budget.py` checks 256 selectors, 768 level writes, 756 redistribution cases and 567 purchase cells with a controlled fee schedule. `reset_points.py` checks the actual table at every index through 750, both allocation orders near each cap, 144 real-price boundary tests, 58 cached rows plus a missing key and seven cache-selection controls. The operation windows stop before UI feedback, save updates and unrelated commands. See `point-budget.json`, `reset-points.json` and [the four independent bonuses](extra-allocation.md).
