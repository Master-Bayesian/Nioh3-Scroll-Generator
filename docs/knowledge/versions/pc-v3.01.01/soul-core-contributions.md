# Soul cores · two Yang slots and six Yin slots

PC 3.01.01, build 27649325 · [Evidence and notation](combat-research.md) · [Selected cases](combat-evidence.json) · [Effect collection](equipment-group-and-set-pipeline.md).

## Decision

Evaluate three things separately for a core. A Yang placement adds a pair of flat values. An open slot admits the core to the passive checks. Each passive then has its own eligibility check. **A Yang core can supply the full flat attack and defense while both of its first two effects are still locked.** Moving the same record to a Yin slot removes that flat pair. The line's Yin permission remains relevant even if the player exceeds every Magic requirement.

The proof starts with the eight records supplied to `0x31604C` at `store+0x80+0xE8 × slot`. It does not construct legal drops, choose an inventory duplicate or spend resources. A search restricted to the two Yang slots must still retain the six actual Yin records, their identities and occupation constraints when computing the resulting group totals.

| Zero-based slot | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Role | Yang | Yang | Yin | Yin | Yin | Yin | Yin | Yin |
| Minimum Magic at `0x7218A4` | 0 | 0 | 5 | 7 | 10 | 15 | 25 | 40 |
| Flat attack and defense | Yes | Yes | — | — | — | — | — | — |
| Needs per-line flag `0x20` | No | No | Yes | Yes | Yes | Yes | Yes | Yes |

Each nonempty line `i` uses the effect ID at `+0x38 + 0x18 × i`, raw value at `+0x3C + 0x18 × i`, and permission byte at `+0x42 + 0x18 × i`. `0x316288` reads the first and second Magic requirements from the core row at `+0x4C` and `+0x4E`. Later lines have no additional Magic minimum in that function. Equality passes. The slot and line gates are independent. The `state+0x7D0` control can disable passive collection while preserving the flat pair. Enabled effects resolve into the same group collection as other sources.

### Worked example

For Jailer Oni (Cold Hells), 狱卒鬼（八寒）, item `0x9443`, core key `0xDF99`, the two line minima are 8 and 12. In slot 2, Magic 5 opens the slot but neither of those lines. At 8 only the first can enter, and at 12 both can enter, subject to their Yin flag. In slot 0 both minima still apply without the Yin flag. In a level-200, rank-5, +30 stage-3 probe at zero familiarity, the flat pair is **264 attack and 262 defense**. Changing only the rank-5 offset suppression bit changes the pair to 249 and 247. This is a controlled transition, independent of whether that flag can be rolled in the example.

## Table and arithmetic

1. Archive 03 ordinal 216 has 96 rows of 84 bytes with key `u16 +0x0C`. Resolve the mode-9 item templates through ordinal 282 field `+0x180`. For this 96-item sample we retain only item `0x8443` among repeated `0x46DA` rows. That sample filter makes no eligibility claim about other templates. Every selected key maps to a different row and the native lookup `0x316B7C` returns that row. The retained list contains both Chinese and English labels.
2. The level coordinate `x` from `0x71601C` starts at `min(level,200)`, or zero for equipment flag bit 21. Add the applicable tier term from `0x78C4` if a familiarity tier is reached, then the rarity offset from ordinal 66 `+0x14`. Offsets for rarities 0 through 5 are 0, 1, 2, 3, 4, 9. Index the level side at most 210.
3. `0x716204` maps the supplied stage codes 1, 2, 3, 4 and 5 to reinforcement ceilings 5, 15, 30, 100 and 120. The tested default is 5. Clamp the record's `+0x0A` first. Rank 5 then adds option `0xAEAC` (3) unless flag bit 18 is set. This yields reinforcement coordinate `y`. These are stage-input controls. A player's actual progression and natural item eligibility are separate checks.
4. Ordinal 1359 has 502 rows of stride 148. Define `rate(a,b) = u16(row[min(x,210)],a) + u16(row[y],b)` at the tested coordinates. Read offsets from the row itself after its eight-byte table header. All fields below are unsigned 16-bit. Compute the integer amount for each core separately.

| Channel | Formula from the core row |
| --- | --- |
| Attack, `0xA57B78` | `u16(+34) + floor(u16(+36) × rate(0x36,0x38) / 1000)` |
| Defense, `0xA57A94` | `u16(+38) + floor(u16(+3A) × rate(0x3A,0x3C) / 1000)` |

Add the two Yang results. The attack value reaches both cells of each of six pairs at `state+0x24+0x40j`. Defense reaches `state+0x1C8`. A contribution to these fields alone does not establish a final damage change. Other components and the hit consumer remain necessary.

## Reproduction

`cores.py` verifies all 96 identities. Seven configurations per core compare both coordinates and both integer values. It checks 6,136 line predicates, including just below and at each threshold, and 536 complete calls to the eight-slot collector. The isolated sums use an artificial, known effect alias and powers of two to identify admitted lines. Full controls include a disabled run and values on either side of the stage ceilings. See `soul-cores.json` and `soul-cores-native.json` in the local evidence package. Never use the fixture lines as a natural-roll list.
