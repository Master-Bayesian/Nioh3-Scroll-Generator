# Water Sword, from one point of Ki to the final two rows

PC 3.01.01, build 27649325 · [Reference](combat-research.md) · [Evidence](combat-evidence.json) · [Ki cost](skill-ki-cost.md) · [Arts Proficiency](arts-proficiency.md) · [Prior scenarios](optimizer-scene-index.md)

## The benchmark

Use resource `0x60000019f`, high stance, upgraded branch, 1,237 starting and maximum Ki, agility score 20, raw group `0FB2` at 36, no recovery, no full-meter exemption and a held input. Each phase has two eligible hit rows on receiver type 0. The four cases rebind PC 2.02 inputs to **current** groups, compute all costs and select exits from current records. The prior contact counts and balances are compared only after simulation.

| Add `30A6` at 125 | Add `0BF9` at 50 | Eligible contacts | Ki before finisher | Ki after settlement |
| --- | --- | ---: | ---: | ---: |
| No | No | 36 | −45.120018 | −228.280014 |
| Yes | No | 40 | −5.053963 | −165.318970 |
| No | Yes | 38 | −41.914490 | −215.916489 |
| Yes | Yes | 44 | −57.139938 | −209.391693 |

All 79 phase IDs and all 75 pre-finisher balances agree bitwise with the old vectors. Running the finisher as one update of length three reproduces all four older endpoints. With unit updates, just the first endpoint differs by one float32 step. The three nominal payments sometimes leave a small residual for another update. Preserve signed remaining debt at a cut rather than discarding it. For the last case the third tick leaves `−0.00000762939453125`. Clearing that debt is a payment update, never another hit.

In the fourth case the last regular phase starts at 3.760765 Ki, pays 60.900703 and leaves −57.139938. The finisher still contributes two eligible rows. Separate tests at constructed maxima of 183 and 184 yield four and six rows. At 247 and 248 they yield six and eight. These are sensitivity probes. They make no claim about reachable player stats. With both groups on at 1,237 and score 20, changing the low-Ki curve grade from disabled to zero raises 44 to 54 contacts. Score 25 yields 56 or 70 under the same two grade settings.

## How the action loop was checked

Number the ten actions 0 through 9 by subtracting 25329. The raw costs are 200, 70, 80, 70, 80, 70, 80, 70, 80, 200. The first trigger is 25, odd interior phases use 1, even interior phases use 16, and the final trigger is 10. The finisher has duration 3. Other phases have duration 1. These are internal action coordinates.

- With a paid hold, no competing inputs and positive Ki, the upgraded sequence starts `0 1 2 3 4 5 6 5 6 7 8` and alternates 7 and 8 until depletion. Without skill `2E74` phase 2 returns to 1. Check the learned skill in the controller and identify the weapon. A matching display name alone does not enable the edge.
- The phase-6 test uses condition 107. On a return to phase 5 the selected edge has flags `0x30`. At `0x5f9715`, bit 4 takes precedence and increments the counter, saturating at 65,535. Bit 5 alone preserves it. The next visit to phase 6 advances to 7. Empty remaining Ki is tested separately, including condition 56 at `0x6991dc`.
- For 51 real transition records, the destination resolver and admission path at `0x70e384` and `0x70dfdc` were exercised at −1, 0 and 1 Ki in five meter states. Ordinary non-exempt entries require positive Ki, independent of the entire forthcoming cost. Eight terminal records carry bit 23 and bypass that comparison. These 765 separate gate trials do not themselves pick the winning edge.
- The primary completion slice starts at `0x3db12f`. The pending check in `0x70cee8` compares expiry before admission. The supplied primary ordered vector feeds the ordinary selector at `0x32c266` and the terminal selector at `0x3d9970`. The controller callback accepts only command 1, mode 6 for a hold. A completion flag selects the latter path at `0x32ee77`. The two selectors are exclusive in that branch.
- At the direct end thresholds, a depleted run uses records 6079, 6084, 6089, 6096, 6099, 6109, 6112, 6121, 6125 for origins 0 through 8 respectively. In particular 6125 is the last qualifying fallback in a 42-entry vector. Direct admission alone would reject the paid terminal action. The fallback path carries that choice to the commit boundary without another ordinary resource test.
- Do not apply that rule to every release. With no pending row, a normal evaluation at 15 on phase 1 selects 6083. A held direct end check there instead takes 6086 when Ki is positive. Normal evaluation at 14 can queue 6085. A queue with positive Ki remains valid at 14 and expires at 15. The fixture tests 324 end choices, 54 queued checks and 54 ordinary boundary checks.

## Why a free opening cannot just be repeated

The opening latch is 190 with the default player rate in the isolated test. A full meter with no object can waive payment. With an active `36D8` object the latch falls to 133. Stages 0 and 1 waive payment. The charge changes 0 to 1. Stage 2 pays 133. The stage tests reset the stage for each independent probe. They do not confer a perpetual waiver. Retain the activation, event and transition order at action boundaries.

The evidence is in `ki-cast.json`, `ki-routes.json` and `water-replay.json`. The replay uses the first direct thresholds 43, 15 and 31 as controlled primary end times. It supplies the ordered primary array without additional expansion sources. Controller state, clock, role and target acceptance are explicit inputs. No live animation timing, interruption rate, physical contact count, critical uptime, HP loss or DPS is inferred from this benchmark.
