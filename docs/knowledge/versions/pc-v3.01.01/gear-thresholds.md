# Can a candidate cross a minimum grade?

[Combat reference](combat-research.md) · [Finite loadouts](finite-loadouts.md) · [Evidence](combat-evidence.json)

The game uses two separate scores and one shared unlock. The player-facing test is a minimum grade. The numeric comparison for both original classifiers is **actual code ≤ requested code**. Confusing the direction silently admits the worst gear.

| Native code | Toughness at `STAT+218` | Agility at `STAT+79C` |
| --- | --- | --- |
| 0 (AA) | ≥320 and unlocked | ≥85 and unlocked |
| 1 (A) | ≥260 after checking code 0 | ≥75 after checking code 0 |
| 2 (B) | ≥130 after checking the better codes | ≥25 after checking the better codes |
| 3 (C) | Below 130 | Positive and below 25 |
| 4 | No such output | Zero |

The agility input is the rebuilt mobility score, not armor weight or percentage of capacity. The upstream weight function can change the score when the unlock changes. Recompute before using either classifier. UI code points `2554150` and `25541A8` load toughness from the finished actor. `A76FB4` tail-calls `A76FC0` with the same field. The three settings keys are `67E1/915D/40C9`, with the first test in `1C50D1E`. The agility classifier `25773C` uses `3312/5A3B/4A39` including the branch at `1B400C6`. Both use a byte at `D+71D` in the selected effect bank. The PC 2.02 routine `9CE9CC` was a search clue. All six settings were reread through the current `617264`.

## Rebuild the candidate first

1. Reinitialize the actor and resolve the selected school, equipment gates and attributes. Eligible armor contributes via `714744` and `316586`.
2. Collect eligible groups. `4329` (Ultimate Stamina) tests the third attribute during collection. Only an admitted entry sets the shared unlock at `1BE0381`. `ECC1` adds its resolved integer through `6FDBF2`. `D+218` is a different field from `STAT+218`.
3. Finish `317030` including the selected groups at `317719`. Read the two unsigned scores, apply the original classifiers, then filter and score eligible candidates. A disabled filter accepts all ranks. A missing input should stay unknown.

In the test bag all 384 rebuilt candidates have toughness 202, agility 50 and codes 2/2. A B minimum leaves the bag unchanged. An A minimum for either leaves it empty. Six of the twenty possible pairs of enabled cutoffs admit candidates. This bag alone cannot test grade transitions.

The second experiment holds the third attribute at 50. A supplied group requirement of 50 succeeds and 51 fails. Adding 57 or 58 effective toughness moves 202 to 259 or 260. Adding 117 or 118 moves it to 319 or 320. At 320 the accepted unlock returns code 0, while disabling it returns 1, even at 452. These are deliberately supplied group values to test classification. They carry no claim about rolling a particular item.

`gear_filters.py` checks 72 such rebuilds across three armor masks. It separately exercises the two flags and both classifiers on every input 0–1,000 and two high unsigned sentinels (4,012 classifications), comparing the toughness wrapper to its target. See `gear_filters` in the evidence index and `gear-filters.json` for the finite rankings.
