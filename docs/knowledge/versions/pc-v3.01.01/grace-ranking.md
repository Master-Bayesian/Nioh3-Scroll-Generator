# Three identical attack panels, three winners

PC 3.01.01 · [Combat reference](combat-research.md) · [Nine-stack equipment](nine-stack-graces.md) · [Saturation](water-application.md) · [Inventory comparisons](finite-loadouts.md) · [Evidence](combat-evidence.json)

Each of three independently generated equipment bundles has **2,613 attack**. Each wins at least one of the three water-coated trials at the same placement. This is a compact regression for a candidate evaluator. It distinguishes the source of a buff, the target that accepts it and the point at which the damage changes.

## Keep the build identity through every column

Use weapon slots 0 and 1 and armor slots 4 through 8. Each bundle has its own actual rolls and seven pieces of one Grace. The other positions are empty. One constant primary selector, `0x600000184/25036/0`, strikes the same associated receiver 17 times from the front. No initial stacks. The [assignment](target-association.md) is explicit. Set the initial response timer to 999 to prevent an unintended Acala reward.

| Placement and schedule | Ame-no-Uzume | Acala | Owatatsumi |
| --- | ---: | ---: | ---: |
| Training 741/4 at 565, 15 units | 13,017 | 12,054 | **13,926** |
| Same, eligible guard before each strike | 12,054 | **15,404** | 15,324 |
| Same, 90 units between strikes | **14,342** | 12,054 | 13,926 |
| 34/40 at its default level, 15 units | **6,168** | 5,712 | 5,746 |
| Same, eligible guard before each strike | 5,712 | **7,295** | 6,324 |
| Same, 90 units between strikes | **6,789** | 5,712 | 5,746 |

Every row starts with one water command. The target advances in one-unit steps. The attacker's status update consumes the declared interval in one call, or the before-guard and eight-unit response intervals separately. For the guard trials, deliver a class-1 receiver callback to a held stack when present. Enter the already-qualified guard handler eight units before each hit. These are admitted contact tests with controlled clocks. They do not establish legal animation timing for 17 rapid attacks or a 100% Deflect rate.

## Where the lead changes

- In the short training trial, Owatatsumi leads on attacks 1 to 4. Ame-no-Uzume leads from contact 5, by 3,676 to 3,670. Saturation on Owatatsumi's 13th contact makes its next hit worth 1,096. It retakes the lead at 14 by 10,638 to 10,381 and keeps it through 17. The other two builds cross the target threshold on 15. At 34/40 none crosses within the test.
- With all guard events, Owatatsumi starts at 808 and Acala at 696. Acala leads from the seventh contact. Its 80-point final advantage includes all the other rolled effects. In particular, the water bundle also activates `CB → 312` and `170 → 3DF` on the supplied guard. Do not attribute the difference between bundles to a single final set bonus.
- The 90-unit trial lets Ame-no-Uzume repeatedly clear its strict **greater than 180** interval. The sixth stack affects contact 17. The 15-unit trial reaches just two stacks before the last contact. No successful guard means no Acala stack in either trial.
- With the coating disabled at 741/4, the short trial scores 10,176, 9,435 and 9,435. The same attack can change its winner solely through the declared command policy.

## Scoring contract

Group the three schedules in the order above. Compare integer prefix totals and all 5,151 nonnegative integer weight triples summing to 100. For the three coated training trials at 45/35/20 the weighted points are 1,294,495, 1,322,650 and **1,441,530**. Owatatsumi wins 4,937 weight choices, Ame-no-Uzume 199 and Acala 15. These counts describe a grid of possible preferences. They say nothing about actual player frequency. Preserve every tie. The uncoated 34/40 grid includes one tied maximum.

`grace_routes.py` records 36 ordered traces with 612 contacts, independent bundle digests, effect objects, pre- and post-hit stacks, buildup, selected guard response and both packet components. `grace_compare.py` independently checks the 17 prefixes, stack calendars, trigger hits, ties and 20,604 weighted comparisons in both traversal orders. A ranking is exact over the three declared bundles. It does not cover all mixtures, an inventory search, natural event rates, Ki costs, HP depletion or the time to kill.
