# When a temporary element costs damage · PC 3.01.01

A temporary coating competes with the weapon's existing element. Evaluate the unchanged weapon as a candidate. On the same generated sword and the same three-row attack, the regular water item loses **505** total damage. A high-level donor gains **9**, despite losing 20 on each of the last two hits.

[Research index](combat-research.md) · [Source selection](shared-spells-and-slot-order.md) · [Scene keys](optimizer-scene-index.md) · [Evidence](combat-evidence.json)

## Paired contacts

These numbers are direct, pre-settlement contacts on a controlled target. The slash separates physical damage from elemental damage. The same scorer, owner rebuild, attack rows and target are used for all three columns.

| Contact | Existing water | Water amulet | Yin water spell |
| --- | ---: | ---: | ---: |
| Mid quick, 25036 / 0 | 573 / 108 | 573 / 160 | 573 / 242 |
| Crescent Moon, 25281 / 0 | 771 / 279 | 771 / 218 | 771 / 328 |
| Crescent Moon, 25281 / 1 | 1,433 / 637 | 1,433 / 415 | 1,433 / 617 |
| Crescent Moon, 25281 / 2 | 1,146 / 637 | 1,146 / 415 | 1,146 / 617 |
| **Crescent Moon total** | **4,903** | **4,398** | **4,912** |

The mid quick example starts at water potency 34. The amulet supplies 30 and still raises elemental damage. The temporary path sets packet bit 28 at +13C. A substitution that changes only the potency field loses this distinction.

The fixed library contains 155 direct contact occurrences, including current/peak duplicates. Each of eight items was applied separately. Each regular item improves 133, lowers 18 and leaves four unchanged. Each tested Yin source improves 147, lowers four and leaves four unchanged. The four unchanged occurrences are rows 25358/0 on resource `600000184` and 25050/0 on `6000000FD`, each used twice. These counts describe the particular weapons and target. They are not a distribution over player builds. The comparison isolates coatings, so the peak-labeled variants do not receive their other peak buffs here.

## Resolve the source before scoring

All IDs in this table are hexadecimal. Selectors are decimal.

| Element | Amulet / command | Yin item / command | Donor core | Selector | Status |
| --- | --- | --- | --- | ---: | --- |
| Fire | `F481 / 2FB1` | `D810 / 3AE8` | `9562` | 0 | `279` |
| Water | `304E / 52D9` | `CBC3 / E208` | `BD34` | 1 | `274` |
| Lightning | `C389 / 0618` | `F450 / 1E09` | `9031` | 2 | `325` |
| Wind | `72BC / C3EB` | `F36A / 32CC` | `D66C` | 22 | `328` |

1. Join item +152 in archive 03 member 282 to an actual item key. Follow the command keys at +114, +118 and +11C to member 1112. The ordinary and Yin commands share their element opcode but differ in their scaling operand.
2. Only consider available sources. The six Yin slots remain fixed for a two-Yang search. The lookup for a missing key can return a default level. That value conveys no ownership or charges. The original ranking at `2311A8C` retains the first highest-scoring donor. In a tie at 1,199, reversing level 200 +99 and level 197 +100 changes the effective level from 209 to 206 and the coefficient from 1.312 to 1.308.
3. For a regular amulet use coefficient 1. For a supplied Yin item use `230CEC8 → 1DCF01C`. Add the two 16-bit fields from the selected level and enhancement rows of member 1359 at +4E and +50, then scale by 0.001 in single precision. The +50 field is zero through the tested enhancement range 0 to 120. Enhancement still matters in donor selection.
4. Let J be the selected player's integer input at STAT+1C4 and k the coefficient. Amulet potency is 30. Yin potency is `trunc(30 × k) + trunc(0.01 × J)`. Base duration is `trunc(1800 × k) + 0.01 × (5 × J)`. Keep the integer truncations separate and preserve f32 operation order. In the rebuilt sword control J is 558, k is about 1.312 and the two potencies are 30 and 44. With the tested duration multiplier at STAT+1AC, the timers read 2039.02246 and 2664.81787. Other status and item modifiers must be preserved.
5. Follow the command body through `230BDD8`. It registers a type-2 object. The ordinary update through `210440`, `355B70` and `231B178` publishes the selector and potency to the owner's status block. Without a weapon the tested update sets the timer to zero. Checking only the just-written selector would miss this cancellation.

## Refresh and eligibility

With a fire duration of 1,800 and potency 30, a second fire application at 1,799 fails even at potency 39. Equal and longer timers replace it. A shorter water, lightning or wind application at 100 also replaces it. A negative prior timer resists a positive same-element application. An incoming zero can be accepted while the zero-tick read still carries the old value. Do not treat insertion success as a scored hit.

At `4EF734`, require a valid applied selector. The two exclusion bits 38 and 39 on the hit row prevent inheritance. A further branch through `ACBD9C` checks the type-2 object at +398 and its byte +CA. When set, a row byte at +20 of at most 28 prevents the override. The eight command cases used a clear byte. The generated packet at +14 and +18 and the temporary flag were checked before the original parent calculated both channels.

## Reproduce

`coating.py` checks 64 command inputs and nine exchanges with the original constructor, status update and deletion path. A local arena owns memory after the original destructor. `coating_contact.py` checks donor identity and order, then scores 1,240 contact occurrences using the current native instruction ranges and the inventory digest from `scene-direct.json`. The [evidence file](combat-evidence.json) records samples under `temporary_element`.

These are accepted-contact comparisons. Donor selection was performed after the equipment rebuild to isolate it from separate donor passives. The test does not spend consumables, infer inventory from a command key, simulate cast times, or establish when an elemental ailment reaches threshold. Projectile inheritance requires a separate check.
