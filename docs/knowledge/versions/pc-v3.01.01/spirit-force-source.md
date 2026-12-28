# Why two players can start with different Spirit Force

PC 3.01.01 · [Combat reference](combat-research.md) · [Source fields](snapshot-fields.md) · [Ignition](spirit-force-ignition.md) · [Evidence](combat-evidence.json)

**A full gauge is a condition on the individual candidate.** In the ordinary untransformed fixture, the ceiling is 500 plus 10 times the integer Spirit Force bonus and the second progression word. A base of 500, synthetic progression of 1,180 and the learned five-point skill produce 1,730. A full gauge of 1,680 is valid for the same progression with the skill off. A previously lower balance stays lower through a ceiling increase.

## Bind the input before running a rotation

| Source | PC 3.01.01 consumer | Verified contribution |
| --- | --- | --- |
| Archive option `FD20` | `257894..2578AA` | 500 |
| Group `54FE` | `6FE965` adds to bank `+5E4`. `2578BA..2578E1` scales it | 10 per admitted point |
| Player progression tag `07F47DD4` | Player `+E0` to source `+5888` via `71C6FC` | Signed word converted to single precision and added once |
| `C4EE` at learned rank 1, enabled | Passive collection, then the same `54FE` bank | 5 points, or 50 units |
| `AD9C` | Bank `+6E8` | Reads the instantaneous balance to scale damage. No ceiling term |

The original tags are written by `113869C..113876B`. The ordered nine-word player region starts at `+DC`. `319B65..319B93` copies it to a different source object starting at `+5884`. Varying each position separately verified that only position 1 in zero-based order contributes here. The historical PC 2.02 source started at `+5880` and used bank `+598`. Neither displacement is valid for this reconstruction. Read tagged fields with length and occurrence checks. A number in a memorized save offset is insufficient.

The ordinary owner component begins at vital owner `+1D8`. `257820` calls `257A74` at component `+1D0`. It writes the maximum at `+1D4` and clips only a current value above that maximum. This fixture uses the ordinary branch without transformed slots. Its test inputs are finite nonnegative values. A separate full-start policy explicitly calls the bounded balance setter after recomputation. Do not refill the player on a capacity change.

## Which combinations fit

The Governor-General's Saber (`3451`) and Kyo-Oh's Blade (`1A94`) are both ninja katana-class weapons. Hold either and carry the other. Equip the Governor-General's Hat (`5189`), four Sinister Tyrant armor pieces (`87C8 D745 FAF9 B89C`), Sinister Tyrant's Earrings (`F5BB`) and the ninja reduction accessory (`A05E`). Two pieces of Empire's Glory and six of Matchless Resentment now give both the three- and seven-piece rewards. The gear rebuild supplies `AD9C` grade 6 and `F019` simultaneously.

There are ten successes among 256 cases. One of the five armor positions must belong to Empire's Glory, both set blades must be present, and the reduction must be equipped. Either hand order works. Substituting the tested dual swords or talons for the saber leaves only one Empire piece with this split. A third melee weapon cannot fit. This is an exact result for the declared slots and alternatives.

## Immediate damage and spending

`69A814:6A0622..6A0668` skips a negative signed grade. Otherwise it reads the current balance through `18C28C` and `2311210` truncates it to an integer coordinate. Interpolate table `1333`, key `0F25`, at the admitted grade. Multiply the result by `0.01f`, add one and submit it to `59C114`. The grade-6 knots are 0 → 0%, 1,000 → 6.6%, 1,500 → 19.2%, 2,500 → 21.2%, 4,000 → 23.2%. These are curve points. They do not establish that any particular ordinary loadout can reach the top of the curve.

The same contact can then schedule the [Ignition debit](spirit-force-ignition.md) against the untruncated balance. At 49 and 49.5 units the reflection lookup is identical and the requested payment that can be covered differs. At the same current balance, different maxima give equal first-hit damage here. Post-hit credit can saturate at the lower maximum.

| Enabled on the same generated records | 16 hits from 500 | 16 hits from 1,680 |
| --- | ---: | ---: |
| Both effects | 9,156 | 11,067 |
| Ignition alone | 9,121 | 10,550 |
| Balance-based damage alone | 8,480 | 9,808 |
| Both removed | 8,208 | 8,208 |

The lower three rows isolate bank fields on the same equipment. They are causal controls, not independent acquisitions. Either weapon hand gives the same values. This is the coated quick strike `0x60000005d/25042/0`, 12-unit gaps, no additional opponent-class credit, fixed receiver and guaranteed contacts. It is a sensitivity comparison without a combat-duration or Ki-feasibility claim.

## Reproduction

`sf_capacity.py` spans 128 owner and ceiling cases. `sf_source.py` checks 24 bounded tag, source and cap transfers. `credit_stacking.py` includes six off/on/off learned-skill cases. `empire-equipment.rs` obtains six generated records, `empire.py` sweeps the inventory and `empire_charge.py` covers 16 balance and reward interventions. These use disposable inputs only.
