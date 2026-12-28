# Spirit Force Ignition over a paid sequence · PC 3.01.01

[Combat reference](combat-research.md) · [Held attacks](held-contacts.md) · [Equipment limits](equipment-group-and-set-pipeline.md) · [Evidence](combat-evidence.json)

**The next hit can replace an outstanding debit.** Subtracting the full requested amount at contact time misprices a sequence. A contact can also replenish the balance while leaving its pending debit intact.

## The source

`A7A1` (Matchless Resentment) awards group `F019` at seven effective pieces. The group toggles the byte at bank `+DE`. The same numeric item key is unrelated. The fixed ninja pieces are `4347 87C8 D745 FAF9 B89C F5BB 1A94`, with the blade in the other melee slot. The additional plus-only tier remains distinct.

The equipment generator sweeps the entire 16-bit seed domain per request with a separate explicit skill set for the restricted accessories. `F5BB` has zero matches for an empty admitted set and a witness for the declared five-skill input. The ninja reduction item is `A05E`. `4987` shares its name but fails the ninja school check. `ignition_set.py` tries every subset of those eight positions on each of two generated primary weapons. Of 512 distinct inventories, 18 enable the effect. Every tested six-piece configuration requires the reduction. These are attainable record witnesses under stated inputs, without an assertion of joint ownership.

## Order of operations

1. Verify the eligible elemental branch in the current hit. `69A814:6A105C..6A11D0` visits the bank and options `35F9` and `456B`. In these contacts `599640` uses the elemental motion. When the `+289` packet flag is on, bit 38 of the row is clear, and a coating or the separate `owner+188` bit is present, the replacement can use the physical motion. A coated talon contact requests 127 instead of 63.5. Use the branch, not the item label.
2. Round after each binary32 operation. Request = `((motion × .01) × 500) × (1270 × .001)`. Read the ordinary balance at `18C28C`. For positive request the applied factor is `1 + (1500 × .001) × min(1, balance / request)`. It enters two existing accumulators. Multiplying the final truncated total by 2.5 gives the wrong result. The isolated Water Sword input is 102 + 293 without the effect, 102 + 718 with full payment and 102 + 320 with 10 available.
3. `AFEDA8 → 18C238 → AFEDC0` selects the debit destination, clears the previous schedule and writes the negative payment and its quotient by 10. A zero amount clears both fields to positive zero. Selection may differ from the original read in a multi-pool form. This proof requires the ordinary destination.
4. `93B6C2..93B712 → 92EAC8 → 599800 → 599BD4` operates on the settled attack packet. On the ordinary enabled route a balance of 500 becomes about 506.615 on the first water hit, before any scheduled debit. `9A8B40` enforces the maximum. A separate periodic recharge flag is clear. The local setting lookup for key 15 is explicitly controlled. No assumption is made about the user's saved setting or the game's default.
5. Each subsequent unit update runs `18BD44 → 18BF6C`. A pending negative balance takes the less negative of its rate and remainder. Apply the balance change with single-precision rounding and clear the schedule at exhaustion. Ten float subtractions can leave a tiny residual. The tests include two extra updates to detect it.

## Integrated controls

| Initial balance and equipment | Water Sword, Water | Ranretsu, Ren |
| --- | ---: | ---: |
| Seven pieces, only `+DE` cleared | 6,202 | 10,175 |
| Six pieces without reduction | 6,202 | 10,175 |
| Seven pieces, empty, recovery off | 6,202 | 10,175 |
| Seven pieces, empty, recovery on | 6,730 | 10,784 |
| Seven pieces, 500, recovery off | 8,234 | 10,664 |
| Seven pieces, 500, recovery on | 8,785 | 11,271 |
| Six plus reduction, 500, recovery on | 8,785 | 11,271 |
| Seven pieces, 1,000, recovery on | 10,579 | 11,754 |
| Seven pieces, 500, plus water coating | 8,790 | 12,617 |

All rows use the same paid Ki trace per weapon. Water has 44 contacts spanning 403 nominal frames from first to last. Talons has 50 spanning 386. `ignition_chain.py` uses current attack row starts, within-action differences and the historical earliest-exit assumption. The repeated default after all interventions must match each hit, gauge, schedule and Ki digest. These totals are conditional on fixed target inputs, 1,149 starting Ki, a 1,000-capacity gauge, the selected recovery switch and the admitted contacts. No elapsed action clock, ailment buildup or real player configuration is inferred.
