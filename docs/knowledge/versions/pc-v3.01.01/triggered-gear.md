# Which triggered bonuses survive the next hit?

[Combat reference](combat-research.md) · [Evidence index](combat-evidence.json)

One Samurai control deals 550 without an event. Amrita absorption raises this to 605 and a successful Deflect raises it to 633. Applying both in either order still gives 633. After the short effect expires, the surviving effect takes the next hit back to 605. A successful style change can contribute separately. Applying all three gives 666.

| Scoring moment | Samurai sword | Ninja quick attack |
| --- | ---: | ---: |
| No event | 550 | 385 + 104 = 489 |
| First evaluation after absorption queues the effects | 550 | 489 |
| Next evaluation | 605 | 423 + 115 = 538 |
| After Deflect or Evade for the selected style | 633 | 443 + 120 = 563 |
| Absorption and style-specific defense in either order | 633 | 563 |
| Both after 400 time units and the next reset | 605 | 538 |
| After both sources have expired | 550 | 489 |
| Style change with the passive learned and enabled | 583 | 408 + 110 = 518 |
| Style change plus style-specific defense | 666 | 466 + 126 = 592 |
| All three accepted events | 666 | 592 |

These are controlled hits on one receiver. Each column has its own weapon, school and mixed gear. The two columns cannot be used to rank the schools.

## From a reward to an event

- `event-equipment.rs` enumerates 65,536 seeds for each of 14 direct reward fixtures. Both accessories need populated skill candidates in this setup. The fixtures supply five skill keys. Two additional runs with empty skill candidates give no result. These tests establish generation under specified inputs, without claiming natural frequency.
- `event_gear.py` rebuilds all 64 subsets of six Samurai pieces and 256 subsets of eight Ninja pieces. The selected item bytes and per-item requirements precede group collection. `event_sources.py` records 30 event groups, 24 set-tier matches, ten guardian lines and four skill fields. A table match alone does not activate an effect.
- In the Ninja fixture, four pieces grant `6B5B`, leading through `D+53B` to source `1F6` and effect `312`. Five pieces additionally grant `579F`. Accessory `F1BD` also carries `579F`. The combined value is 102 and the accessory alone contributes 22. The latter effect uses `D+53E`, source `4` and class `345`. With just three pieces including the accessory, `345` persists and this hit stays at 489. Four pieces excluding the accessory give `312` and a hit of 563 without `345`. An effect-presence check, a piece-count check and a damage check answer different questions.
- The global `E8F6` node is toggled before the original 1,191-row skill collector. Enabling it admits `8556` with 60 and sets `D+8B9`. After a successful style change the original event supplies source `1A1` and class `16B`. The same event with the node disabled leaves both hits at baseline.

## Timing and competition

The controlled entry blocks are `5806F1..5808E6` for absorption, `25F2A60..25F2D8C` for Deflect, `25F243C..25F2892` for Evade and `70B6EC..70B70C` for the style change. Entry assumes success. Movement, timing windows, the availability of Amrita, and event probability are outside these blocks.

Absorption queues entries through `251DF0`. The first `210440` drains pending entries after the current application step. The next evaluation uses them. Before each evaluation, the original `1877D8` resets derived coefficients, following the call order at `188184`. The fixture restores the presentation suppression bits on the isolated owner. Omitting the reset can apply a multiplier repeatedly.

For class `312`, source `280` supplies 1.10 and sources `37D` or `1F6` supply 1.15. The weaker object remains in the tree with its suppression flag set. Advancing by 400 leaves the short duration at zero on that evaluation. The next reset and evaluation remove it and restore the longer source. The distinct class `16B` contributes via another pair of fields. Do not simply multiply three displayed bonus percentages.

## When a style-change bonus is consumed

After the original contact parent, `932561..93258D` combines bytes `296`, `297` and `298`. In `939F52..93A006`, the actor at `packet+198` must resolve as a character with a linked state. The combined flag must be zero and its controller query `F1` must be false. `ABB628` looks for `1AD` or `16B`. If either signed motion field at `[packet+190]+10/+12` is positive, `2308150` requests removal of both classes through `25010C`. This is a motion check, not a check of the final number displayed on screen.

The unchanged sword row has 26 and 16. The first hit scores 583 and the second 550. The Ninja row has 25 and 15 and goes from 518 to 489. In controls changing only the post-contact inputs, either positive field suffices. Two zeros, two negatives, or any of the three packet flags preserve the bonus. Original bytes are restored before the second hit. The isolated allocator records the retired status and list node.

Follow `event_rebuild` and `change_consumption` in the evidence index. `event_trigger.py` records 39 timelines. `change_consumption.py` tests 70 pairs of hits, including both unchanged paths. The controls do not infer that a canceled swing, a block or an arbitrary projectile always reaches this block.
