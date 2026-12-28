# The second weapon pass and a missing 82 attack · PC 3.01.01

[Combat reference](combat-research.md) · [Earlier set analysis](equipment-group-and-set-pipeline.md) · [Evidence](combat-evidence.json)

A scroll that grants **82 attack and 45 defense** can finish the equipment calculation contributing **zero attack to the selected weapon and all 45 defense**. It still supplies an effect group. The determining event here is the second weapon calculation after a cross-style set reward. This provides a way to tell a change of scaling from a lost flat bonus.

## One controlled swap

Use stat order from [weapon scaling](weapon-attributes-and-allocation.md), points 100/25/50/200/130/25/82. Equip `9F24` in slot 0 of side 0 and 蜥蜴丸 (`39D9`) in slot 0 of active side 1, held selector 1. Place the first four or five armor pieces of 太平先驱 (`725A`) on side 0. Use level 200, rank 5, +30, no familiarity. On the active side test slot 15 empty versus `E604` at 180, rank 4, +0 with one `F9DD` line, raw 11. No soul cores or extra combat passives in this control.

| Opposite pieces | Active scroll | Weapon passes | Record 0 pair | Defense | Relevant group after assembly |
| ---: | --- | ---: | --- | ---: | --- |
| 4 | Empty | 1 | 2,670 / 2,670 | 0 | None |
| 4 | Present | 1 | 2,752 / 2,752 | 45 | `E16D` 11 |
| 5 | Empty | 2 | 2,613 / 2,613 | 0 | `CB4B` 120 |
| 5 | Present | 2 | 2,613 / 2,613 | 45 | `E16D` 11 and `CB4B` 120 |

The 139-point drop with the scroll splits into **57** from borrowing mask `2A` and **82** from overwriting the earlier addition. Two subtractions isolate them, 2,670 − 2,613 and 2,752 − 2,670. An empty slot 13 retains its addition in record 4 when the recalculation skips the slot. Filling it removes that exception. The sixth record and the other empty baseline records are rewritten too. A later [Yang core](soul-core-contributions.md) addition survives both passes. In 24 combinations of number of pieces, scroll, Yang count and six plain Yin samples, two Yang samples (`3DA6`, `9443`) add 529 attack and 523 defense. The last row ends at 3,142 and 568 with the pair.

These are controlled records. Actual gear eligibility, a particular save's extra bonuses and the rendered panel remain separate questions. The pair uses adjacent +24 and +28 fields. The contact getter uses +24 and +2C.

## Where the order comes from

`317030` builds the stat object. In `317614..31769C` it calls `315F90`, `314F80` for weapons, `316354` for armor/accessories, `A40FA0` for scrolls and `317D08` for set rewards. A nonzero byte at STAT+7D1 requests another `314F80` and is cleared. Later work includes `A57758`, `3143EC` for spirits and `31604C` for cores. The second pass does not repeat `A40FA0`. Compare the [guardian effect of the same set on the active side](guardian-spirit-contributions.md).

The 384 cases vary active side, set side, three through five pieces, requirement reduction, plus tier, scroll, occupied extra slots and held selector. Exactly 48 cases request the second pass, all with side 1 active, side 0 holding this particular set and five effective pieces. Four plus the reduction qualifies. The plus tier is optional. Each case ran the assembly slice **and** the original `317030` to return with nine checkpoints. The endpoint agrees on all six pairs, the groups and four armor totals after including the late defense effect below.

## What the scroll contributes

The current side reads five category-18 parameter records. At `A40FA0`, the growth lookup ignores familiarity for the two coordinates. In 1,350 controls across levels, upgrade, rank, flags and familiarity, attack uses columns +3E and +40 of table 1359 and defense +42 and +44. Apply item +D4 (nonnegative) and +F8 respectively as thousandths to the summed coordinate contributions, truncate and add item +10 or +50. Clamp each result to at least 1. The attack addition reaches both cells of all six pairs. Defense is added once. These tests include deliberately extreme inputs.

The **opposite** scroll supplies no such flat numbers here. It can still give a group to the active side. Exhausting 3,996 nonzero aliases found **28 aliases for 14 distinct groups** among 19 literal comparisons. Five compared keys had no matching alias in this catalog. The full set of accepted aliases and their destinations is in [the evidence](combat-evidence.json). A second grid covers all seven lines, side, zero or full mask and the STAT+7D0 switch, with a negative control, 1,624 cases.

- A foreign `F9DD` 19 and local `F9DD` 11 combine to `E16D` 30. A foreign `D280` 19 (`AFD5`) leaves only local 11.
- With +7D0 set the corresponding results are 19 and no group. The active flat numbers stay at 82 and 45. A zero line mask in that foreign scan does not suppress the accepted line. This says nothing about how to roll that line legally.

## Armor and late defense writes

`316354` consumes slots 4–12. The 1,078 armor/accessory rows in 120 batches and 216 mixed configurations match independent slot totals. Read individual defenses at STAT+1F4 in four-byte steps. The total, auxiliary, weight and physical reduction inputs are +1C8, +218, +7B8 and +21C. Six values from +13A, +13C, +140, +13E, +142, +144 and six more from +146, +148, +14C, +14A, +14E, +150 feed STAT+77C..790 and +4DC..57C with the latter spaced by 32. Preserve the swapped middle pair and signed widths. For category key `2D32` the two sets of six scale with different level columns before truncation. See also [item values and requirements](item-combat-values.md).

A scan limited to the effect bank and an actor window misses writes to STAT itself. In 160 cases 防御反映（心） `B00A` at grade 6 added 28 to +1C8 after the earlier armor total. The write was observed at `1BE426A`. Across seven attributes, 16 values and 15 grades, all 1,680 direct calls to `6FDB28` matched truncation of the current `230E140` matrix lookup on the corresponding +34 attribute copy.

| Attribute index | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Group | DCBD | B00A | 39B8 | 24EE | E5B9 | 09B1 | 8997 |
| Curve | 6498 | 8D7E | 14FD | 3B50 | 52F6 | 13D0 | 5BE3 |

**Scope.** The 408 full calls here use a synthetic normal owner, level field 400, neutral ratios, zero prototype resistances, no stage status, no auxiliary wardrobe and a spirit ID 1 control. Empty optional manager tables at +200 and +158 avoid external dependencies. Table 420 at +10 is a fixture binding without independent provenance. This test does not establish stage scaling, other owners, availability or live menu behavior. Reproduce with `equipment.py` and `stat_builder.py`. Inspect `equipment.json`, `stat-builder.json` and their native receipts in the local research packet.
