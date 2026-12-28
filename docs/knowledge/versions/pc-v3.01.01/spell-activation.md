# Spell activation, empowerment and recovery · PC 3.01.01

[Combat reference](combat-research.md) · [Preparation](prepared-rebuild.md) · [Command interactions](peak-commands.md) · [Evidence](combat-evidence.json)

**An eligible spell can damage, empower, consume and later replenish a charge in separate steps.** A set bonus alone does not establish that a candidate can do all four.

## Two sources on generated gear

`spell-equipment.rs` sweeps the 65,536 seed domain for each of 18 R5, level 200 +30 reward requests. `spell_sets.py` checks the returned effect order against the reconstructed record before assigning disjoint synthetic identities. The two samurai families each have nine available pieces. All 1,024 subsets produce 1,023 distinct inventories including one shared empty layout. The reduction comes only from `4987` in slot 9, with `53D4`. Six physical pieces with that reduction meet an effective seven. Six without it fail.

| Set marker | Effective count | Group | Grade field on the pointed bank | Full owner power | Source to status |
| --- | ---: | --- | --- | ---: | --- |
| `BABD` | 7 | `8505` | `+728` | 628 | `1C6 → 1AC` |
| `0124` | 6 | `A180` | `+BE4` | 558 | `2E7 → 4E` |

Both witnesses resolve grade 10. Check the signed grade on the bank reached via `STAT+7C0`. Reusing the former version's offset reads a different value. The fixture installs individual preparation donors after the stat rebuild to isolate the cast input. Compare only within a column for marginal gain.

## What changed on the next katana hit

| Item | Capacity | BABD total | 0124 total | Matching set's contacts to one return |
| --- | ---: | ---: | ---: | ---: |
| `10DE` | 5 | 1,033 | 940 | 7 |
| `D247` | 4 | 1,408 | 1,280 | 8 |
| `D138` | 6 | 930 | 845 | 7 |
| `CBC3` | 5 | 1,011 | 884 | 7 |
| `DA70` | 3 | 622 | 808 | 9 |
| `F004` | 4 | 622 | 808 | 8 |

The initial hit is 622 except `D138`, where the weapon is rebuilt at raw familiarity 30,000 and scores 626. `CBC3` includes a second channel, 706 + 305 on BABD and 622 + 262 on 0124. `DA70` and `F004` include the local use notification only. Neither result establishes a summoned entity hit or a separate Berserk activation.

1. `A81280` checks use. `348B00` reads effective familiarity. Integer division by 100 precedes the `CA71` threshold of 300 for `D138` and `6548`. A blank record or suppressed bit 23 fails. The 30 controls include raw 29,999 versus 30,000. The on-weapon attack changes from 2,613 to 2,616. At 30,000, 60,000 and 99,900 the successful BABD casts score 930, 949 and 992. The local owner retains familiarity when both statuses expire. Weapon swap, global cleanup and save persistence are untested.
2. `186F7B..187071` receives an admitted action, an item at agent `+9B0` and a positive quantity at `+9B8`. It executes `A80E84` followed by `A80490`. An isolated notification for `10DE` gives 706 on BABD, versus 1,033 for both steps. Test the trigger separately from the spell. For BABD the `DCF1` grade curve evaluated at 628 gives an observed multiplier near 1.1355. For the active 0124 summon donor the result is 1.3. Both feed `H+78` and `H+7C`. The status stores its source and the actual item key.
3. The ordinary use path enters `240AC6C → 240AA08 → 347ECC`. Its low-byte return of one accompanies a decrement. A controlled preservation draw enters the zero return path while the trigger still exists. Capacity and current quantity remain distinct.
4. `spell_return.py` runs the original `9324CC` prefix on each subsequent contact. On the unguarded branch with `+2AE` clear, `582118` reaches the two statuses' virtual `+A0` callback at `2319328`. With packet `+288` enabled, the signed physical motion at `[packet+190]+10` contributes `motion × 0.01 × 500`. Motion 26 yields 130. Type `3C2E` multiplies this by 2.4 in the controlled packet. The cast, contact selection and actor are kept separate.
5. `2316824` sets `+B4` to `450 + 2000 / max(1, capacity)`. If the item has bit 19 at `+108`, apply the selected multiplier, 3.9 in both current rows. Retain binary32 operation order. Progress `+B0` saturates there. `231FE70 → 250A880 → 347ECC` adds at most one to the keyed preparation row and clamps at capacity. The completion byte `+B8` stays set even at full capacity. Two further contacts do not pay again. The status still exists after one time unit.

## Reproduction boundaries

`spell_catalog.py` joins 219 consumables to the two notification families using the item flags and categories. The extra 16-byte row match in member 585 is a structural candidate without loader proof. `spell_trigger.py` covers 36 rows plus 12 repeats in reverse. `spell_return.py` covers ten runs and 96 contacts including ineligible motion, blocked routing, low quantity and a preserved use. These checks hold time fixed during the contact sequence. Actual animation admission, interruption and contact cadence require separate evidence.
