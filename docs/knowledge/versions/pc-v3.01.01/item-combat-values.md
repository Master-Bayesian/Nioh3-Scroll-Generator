# Weapon values, armor renovation and requirements · PC 3.01.01

[Combat reference](combat-research.md) · [Set collection](equipment-group-and-set-pipeline.md) · [Soul Core coordinates](soul-core-contributions.md) · [Attack and defense](attack-defense-and-motion.md) · [Evidence](combat-evidence.json)

**Player decision.** Two pieces at the same level and plus value can read different base parameters, use distinct growth columns or cross a requirement threshold. Compare the selected base, active channel, rank and modification together. The numbers below are per-piece contributions before character scaling and encounter effects.

## One extra plus, one extra level, or full familiarity?

Use `9F24` 美浓传打刀 / Mino Uchigatana. In stage 3, rarity 5, mode 1, primary channel, with no local lines and no special flags, vary one input. Index and rate values are available in `item-scalars.json`.

| Level | Plus | Familiarity raw | Level index | Plus index | Piece value |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 199 | 30 | 0 | 208 | 33 | 2,273 |
| 200 | 30 | 0 | 209 | 33 | 2,277 |
| 200 | 31 | 0 | 209 | 33 | 2,277 |
| 200 | 30 | 99,900 | 219 → 210 | 33 | 2,280 |
| 200 | 0 | 0 | 209 | 3 | 1,227 |

The stage-3 fixture clips the input at +30. The +31 row is a boundary control. Stage limits in this calculation are 5, 15, 30, 100 and 120 for inputs 1 through 5. They describe lookup behavior and say nothing about ordinary drop limits. At rarity 4, level 170 and zero familiarity, changing only +20 to +22 gives 1,699 to 1,769 on this weapon.

At level 200 +30 the rarity-3/4/5 readings are 2,045, 2,154 and 2,277. The selected base changes from `9F24` to `9CD7` at rarity 4. Rarity 5 changes coordinates again. The 2,277 case uses starting value 149, slope 700 and rates 1,390 and 1,650. Compute `149 + floor((1390 + 1650) × 700 / 1000)`. Keep integer division after the rate sum.

## Where an equipment comparison can go wrong

The inventory key joins to archive 03 table 282 at `+152`. The local instance and the parameter row are different structures. For example, `+98` on the selected parameter row is the weight input. Reading the same offset on a local instance would reach an affix record.

1. The active computation wrappers `0x7141A8`, `0x7141F0` and `0x714568` call `0x315E28` first. At rank 4 or above a nonzero `+160` link can substitute another parameter row. This occurs for 466 of 601 melee records, 34 of 42 ranged records and 676 of 976 armor records. The other 102 type-3 records are accessories with `+60 = 2D32`. These counts include parameter templates.
2. `0x71601C` builds the two coordinates. The raw level is limited to 200 or zero when bit 21 is set. Add the familiarity adjustment from `78C4` after the `3464` thresholds, then the rarity adjustment 0/1/2/3/4/9. The level lookup clips the result at 210. Reinforcement clips first, then adds three at rank 5 when bit 18 is clear. The plus reader allows the stage ceiling plus three. See the [coordinate study](soul-core-contributions.md).
3. The ordinary weapon reads start `+10` and slope `+D4`. The second channel uses `+14/+D8` only with a nonzero weapon token from the **original** row at `+58`. Modes 0 and 2 add pairs from `+18/+30` on the first channel or `+20/+38` on the second. Mode 1 provides the unadjusted case. These are internal selectors. Labeling all three as player stances would need a caller match.
4. Table 1359 supplies 502 rows of 148 bytes. The ordinary level and plus columns are `+1E/+20`. The second level reader `0xA6BE34` uses the class token. Among the tested tokens only `04E6` (e.g. 皮手甲) and `17D6` (e.g. 下忍机关棍) diverge from the ordinary growth values at 209 of the 211 level coordinates. Each has a level rate of 995 at index 200 versus 1,345 on the primary path. Starting value and slope can differ even with identical rate tables.
5. The selected armor row supplies `+50/+F8` and uses table columns `+26/+28`. The optional local scans sum the seven `8459` lines for weapon value or `DA05` for defense, through the line identity resolver. Synthetic values 19 and 3 add 22. Clearing the local bit-5 mask alone does not change this particular read. The caller can still turn the entire local scan off.

