# Arts Proficiency · PC 3.01.01

**What makes the first art stronger?** The fifth attribute (技, Skill) supplies a base bonus. The history of completed moves adds to it. With the same stat, a first Iai and a later Iai can therefore carry different attack values. With 秘奥·武士, leaving 紫电 (Flash Attack) adds twice the usual history weight. Repeating it after it has already been recorded adds nothing in our retained-object test.

[Combat index](combat-research.md) · [Iai example and order test](atago-iai-and-followups.md) · [Versatility](versatility-and-hit-order.md) · [Compact evidence](combat-evidence.json)

## Recover the base

Start with an empty equipment projection. Vary only input 5 and run the actor builder, an eligible action, activation and the attack constructor. For each input from 1 through 999, the stat at `STAT+1BC` matched the unsigned halfword at offset `10h` of table 455. The first packet agreed within 0.0000005 with the following expression. The high end is a stress test of the reader, with no implied character-building entitlement.

```
first = 0.10 + curve_EACD(STAT+1BC) - 1
packet[178h] = first + min(0.10 × sum(stored weights), limit)
```

| Raw Skill | Internal stat | First packet addition |
| ---: | ---: | ---: |
| 1 | 8 | 10.00% |
| 88 | 576 | 34.40% |
| 129 | 612 | 35.30% |
| 130 | 614 | 35.35% |
| 199 | 640 | 36.00% |
| 200 through 999 | 642 | 36.05% |

Linear table 228, key `EACD`, has knots 10 / 200 / 400 / 600 / 800 with values 1 / 1.10 / 1.20 / 1.25 / 1.30. The builder never reached the final knot here. A field of 0.344 is reproducible at raw 88 in this neutral first-hit experiment. This cannot recover an earlier player's allocation from a recording with unknown gear and history.

## Which actions count?

1. The action gate at `18BC18` uses the key at action `+DC`. In a nonnegative field the branch-zero rule with bit `0400h` at `351+1C` or either exception `457F`, `8677` passes. A negative field instead uses action `+F8` bit 21. All 1,191 direct rules were checked with the ordinary field, including 488 positives, plus four sign/flag controls.
2. In Samurai style, the block `3DD767..3DD7D3` reaches `7C58C0` on positive signed physical **or** elemental potency. With a local owner, eligible Iai, a 100-point maximum and the required world condition satisfied, 100 armed the state. Neither 0 nor 99 did. Zero/zero and negative/zero did not start it. A disabled owner (`+AB94 = -1`) reached the positive hit path without constructing anything. Thirty controls cross all three meter values, both owners and five potency vectors. Meter filling and collision detection precede this test.
3. The producer creates source `7011`, table 129 row 27, type `36D8`. Follow `7C5AE4 → 6FA2A8 → 6FA3D8 → 6FAA08`, the virtual table at `3C30A70` and insertion via `6F9F8C`. The first hit already sees the active state with an empty history. A positive-effect counter alone cannot supply the history.
4. `6FC954` publishes the transition. Event 11 reaches `6FB094`, then `6FB92C` and the `AE7700` callback with cold code at `1C5F364`. A changed, nonempty previous pair can enter the ordered tree at `object+98`. Count at `+A0` counts entries. The node stores a skill at `+1C`, signed discriminator at `+20` and float weight at `+24`. A previous pair can contribute once while it remains present. A direct callback can distinguish the same skill and two discriminators. Four action-level controls show that when the transition producer supplies the incoming discriminator for the outgoing record, changing that input alone on the same art fails to add a second entry. Do not infer a weapon-swap bonus.
5. `6C3DEC` and cold path `1BD8496` read the accumulated weights. The primary and secondary packet keys at `+136/+138` were produced separately. Only the primary was populated on this sword route. The multiplier becomes part of the two damage pools through `+178` (`0x69E707` adds `packet[178h] + D[62C5]` whenever `packet[178h] > 0`, without excluding `hit.uses_unarmed` bit 39 or bare-handed token `0x3C2E`). A packet produced while the Arts Proficiency state is **not primed** (not armed by a full meter, or in Ninja style) has zero in `+178`. History weights are added only when `0x6C5B6C` (`param+0xDC >= 0`, i.e., skill-bound martial arts) or `0x6FCF44` (`0x15CC`/`0x62CC`/`0x7BD5`/`0xE01E`) passes; eligible strong attacks with negative `param+0xDC` (including Samurai bare-handed strong attacks whose `param+0xF8` bit 21 passes `0x18BC18`) receive only `first + D[62C5]` with zero history bonus.

| Condition | Nonzero key in the direct callback | History limit | Base duration |
| --- | --- | ---: | ---: |
| Without `FA29` | One per unique pair | +50 points | 50 |
| With `FA29` | Byte `351+C0` per unique pair | +100 points | 60 |

The weights were read and exercised twice for every direct rule. There are 1,173 ones, 17 zeros on passive rules and one two (`44AC` 紫电). The callback was deliberately invoked for entries the ordinary action gate would reject. A zero-weight passive is not an executable attack. Duration is in the reader's own time units.

## How long does it last?

The six clock experiments cross `FA29` off/on with `D+8C4` at zero, +0.25 and −0.25. Positive values scale the timer, giving 62.5 and 75. Negative values left it at 50 or 60. A qualifying action refreshed the timer through `7C5700`. After switching away, subtracting exactly the full duration took the timer to zero. One further unit made it −1. The next update issued a removal request. An immediate repeat could also consume the meter and request removal.

**Removal requests and object lifetime are separate observations.** The constructor set byte `object+50` to one. In the retained local list, `6FB888` rejected removal while that flag and the source flags were present. After changing that byte to zero as a control, `6FAFDC` reached `6FAE70`, removed the node and requested one destruction. The normal live owner of the flag transition is unresolved. The retained-history sequences exclude phase changes, animation timing, interruptions and automatic cleanup.

## Reproduction

The delivery's `arts_stats.py`, `arts_state.py` and `arts_contacts.py` use `polish.py` with the pinned image and archives. The fixture binds a local actor, a registered world entry, two status lists, an external handle, an isolated allocator and explicit event ordering. It restores transient slots and compares the equipment window after activation. Allocation, telemetry and destructor boundaries use controlled substitutes. Records are `arts-stats.json`, `arts-state.json` and `arts-contacts.json`. The separate order comparison documents which records supplied each number.
