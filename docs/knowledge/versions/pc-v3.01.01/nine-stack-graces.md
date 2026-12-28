# When does a nine-stack Grace pay off?

[Combat reference](combat-research.md) · [Triggered equipment](triggered-gear.md) · [Facing and target association](target-association.md) · [Evidence](combat-evidence.json)

PC 3.01.01. On the same forward katana light attack, Acala wins at one stack, the two tie at two and Ame-no-Uzume leads from three onward. The score of an attack uses the state **before** that attack earns or refreshes a stack. The two full-stack multipliers in the older optimizer survive this check. Their availability differs sharply.

| Stacks at impact | Ame-no-Uzume | Acala | Physical packets | Water-coated totals |
| ---: | ---: | ---: | --- | --- |
| 0 | 1.00 | 1.00 | 622 / 622 | 795 / 795 |
| 1 | 1.07 | 1.10 | 665 / 684 | 851 / 875 |
| 2 | 1.14 | 1.14 | 709 / 709 | 907 / 907 |
| 3 | 1.20 | 1.18 | 746 / 734 | 954 / 939 |
| 4 | 1.25 | 1.22 | 777 / 759 | 994 / 971 |
| 5 | 1.29 | 1.25 | 802 / 777 | 1,026 / 994 |
| 6 | 1.32 | 1.28 | 821 / 796 | 1,050 / 1,018 |
| 7 | 1.35 | 1.30 | 840 / 808 | 1,074 / 1,034 |
| 8 | 1.37 | 1.32 | 852 / 821 | 1,090 / 1,050 |
| 9 | 1.41 | 1.36 | 877 / 846 | 1,122 / 1,082 |

Each pair uses Ame-no-Uzume first. These are whole packets from two generated, qualifying seven-piece fixtures. They share attack 2,613 and the same selected action, receiver and facing. With the water command, the opening 622 + 173 becomes 877 + 245 or 846 + 236 at nine. The tested buildup input stays at 9.4477501. Do not scale a rounded packet or apply the increase to the buildup quantity. The table holds the receiver clear of accumulated ailments.

## How to score a sequence

1. Rebuild and identify the reward first. Marker `4FE4` gives group `5E16` at seven and sets `D+722`. Marker `71F6` gives `DD84` and sets `D+723`. A six-piece control without reduction earns neither corresponding first stack. The shared [equipment tests](receiver-status-and-counts.md) include all five-, six- and seven-item subsets within their defined stock.
2. Compute the packet. Send its committed fields through `9324CC → 582118`. The existing object receives slot `+A0` before the grant block at `938337..938599`. That block first checks `packet+288` and resolves the owner. Incoming notifications use slot `+A8` with sender and receiver exchanged. A physical interpolation alone omits the post-hit transition.
3. Select the current source with `230EEF0`. A source can change when the count changes. The first and ninth sources are `19E / 333` and `1C3 / 383` respectively. Reset and evaluate the active effects before scoring the following hit. The two `+E8` implementations are `231CA08` and `231C97C`. Acala also multiplies two secondary fields by 0.96 through 0.80. No damage-taken claim follows from those fields here.
4. Report the time interval and the source that actually survived. The observed full-stack maximum timers are 611.55 and 911.55 on these rebuilds. The first-stack timers are 2,711.55 and 3,011.55. In the boundary test, the evaluation that brings the timer to zero still contributes to that frame. One more reset and evaluation removes the effect and returns the packet to 622.

### Ame-no-Uzume

The first award checks the specific attacker's slot in the target's table (`2307A14`). With an active object, `231925C` checks elapsed time **strictly greater than 180**, `+288`, a positive motion value at the hit description's `+10` and packet class other than 1. Both 180 and 180.0001 were tested. Loss of the original peer association after the first award still allowed an increment. Losing that association also affects damage independently. The next comparison restores the original association before measuring damage.

Class 1 at the incoming callback deducts one, the ordinary class deducts two (`23198D4`, keys `B353 / 98A5`). This is conditional on reaching the callback's deduction path. It contains additional checks for blocked or negligible contacts. A synthetic zero-motion substitution at the **first grant** was accepted after `+288` was already set. That control only describes the consumer. It does not prove that an ordinary empty swing can reach it.

### Acala

The controlled Deflect dispatch starts at `6B6F75` **after** the timing-window test. It requires class 1 and bit 48 of the supplied event descriptor at `+F8`. The original `25F2A60` handler reaches `25F4700` and resets the controller's `+ED4` only for a qualifying owner. The update at `3DB45C` uses `CFD54`, which normalizes elapsed time to a 60-unit basis. Response delay 480 passes, 480.001 fails. The value is a game-clock interval. Pause, slow motion and the player's actual input window are outside this test.

The first valid hit uses `23079A0`. For a further increment `2319150` also needs a ready flag. The corresponding receiver callback `2319804` sets it on class 1. An ordinary return hit subtracts one. A drop in the stored clock at the next effect evaluation also rearms the flag. Consequently a receiver callback alone with a stale clock fails, while a fresh reset observed after the previous positive elapsed value can succeed without calling that callback. A successful strike consumes readiness even at the cap.

## Reproduce

`combat_stacks.py` checks two 11-hit timelines, 24 controlled gates and two expirations. `stack_windows.py` checks 35 interval variants, 49 response variants and 20 incoming packets. `peer_states.py` independently checks coated contacts and the identity controls. See `stack_sequences` in the evidence index. These experiments do not fix an enemy's AI trajectory, a natural dodge frequency or a universal time to nine stacks.