For example, `5EF1` 黑铁薙刀镰 / Iron Switchglaive, level 200 +30, rank 5, zero familiarity, selects `6B89`. Modes 0/1/2 give 2,299/2,277/2,266 on channel one and 3,621/2,246/1,901 on channel two. A single weapon number would erase this distinction. Which result reaches a particular motion still depends on the actor and attack source.

Bit 18 also leads to separate candidate coefficient tables. The fixture binds 34 keyed records of 28 bytes from ordinal 258 and three records of 20 bytes from ordinal 1349. Both readers resolve every supplied key and reject the missing-key control. With the bit set, `0x714334` can reduce the starting value after a linked lookup. Armor uses the branch at `0x1BE690C` and can reduce the start using weight. The coordinate shift also changes. The special-case bindings are conditional. No ordinary activation rate or exact UI label is inferred from a bit. The main comparison table above leaves this bit clear.

## The price of an armor modification

Example `E990` 盗贼轻铠　面具 / Thief's Plated Headband, stage 3, level 200 +30, rank 5, zero familiarity. The two bytes at item `+31/+32` are set directly. Swapping their order leaves these results unchanged.

| Two selector bytes | Defense | Required entries 1 and 5 | Internal weight |
| --- | ---: | ---: | ---: |
| 0, 0 | 532 | 2 each | 10 |
| 0, 1 | 562 | 11 each | 10 |
| 0, 2 | 577 | 2 each | 16 |
| 1, 1 | 592 | 20 each | 10 |
| 1, 2 | 607 | 11 each | 16 |
| 2, 2 | 622 | 2 each | 22 |

An input with both required entries at 11 passes the mixed case. Lowering either entry to 10 fails. The second selector costs weight, so its extra defense may change a load threshold. All combinations are arithmetic controls. No assertion is made that the interface allows every pair or that the weight column matches a displayed unit.

- `0x316ABC` reads each of seven requirement pairs from the original row at `+18C + 2i`. Rank 5 uses the adjacent byte at `+18D + 2i` except for accessories. At the selected profile 969 armor records change their requirement vector between ranks 4 and 5. Some change to zero. All 102 accessories keep the same base lane.
- At rank 3 or above each selector equal to 1 contributes half of table 1359 column `+62` at the ordinary capped plus index. Sum the two halves and truncate once. Only nonzero base requirements receive this increment. `0x316A4C` checks all seven entries, with equality admitted.
- Each selector equal to 2 instead contributes half of `+6A` to weight. `0x315D90` returns the selected row's `+98` plus that truncated cost. The consuming instructions at `0x316567..0x31659F` add defense to STAT `+1C8`, a separate auxiliary value to `+218`, and weight to `+7B8`. All three deltas and the local piece output were checked against nonzero starting values for all 810 modification controls.
- Defense adds two separately truncated bonuses. For the first selector type the three rates are at `+64/+66/+68`, for the second at `+6C/+6E/+70`. Each triplet selects the default, `403B`, or `2B2F` armor class, respectively. Neither bonus uses the extra rank-5 plus shift.

## Scope and checks

`panel.py` checks 19,748 scalar evaluations against independent calculations, 3,638 category lookups against the actual read positions, 41,811 individual thresholds, and 12,822 full seven-entry predicates. It also checks 56 line controls and 810 modification combinations. The compact matrix `item-scalar-rows.json` includes every covered record and the installed Chinese and English names where available. Invalid-looking or duplicate-name templates remain separate. The column dictionary, profile, change vectors and hash are in `item-scalars.json`. A passed seven-entry predicate alone does not establish natural generation, unlock status, visibility, or legal simultaneous equipment.
