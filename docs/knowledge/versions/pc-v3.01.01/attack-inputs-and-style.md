# Which attack value reaches a hit? · PC 3.01.01

A value of 2,670 is enough to get **830 or 539** on the same controlled contact. The difference came from the style field that the input builder wrote. The hit also has ways to choose another record or replace the selected value altogether. Any optimizer needs to identify the actual input **per contact**.

[Research index](combat-research.md) · [Equipment assembly](equipment-assembly-and-scrolls.md) · [Position and ownership](direction-and-attack-ownership.md) · [Numerical checks](combat-evidence.json)

## Start one step earlier

Use the complete `0x317030` stat build, the ordered status inputs, the single-owner `0x4EEAC8` builder, both protected owner links, the original `0x69A814` hit and the unlink. Here the builder receives zero for its paired input. Its packet goes directly to the hit. No intervening gameplay scheduler or secondary packet copy is modeled. Actor virtual slots `+C0` and `+178` resolve through the retained vector at `0x3C14CB8` to `0x32F444` and `0x31AD90`. Each owner cycle has four paired acquire and release calls. The synchronization service is external and replaced by a checked, single-threaded boundary.

The first test compares the linked packet against the earlier template with only its attack field at `+08` supplied. It holds the 26 motion input, target, six counted sources, front marker and style-1 owner fixed. This particular control uses actor `+24 = 1`. The [per-row comparison](which-attacks-scale.md) uses the separate player-side setup.

| Foreign pieces | Scroll | Weapon passes | Input | Earlier template HP | Linked HP |
| ---: | --- | ---: | ---: | ---: | ---: |
| 4 | off | 1 | 2,670 | 830 | 539 |
| 4 | on | 1 | 2,752 | 935 | 608 |
| 5 | off | 2 | 2,613 | 743 | 483 |
| 5 | on | 2 | 2,613 | 743 | 483 |

Each changed four-byte field outside `+08` was reset individually. In eight comparisons, including zero counted sources, only resetting `+140` recovered the template's hit. `0x32B4E0` reads the actor style at `+2C`. The constructed packet has that value in both `+140` and `+144`. The latter did not change this hit on its own. The [earlier contact results](full-contact-and-survival.md) still describe their specified packet.

## Selection, scaling and replacement

Bit numbers below start at zero in the little-endian leading motion qword unless a byte offset is given.

1. At `0x4EF473`, the path through `0x4EDEB4` and `0x6B4838` sums the first and third fields of a 64-byte stat record, starting at `STAT+24` and `STAT+2C`. With held selector 1 it reads record 0, and with selector 0 it reads record 1. Adding 90 to the middle field leaves this route unchanged. Bit 39 selects record 5. The different record-4 route requires a different caller context.
2. Bit 59 can replace the selected input before owner scaling. At `0x4EF508` the controlled branch uses `0xABB50C` and option `D47F = 1`. It wins even when bit 39 selected record 5. Empty reaction lists and the recorded template select the default case. Other mixture and target-dependent paths remain outside this comparison.
3. The owner float at `+2DF8` scales the selected integer before truncation. Byte `+48` bit 2 bypasses this step. The controls use 0, 0.75, 1 and 1.25. For example the alternate input 2,542 becomes 3,177 at 1.25.
4. Byte `+44` bit 2 can add `trunc(f32(f32(familiarity × 0.01) × floor(familiarity / 30000)))` after scaling. Item flags at `+18` bit 23 suppress the addition. With a 2,670 base and ratio 1, raw inputs 29,999, 30,000, 59,999 and 60,000 produce 2,670, 2,970, 3,269 and 3,870. This is a separate route from the ordinary [item scalar](item-combat-values.md). The single observed global row carrying the flag is insufficient to prescribe a familiarity build.

### Role is an input

The old PC 2.02 player observation provides the actor-class hypothesis `+20/+24 = 1/0` and shared unarmed values 180/+30. Current pinned code supplies every number below. This is not a current live capture. The held weapon is level 200/+30. Each row starts from a freshly built stat state.

| Actor +24 | Ordinary | Bit 39 | Bit 59 | Both 39 and 59 |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 2,670 | 2,442 | 2,542 | 2,542 |
| 3 | 2,670 | 25 | 2,542 | 2,542 |
| 1 | 2,670 | 25 | 1,722 | 1,722 |

For roles 0 and 3, a present weapon supplies a level limited to 200 and an upgrade limited by the selected stage. Item flag `0x200000` makes the level input zero. Empty role 0 draws on shared unarmed values, while the empty role-3 control uses 1/+0. The shared calculation at `0x3137B0 → 0x3137CC` accepts levels through 210. It adds the two u16 columns `+22` and `+24` of member 1359, using separate level and upgrade indices. The test checks 715 level and upgrade combinations at five stages, 28 held-slot cases and 15 role/flag cases. The role-1 test uses the bounded auxiliary data at manager `+08` (member 1346). A 3.00.01 level-table fingerprint independently matches these 6,200 bytes.

## Two factors late in the hit

A 128-case grid varies owner style, bit 48, two actor predicates, rear marker `+282` and packet bytes `+285/+28E`. The original calls at `0x6A3EB2` and `0x6A40BE` expose the multipliers before final integer conversion. Thirteen option keys were checked through the integer and float readers. The style-sensitive branch here requires style 1 with bit 48 clear.

| Branch | First factor | Rear factor, plain | Front HP | Rear HP |
| --- | ---: | ---: | ---: | ---: |
| Style 0 or bypass | 1 | 1.20 | 830 | 996 |
| Style 1, default | 0.65 | 2.60 | 539 | 1,403 |
| Style 1, actor +895 set | 0.85 | 2.60 | 705 | 1,835 |
| Style 1, matching auxiliary policy | 1 | 2.60 | 830 | 2,159 |

The first keys are `A50E`, `EB07` and `A1D1`. The last case uses one synthetic policy row with key 17 and a zero condition at manager `+8D0` and a matching actor `+ADC8`. It verifies branch precedence, including when `+895` is also set. Neither control establishes an ordinary player unlock. The rear factors come from `6AFE/6737`. On rear hits `+28E` changes them to 1.10/1.70. `+285` takes priority at 1.50/2.80, or 1.50 from the front. The Ki output stays about 122.99 throughout this grid.

The 539 and 1,403 example illustrates why multiplying a displayed front integer by 2.6 misses the result. The internal value near 539.75 is still fractional. Actual rear eligibility depends on the target and geometry. Do not turn these conditional ratios into a universal style comparison or an expected rotation total.
