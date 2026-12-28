# Which hit gets the stack? · PC 3.01.01

**In this event path the acquisition hit is already resolved.** The next eligible hit reads the new value. From zero stacks, a controlled hit worth 624 followed by two events carrying the same new art gave the sequence 624, 650, 650. A ninth distinct art changes the coefficient from 1.336 to 1.420. With Versatile Core, the ninth coefficient is 1.704. The active effect is a single counted status at every stack.

[Research index](combat-research.md) · [Status construction](status-sources-and-suppression.md) · [How the attack reaches the packet](attack-inputs-and-style.md) · [Evidence](combat-evidence.json)

## One word, two histories

The normal damage source is group `8235` (多才多艺, Versatility), which enables byte `D+6E3`. The percentage source is `E2CD` (多艺真髓, Versatile Core). At raw 200 it stores 0.20 at `D+B48`. Without a damage status, that field alone gave no stack and no increase. With the status present, the getter at `0x230DD9C` multiplies the **whole** active coefficient by `1 + D[B48]`. It is read at `0x69CD3E` on the measured standard path. At one stack the result is already `1.042 × 1.20 = 1.2504`.

The five-piece benefit `D227` of 二心将领 enables `D+DD`. Its event history sits at actor status manager `+4A0`, separate from `+408` for damage. Its type 115 status (多才多艺（精力消耗减轻）, Versatile Warrior) can coexist with type 114. Together they counted as two positive objects, even at nine stacks each. Read the cost column below as the stored fraction. Actual Ki expenditure during a Style Shift is a separate endpoint.

| Stacks before next contact | Nominal duration | Damage factor | With Core | HP | HP with Core | Other status field |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | — | 1 | 1 | 624 | 624 | — |
| 1 | 2,700 | 1.042 | 1.2504 | 650 | 780 | 0.05 |
| 2 | 2,400 | 1.084 | 1.3008 | 677 | 812 | 0.09 |
| 3 | 2,100 | 1.126 | 1.3512 | 703 | 844 | 0.13 |
| 4 | 1,800 | 1.168 | 1.4016 | 728 | 875 | 0.17 |
| 5 | 1,500 | 1.210 | 1.4520 | 755 | 906 | 0.21 |
| 6 | 1,200 | 1.252 | 1.5024 | 781 | 938 | 0.25 |
| 7 | 900 | 1.294 | 1.5528 | 808 | 969 | 0.30 |
| 8 | 600 | 1.336 | 1.6032 | 834 | 1,000 | 0.35 |
| 9 | 300 | 1.420 | 1.7040 | 886 | 1,064 | 0.40 |

These are internal time units and two separately truncated HP components. The controlled mixed contact uses weapon 39D9, attack input 2,670, no starting statuses, physical motion 26 and elemental motion 14. Ki damage stayed near 122.99. With the alternate attack using row bit 59 and the derived ownership flags, HP stayed at **484** across the entire grid. The 160 returns cross damage on/off, cost on/off, Core 0/200, ten stages and two routes. Do not apply the table blindly to projectiles, replacement attacks or a whole combo.

## Why repeating an art can fail

1. The event block reads the selected actor. The primary skill at packet `+136` wins if nonzero. If it is zero, the earlier predicate `0x228E22C` accepts only eight of 65,536 secondary values at `+138`. These are `028E, 15CC, 3FAC, 62CC, 7BD5, 8706, 94AF, E01E`. A displayed art name alone is insufficient.
2. `0x938F76..0x938FF2` writes a 16-byte record. It includes the selected key, a 32-bit discriminator from `+148`, two bits from queries DF and E7 and a separate 32-bit tag. This call site sets the tag to zero. In the fixture DF is clear and E7 set. The 96 event controls test both status switches, Core, absent keys, conflicting keys and all eight exceptions.
3. The append routine `0x230C3D8` first rejects ordinary zero keys and immediate repeats of the last key, even if the discriminator changed. It rejects a tenth entry. Below nine it updates the last key **before** the full-history lookup. Even a duplicate caught there changes which key is blocked next.
4. For untagged records `0x23139DC` compares the skill, flag bit 0 and the discriminator. Equal discriminators match. Different discriminators also match if both flag bytes have bit 1 set. If either record has a nonzero tag, the lookup compares those tags. The nonzero-tag path was tested at the append routine only. The grid has 2,592 sequences and 9,072 native append decisions, plus explicit cap and ordering examples.

This explains why testing only two consecutive hits can hide the second comparison. The sequence `(A,1), (B,1), (A,1), (A,2)` with clear flags produces counts `1,2,2,2`. The third packet fails the history lookup but reestablishes A as the immediately previous key. In `(A,1), (B,1), (A,2)` the final count instead reaches three. This is a test of tokens presented to the comparator. Whether a named derivative is normalized to its parent upstream still needs its own event evidence.

## Order, duration and removal

In the inspected caller, `0x92D130` processes the hit through `0x92D4B0` and `0x9312A8`. The latter can call the main damage routine at `0x931E2D` or `0x931E65`. The later event call is guarded, including packet `+2A1` and the `+1E4` sentinel in `0x698B74`. The first studied dispatch in the large handler at `0x9324CC` calls `0x230C4F8` at `0x938FFE`. The complete decompilation exceeded the provider response limit. Five smaller REA probes and the original instructions cover the selected sites. Execution starts at `0x938ECE` with the resolved state, exercises the rejection exit or returns from the event call, and runs a separate complete next contact. There is no claim of an uninterrupted encounter replay.

A sequence of keys from the historical Sword Ki, Sword of Celerity, Flowing Shadow and Severing Spin example was applied to the new path. The stack counts **entering** each contact were `0 / 1,2,2 / 2,3,3 / 3,4,4,4`. Clearing `+138` on the last three while retaining the primary key did not add a fifth. These inputs are supplied deliberately. A current recording would still be needed to certify animation order or the behavior of a miss.

The selector `0x230EEF0` maps the count to a new source. It is created through `0x251108` and replaces the prior entry. Under the tested flags the duration includes a term at `0x25143D..0x25145C` proportional to `(100 × state[1AC] − 100) × source[24] × actor[2DDC]`, then the duration scale. The square brackets here denote float fields at hexadecimal offsets. The coefficient and duration scale were 1. With `state[1AC] = 1.1155` and `actor[2DDC] = 1`, the timer starts at about **311.55** for stack nine. A separate measured timer with state 1.125 and actor 1 drops from 312.5 to 311.5 in one update of 1. A duplicate or an additional distinct key at cap does not refresh it.

In 18 duration controls, reaching time zero left the status counted and effective for that update. On the next update, even with delta zero, it was removed and the history cleared. The same key could then open a new stack. The final update is significant when evaluating a boundary hit. See `versatility.json` and `versatility-native.json` for the float values, counterexamples and code-range receipts.
