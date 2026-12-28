# Dual Protection and Guardian Spirit contributions · PC 3.01.01

[Combat reference](combat-research.md) · [Sets](equipment-group-and-set-pipeline.md) · [Weapon masks](weapon-attributes-and-allocation.md) · [Soul Cores](soul-core-contributions.md) · [Evidence](combat-evidence.json)

**Choose the main spirit for its flat attack and defense.** Dual Protection (双灵庇佑, `8508`) admits eligible passive lines from the second slot. The main slot alone supplies the two flat amounts in the measured collector. The set that grants Dual Protection must qualify on the active side. Some of its other effects can cross over.

## A swap with two distinct, named records

Equip level 50 金刚狮子 (Kongojishi, ID 3) and level 25 刻耳柏洛斯 (Cerberus, ID 45). IDs in this article are decimal, except for offsets and effect keys in monospace. The two slots read the same eligibility value and their own levels. The table counts contributed spirit lines before combining identical keys. This pair has disjoint groups.

| Dual Protection on active side | Main | Eligibility value | Lion lines | Cerberus lines | Flat attack | Flat defense |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Absent | Cerberus | 16 | 0 | 3 | 46 | 42 |
| Present | Cerberus | 16 | 5 | 3 | 46 | 42 |
| Present | Cerberus | 22 | 5 | 4 | 46 | 42 |
| Present | Cerberus | 25 | 5 | 5 | 46 | 42 |
| Present | Kongojishi | 25 | 5 | 5 | 67 | 72 |
| Absent | Kongojishi | 25 | 5 | 0 | 67 | 72 |

- At 14, the lion has three active lines. At 15 its fourth line `AC34` (Damage Taken While Attacking) enters with raw value 131. At 16 its fifth line `70DB` (Guard Ki Consumption, Critical) enters with 248. Use [group-specific interpretation](equipment-group-and-set-pipeline.md) before translating raw values into a display percentage or a hit prediction.
- Two records can display the same name. At **level 50** Cerberus ID 45 gives 73 attack and 69 defense, with Guardian Spirit Skill **Ki** Damage (`7EB0`) in the third line and a Deflect trigger (`181D`) in the fifth. ID 465 gives 69 attack and 73 defense, with Guardian Spirit Skill **Damage** (`CFEC`) and an Evade trigger (`C6D2`). Both have thresholds 22 and 25. Record identity matters even at the same level. These controls do not resolve every ID's normal availability or bank restriction.

## How to obtain the second set of lines in this test

Feed the first pieces of 太平先驱 (Herald of Peace, marker `725A`, side `CD36`) at level 200 into `316E5C` and call `317D08`. With three or four ordinary pieces there is no `8508`. With five, or four plus the reduction group `38BA`, the current side gets `8508` at raw **zero**. A signed nonnegative lookup opens the gate. A missing group returns −1 and closes it. The plus-exclusive tier is unnecessary.

Move the pieces to the other bank. The same thresholds can now yield `CB4B` (120) and, for qualifying plus pieces, `AFD5` (0). Neither enables a secondary spirit. The group `8508` stays off the recipient's list. For active bank 1 the separate second-weapon signal can still fire. It has its own [mask selection rule](weapon-attributes-and-allocation.md#borrowing-the-other-weapons-mask).

## Where the numbers come from

- Member 574 in archive 03 has 58 records of 256 bytes followed by other data. The key is `u32 +24` and the localized name token is `+2C`. Every supplied key returned the expected record via `58511C` at manager `+3F0`. Archive 17 members 441 and 144 provide the labels. Twenty-eight records have populated group IDs, with five each. Other entries, including placeholders and records with zeros in all group fields, remain in the matrix.
- The level table bound to `+408` is member 987, 101 records of 64 bytes. Functions `A7CB58` and `6FD848` take the spirit base/slope pairs at `+5C/+60` and `+64/+68`. Add the truncated binary32 product of the slope, the level row's `u16` value at `+16` or `+18`, and 0.001 to the base. `313850` does the same with six line records at `+6C + 12i`. The group is the low word, followed by base at +4 and slope at +8. The selector at `+C4 + 4i` chooses the coefficient at `+2A + 2×selector`. With out-of-range index 101 the growth term disappears. Level 101 is a negative control, not a level-cap claim.
- The source block at STAT `+7D8` holds two slots at `+58 + 8i` with ID and `u16` level at +4. Byte `+70` chooses the main slot. `3147F8` compares each `+C6 + 4i` requirement against shared `u16 +72`, inclusively. The retail label and origin of this latter value need separate evidence. ID 1 is skipped in the passive loop.
- The group loop requires STAT `+7D0` clear. The main-only flat pass has a separate guard, source `+71` clear. It increments **both** attack channels in each of six records once and defense once. The matrix starts each record at different nonzero values to expose replacement or double addition.

## Bounds

`guardians.py` checks 47,328 scalar values including the out-of-range controls, 1,270 eligibility decisions, 448 flag comparisons, 672 actual marker and reduction comparisons, 2,320 pairings across the 58 records and one isolated lion case. The 3,441 collector calls start at `3143EC` and stop immediately before `3145EE`. This isolates flat contributions and group lists from the [separately verified temporary guardian and rank lookup](guardian-attack-and-levels.md) used for STAT `+1B0`. Inputs are synthetic. All rows, localized labels, thresholds, selected levels and group lists are in `guardians.json`. The collector does not establish buff uptime, final damage, the normal equipment UI or whether a particular pair can be selected in play.
