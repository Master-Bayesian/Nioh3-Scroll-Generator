# A complete hit computation · PC 3.01.01

[Combat reference](combat-research.md) · [Earlier terms](attack-defense-and-motion.md) · [Status objects](status-sources-and-suppression.md) · [Evidence](combat-evidence.json)

**Keep two readings.** On a hit worth 572 physical and 306 elemental, a receiver with 350 HP and an eligible, already successful survival check ends this function with 228 physical and 121 elemental. The total of 349 leaves room for one HP. A different receiver flag can clear the HP result and leave the Ki result intact. The caller still owns application to the health bar.

The pinned x64 interpreter starts at `0x69A814` and follows the original instructions to the return. A read-only checkpoint at `0x6A4901` records the first complete packet. Neither the numerical model nor a predicted return value is injected into the run. The function's static inventory contains 1,740 direct call sites targeting 247 distinct entries and ten indirect sites. All 247 were submitted to REA. This inventory describes where to look. It does not imply execution of every branch.

## What changes when the clan changes?

Set attack to 2,632, defense to 2,636, physical motion to 26 and Ki input to 100. Select a front hit with the two owner flags set, a held weapon at 999 familiarity, no guard, and two separate actors with independent benefit banks. Both sides have full HP. The ordinary physical term is 572.160034 before the two outgoing pools.

The table shows the HP packet at **return** for the physical-only row, highest tested clan step. The count is a prefix of the same ordered list of source records as the [swap study](clan-benefits-and-positive-effects.md). Each source goes through construction, insertion and a zero-time update on the attacking actor. Compare a single line horizontally. Moving down the table also changes the strongest active outgoing status.

| Count | Earlier factor | Empty clan | Kuroda | Yamauchi or Shinsengumi | Empty with K10 | Kuroda with K10 | Yamauchi or Shinsengumi with K10 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 1.00 | 572 | 572 | 630 | 572 | 572 | 630 |
| 5 | 1.30 | 743 | 813 | 819 | 812 | 815 | 888 |
| 6 | 1.35 | 772 | **852** | 851 | 851 | 854 | **929** |
| 10 | 1.50 | 858 | 998 | 945 | 997 | 1,000 | 1,084 |
| 14 | 1.50 | 858 | 1,033 | 945 | 1,031 | 1,035 | 1,119 |

K10 supplies only the `F2CA` contribution of ten from a qualifying [five-piece tier](equipment-group-and-set-pipeline.md). The benefit collector combines that value with the selected clan. Kuroda at grade 11 becomes 12. Choosing either competitor preserves grade 10 and adds a separate contribution. Shinsengumi's directional downside belongs to the receiving bank. This outgoing comparison cannot price that risk.

For a mixed hit, supply secondary motion 14, type 0 and rate 100. At six counted objects without K10 the top Kuroda result is 852 + 456 = 1,308. Summing the raw floats 852.747314 and 456.420135 before truncating would give **1,309**. The competitor results are 851 + 455 = 1,306. The arithmetic check rounds both multiplications to float32, in order, for each HP channel, then truncates separately. All 15 populations × two fixed-source conditions × eight rank steps × four choices × two hit configurations passed, or 1,920 full returns.

These are conditional swaps. A population made by calling source records at one instant has no established in-game rotation, uptime, activation cost or simultaneous equipment legality.

## A percentage needs a location

| Change to the neutral hit | Returned HP | Returned Ki | Why it matters |
| --- | ---: | ---: | --- |
| No change | 572 | 100 | The starting amount contains a defense correction of four. |
| Source agent `+E9C` at 50% | 284 | 100 | Halve 576.16 before subtracting four. |
| Source prototype `+31A` at 50% | 286 | 100 | Halve 572.16 after the correction. |
| Receiver prototype `+31E` at 50% | 286 | 100 | Same neutral number, different owner. |
| Receiver prototype `+320` at 50% | 572 | 50 | Only the tested Ki channel changes. |
| Packet `+282` set | 686 | 100 | Baseline direction change in this fixture. |

