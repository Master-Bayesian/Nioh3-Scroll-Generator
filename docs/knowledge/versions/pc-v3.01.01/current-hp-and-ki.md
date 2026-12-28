# When 585 poison damage costs nine HP · PC 3.01.01

[Combat reference](combat-research.md) · [Periodic amounts](periodic-damage-and-buildup.md) · [Hit computation](full-contact-and-survival.md) · [Evidence](combat-evidence.json)

At **10 HP**, an incoming poison tick for **585** can cost ten, nine or zero HP. Even the two cases that leave the target at **1 HP** take different paths. A current HP screenshot cannot tell them apart.

| 820/16 · Stone +5 · at 10 HP | Computed | Submitted | Stored HP | Zero state |
| --- | ---: | ---: | ---: | ---: |
| No protection | 585 | 585 | 0 | 1 |
| 持续性伤害不会导致死亡 · group `1362` | 585 | **9** | 1 | 0 |
| Owner flag `+2DC8` bit 53 | 585 | **585** | 1 | 0 |
| Controller `+1060` bit 54 | 585 | 0 | **10** | 0 |

The actor uses the [Mezuki placement](stone-and-enemy-vitals.md) and controlled flags. This does not say that a Mezuki can naturally wear a player's Tenacity roll. The bank, controller and owner are separate. Bit indices start at zero. A positive request can exceed current HP.

## Three checks between a source and a debit

1. **Activation.** With the fixture threshold set to 900, an applied value of 899 produces an object with its active bit clear. At 900 the sequence from `1888CC` through `24FC24` sets bit 0, duration and remaining time. Stop at `24FCDC` before follow-up effects. This input is a control for three specific statuses, not a general threshold for triggering them.
2. **Request.** Reconstruct the relevant object fields, use the original virtual slot `+E8`, and run an elapsed interval from `355B70`. The callback sends a request to `2287BBC`. Tenacity pre-trims it to leave one point. A block can send zero. The latter skips the HP debit at `B0A395`. On the unblocked positive path, `B0A1B4` passes a separate keep-one flag to `A97698`.
3. **Storage.** Let `R = owner+38`. Its maximum, current and flat reduction are at `+18/+20/+28`. For a positive maximum the tested limit from `6F9118` is `min(maximum, max(1, min(maximum − flat, trunc(maximum × factor))))`, with single-precision input `R+38`. An already terminal record refuses further loss. An eligible positive current value can be protected at one, then the limit still applies. The lethal control sets `R+10` and records the requested 585 at `R+40`. The nonlethal stop at `6F90C2` immediately follows the current HP write. It says nothing about later notifications.

### Real group writes

The first 48 controls set the three flags independently. A second matrix calls `6FDB28` for each selected group before running the same schedule. For a receiver at 10 HP, turning on each of these controlled group values gives the following requests **before** Tenacity.

| Selected groups and raw inputs | Fire | Poison | Inferno |
| --- | ---: | ---: | ---: |
| None | 273 | 585 | 999 |
| `2EAD` fire 250 | 204 | 585 | 999 |
| `E166` poison 250 | 273 | 438 | 999 |
| `3832` common 200 | 218 | 468 | 936 |
| All three | 163 | 351 | 936 |

Every combination is run with and without `1362` at raw 1. It writes `D+348`. Fire, poison and common reductions write `D+2A4`, `D+2A0` and `D+2C8` respectively. Inferno's first integer is 1,171. Calculate 80% of **1,171** before the 999 ceiling to get 936. Applying 80% to the displayed 999 would predict 799. Equipment legality and slot requirements are outside the controlled group test.

## Current Ki and the ceiling can move separately

Start at 60 of 100, no previously lost capacity and zero minimum reduction. These rows run **both** debits from `934733` to `9347D4` in the original caller.

| Direct loss | Capacity loss | Suppress direct loss | Current Ki | Available ceiling |
| ---: | ---: | --- | ---: | ---: |
| 80 | 20 | No | −20 | 80 |
| 80 | 20 | Yes | 60 | 80 |
| 80 | 70 | Yes | **30** | **30** |
| 5,000 | 0 | No | −1,000 | 100 |

The relevant Ki object starts at `owner+98`. The tested branch debits `+14` first. Its lower bound comes from option `7E3D` (table 1449, row 788). Current Ki can be negative. The second operation adds a positive capacity loss to `+88`, clamps it between `+8C` and maximum `+18`, and can lower current Ki to fit. The direct loss gate is insufficient to prevent this second change.

Under the supplied controller, command 23 at `25FBB4` accepts either `+A8` bit 41 or `+1060` bit 58 **with a positive timer** at `+1014`. A bit alone or a timer alone fails the control. The separate no-controller path also takes direct loss. See modes 0–5 in `resource-spend.json` (absent, first bit with timer, second bit with timer, second bit alone, first bit alone, timer alone). These are branch inputs, with no inference about a playable skill name.

## Connecting the hit packet

At `932AF6` the ordinary branch loads the Ki terms from `P+22C/+220`, the secondary term from `P+250` and HP from `P+218`. A guard result of one at `P+1E4` selects the alternative at `932D91` with `+264/+258`, `+278` and `+254`. `93411E` converts the HP term to an integer before the call at `93412A`, with `P+28D` supplying a keep-one argument. This is a control-flow join. Intermediate checks can change or consume the amounts. The cached survival decision involving `D+B20` belongs to the [hit computation](full-contact-and-survival.md), separately from the periodic group above.

## Checks and limits

`resource_spend.py` exercises 720 HP and 1,800 Ki combinations. `tick_sources.py` and `tick_spend.py` independently bind the status and the debit. The latter records 198 full-HP debits, 48 flag contrasts and 48 group contrasts, including terminal, suppressed and surviving outcomes. No death animation, stagger, recovery, controller lifetime, save or live run is inferred.
