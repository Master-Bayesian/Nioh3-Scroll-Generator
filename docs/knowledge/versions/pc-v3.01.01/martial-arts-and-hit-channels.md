# A weapon selection and a hit are different records

PC 3.01.01 · 3.1.1.0 · [Evidence and notation](combat-research.md) · [Selected data](combat-evidence.json) · [Equipment and sets](equipment-group-and-set-pipeline.md).

## Decision

At a fixed equipped enhanced art, **different contacts can receive different channels**. With 剑气 (`0x60C7`) equipped, a 剑气 contact gets a Ki term. Its 乱迅剑 (`0x454C`) follow-up gets physical and elemental HP terms instead. Two other selected entries carry the Hell flag. That flag takes precedence in the tested component, even when both packet booleans are set. A menu badge or a single enhancement weight per action loses information.

These results identify the destination and size of the *term*. The outcome also depends on the hit's starting values, existing bonuses, other reductions and whether a contact is made. A synthetic match of two IDs establishes a branch, without proving that the attack can be performed under a particular loadout.

## Reconstruct the selector

Archive 03 ordinal 351 holds 1,191 rows, stride 196 bytes. Join skill ID `u16 +0x18` to the flags at `+0x1C`, parent `u16 +0x24`, three child references `+0x70/+0x74/+0x78` and family byte `+0xAC`. Retain the distinction between a nonzero parent and being listed by another row. The list of children has 60 unique nonzero keys, some shared by several parents. The controlled ordered tree used the first parent for a shared key. The selector needs only a nonzero result from `0x1DC2F88`.

- The family lookup `0x31AD98` maps 596 melee templates in ordinal 282 into 16 families using the token at `+0x58`. Five other mode-1 templates return `0xFFFFFFFF`. They are retained separately.
- At `0x25096A8..0x2509735`, preallocate the vector and iterate the original selector with each valid family and the invalid result. The emitted order equals archive order filtered by family, at least one of flag bits 20 and 21, and absence from the child lookup. There are 407 flagged rows. Removing 53 listed children and one outside the melee families leaves **353**, with 269 physical/elemental and 84 Ki flags. This is a candidate loop before any subsequent draw or mode restrictions.
- The packet emitter `0x931878..0x93195D` supplies three bytes. With the held-record path enabled, `+0x29A` reads equipment `+0x18` bit 20 (Crucible), `+0x29B` reads the hit skill's bit 15 (Hell), and `+0x29C` checks equipment `+0x12` (enhanced art) against the mapped skill, its parent or a key listing the mapped skill as a child. `0x40BA` maps to `0x578B` in this path. A zero skill is excluded. A mere match of equipment `+0x10` does not force `+0x29B`. The 43 tagged records and the 43 keys from ordinal 827 agree here. This test is independent of whether an editor allows a particular pair of fields.
- At `0x6A4101..0x6A4214`, Hell takes the first branch. Otherwise an enhanced match resolves the mapped row's parent when present, reads that row's two mode bits and uses the resulting channel. Bit 20 reads option `0xB6EC` (1.50) for both physical and elemental. Bit 21 reads `0x2D09` (1.20) for Ki. A factor of 1.50 adds 0.50 in the positive lane at this point.

### Five choices with mixed channels

| Selected Ki entry | Linked physical and elemental entry |
| --- | --- |
| 上踢 `1695` | 断潮 `7267` |
| 周天发止 `4016` | 群狼 `23EF`, 群狼　贰 `F771` |
| 金城汤池 `4D48` | 屠龙 `278E`, 屠龙　贰 `FBCA` |
| 暗影剑 `5646` | 暗影朗月 `6CB8` |
| 剑气 `60C7` | 乱迅剑 `454C` |

Hexadecimal keys are the reproducible join. Across 585 selection/contact pairs covering 568 contact IDs, 459 reached the HP branch and 120 reached Ki. Four matched contacts produced no enhanced term, including 逆波　贰 (`970E`) and 捕缚　贰 (`B539`). Two were preempted by Hell. Among **self** matches, 265 reached HP and 84 reached Ki. All four self-match exceptions also lacked another enhanced contact in this candidate mapping.

| Selected entry | Why the enhanced branch adds nothing on its own ID |
| --- | --- |
| 旭光 `0606`, 地杀 `6EB6` | Hell takes precedence. The physical Hell factor still applies. |
| 斩钉截铁（重） `CCF6` | Resolves to `7883` with neither enhancement mode. |
| 震霆（雷） `5E25` | Resolves to `99AF` with neither enhancement mode. |

This identifies an exception worth testing on a natural drop. It does not establish that these four choices are all obtainable in normal play or that an art has no other effects.

## Familiarity and conditional bonuses

`0x716B38` evaluates five thresholds from `0x3464` using raw familiarity, one hundred times the displayed coordinate. `0x25078D4` evaluates `0x4058` at the clamped tier minus one. These **physical-only** factors require a qualifying Hell Martial Art in the rank-5 branch. Ordinary enhancements use the separate HP or Ki rule above. Applying the 1.50 enhancement again to 2.10 would double count the choice.

