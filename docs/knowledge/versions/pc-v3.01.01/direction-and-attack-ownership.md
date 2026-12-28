# Direction and attack ownership · PC 3.01.01

[Combat reference](combat-research.md) · [Clan effects](clan-benefits-and-positive-effects.md) · [Action rows](action-catalog-and-collisions.md) · [Attack and defense](attack-defense-and-motion.md) · [Evidence index](combat-evidence.json)

## When does the receiving penalty apply?

A target carrying grade 8 of the Shinsengumi benefit receives a **+50 point entry** in both tested receiving pairs when hit packet `+0x282` survives. The target's identity, facing, offset point and exceptional flags matter. A single fixed rear angle is a poor model. At the same synthetic bearing of −120° the Yatsu-no-Kami example misses the condition while the Yagyo Soldier example meets it. Two records with the **same** Gozuki text key disagree even directly behind the actor.

The table uses the installed descriptor, a neutral type-0 source at radius 100 in engine units, target at the origin with an identity transform, zero yaw and orientation correction, no auxiliary or status override and an ordinary damage row. The last three columns show the **receiving factor from this benefit alone**, starting at one. The test injects grade 8 on the receiving side so that the consumer exposes the decision. It makes no claim that these enemies actually have a player clan.

| Descriptor label | Prototype (decimal) | Full width | Bias | X / Z shift | −177° | −120° | +110° |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 夜刀神 · Yatsu-no-Kami | 358668 | 80° | 0° | 0 / 0 | 1.50 | 1.00 | 1.00 |
| 夜行兵 · Yagyo Soldier | 345505 | 150° | 0° | 0 / 0 | 1.50 | 1.50 | 1.50 |
| 蛇骨婆 · Jakotsu-baba | 947280 | 120° | 0° | 0 / 0 | 1.50 | 1.50 | 1.00 |
| 马头鬼 · Mezuki | 492278 | 110° | −5° | 0 / 55 | 1.50 | 1.50 | 1.50 |
| 草薙 · Kusanagi | 656503 | 120° | +25° | 15 / 40 | 1.50 | 1.50 | 1.00 |
| 牛头鬼 · Gozuki | 665148 | 90° | 0° | 0 / 0 | 1.50 | 1.00 | 1.00 |
| 牛头鬼 · Gozuki | 470529 | 90° | 0° | 0 / 0 | 1.00 | 1.00 | 1.00 |

A target point displaced by 55 units changes the angle as distance changes. The 120° boundary in the table is a captured floating-point comparison. Match the engine convention and include points to either side before generalizing to an encounter.

### What is counted?

1. Archive 03 member 1155 has 1,163 records. Dividing all bytes after the header by the count gives **927**, a misleading stride. The reader `0x21D488` multiplies the selected row by **924** (`0x39C`) and adds 8. A 3,489-byte trailer follows the fixed rows. The first dword of each row advances by three. The repeated trailer entries are left uninterpreted.
2. At `0x3C30A4..0x3C30C0` the game selects the bank (`0x21D3FC`, manager `+0xBD2` selects `+0x38` or `+0x40`), shifts the first object dword right four, calls the lookup and stores the result in `actor+0xE8`. In rebuilt indices the 1,163 distinct dwords at row `+0x64` return every expected pointer and byte sequence on each of two paths. The same current table was bound twice. Two missing-key controls return null. This does not identify a mission's selected runtime bank.
3. Four independent callers read `+0xA0` from the result of the same lookup and pass it to `0x3558B0`. See `0x3B9AB0`, `0x594ED4`, `0xB0B225` and `0x1F51084`. Archive 17 members 441 and 144 furnish 1,095 nonempty labels each. Among 261 distinct nonempty Chinese labels, 92 have more than one combination of width, bias, suppression or offset. No default boss name is supplied for the remainder.
4. Of the 1,163 records, 755 use width 90°, 389 use 150°, 12 use 110°, three each use 120° or 130°, and one uses 80°. All 179 descriptor-bit vetoes in the sample have width 90°. Seven records have a nonzero bias, five have a shifted point. These counts describe prototypes including alternate forms and non-enemy actors. They cannot be interpreted as encounter frequencies.

