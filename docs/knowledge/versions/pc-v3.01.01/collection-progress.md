# Crucible Wraiths, skill books and smithing texts · PC 3.1.1.0

**The game records all three but shows no total.** Skill Capacity compares four save tables with the lists in the installed data.

| Collection | Complete list | Save record |
| --- | --- | --- |
| Crucible Wraiths | Archive 03 member 216, 96 yokai kinds, key at `+0C` | Table `5368AEC5`, 256 rows of 84 bytes. Field `11969EEB` is the defeat flag. The next four bytes count defeats in playthroughs one to four. |
| Skill books | Archive 03 member 351, skill at `+18` and item at `+20` | Learned skills in `9BB231A2`. Acquired items in `B4801375`. |
| Smithing texts | Archive 03 member 1241, recipe at `+08` and item at `+5C` | Open recipes in `82D547D1`. |

## The wraith flag

The enemy death handler at `0x6F4A1C` tests the enemy's state through `0x6F66B4` and then calls `0xEF8630` with the kind and the playthrough. That routine raises the count and stores the flag at `0xEF89E1`, the only write site found. The Soul Core screen shows its "defeat a Crucible Wraith to strengthen" message while the flag is clear. The record is per kind, so it does not say which encounter on the map was defeated.

## What is left out

- 23 of 345 books are in no direct reward slot and no drop group. Skills they name are granted another way or never appeared in the three saves. Five more have no usable skill name.
- Acrobatics (轻业法, item 59016) and Rising Frost Moon (冬月明澄法, item 59078) are left out too. Each sits in one reward group of member 404 (rows 807 and 822), and no traced placement, mission or enemy uses it. None of the three saves holds either book. The 3.1 save has every other book, and a player's save stops at the same two. This suggests unreleased content but does not prove it: 136 other books have no traced source either, and the 3.1 save holds them. One unmodified save with either book would put both back on the list.
- 14 texts for "狱妖" weapons have no source and no recipe row in any of the three saves.

## Sources

Placement labels and coordinates give the mission or the nearest calibrated region. First-clear rewards come from the mission rows. Enemy drops join member 211 to member 1155 at `+19C` and to the drop groups in member 1347. A source is listed only when that chain is complete: 179 books and 174 texts have at least one. A listed enemy can drop the text. The rate, playthrough and other conditions are not established.

## Check on real saves

| Save revision | Wraiths left | Books missing / unread | Texts left |
| --- | ---: | ---: | ---: |
| 2.02 | 13 | 57 / 51 | 82 |
| 3.0 | 5 | 53 / 0 | 55 |
| 3.1 | 1 | 0 / 23 | 25 |

The lists follow 3.1.1.0. A save from an older version therefore counts later additions as missing, and the page says so. Obtaining an item and watching its row change in the game remains open.

[Research index](combat-research.md) · [Skill book rewards](skill-book-rewards.md)