| Hell branch · familiarity | 0–299 | 300–549 | 550–749 | 750–899 | 900–998 | 999 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Tier | 0 | 1 | 2 | 3 | 4 | 5 |
| Factor | 1.50 | 1.50 | 1.65 | 1.80 | 1.95 | 2.10 |

The first tier transition changes the index before clamping and leaves the factor unchanged. Six rarities were sampled immediately below, at and above the thresholds, with 6 and 255 as invalid controls.

The following rows describe local branches with the enclosing attack path open. All six groups were fed through the dispatcher at raw 200. Each corresponding bank value was checked as 0.20. `0x69D146`, `0x69E057` and `0x69E607` were then exercised with all 1,191 skills × 2 weapon states × 2 packet tags.

| Group → bank offset | Additional condition | Channel in this block |
| --- | --- | --- |
| `B762 → 2C` | No Crucible, no Hell and packet `+0x148` differs from `0x3C2E` | Physical and elemental |
| `1A25 → 17C` | Crucible | Physical and elemental |
| `2F6E → 34`, `DF90 → 30` | Same as `B762` plus martial classification | Physical and elemental, then Ki respectively |
| `5049 → 1C`, `80BD → 18` | Martial classification with nonzero parent and no Hell | Physical and elemental, then status respectively |

A nonzero skill and a clear byte at row `+0xB9` gave 798 martial entries here. The second classification has 165 entries. The variation branch can still fire on a Crucible weapon.

### Arts Proficiency gate · 琢技

`0x69E707..0x69E858` tests a **positive** packet `+0x178`. An admitted term joins the physical and elemental lanes. Group `0x62C5` reaches `D+0x168` and adds its own value in that path. With input 0.25 and this single raw-200 benefit, both neutral lanes become 1.45. With a zero input both stay 1.00. Companion groups `4BBD`, `869D`, `9BE7` and `BD23` affect Ki, elemental, status and an eligible meter respectively. All 32 subsets were compared with the gate both closed and open. These fixtures check the consumer. They do not explain when the producer first supplies a positive input for an actual player.

The [previous Atago Iai observations](../pc-v3.00.02/atago-gongen-iai.md) belong to a different binary. The local branch has been verified again. Those displayed hits remain historical.

## First materialized hit packet

`hit.py` starts at `0x6A4101` and stops just before `0x6A4901` in `0x69A814`. Starting damage is supplied. Each pair holds a positive lane and a separate reduction lane. For each factor at least one, add the excess above one to the first lane. Otherwise multiply the second. Multiply the hit component by the product of the two lanes. Keep the single-precision order. Packet inputs start at `+0x158`. Different components are separately rounded, gated and capped.

| Output | Counterexample | Result at the stop |
| --- | --- | --- |
| Physical `+224`, elemental `+228`, total `+218` | 1.9 physical and 1.9 elemental | 1 + 1 = **2** |
| Same | Two eligible positive 0.1 components | 1 + 1, or 0 + 0 when the minimum is disallowed |
| Same | 1,000,005 physical and 1,000,002 elemental | Each caps at 999,999, total 1,999,998 |
| Physical | An enabled target-HP override supplies 1,050,000 | 1,050,000 replaces the capped physical value |
| Ki `+220` and guard `+22C` | 8,000 and 4,000 | **6,666 + 3,333** after the shared 9,999 limit |
| Same | 80 + 40 versus 100 remaining, damage-row bit 14 set | 66 + 33 in the first packet, one below 100 |
| Elemental | 14 after truncation, same 80 + 40, bits 35 and 36 set | 140 at 100 Ki, 14 at 121 Ki |
| Status `+238` | Packet `+28B` set | The three HP/Ki components can be zero while guard and status survive. `+2AE` clears all five in the fixture. |

Bits 14, 35 and 36 and the signed field at `+0x88` are relative to the damage row pointed to by packet `+0x190`. At the break check, row bits 35 and 36 multiply the truncated elemental component by 5 and 2 respectively. This occurs after the ordinary cap. A synthetic combination of flags need not occur in a shipped action.

For a target of the tested type 1, the maximum-Ki contribution `+0x250` starts from combined Ki and guard. A positive signed damage-row field `+0x88` overrides the rate in hundredths. Otherwise packet `+0x13C` checks masks `0x40`, `2`, `1` in that order. All three select 0.10 in this build. The default selects zero. The branch for only the target condition at `+0x8AC` multiplies by 1.4, nonpositive Ki alone by 2.5, both together by 4.0. It then applies the supplied receiver multiplier and any enabled extra factor. In a type-0 control the destination retained its sentinel. A skipped write should not be recorded as a measured zero.

### Evidence boundary

`arts.py` checks 3,847 emitter cases and 4,764 consumer combinations. `selection.py` additionally runs the selector and the 585 positive links, 4,764 conditional cases and 64 Arts combinations. `hit.py` checks 4,356 complete seven-output vectors at the stated stop, including 1,058 skill-linked trials and 1,200 fixed-seed combinations. These counts overlap in subject and must not be summed into distinct natural attacks. The world and actor inputs are synthetic. The first packet precedes later rewrites, including code at `0x6A49E3` and `0x6A4D1E`. Do not quote a final HP loss, an entire move total or a best-weapon ranking from this stage alone.
