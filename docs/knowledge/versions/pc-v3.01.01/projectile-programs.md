# From an item to an attack row

PC 3.01.01, build 27649325 · [Reference](combat-research.md) · [Evidence](combat-evidence.json) · [Shared spells](shared-spells-and-slot-order.md)

## Two decisions that change a score

A spell source supplies the attack value. A running projectile chooses which attack to build. Keep both choices and the resulting row through contact. In a controlled Water Shot Talisman trial, the source and attack remain at 78 and 1,307. An explicitly linked receiver gives 862 elemental damage. Omitting that link silently produces 250 physical damage. An optimizer must reject an unresolved receiver, even when the numerical result looks plausible.

For a second control, fix the spell input and two competing sources at rarity index 3. A at level 150 +0 and B at 100 +5 both score 153 for selection. A gives 1,187 HP-channel damage alone, B gives 1,133. Placing B first changes the result. Raising B to +6 raises its isolated damage to 1,135 but wins the shared slot at score 154, reducing A-first damage by 52. This holds for the specified constructed equipment and target. This is a useful failure case for a search algorithm that assumes every upgrade improves a loadout. The seven permutations at each of seven settings are in `spell-swap.json`. Preserve the six physical Yin positions during a two-Yang search.

## Resolving a projectile

1. Match the type at item row `#282 + 0x120` to `#758 + 0x14`. Keep the item, spell key, prototype and member distinct. A member can serve multiple prototypes. There are 303 matching items, 100 distinct types, 114 items with a program and 95 whose program contains a direct collision-add call.
2. Decode instruction boundaries, indexed native calls, branches and subroutines. All 357 members contain 418,811 instructions and 736 attack-add sites in aggregate. The 624 scripted prototypes among 1,655 reference 308 members. They account for 374,618 instructions, 51,829 native calls, 7,812 subroutine calls and 43,340 branches. A direct call occurs in 260 linked programs serving 546 prototypes. Of 663 linked sites, 661 take one of 481 immediate row IDs. The remaining two take a computed value in member 315. The catalog is an index of possibilities.
3. Execute a bounded type switch with the original interpreter at `0x60dd0`. A name-resolved callback table and supplied object state lead through `0x3f490c`, `0x3f4940` and `0x4ee180`. Check the row pointer at `0x4ee49c`. With a successful fixture shape allocation the writer continues through `0x4ee9f8` to `0x4eeac8`. A rejected allocation never supplies a contact. The fixture controls placement, allocation and the explicit receiver link. It does not establish a world collision.

| Member | Prototype or input | Selected global rows in input order |
| --- | --- | --- |
| 230 | Fire 224, water 225, wind 226, lightning 228, control 227 | 519, 520, 522, 521, none |
| 178 | 115, 116, 117, 118, 119 | 396, 397, 398, none, 400 |
| 168 | 54, 55, 206, 207 | 17, 17, 53, 54 |

Rows 519–522 differ at a single byte, `+0x20`. In numeric row order the element keys are 0, 1, 2, 22. Each has a raw physical, elemental and Ki tuple of 0, 50, 100, with source byte 78 at `+0x98`. These raw coefficients cannot be added to the final HP result. `shot-program.json` and `shot-commands.json` pin the dispatch and command tests. `shot-bridge.json` has 24 construction trials, 14 additional Water Shot controls and the missing-link control.

## Familiar commands

| Familiar | Item | Selector | Prototype | Standby | Shot, parent marker zero | Shot, marker ±1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fire | 1920 | 0 | 663 | 543 | 544 | 396 |
| Water | 1984 | 1 | 1285 | 545 | 546 | 397 |
| Lightning | 1985 | 2 | 1286 | 547 | 548 | 400 |
| Wind | 1986 | 22 | 1474 | 717 | 718 | 398 |

These are 24 interpreter trials. The status source, base timer of 1,800 game units, timer modifiers, four-slot occupancy, action commands and eventual collision command are separate checkpoints. A controller that issues a command has not yet established aim or contact.

Across 12,210 actions, 366 have 374 references to commands 10233 and 10234. Eight rows issue two requests, 15 have no direct attack. One command-bearing action lacks the tested bit 41. Scanning only hit rows or only that bit loses cases. In the all-occupied active fixture, draining 10234 and then 10233 separately visits two slots. Combining the two flags before one drain visits one slot. Keep the drain boundary in the event order.

The fixture records 180 timer trials, 160 slot states, all 16 activation masks and 320 controlled drains in `familiar-cast.json`, `familiar-status.json` and `familiar-trigger.json`. The attraction radius, contact frequency, release time, aim, deletion and re-entry determine encounter totals. They remain outside these tests. Use an explicit contact schedule for conditional comparisons and leave unscheduled extra hits out of automatic rankings.
