# When an extra element matters

PC 3.01.01 · [Combat reference](combat-research.md) · [Water buildup](water-application.md) · [Enemy status](receiver-status-and-counts.md) · [Evidence](combat-evidence.json)

**A fourth distinct qualifying element can refresh the timer and raise a count-based gear bonus even when the confusion multiplier stays the same.** On the training fixture, adding a third element after 200 updates preserves the first two elements for 200 more updates than adding water again.

## What the following attack sees

Both builds face placement 741/4 at level 565. The first contact test is physical. The second records physical plus element and has a separate count-based bonus. Immediately after each single-channel threshold a probe reads the resulting state without depositing anything else. The example order is water, lightning, wind and fire.

| Primary count | Confusion object | Physical factor with water | Element factor | Owatatsumi | Ninja count build |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | None | 1.20 | 1.00 | 873 | 475 |
| 2 | `2E9` | 1.68 | 1.40 | 1,222 | 709 |
| 3 | `1D8` | 2.04 | 1.70 | 1,484 | 911 |
| 4 | `15` | 2.04 | 1.70 | 1,484 | 950 |

These are separate probes on two characters with different attacks. The factor columns cover the receiver fields only. Without water, remove its 1.2 physical factor and retest conditional gear. All 24 orders on both builds agreed at identical sets of active elements. Thirty grouped admission trials, including all simultaneous pairs, triples and quadruples, reproduced the corresponding immediate factors and damage. Different start times still change the remaining durations.

## Which state advances?

1. Each original record accepts deposits through `A581D0`. `188DC0` visits the primary entries first. For the active count a qualifying entry must have state 1 and nonzero `+5C`. Its `+5D` marks a processed entry. `+5E` indicates a recent activation. The four qualifying channel types are 0, 1, 2 and 22 in decimal. Neither poison nor paralysis contributed. Repeating a channel did not add a distinct entry.
2. The special table ordinal is **7**. The record type at `+54` is **9**. At `18905F`, a new combination needs a recent activation, at least two qualifying primaries and at least one unprocessed qualifier. `1CB68FC → 251F04 → 1CBE79C` registers the first level. The special record does not count itself.
3. `1CB6718` raises the tier at `+60`, replaces the key at `+50` and refreshes the capacity and remaining amount. While already active, `188FD7` compares the primary count with tier plus one. `1CB5088` is a separate extension path for unprocessed entries without another tier. It is not a per-hit refresh. The tail of the scan marks processed primaries and clears the recent flags.
4. For the tested targets, the status tree and active records can disagree at the last update. Check both when they feed different conditions. `ACF62C` and the branch at `1C5B8FE` restore the base key and tier when the combination retires.

## Single-step clock

Apply 100 units to each indicated channel before the initial refresh. Run one update at a time, with a 32-bit float decrease of 0.11 per update for active water and 0.2 for confusion. No source-side or target-side damage is applied to HP. An additional channel, when present, is processed immediately after update 200.

| Initial channels | Addition | First loss of the combination | Remaining primaries cleared |
| --- | --- | ---: | ---: |
| Water only | None | No combination | 911 |
| Water + lightning | None | 501 | 502 |
| Three or four at once | None | 501 | 502 |
| Water + lightning | Repeat water | 501 | 502 |
| Water + lightning | Add wind | 701 | 702 |
| Water + lightning + wind | Add fire | 701 | 702 |

For the pair, about 44.89 units of water remain at update 501. The physical probe has already fallen from 1,222 to 873. At 502 all entries have cleared and the probe gives 555. Refreshing water leaves about 66.89 units at 501, yet the same reset follows. For water alone the status disappears at 910 and its record resets at 911. Dividing a threshold by a nominal rate loses the actual boundary.

## Coated weapon controls

Use a generated Owatatsumi loadout and the same katana light attack throughout. On a switch, run the command and verify its replacement object, both selectors and the unchanged equipment block. Preserve receiver history. Give the target one or 15 time units between noncrossing strikes, followed immediately by the switch on each crossing. The timing is a controlled input. There is no assumption that a player can change elements instantly.

| Order of coating | Accepted hits | Sum of contact packets |
| --- | ---: | ---: |
| Water, lightning, wind, fire | 58 | 74,642 |
| Wind, water, lightning, fire | 58 | 69,212 |
| Fire, wind, water, lightning | 58 | 61,244 |
| Lightning, fire, wind, water | 58 | 51,742 |

Water crossed on its 13th hit. Each other element needed 15. Each crossing strike retained its previous state. In the first order the independent following probes totaled 1,096, 1,482, 1,800 and 1,800. These probes are excluded from the sums. At the longer interval, the last two orders produced 13 and eight separate periodic requests at the fire callback. They are also excluded. Scoring damage over time requires [HP settlement](periodic-damage-and-buildup.md), action time, coating uptime and a stop rule.

`confusion.py` and `channel_batch.py` supply the 48 ordered cases, seven counterexamples and 30 grouped cases. `confusion_timers.py` checks seven lifetimes one update at a time. `channel_mix.py` runs 464 accepted weapon contacts across eight rotations. These results apply to the stated receiver and commands. Recompute resistance, threshold, owner availability and phase behavior for another encounter.
