# Which Iai gets the bonus? · PC 3.01.01

**One extra Atago marker gave 947 more HP damage on the full-meter Iai in this setup.** Going from three to four marked armor pieces with a count reduction opened group `62C5` at raw 200. At zero meter the same two trials both dealt 5,820. With the meter full, they dealt 7,493 and 8,440. That is about 12.64% more on this hit. The change is 20 percentage points in a pool that already contains other bonuses.

[Combat index](combat-research.md) · [The two loadouts](ng4-equipped-loadouts.md) · [Arts Proficiency](arts-proficiency.md) · [Versatility](versatility-and-hit-order.md) · [Earlier recording](../pc-v3.00.02/atago-gongen-iai.md) · [Evidence](combat-evidence.json)

## Keep the attack constant

The full projection uses the 11-position Atago fixture, `4BF7` sword, Samurai, Skill 130, selected `8781`, count reduction, and a `DD82` scroll. Incoming attack is 2,705. At lower counts the test takes away armor in reverse slot order. These are controlled partial projections. The full preset alone has the complete 11-slot readback. The first test uses resource `0x600000184`, parameter 295, action 25248, Iai `91B3`, local hit 169. Signed potencies are 170 and 100. The recipient, direction, position, equipment seed and no-history condition are fixed.

| Armor markers | Effective contribution to the hit | Zero meter | Full meter | Change upon filling |
| ---: | --- | ---: | ---: | ---: |
| 0, 1, 2 | Lower tier absent | 5,348 | 7,021 | +1,673 |
| 3 | Lower tier active | 5,820 | 7,493 | +1,673 |
| 4, 5 | Lower tier and `62C5` active | 5,820 | 8,440 | +2,620 |

| Conditions | Physical | Element | Total HP | Physical and elemental pools |
| --- | ---: | ---: | ---: | ---: |
| Three or five, empty | 4,794 | 1,026 | 5,820 | 1.2300 |
| Three, full | 6,172 | 1,321 | 7,493 | 1.5835 |
| Five, full | 6,952 | 1,488 | 8,440 | 1.7835 |

The base Arts field is 0.3535 when primed. Both armed variants share that field. Atago changes downstream pools. Each channel truncates separately. The other records for the same skill give a reason to label a clip precisely. Every measurement below starts from a fresh state. Four helper records remained zero in both conditions.

| Parameter / action | Local records | Empty, full preset | Full, three markers | Full, five markers |
| --- | --- | ---: | ---: | ---: |
| 293 / 25247 | 166 | 0 | 0 | 0 |
| 294 / 25283 | 167, 168 | 1,756 + 0 | 2,260 + 0 | 2,545 + 0 |
| 295 / 25248 | 169, 170 | 5,820 + 0 | 7,493 + 0 | 8,440 + 0 |
| 297 / 25336 | 171, 172 | 6,657 + 0 | 8,571 + 0 | 9,653 + 0 |

These alternatives do not state which charge stage, collision or number of hits a particular button sequence produces.

## Play the same names in a different order

| Supplied order before Iai | Prior Arts entries at Iai | Prior Versatility count | Iai Arts addition | Iai HP |
| --- | ---: | ---: | ---: | ---: |
| 剑气 → 乱迅剑 | 1 | 2 | +45.35 points | 11,595 |
| 乱迅剑 → 剑气 | 2 | 2 | +55.35 points | 12,212 |

`3F3190` tests the three directed fields of table 351 at offsets `70h, 74h, 78h`. The 8,438 controls found 109 direct named edge records under the branch-zero filter. Sword Ki `60C7` lists Sword of Celerity `454C`. On that transition the Arts state retains Sword Ki, while the hit packet carries Sword of Celerity and the separate Versatility history records both. In the opposite order, both keys enter the Arts history by the time Iai starts. The coefficient from the two earlier Versatility events is 1.3008 on both paths. The count becomes three **after** Iai. The reversed route is a call-order counterfactual. No assertion is made that a human can enter it from neutral.

## Separate the two histories

Take 12 distinct parameter records in order 295, 356, 344, 455, 493, 472, 443, 430, 431, 47, 176, 300. Run 295 once more. Keep the owner and object, and apply one clock unit between dispatches. The first Iai has no earlier Arts entry and no Versatility stack. At the last Iai, there are 12 entries with total weight 13 when the secret is enabled. The contribution caps at +100 history points. Without the secret it caps at +50. Versatility separately tops out at nine.

| Full Atago, final Iai | Without the secret | With the secret |
| --- | ---: | ---: |
| No Versatility, scroll present or removed | 10,807 | 13,173 |
| Passive on, scroll removed | 15,347 | 18,707 |
| Passive on, scroll present | 18,416 | 22,448 |

With both effects on, the local pool is 2.7835 and the separate Versatility coefficient is 1.704. The result is 18,489 physical plus 3,959 elemental. Neither the chain nor the value is a maximum-damage claim. Dropping slot 15 changes more than one item field. The separate [single-effect test](versatility-and-hit-order.md) isolates the coefficient.

## Evidence and recording protocol

Use `arts_contacts.py` with `arts-contacts.json`. There are 208 long-sequence contacts, 42 order and repeat contacts, 28 fresh Iai trials and 12 threshold contacts, totaling 290. Each uses a real action transition, a bounded activation block, attack construction at `4EEAC8` and the parent hit routine `9312A8` through return. The ordered cases then pass the resolved packet to the `938ECE` event block. The fresh-record sweep omits post-hit dispatch. The body, status lists, peer context, neutral recipient thresholds and available meter are controlled. The previous live 3.00.02 recording has a different input and remains historical.

For footage, keep the sword, target, facing, camera and Iai charge fixed. Show the reduction and equipped markers in the same take. Record empty and full meter separately, with no preceding hit, then save the complete damage numbers and resource bars. For a repeat test, retain the moments when the active icon disappears and the timer resets. If a route is unavailable in play, show a diagram and label the unresolved transition. Do not substitute a simulated damage number for a captured result.
