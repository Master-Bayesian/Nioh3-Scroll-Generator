# Agility, equipment weight and the Ii clan · PC 3.01.01

**Four marked pieces plus a set reduction failed the Crimson Zephyr check.** Five marked pieces passed. Even then, weight above capacity produced a zero score on the normal path. Agility and Equipment Weight are separate damage bonuses. A heavier piece can increase one at the same time as it costs a tier of the other.

[Research index](combat-research.md) · [Set count rules](equipment-group-and-set-pipeline.md) · [Stat build](equipment-assembly-and-scrolls.md) · [Evidence](combat-evidence.json)

## The integer used by the hit

The two calls in `0x317030` at `0x31778D` and `0x3177C1` write `STAT+798` and `STAT+79C`. The second allows the extra top tier when effect-bank byte `+71D` is set. The agility damage consumer at `0x69F949` reads the **second** score. The numerical labels below avoid assigning a retail letter to an internal integer.

For positive capacity and the normal actor, compute `q = floor(1000 × weight / capacity)` in the integer units of the two fields. The original `0xA3FED0` and its cold block `0x1C48F2A` give the following values. Both styles currently resolve their independent threshold keys to 20, 30 and 70, multiplied by ten inside the function.

| Condition | Ordinary | Unlock only | One improvement | Both |
| --- | ---: | ---: | ---: | ---: |
| q ≤ 200 | 80 | 100 | 80 | 100 |
| 201–300 | 80 | 80 | 80 | 100 |
| 301–700 | 50 | 50 | 80 | 80 |
| 701–1,000, within capacity | 20 | 20 | 50 | 50 |
| Weight above capacity | 0 | 0 | 0 | 0 |

Two details affect tests near a breakpoint. At **301/1,001**, q is 300. At **301/1,000**, q is 301. Also, a weight of 1,502 exceeds 1,501 even though the integer quotient would be 1,000. Overload is decided first. The zero/zero synthetic case returns 100. Positive improvement counts subtract tiers, bounded by the permitted top tier. Nonpositive counts do nothing. Separate actor flags around `0x3177CF` can impose a minimum of 20 after the score calls. The table applies before that special override.

`0x4329` (刚之深奥, Ultimate Stamina) opens the extra tier. Its threshold is checked at collection against the third stored attribute. With the 23E8 input set to 50, points 49, 50 and 51 gave reject, accept, accept. This verifies the inequality. The chosen raw 50 is a test input. Inspect a particular item for its actual requirement.

### A different value is cached earlier

The earlier float at `STAT+7A0` uses `0.75 + weight / initial_capacity × 0.26999998` with single-precision operations. This happens before group dispatch. Equipment Weight Max (`B3FE`) later adds the truncated fractional increase to `STAT+7B4`. A synthetic 200 increases 503 to 603 or 237 to 284. The integer scores use the new capacity. The prior float retains the initial one. No claim about run speed or recovery follows from finding that float.

## The five slots

Member 329 groups `CBEE` (如火赤备, Crimson Inferno) and `E63F` (如风赤备, Crimson Zephyr) both call `0x1CB72E4`. The list at `0x3C97F40` selects five armor slots. Each resolves the current item via `0x262EC0` and `0x3033E4` and checks item-definition dword `+B0 & 0x100`. The five flagged definitions in the equipment sweep are `4686, BE08, 39F3, 2677, F85C`, matching the armor members of 赤备的骄傲. Its other listed members do not enter this five-slot loop.

- With the chosen Ii (井伊) inputs 30 and 1, Crimson Inferno adds about 0.030 per marked piece to bank `+118`. Crimson Zephyr adds one to bank `+668` only when the count reaches five.
- Both styles, all 32 masks of marked pieces, reduction present or absent and a full or empty opposite armor bank give **256** tests. Neither the opposite bank nor the set reduction supplies a missing flag. The masks used a second unmarked item in each remaining slot.

## Trace both deposits before making a recommendation

Damage Bonus (Agility) `AE3D` uses `+2AC` and curve `4354` at the score. Damage Bonus (Equipment Weight) `267E` uses `+368` and `8E2D` at the absolute weight. They pass through `0x2311860` and `0x2311E18`, followed by `0x59C114` for both HP pools. At grade 6 the agility additions are 0, 2.3, 2.7, 3.1 and 3.7 percentage points at scores 0, 20, 50, 80 and 100. The equipment-weight addition at the same grade goes from zero at 0 to 3.7 points at 500, staying there through 600. Its intermediate values interpolate, including 2.712 at 253 and 2.896 at 299.

These style-0 front contacts use held 9F24, attack 2,613, capacity 503, six status sources, third attribute 50, both grade-6 bonuses and the threshold-50 unlock. The Ii pair is varied together. Armor is supplied without implicit extra set markers. The source-side pool starts at one.

| Marked pieces | Ii inputs | Weight | Score | Effect-bank +118 | Final pool | Physical HP |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 4 | off | 253 | 50 | 0 | 1.05412 | 783 |
| 5 | off | 299 | 50 | 0 | 1.05596 | 785 |
| 4 | on | 253 | 50 | 0.12 | 1.17412 | 872 |
| 5 | on | 299 | 80 | 0.15 | 1.20996 | 899 |

The last jump has three sources, adding 3.0 points from the clan, 0.4 from the score and 0.184 from absolute weight. The total gain on the displayed integer is about 3.1%. In the style-1 control with final capacity 284, 253/284 scores 20 while 299/284 scores 0 despite the extra improvement. The corresponding isolated HP still rises from 631 to 636. That says nothing about the practicality of fighting overweight.

**Coverage.** 56,540 native score calls, 9,090 curve checks, the 256 equipment masks and 1,152 full builds with linked hits. Every build checks the admitted groups, both capacity stages, the two scores, both channels' pools, the unrounded physical result and its final truncation. The items and test levels isolate mechanics. They do not certify natural rolls or timing.
