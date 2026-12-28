# Medicine, Kodama Merit and regional progress · PC 3.01.01

[Combat reference](combat-research.md) · [Status source rules](status-sources-and-suppression.md) · [Evidence](combat-evidence.json)

## A misleading input of 200

Both `0x27D` and `0x31C` start at raw 200 with a duration of 900. The source-specific code replaces their strengths. At the highest measured step the first creates a **1.060 outgoing** coefficient and the second creates **0.946 in both receiving fields**. These two effects can supply two eligible objects to Kuroda in the constructed owner. A damage source, a mitigation source and a count-based clan benefit are distinct contributions.

| Region progress selected by the game | Internal range | Step ceiling | Cumulative input to reach it | Outgoing at ceiling | Received at ceiling |
| --- | ---: | ---: | ---: | ---: | ---: |
| 江户, 战国 | 0–1,999 | 3 | 90 | 1.030 | 0.973 |
| 平安, 古代, 江户 重返 | 2,000–4,999 | 6 | 330 | 1.048 | 0.957 |
| 幕末, 江户 决战, 庆安地狱变, 天草大乱 | 5,000 onward in the tested domain | 9 | 800 | 1.060 | 0.946 |

The input is per reward. The example evaluates each independently at its cap. The code here does not establish the available budget, an unlock route or simultaneous affordability. The selected era depends on three progress tracks. Simply installing a DLC does not select its maximum.

## What is being invested?

The interface calls this **木灵功德 / Kodama Merit**. In the same screen builder at `0x21A1C1C`, the original instructions at `0x21A1CD0` and `0x21A1F11` reference `0x3EC2B72` and `0x3E0AD5B`. Archive 17 members 866 and 882 resolve the second key to 强化所需的木灵功德 / Kodama Merit required to enhance. Between those operands the code reads the resource at manager `+0x7C0` and calls the row, step and value readers at `0x21A1EA6`, `0x21A1EBD` and `0x21A1EE7`. The per-reward investment is distinct from the total visible currency.

## What changes at a threshold?

Archive 03 ordinal 70 contains seven records of 112 bytes. The record key at `+8` indexes the player's amount. The effect group at `+0x0C` joins to ordinal 329. Each pair consists of a raw value at `+0x20 + 8i` and a **marginal** cost at `+0x24 + 8i`. The lookup accumulates costs. Treating 180 as the total needed for step 9 would overstate the result by five steps at that amount.

| Step | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Cost from previous step | 0 | 10 | 30 | 50 | 60 | 80 | 100 | 130 | 160 | 180 |
| Total | 0 | 10 | 40 | 90 | 150 | 230 | 330 | 460 | 620 | 800 |
| Medicine drop · `0x158C` | 0 | 40 | 80 | 120 | 150 | 175 | 200 | 220 | 235 | 250 |
| Medicine recovery · `0xD049` | 0 | 25 | 50 | 75 | 90 | 105 | 120 | 130 | 140 | 150 |
| Spirit on use · `0x370F` | 0 | 3 | 6 | 8 | 10 | 11 | 12 | 13 | 14 | 15 |
| Elixir attack · `0xD60F` | 0 | 12 | 21 | 30 | 36 | 42 | 48 | 54 | 57 | 60 |
| Elixir mitigation · `0x8606` | 0 | 10 | 18 | 27 | 32 | 37 | 43 | 48 | 51 | 54 |
| Luck · `0x3B0E` | 0 | 1 | 3 | 5 | 7 | 9 | 11 | 13 | 14 | 15 |
| Equipment drop · `0x3086` | 0 | 25 | 40 | 53 | 64 | 74 | 84 | 91 | 96 | 100 |

Only the two Elixir rows above are converted to status factors in this study. The other five use raw game units. Their final consumers and their display scaling require individual checks.

## From progress to the owner

1. `0x2043B8` reads the three tracks selected by `0x262B30` and takes their maximum. `0x1E3403C` performs the boundary lookup via `0x3B1454` and `0xDD8CB0`. Ordinal 1088 contains nine 48-byte rows. The boundary is at `+4`, name at `+0x28`, region ID at `+0x2C`. Simplified Chinese and English identities were joined to archive 17 members 866 and 882.
2. `0x1DD0D24` reselects the region through the ID and reads the ceiling at `+0x1C`. `0x1E4962C` gets the per-key amount at `0x24017C8`. `0x1E49650` walks the costs returned by `0x1DCFAC8` up to that ceiling, accepting equality. `0x1E49924` obtains the selected value through `0xA79384`, including the split branch at `0x1C51426`.
3. `0x3F1378` verifies the effect group and searches for it among the seven rows. `0x1B7AB8A` supplies the corresponding value. The synthetic per-key map preserves the real lookup reader. The fixture binds one key at a time.
4. In the tested item-use slice `0x56EEF7..0x56F021`, the outgoing trigger checks `D+0x6CC` or positive `D+0x7A8`. The receiving trigger checks `D+0x6CD` or positive `D+0x7AC`. The boolean fields can come from groups `0xC990` and `0x3B28`. The numeric fields can come from `0xD60F` and `0x8606`. Both checks use the selected benefit bank.
5. The first branch passes source `0x27D` to `0x251108`, targeting `0x312` (造成伤害增加). The second passes `0x31C`, targeting `0x2D6` (承受伤害减少). The cold branches at `0x1B3E13A` and `0x1B3E141` use `0x3F1378`, then multiply by 0.001. The attack class adds this to one. The mitigation class subtracts it from one. A trigger field of 1 versus 200 did not force the strength to follow the trigger value. At a shared zero progression value, forcing the trigger created a neutral coefficient in the fixture.

## Coverage and limits

`progress_bonus.py` checks all 70 step/cost pairs, 405 track and region cases, and 1,890 group-value cases around cumulative boundaries. `medicine.py` tests 684 trigger combinations, 16 deliberately separated gate/value controls and six two-object cases. The output captures the state after the owner pass. `progress-bonuses.json`, `medicine.json` and the corresponding native receipts retain the coordinates.

The numerical contribution is supplied to the group collector explicitly after the authentic progression query. The study starts at the two trigger branches. It does not execute a medicine-use animation, the inventory check, party propagation or all conditions that reach that item branch. Durations are internal units. Final damage after other pools and mitigation remains a separate question.
