# Why did one of the six loadouts win?

PC 3.01.01 · [Combat reference](combat-research.md) · [Capacity and gear](spirit-force-source.md) · [Ignition](spirit-force-ignition.md) · [Water application](water-application.md) · [Evidence](combat-evidence.json)

**On the six generated choices, the winning roll beats the baseline by 1,147 damage. Only 108 goes away when its status-triggered Spirit Force gain is disabled.** Its other lines let the player pay for four more contacts and hit harder. A headline attributing the whole improvement to recovery would mislead players.

## Recompute after each change

All six candidates use the seven-piece Matchless Resentment reward. Hold the water-coated ninja dual swords for the Water Sword, Water route or the water-coated talons for Ranretsu, Ren. Start with full Ki (1,149) and a 500-unit ordinary Spirit Force gauge. Use 741/4 at level 565, distinct comparison classes and the nominal contact clock. The baseline and winner differ in multiple equipment records. Mask tests below then change one bank field at a time on the **same winning records**. The masks are experimental controls.

| Change on the winner | Water Sword, Water | Ranretsu, Ren |
| --- | ---: | ---: |
| All enabled | 9,455 over 48 | 15,005 over 54 |
| Clear generic status credit | 9,347 over 48 | 14,955 over 54 |
| Clear martial art Ki saving | 8,840 over 44 | 13,915 over 50 |
| Clear martial art damage | 8,751 over 48 | 13,645 over 54 |
| Clear all three | 8,089 over 44 | 12,606 over 50 |
| Separate baseline inventory | 8,308 over 44 | 13,039 over 50 |

The helmet carries raw 80 in the saving group (`+1BC`, about 8%). The active weapon contributes raw 108 to the damage field (`+59C`, about 10.8%). All eight disable masks were evaluated. Their differences are conditional and can interact. In particular the last two rows are different because additional rolls changed too.

The six choices have the same physical records within each weapon route across the four conditions. The same roll wins all four in this limited menu. At source progression 1,180 it scores 12,398 and 16,164. Adding the five-point capacity skill leaves the first total unchanged and raises the second to 16,193. The fourth condition uses placement 34/40 with zero added progression. None of the six choices on either weapon saturates that target before the paid route ends. The winning totals there are 1,599 and 6,203. Do not advertise this menu as an inventory-wide optimum.

## Four different award windows

For the ordinary packet `+298 = 0`, start at `93B6C2 → 92EAC8`. The recovered step occurs after the current [charge](spirit-force-ignition.md), before the next target update. A target with a new crossing can be pending even though its trigger bit is set. These isolated grade-8 cases use the baseline inventory at the same initial conditions as above.

| Condition | Source group and D offset | Water contacts with the extra term | Talon contacts |
| --- | --- | --- | --- |
| Water damage | `9554 +674` | 1–44 | 1–50 |
| Any positive elemental damage on these water hits | `9EAC +680` | 1–44 | 1–50 |
| Crossing into water | `68A5 +688` | 18 only | 12 only |
| Already saturated | `E583 +600` | 19–44 | 13–50 |
| Any covered new ailment | `A453 +69C` | Uses the crossing event | Uses the crossing event |

The last two crossing groups can pay together. Elemental credit can move the crossing itself by paying for a stronger subsequent attack. The isolated damage-grade talon case crosses at 11 instead of 12. Do not take one candidate's crossing index as a route constant.

1. Decode the coordinate through `5995D0/5995F4`. For selector 1, scale signed motion fields `+10` and `+12` separately by `0.01f` then 500, add as two single-precision terms and truncate. For water, `AC1C3C` adds the general then water-specific result from matrix `5C68` only for positive elemental damage.
2. Check the active channel state at `92EEA2`. The ordinary water term uses `6342`. The crossing event at `92F0A5` uses `1CBCD44`. Selector 1 reaches water after one subtraction. Its `6342` result is followed by the generic `E465` result. Negative signed grades skip their own contributions. Scale each curve result by option `DA2B` before adding, preserving rounding at every step. The distinct `+298` branch has additional scaling and is outside this comparison.
3. Preserve the two branches at `92F0C3..92F34C`. In these ordinary attacks each entity's `+B0` object must be present and its `+10` class must differ for the extra lane to merge. Missing and matching class controls still call the curve routines. Both end with the baseline gauge trajectory. The tests explicitly supply these class values, without identifying them with a global faction list.
4. Apply the packet modifier and the owner's modifier. `599BD4` checks the configured recovery rule and on the ordinary path adds the gains to the balance at `+1D0`. `9A8B40` respects the maximum. A hit while full can waste credit. Scheduled debit stays pending.

## Which grades are attainable here?

Each of 12 item requests is tested against all aliases of each of three groups, or 2,359,296 candidate seeds. Twenty-seven requests return a witness. The three no-match items (`87C8`, `FAF9`, `F1BD`) fail for each group under the selected requests. Other pools are independent. The generator, not the displayed label, identifies the actual line.

The active blade contributes grade 4, the earring 3 and each of three armor positions 2. A spare bearing the same line contributes the set marker and zero additional grade. Among admitted contributors the result is the largest value plus one per duplicate. In the water group `4,3` gives 5 and `4,3,2,2,2` gives 8. Two matching grade-2 pieces give 3. No contributors produces the disabled value −1. This follows the [maximum-mode group rule](equipment-group-and-set-pipeline.md).

## Reproduction

`credit-equipment.rs` requests the current generated rolls. `credit_gear.py` rebuilds 512 distinct inventories. `credit_stacking.py` covers 192 focused held-weapon comparisons. `channel_credit.py` exercises 14 conditional trajectories with explicit grade-9 probes and 658 contacts. `credit_routes.py` runs 48 paid routes on generated records. `credit_controls.py` isolates 16 interventions and 12 timing cases. The experiments use independent synthetic owners, a declared coating, guaranteed hits, a full-start policy, fixed recovery setting and no idle regeneration or lethal stop.
