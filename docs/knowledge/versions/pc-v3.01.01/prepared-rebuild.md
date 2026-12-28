# How many casts does a core actually grant?

PC 3.01.01 · [Combat reference](combat-research.md) · [Core ranking](shared-spells-and-slot-order.md) · [Evidence](combat-evidence.json)

**Rank resolves a shared spell before the rebuild accepts its charges.** Never sort by the largest displayed count. Treat a fresh grant, current remaining charges and the inventory lookup as three separate quantities.

| Case | Physical inputs | Rebuilt prepared rows |
| --- | --- | --- |
| Equal rank, same key | Slots 2 and 7, `EB60` and `6D36`, both rank 509. The acquired subtype bit is clear for the first and set for the second. | One `10DE` with 3 charges. The later 5 loses. |
| Stage 3 | `A688` level 200 +99 and `2E00` level 198 +100 in slots 2 and 7. Magic 39. Ranks 509 and 507. | Slot 2 grants 12 of `0F9F`. |
| Stage 4 | Same inputs, ranks 1199 and 1200. | No row. The higher rank blocks the other source even though slot 7 cannot pass the magic test. |
| Stage 4, magic 40 | Both slots meet the threshold. | Slot 7 grants 12 of `0F9F`. |

The 39-point case deliberately places an item beyond the unlocked slot range. It exposes the test order. It does not prove that an in-game player can equip this layout. All slot numbers here are zero-based.

## Replay a candidate

1. Keep the selected physical indices in order. Resolve each owner through `346D04` and the current core row in member 216. Read slot types, actor magic, rank stage, acquired subtype information and the two actor modifiers together. The ordinary magic gates in slots 0 through 7 are 0, 0, 5, 7, 10, 15, 25 and 40.
2. Use `346B80` for the output identity. In the tested branch, read the core row's little-endian key at `+18` for Yang and converted Yin or `+1C` for ordinary Yin. Zero does not make a row. Compare all sources for each output using `71FDDC`. Retain the earliest highest-ranked slot. See [rank details](shared-spells-and-slot-order.md).
3. Apply `71FBD8`. The chosen slot still needs enough magic and the acquired subtype marker unless it is ordinary Yin. The marker comes through `317A18`, separate from the known-item path. The fixtures seed both registries explicitly. Deriving those registries from an unknown save layout is outside this test.
4. Evaluate `71FAD4`. With the marker set or clear respectively, use `+40/+42` for Yang and `+48/+4A` for ordinary Yin. `BANK+781` selects the Yang value for a converted Yin slot and halves the count rounding up. `BANK+782` doubles native Yang. Preserve the original unsigned word. Both flags are controlled operands in this grid.
5. `71F290` clears the 200-row prepared table through `71DB30`, visits eight physical selections and emits survivors in slot order. Existing metadata can survive this reset. A synthetic count of 777 is replaced, while the tested `+18` bit `1000` follows the prior matching entry. A generic duplicate-insert helper alone cannot predict the final counts. The independent `23FE76C` capacity query runs the eligibility logic and agrees with the surviving quantity in these cases.

The stage input follows `716204`, a byte at `[[4EB9D50]+8]+45`. Values 1 through 5 select plus ceilings 5, 15, 30, 100 and 120. The current save field `A6C2D359` has the matching byte offset in `1135290` and `111D25F`. These instructions and the existing character parser support a candidate mapping. A live pointer identity through a difficulty transition has not been established. If stage is ambiguous, compare results across plausible stages and retain the uncertainty if they differ.

## Current availability

`7165F0` checks the first matching carried row before prepared, then checks the first 2,500 held-equipment records. The first matching row wins even when its count is zero. The tables at inventory offsets `927D8`, `1E0AD0` and `10` have 1,500, 200 and 2,500 searchable records and strides 232, 232 and 240. Storage does not participate. `7166B4` returns one for flag `800000`, otherwise the 32-bit count for `200000`, otherwise the low 16 bits. These offsets and flag masks are hexadecimal.

Use the save reader's distinct held, prepared and equipment sections. Shortcut selections are a separate input. Rebuild only for an event known to rebuild, for example the changed-slot branch at `2417C90`, the enabled refill branch at `2406E26`, or the relevant initialization paths at `2416F67` and `2417660`. Ordinary consumption updates an existing record. Preserve the six fixed Yin selections and their occupied serials when searching only the two Yang slots.

## Reproduction

`prepared_rebuild.py` checks 384 single-donor runs over 96 current cores, 130 paired runs covering all 13 shared keys, 130 stage and magic permutations and 27 additional controls including full eight-slot rebuilds. Of the first 384 runs, 285 produce an item. `supply_counts.py` adds 252 quantity cases, 27 table-priority combinations and 18 repeated-ID cases. These are offline executions with synthetic inventories. The evidence separates cold rebuilds from inventory lookup and does not imply replenishment after each cast.
