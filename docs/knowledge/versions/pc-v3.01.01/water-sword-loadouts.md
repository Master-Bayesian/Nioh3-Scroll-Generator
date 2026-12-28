# Why the same 2,739 attack produces 48 contacts or 42

PC 3.01.01 · [Index](combat-research.md) · [Evidence](combat-evidence.json) · [Eleven positions](ng4-equipped-loadouts.md) · [Water Sword](water-sword.md) · [Ki cost](skill-ki-cost.md)

Both projections use the same direct-roll dual swords, 1,149 starting and maximum Ki, agility 50, selected skill `8781` and the same action program. The first three actions give six contacts on this receiver. Holding through exhaustion changes the comparison.

| Profile | Opening cost | First six, paid | First six, full meter | Full paid contacts | HP channel sum | Without `2E74`, paid |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Atago | 129.6 | 3,044 | 4,368 | 48 | 26,757 | 22,965 |
| Eccentric | 144 | 2,491 | 3,338 | 42 | 19,224 | 16,557 |

**A controlled reversal.** The Atago loadout supplies group `E947` at raw 100, reaching the regular martial-art Ki field `B+38` at 0.1. Removing just that field gives 42 paid contacts and 23,463. Granting that group through `6FDB28` on Eccentric gives 48 and 21,924. This isolates six extra contacts. At 42 contacts Atago still leads by 4,239, so attributing the entire 7,533 difference to Ki would be wrong. The two altered states are diagnostic interventions and have no acquisition claim.

**History changes a hit after the one that earned it.** The first two Atago packets report 626 and 628. The first observes zero prior keys, then leaves one. The seventh raises one to two. Dropping the upgrade keeps 48 and 42 contacts respectively but changes the sequence and damage. A count times the opener discards both the current row and the incoming history.

## How to reproduce

1. `water_loadout.py` rebuilds each checked 11-record projection with `317030`. The two independent snapshots share fixture identities. Do not concatenate their records as an owned inventory.
2. Keep the actor and its resource owner distinct. Set `[actor+3A0]` to the latter, link its `+00` back to the actor, its `+40` and `+A0` to itself and `+2D90` to the same stat source. Copy the embedded stats and initialize the dynamic state. Validate the inventory before and after the run. Aliasing these two objects makes a maximum Ki float masquerade as an actor pointer.
3. Latch the action with its current Ki, run the natural transition and trigger, then pay the scheduled debits up to each accepted row. The final action splits the charge over three updates. The signed terminal balance may be negative. At each hit, test activation, build and resolve the original packet, then dispatch the history event. Select the next action with the original selector and its progression counter. Stop after the last two rows.
4. For the full-meter column stop after six contacts. Only the first activation creates an object. All three triggers waive the debit on this controlled clock. No claim about duration or indefinite sustain follows. The other profiles have ordinary paid triggers. A final repetition of the initial run compares every intermediate value.

The proof uses the controlled neutral receiver, no recovery, an explicit held input and the end thresholds from the [route proof](water-sword.md). These sums precede target HP depletion, hit geometry, interruption, time scaling and other combatants. They do not measure DPS. `water-loadout.json` retains both packet traces and every action debit. `water-loadout-native.json` pins the executed ranges.