## How the byte is produced

For the tested active type-0 source, `0x92F91C(packet,1)` uses the source and target positions at `+0x110`. With descriptor data, the signed components at `+0x328/32A/32C` are transformed through the target basis starting at `+0x120` and added to the target point. The bearing follows `atan2(sourceX − pointX, sourceZ − pointZ)`. Near zero there is an explicit dead band. Different packet selectors or a switch in position source require separate analysis. Do not substitute the result of mode 0.

1. In `0x9312A8`, subtract the orientation term derived from the target basis and the target agent's `+0x310`. Normalize the difference. For the ordinary angle calculation at `0xA53778`, normalize that bearing plus π and separately normalize target `+0xB4C4` plus descriptor bias `s16 +0x326` converted from degrees. Compare their normalized difference against both bounds of half the full width `s16 +0x324`. The comparison includes equality in float32. Each normalization adds or subtracts one turn if needed, mapping −π to +π for normal inputs.
2. Target actor `+0x2DC8` bit 42 enables the extended path. Its unit expansion doubles the width up to a full turn through cold block `0x1C4CB4B`. A directional success sets `+0x282` and also `+0x292` on that path. A later owner-bank byte `D+0x349` can clear `+0x282` alone. The fallback width of 90° for a missing descriptor was checked only in the angle helper.
3. A row's bits 16 and 19, the conditional bit at `+0x4C`, target descriptor `+0x68` bit 25, target queries 9, 35 and 207, auxiliary flags and source class can alter or skip the test. When the tested branch remains eligible, the angle missed and the owner has no veto, packet `+0x148 = 0x33C9` combined with the owner's `0x800` condition can still set `+0x282` together with `+0x2AD`. This alternate route does not establish that the bearing succeeded.
4. The receiver is selected at `0x6A2ADB`. Its grade at `D+0xAFC` and `+0x282` drive the two receiving pairs in `0x6A2D3B..0x6A2D8F`. The attacker has a separate outgoing test. In both cases an added term enters a pool with any other eligible contributions.

## Which attack carries a clan bonus?

At `0x931795..0x931878`, let `self` mean that `0x930490(packet.source)` resolves to that same source. Let `base` be `self` or packet `+0x136` equal to `0x058E` or `0x7149`. The test covers a type-0 direct owner and a type-4 source pointing to a distinct type-0 owner at `+0x260`. The actor fields `+0xAB94` are treated as present when different from −1.

| Byte | Predicate in the tested branch | Example consumer |
| --- | --- | --- |
| `+0x287` | Resolved owner and target both present by the field test | Motion scale and Ki row override |
| `+0x288` | `base` and damage-row bit 59 clear | Shinsengumi outgoing term |
| `+0x289` | (`base` or packet `+0x13C` bit 9) and no `0x699100` veto | Kuroda count branch |
| `+0x296` | Damage-row bit 59 set | Preserved separately |

The veto for the tested type-4 source is dword `+0x5EC = 2`. For the tested direct owner with the required agent chain and a present `+0xAB94`, `0x699158` recognizes action words `84E6, 84E7, 84E8, 8506, 8507, 850A, 850B, 850C, 8512` in hexadecimal. Neighboring words were used as controls. A direct hit with bit 59 can keep `+0x289` while losing `+0x288`. A vetoed direct hit can do the opposite.

## Checks and limits

`packet_filters.py` compares 1,472 ownership cases, 8,191 standalone angle checks, 2,560 branch combinations, 25 position pairs and 3,888 uninterrupted packet-prefix cases. `targets.py` replays 2,326 positive pointer checks and seven bearings per descriptor, 8,141 cases. Each latter case executes the packet prefix to `0x9316B0` and transfers the actual byte to the receiver slice. The two slices are logged separately. The identity of a placed enemy, its phase, animation, collision, relative scale and final post-hit result need encounter evidence. Record the prototype and geometry alongside the displayed name.