Of 1,163 [prototype rows](direction-and-attack-ownership.md), 1,120 have 100 in all four signed percent fields `+31A/+31C/+31E/+320`. The ten distinct tuples were tested in both roles while holding other attributes fixed. One tuple gives a received Ki rate of 1,000. The triple of bytes per row after the record block is a separate trailer. Using a stride of 927 in place of 924 shifts the fields and ruins this join.

The source read pair is at `0x69BFEE..0x69C05F`. The receiver read pair is at `0x6A2613..0x6A2679`. The receiver also reads STAT `+1CC/+1D0`, the agent values near `+E34`, the actor at `+3798` and status rates. For this reason, a blank actor can return one point from the minimum rule even though the earlier attack term was 572.16. The fixture resets the known windows, supplies neutral role rates, and gives both actors eight inactive condition records. A separate check varies 13 individual fields through five values each. These are explicit scene inputs, without a claim that all unobserved fields always start neutral.

## A row can carry secondary motion without elemental damage

At `0x69AAFF` packet `+14` overrides row byte `+20` unless the packet has the sentinel −1. With secondary motion 14 and rate `packet+18` equal to 100, selectors 0, 1, 2 and 22 give 306 in the second HP channel. Selector 7 instead gives 70 on the guard field in this fixture. The other tested selectors in 0–29 produce zero second-channel HP. Both selector paths were exercised at rates 0, 1, 50, 100 and 200. For type 0 the elemental HP readings are 1, 2, 151, 306 and 616. The first result comes from the minimum rule. A label for an element or a move requires separate evidence.

## Late decisions

- Setting the receiver's `+48` state to 1 exits with return 1 before the first packet. A neutral nonlethal hit returns 2. An unprotected lethal example returns 0 with the original amount intact.
- A nonzero byte at `[receiver+3B0]+64F` reaches the clearing writes at `0x6A49E3`. In the mixed control, 878 HP becomes zero and 100 Ki remains. The `packet+28D` guard bypasses this clearing case.
- For the survival control, the receiver supplies positive `D+B20` and the two bytes at `+2DB8/+2DB9` already record success and evaluation. This bypasses any new draw. The comparison uses current `+58` and maximum `+50`. At 1,000 maximum, 309 HP blocks this route and 310 permits it if the hit is lethal and the other gates pass. The observed threshold follows integer percent below 31 at `0x18868C`. There is no inference about the probability of getting the cached result.
- The rewrite saves the original components at `+2B8/+2BC`, sets total to current HP minus one, truncates the new elemental share using the old ratio, assigns the remainder to physical and sets `+2A4`. In 224 controls, 30 took this rewrite. Other survival routes at `D+E0` and `D+75C` require separate activation evidence.

## Real contact rows on the same receiver

The full return was reached for all **12,505** current direct references and all **877** global rows. Packet `+18` remained zero. On this fixed input 8,877 direct references and 680 globals yielded positive total HP. Two global rows, 279 and 876, were lethal to the 100,000 HP receiver and returned 0 with 110,796 total. Both had physical motion 5,000. Every run checks the seven fields at the first packet and return, resets observed side effects outside the packet, and starts the next row with the same synthetic actor windows. The observed four-byte scratch write at attacker `+37A8` occurred in every run.

For hatchets resource `0x600000158`, action `25296`, replay the five [direct references](action-catalog-and-collisions.md) in the current calculator. Substituting the earlier PC 2.02 rows gives 239, 261, 284, 306 and 2,212. Current rows give 350, 394, 439, 483 and 2,212. Keep the five observations separate. Timing, collision, target class and the number of connected hits determine an attack total. Only row data changes in this comparison. Both sides use the PC 3.01.01 executable.

## Reproduction

The local bundle includes `contact_chain.py` (616 calls), `unified.py` (1,920) and `full_rows.py full` (13,382 current and five earlier inputs). Use `contact-chain.json`, `unified.json`, `whole-contacts.json` and `whole-contact-rows.json` to distinguish controls from the catalog. The limited world, empty peer set, cached condition and synthetic actor data are declared fixtures. The full return here ends before health subtraction, animation, subsequent status triggers and UI. A player-facing damage or survival claim still needs matched scene evidence.
