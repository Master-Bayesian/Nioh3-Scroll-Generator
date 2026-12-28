# Why 309 HP can count as critical at a maximum of 1,000

[Combat reference](combat-research.md) · [Evidence index](combat-evidence.json)

The low-life comparison uses a truncated integer percentage. In the tested nonnegative domain the base test is `maximum > 0` and `floor(100 × current / maximum) ≤ 30`. The first value outside the range is `ceil(31 × maximum / 100)`. At maximum 1,000 this puts 309 inside and 310 outside. Setting HP to 30 percent and testing whether a character is already critical are two different operations.

The routine `18868C` receives the life structure at linked actor state `+38`. The guarded check `18864C` additionally needs the owner link, a zero low nibble on the character, and a clear bit `2` in the linked flags at `+188`. The contact writer sets bit 27 at `+13C`. In the direct attack used here the parent overwrites the input byte `+288` at `931795`. Presetting that byte to zero cannot simulate a different owner.

| Attacker group | Defender group | Physical | Elemental | Total |
| --- | --- | ---: | ---: | ---: |
| None | None | 573 | 108 | 681 |
| `3864` | None | 683 | 129 | 812 |
| None | `4231` | 459 | 86 | 545 |
| `3864` | `4231` | 547 | 103 | 650 |

Here the sword owner has 309/1,000 HP and the receiver 30,900/100,000. Both guarded checks are true. Each row independently sends zero or 200 raw group units through `6FDB28`. The effect fields are `D+1E8` and the receiver's `D+204`. The displayed amounts do not justify multiplying the rounded final total by a standalone advertised percentage.

`critical_life.py` verifies 205 predicate combinations over ten maxima and 128 controlled contact cases. Moving either side above its threshold, or invalidating its own guarded condition, removes that side's differential. Compare the same owner flags in each pair, since those flags can also affect unrelated calculations. The test measures group application, without claiming the input units can be generated on a single item. See `critical_life` in the evidence index.
