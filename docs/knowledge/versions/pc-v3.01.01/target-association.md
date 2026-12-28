# Which attacker matters to the target?

PC 3.01.01 · [Combat reference](combat-research.md) · [Facing](direction-and-attack-ownership.md) · [Nine-stack Graces](nine-stack-graces.md) · [Evidence](combat-evidence.json)

**There are two questions.** Does the receiver have any marked actor in its eight valid slots? Does it have a mark for this particular attacker? The first changes the tested damage packet. The second controls the first award of Ame-no-Uzume. The following figures come from the same generated seven-piece katana owner, once per condition.

| Receiver context | Forward | Rear | Forward with water | Rear with water | First stack |
| --- | ---: | ---: | ---: | ---: | --- |
| Mark on this attacker | 622 | 746 | 622 + 173 | 746 + 208 | Yes |
| Mark on another actor only | 622 | 746 | 622 + 173 | 746 + 208 | No |
| Both actors marked | 622 | 746 | 622 + 173 | 746 + 208 | Yes |
| Table present, no valid mark | 933 | 933 | 933 + 260 | 933 + 260 | No |
| No table owner | 622 | 746 | 622 + 173 | 746 + 208 | No |

An unmarked receiver with a table and an absent table are different. Clearing, invalidating the handle, changing its generation or resetting the table all reproduce the no-valid-mark row. A comparison that silently removes a table on one side can attribute 311 points to an equipment change.

## Why the two lookups disagree

- `6E1018 → 6E1064` updates a selected slot. `109E990` updates slots for a specified actor index. `6E1034` clears the eight. `peer_states.py` uses the original setters, a controlled target controller, two actor identities and generation checks. The helper does not decide when an AI should engage.
- `931778..93179C` consults `20E748` when the controller provides the table. That lookup accepts **any** live generation-matched handle with `slot+10` set. If there is no such handle, `packet+285` stays set. The lookup that grants the first stack (`2307A14 → 9812A8 → 211100`) resolves this attacker's pointer and tests only that slot. Each slot spans `0x58` bytes with its handle at `+28`. The proximity check near `325607` addresses a different field, `+60` relative to the first slot. It cannot explain the mark here.
- `6A3FDC..6A40CF` selects a single modifier path. For this motion, the no-mark forward coefficient is `CCC1 = 1.50`. The rear case with that flag takes `DC18 = 1.50`. With a marked receiver the ordinary rear path takes `6AFE = 1.20`. The combined rear/no-mark result is 933, well below a compounded 1.8. Other motion classes, modified rear and `+2AD` have distinct paths. The alternate `packet+258` component is stored for audit only. It is not final HP loss.
- The tested coating enters both the physical and elemental calculations. The individual components are rounded at packet materialization. 173 times 1.5 does not determine the new integer in isolation.

## Optimizer contract

Keep receiver-table presence, valid associations, acting identity and orientation explicit across candidates. The plain neutral fixture lacks the table. For an engaged target use a current mark and state whether the contact is from that actor. Make separate calculations for initial and subsequent hits. No association transitions are implied by time, distance, player lock-on or an evade alone. These 36 comparisons give conditional packet values, without estimating the frequency of surprise attacks.
