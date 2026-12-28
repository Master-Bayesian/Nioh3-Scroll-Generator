# Does this attack use the weapon? · PC 3.01.01

**Cyclone Kick** (蹴闪) moved from **367 to 432** with Attack +148. With Base Attack +148 it stayed at **367**. For the first eight entries in one **Kurama's Slicer** (鞍马之妙剑) action, both changes left **538** intact. Dropping the held weapon from level 200 to 180 changed that second example to **474**. These are completed single-row comparisons under controlled conditions. No timing or combo count is assumed.

[Research index](combat-research.md) · [Catalog and identity](action-catalog-and-collisions.md) · [Builder](attack-inputs-and-style.md) · [Flat effects](weapon-effects-and-loadout-tests.md) · [Evidence](combat-evidence.json)

## Reproducible comparisons

Hold the player-like actor `+20/+24/+2C = 1/0/1`, held selector 1, slot 0 weapon 39D9, level 200/+30, shared unarmed 180/+30, four foreign pieces, six status sources and one target fixed. Use the current parameter bytes unchanged. For each reference and variation, build the selected stat input in the original packet writer, run the [four ownership fields](direction-and-attack-ownership.md) at `0x931795..0x931878` with a direct owner and both `+AB94` fields absent, execute the full front hit and unlink it. Attribute vector in stored order is `100,25,50,200,130,25,82` unless changed. The earlier front/rear sweep separately forces the rear marker. No rear geometry is implied.

| Row | Attack | Base Attack | Level | Upgrade | Unarmed | Attributes | Owner scale |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Change from reference | +148 | +148 | 180 | +0 | 1/+0 | All 5 | ×1.25 |
| Cyclone Kick, ref 367 | 432 | 367 | 367 | 367 | 30 | 367 | 682 |
| Kurama's Slicer, ref 538 | 538 | 538 | 474 | 237 | 538 | 538 | 1,127 |

- **Cyclone Kick**, key `BB03`, resource `0x6000000FD`, parameter 325, action 25050, local row 0, hit 251. Bit 39 selects record 5. Its input rises from 2,442 to 2,590 via the global third field. Raising the held weapon's local base leaves that record alone. Another resource's 25050 has a different input route.
- **Kurama's Slicer**, key `C8F0`, resource `common.7`, parameter 59, action 17168. Positions 0–7 all use the replacement input 2,542, producing 329 physical and 209 elemental HP each. At level 180 this becomes 2,442 and 292 + 182. With attributes set to five the same 538 remains while Ki changes from about 35.667 to 29. Positions 8 and 9 read 2,670, yet give zero physical and elemental output on these tests. Bit 48 is set on all ten entries. Treat the other parameters 58, 60 and 61 separately.
- **Scope.** The position is a zero-based index within the action's stored row list. Duplicate values need an actual ordered contact trace before any summation. The catalog includes alternate branches, no-HP records and actions for different actors. A row count is not an incidence rate in player combat.

## How many rows change?

The initial writer sweep processes 12,505 current direct rows, 877 current global resolutions and five earlier controls twice for a total of 26,774 full hit returns. The reference fronts return 2. Five current global rears return 0. Two further comparisons each execute **107,056 fresh writer and front-hit pairs**, eight profiles across the 13,382 current rows. The first keeps the template's four ownership flags fixed at 0/1/1/0 and exactly reproduces the initial front sweep. The second recomputes all four flags. Only the 238 replacement rows switch to 0/0/1/1. Under the reference profile that changes 228 direct and four global HP results, 144 direct Ki results and no returns. Every unflagged row matches for all eight profiles.

For Kurama's Slicer the fixed template gives 727 → 642 at levels 200 → 180. These numbers isolate an artificial route. Use **538 → 474** with the derived ownership flags. The row counts of within-profile changes below match under both methods. Global rows remain separate.

| Variant | Direct input changed | Direct HP changed | Direct Ki changed | Global HP changed |
| --- | ---: | ---: | ---: | ---: |
| Attack +148 | 12,271 | 8,649 | 0 | 676 |
| Base Attack +148 | 12,214 | 8,604 | 0 | 676 |
| Level 180 | 12,448 | 8,832 | 0 | 680 |
| Upgrade +0 | 12,448 | 8,832 | 0 | 680 |
| Shared unarmed 1/+0 | 57 | 45 | 0 | 0 |
| Attributes all 5 | 12,214 | 8,604 | 9,603 | 676 |
| Owner ratio 1.25 | 11,962 | 8,680 | 0 | 677 |

**Partition by the final input.** The 89 direct slot-5 requests include 32 replaced by bit 59. This leaves 57 unarmed rows, 234 replacements in all and 12,214 ordinary inputs. Exactly 45 of the 57 extra Attack inputs change total HP. Of the 234 replacement rows, 228 change HP with level 180. There are 242 direct bit-48 bypasses and 543 direct rows skipping owner scaling. These flags can overlap. One global row requests the additional familiarity path. Two global returns change for each of the flat increases and the owner-scale test. Preserve returns and separate channels alongside the amount.

The exception index joins by resource, parameter and action. It has 677 direct actions with one or more listed switches, 28 with multiple final inputs in this setup. It is possible to assign a useful rule to an individual **entry**, but assigning it to an entire skill label loses that distinction. For optimization, rerun the writer when levels, plus values, slots or flags change. Recalculate output independently when Ki, thresholds or survival are the objective.
