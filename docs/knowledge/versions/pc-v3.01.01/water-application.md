# The hit that saturates a target · PC 3.01.01

[Combat reference](combat-research.md) · [Target status and counts](receiver-status-and-counts.md) · [Placement inputs](enemy-placement-and-levels.md) · [Buildup initialization](periodic-damage-and-buildup.md) · [Evidence](combat-evidence.json)

**The crossing contact keeps its old damage.** A separate award can see the crossing on that very contact. A score that changes the damage retroactively, or delays the award until the next attack, puts the bonus on the wrong hit.

## Timeline on a real generated equipment set

Use the seven-piece Owatatsumi configuration from `combat_sets.py`, the same active katana and one water command. The ordinary contact selector is `0x600000184/25036/0`. The source already has the receiver association in [Target association](target-association.md). The counter begins empty. No remapping of a weapon's damage, threshold bit or attack-side state is needed.

| Receiver | Water per hit | First crossing | Damage through crossing | First later hit | Pending / active rate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Constructor control | 11.33730 | 9 | 842 | 1,251 | 0.2 / 0.1 |
| 741/4, level 565 | 8.31402 | 13 | 734 | 1,096 | 0.2 / 0.11 |
| 741/0, level 565 | 7.55820 | 14 | 751 | 1,111 | 0.2 / 0.11 |
| 146/50 | 2.26746 | 45 | 414 | 624 | 0.2 / 0.11 |
| 34/40 | 1.70060 | 59 | 338 | 529 | 0.26 / 0.143 |
| 688/34 and 688/35 | 0 | No gain | 33 | 33 | 1 / 1 |
| 820/16 and 1186/38 | 2.26746 | 45 | 462 | 703 | 0.24 / 0.132 |

Values above show per-contact totals. Both 741 placements use the explicit training level. The six other profiles use their recorded default resolution. All eight use a gap of 15 simulation units, an immediate update for registration, and the target's own scalar parameters. The constructor control uses one update per hit. A zero first gain ends the test without inferring immunity on every attack. These are separate accepted-hit benchmarks with a fixed coating and no HP depletion, movement, player hit stun or task scaling. The cases with long sequences make the threshold measurable even when a real enemy could die first.

## Reconstructing one transition

1. Keep the attacker's and target's entity, vital owner, stat block, bank, status container and ailment index separate. For the receiver, the vital owner points back to the entity. The index starts at owner `+34D0`. Its `+8` holds that owner. `1748F0` must resolve the original target. A missing owner admits a buildup number but loses the threshold at `B0D260`. A separate 11-contact negative control stays at 842.
2. Supply the 21 registered entries and verify all ordinal lookups with `189FC0`. `3206C0 → 3206F0 → 320754` refreshes 20 entries, skipping index 14. The source row starts at incoming stat `+224 + 32 × ordinal`. For water, row `+04/+08` populate record `+14/+18` through the cached rates and row `+1C` supplies `+38`. Never keep the constructor rates after a placement reload.
3. Score the current contact against the existing status. `932B03..932B53` reads the ordinary pair at packet `+230/+238`. The separately isolated `932D9A..932DFF` reads `+268/+270`. The alternate probe verifies only the input selection. It does not establish when guard or collision code selects it.
4. `934DCA..9350DA → A580D4 → A581D0` deposits the selected amount on the record. Check the source actor, packet and channel identity at the callee. The record holds the running single-precision gauge at `+0C`, threshold at `+10`, refreshable grace timer at `+90` and mode at `+00`. `189304` asks whether the pending record meets its threshold. Packet `+2B4` can now be one while the active flag on the object is still clear.
5. Settle resource credit first. `188DC0 → 1888CC` updates the target list. The pending path visits `2506D0 → 251108` with command `37A` and creates key `22F`. `24FC24` activates the pending object. `1877D8 → 210440` then makes its receiver modifiers effective. On the constructor control the crossing still yields 622 physical plus 220 water. The next evaluated contact yields 978 plus 273.

## Delay, refresh and removal

At 741/4, a 40-unit deposit followed by 60 reaches 100 at gaps 0, 1, 23, 119 and 120. At 121 a single 0.2 decrement prevents crossing. At 124 four decrements have occurred. The probe uses repeated one-unit updates. A further unit reaches the threshold in every case. Asking twice before updating can return true twice. After confirmation it returns false. A solver must consume the packet event once.

At full gauge with no further contacts the tree loses `22F` on update 910. The channel still reports active with a nonpositive remaining amount until update 911. An independent damage read during that boundary already gives 734. A fresh hit on active update 200 adds 8.31402 without a second award, postponing the record reset to 986. At 34/40 the corresponding reset is 701. After complete removal, a second identical cycle matches the first, including hits 13 and 59. The observed water runs did not access the record's `+1C..+2B` region after initialization. They supply no universal adaptation rule for bosses.

## Reproduction

`channel_contact.py` exercises the two readers, the absent-owner control, no coating and a complete repeat. `channel_cases.py` checks 223 deposits across the eight placement profiles and seven delay boundaries. `reapply.py` runs three single-step expiry and second-activation controls. Keep fixed target projections for a theoretical equal-conditions comparison separate from this timeline. Each requires its own initial condition and acceptance tests.
