# Scroll Path effect IDs and calculation order

PC v3.00.02, executable file version 3.0.2.0. Co-author Saber_Li wrote the original research. The effect rows below are supported by PC 3.0.2.0 tables. The independent Slot 2 check uses retained PC 3.0.1.0 disassembly with matching table data. The remaining runtime addresses come from the original PC 3.0.2.0 observations. No controlled combat or roll-frequency samples accompany this note. Addresses are executable RVAs unless marked as field offsets. See the [player guide](scroll-paths-player.md) for examples.

## Candidate rows and dispatch

Read the manager pointer at `0x48EC640`. Its effect table at +0xC8 has 0xD8-byte rows. The first two little-endian words are the effect ID and prefix key. Match the latter against the +0xA8 table (stride 0x70, key +0x0C, name and description IDs +0x2C and +0x30). The dispatch tree near 0x6FD20E sets one byte per Path in the effect block. Setting that byte twice cannot itself double a bonus.

| Row | Path | ID | Prefix | Byte | Set at | Flags at +0x20 |
| ---: | --- | --- | --- | --- | --- | --- |
| 1263 | 地狱道 | 0x5A80 | 0x18AF | +0x76C | 0x1BDAD3F | 0 |
| 1264 | 饿鬼道 | 0xE2E1 | 0x0432 | +0x76D | 0x1BDA4F9 | 0 |
| 1265 | 畜生道 | 0xA153 | 0x1A00 | +0x76E | 0x1BDADEE | 0 |
| 1266 | 修罗道 | 0xCF2B | 0x8048 | +0x76F | 0x1BDDBF6 | 0 |
| 1267 | 人道 | 0xBA1C | 0xC652 | +0x770 | 0x1BDF820 | 0 |
| 1268 | 天道 | 0x8BDA | 0x3787 | +0x771 | 0x1BDBC84 | 0 |
| 1269 | 欲界 · Steered to Desire | 0xC21E | 0x8881 | +0x0A | 0x1BDE0F4 | 0x20 |
| 1270 | 色界 · Steered to Form | 0xCB6E | 0x5EAA | +0x09 | 0x1BDCDA5 | 0x20 |
| 1271 | 无色界 · Steered to Formlessness | 0x1FCF | 0xB709 | +0x08 | 0x1BDF295 | 0x20 |

All nine have +0x1C = 0x540, +0x24 = 5 and zero thresholds at +0x54/+0x56. Of 64 uint16 weights starting at +0x58, only zero-based columns 59–62 are nonzero (100 each). Each column has 110 weighted rows before filtering. The last three rows reuse the preceding three values at +0x04 (0x4AC9–0x4ACB). Use the effect ID for identification. Ordinary D523 generation requests the nine-Path special group in Slot 2, excluding the 101 ordinary rows from that request. Authored records and rerolls are outside this check. The meaning of flag 0x20 and mutual exclusion still need verification.

## Modifier pools

The +0x230 parameter table has 0x20-byte rows. 0x61640C looks up the key at +0x14 and multiplies the signed integer at +0x10 by the float at +0x18. The pool initializer 0xA15B78 splits a starting factor around 1. For a neutral pool start both fields at 1. The update at 0x59B2C4 is equivalent to

```python
def submit(up, down, factor):
    if factor >= 1:
        up += factor - 1
    else:
        down *= factor
    return up, down
```

The result is `up * down`. Multiple gear lines can combine into one field before submission. Separate pools multiply later. For an additive bonus b and existing same-pool increase a, relative gain is b / (1 + a) before caps and rounding.

| Path | Parameter keys and consumption sites (hex) |
| --- | --- |
| Demon | 188B09 and 35559A divide elapsed time by 1.40 (2F7D) or 1.30 (7247) according to virtual call +78. Check polarity with timed buffs and debuffs. Removal gate at 24FF00 and 1B39BB2. |
| Ravenous | 580896 adds trunc(50 + 0 × reference) via F807 and 64CE before 680704. 5805C0 multiplies gauge gain by 0.8 (38E6) before truncation. |
| Beast | 68B957 adds 30% (446F) alongside +6D0 and 20% (855D) alongside +45C for Ki. 684090 submits 1.30 (B943) separately from cost reduction +6B0. |
| Ruthless | 687C10 submits 1.20 (3CE1) to the same two pools as +154 and eligible stance fields +158/+15C/+160 at 687E7B. Conditional cap at 68B6EE, products at 68B771. 1B26F5D multiplies recovery by 1.20 (9976). 68D581 submits 1.30 (344C) to incoming damage. |
| Avaricious | 59CB2F adds 0.60 (798E) to general drop factor +214. Equipment factor +220 applies separately at 59CD43. Compare truncated threshold to a roll below 10000 at 59CD4A. 31777F subtracts trunc(0.50 × A72438 result) via 51A7. |
| Gods | 3F2616 submits 1.45 (8349) after Ki Pulse fields +228/+22C. 1B26F25 multiplies recovery by 0.75 (1E21). |
| Desire | Gold +50% (2F3D) at 59AC80 and 68A6B7 shares +10C. Amrita +50% (97CD) at 599F26 shares +104. Medicine ×0.50 (5FF5) at 56E84F. |
| Form | 68DD01 adds 30% (2647) alongside +3DC. 68D645 and 68D67A submit 1.15 to incoming Ki damage (1614) and status (D579) separately. |
| Formlessness | 92E110 and 6B7F16 apply ×0.85 (B4E8 and 23E2). 68D5CA and 68D610 submit 1.25 to incoming damage (E9D9) and Ki damage (8B5B). Guard key 02BF supplies 60 points. |

## Guarded elemental damage

The caller at 0x92F18B and 0x92F1C3 runs 0x68476C before 0x92D89C. Incoming elemental damage consumes the +25% pool at 0x68D8FB. Follow the product through 0x68E264, 0x68E2EB, 0x68E3A6 and integer conversion at 0x68E4BE to +0x228 at 0x68E7D2. The guard stage reads +0x228 or its +0x2BC copy and writes +0x260 at 0x92E2A3.

Curve 0xA988 in manager +0x720 uses linear interpolation between (points, percent) pairs (0, 0), (50, 25), (100, 45), (250, 80), (350, 95), (1000, 100). Evaluator 0x6FCD98 clamps the interpolation fraction to [0, 1] via 0x6A50C. At 60 points the result is 25 + (60 − 50) × (45 − 25) / 50 = 29.

- 0x92E362 evaluates positive ordinary +0x340 points after truncation. 0x92E37B applies the remaining fraction.
- 0x92E3C1 evaluates 60 separately. 0x92E3DA multiplies the remainder by 0.7100000381469727 in binary32. Adding 60 to ordinary points would give a different result.
- 0x92E4AD clears this component below 1. The subsequent clamp precedes recombination with +0x25C.

For an existing incoming increase a, the estimated equipped-to-unequipped ratio is `0.71 × (1 + a + 0.25) / (1 + a)`. At a = 0 this gives 0.8875. This estimate assumes the ordinary branch with unchanged guard factors and no rounding or caps.

## Validation still needed

Compare matched hits with and without each Path, holding gear, stance and attack fixed. For Formlessness record elemental life loss and guard Ki loss separately, then repeat with another source of increased damage taken. Check the Demon timer polarity, the life components included by 0xA72438 and downstream healing modifiers. Collect actual roll and reroll samples before assigning probabilities or changing generator constraints.
