# The same Mezuki swaps places at Stone +5 · PC 3.01.01

[Combat reference](combat-research.md) · [Placement levels](enemy-placement-and-levels.md) · [Base stats](enemy-stats-and-breakpoints.md) · [Evidence](combat-evidence.json)

**The case.** Compare 马头鬼 in 恐惧城塞 (Fortress of Terror) with the two matching records in 宿怨的尽头 (A Sinister End). All three use template 34, prototype 492278 and level 1,000 on the fourth difficulty. Apply the same Stone of Penance (难行石) setting to both missions. The second mission gives Mezuki more HP through +4. At **+5 it has 31 less HP**. Its Ki remains higher.

| Stone setting | Fortress HP | A Sinister End HP | Second minus first | Fortress Ki | A Sinister End Ki |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 155,218 | 161,426 | +6,208 | 3,120 | 3,744 |
| +0 | 205,042 | 226,120 | +21,078 | 3,432 | 4,056 |
| +1 | 240,743 | 254,681 | +13,938 | 3,510 | 4,134 |
| +2 | 264,025 | 273,307 | +9,282 | 3,588 | 4,212 |
| +3 | 282,651 | 288,208 | +5,557 | 3,665 | 4,290 |
| +4 | 298,173 | 300,625 | +2,452 | 3,744 | 4,368 |
| +5 | 310,591 | 310,560 | −31 | 4,055 | 4,680 |
| +6 | 323,008 | 320,493 | −2,515 | 4,212 | 4,836 |
| +7 | 332,321 | 327,944 | −4,377 | 4,368 | 4,992 |
| +8 | 340,082 | 334,152 | −5,930 | 4,524 | 5,148 |
| +9 | 344,739 | 337,878 | −6,861 | 4,680 | 5,304 |

“Off” means a disabled Stone. “+0” means enabled at the first table row. Neither changes the level in this comparison. The scope is the computed upper limit before a hit, in an isolated session with no other active status. A current health bar may be lower.

## Why it flips

Both start from 155,218 base HP. Three ordered operations explain the reversal.

1. The placement bit `+9C & 4` is clear at 820/16. At 1186/38 and 1186/219 it sets the actor flag `+8A3` and the owner's `+37A4` and `+37B0`. In this scene `+37A4` contributes a 30% HP increase on the fourth difficulty. The second site also gets 20% more Ki.
2. The flag at `+37B0` selects a different Stone curve. At +5 the Fortress row adds 100.1% and the second row adds 120.1%. The positive terms in this builder add. At the second site the pre-placement calculation is 155,218 × (1 + 0.30 + 1.201), truncated to **388,200**.
3. A Sinister End also specifies a separate `+84` placement multiplier of 0.8. It takes 388,200 to 310,560. The Fortress site stays at 1.0 and reaches 310,591. At +9 the corresponding second-site builder value is 422,348, with a limit of **337,878** after scaling.

Rounding follows binary32 at each operation and integer conversion where the original performs it. In Fortress, 3,120 × the stored +5 Ki factor lands just below 4,056. The builder stores **4,055**. Rounding the percentage table first loses that point.

## Health does not determine outgoing damage

The outgoing opponent-to-player branch `69C18D..69C261` was exercised with input lanes 1,000 physical, 100 elemental and 100 primary Ki. Here are the local factors at +9. Later mitigation, guard selection, channel composition, clamping and available HP can change the final result.

| Location | Fourth-difficulty Stone key | HP term before other bonuses | Ki term | Physical and elemental | Primary Ki term |
| --- | --- | ---: | ---: | ---: | ---: |
| Fortress 820/16 | `21CB` | 2.221 | 1.50 | 1.175 | 1.40 |
| A Sinister End 1186/38 and 219 | `A33F` | 2.421 | 1.50 | 1.35 | 2.00 |
| The Hollow Schoolhouse 1440/105 | `A33F` | 2.421 | 1.50 | 1.35 | 2.00 |

The Stone key follows a flag on the actor. Labeling the curves solely by species, enemy class or whether a boss bar is visible would collapse these examples. Likewise, a positive term of 2.421 does not mean that the final HP limit rises by a factor of 2.421 relative to an already boosted, Stone-off encounter.

## Level and Stone are separate controls

Yatsu-no-Kami (夜刀神) in 空虚的学舍 starts at 1,016. Holding the Stone off and increasing the recommended level gives the following limits and stat inputs.

| Selected increase | Level | HP limit | Ki limit | Attack | Defense |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 1,016 | 290,342 | 3,744 | 6,782 | 4,859 |
| 1 | 1,017 | 290,472 | 3,744 | 6,784 | 4,860 |
| 25 | 1,041 | 293,592 | 3,744 | 6,847 | 4,896 |
| 1,600 | 2,616 | 462,279 | 3,744 | 10,942 | 7,259 |

At +0 recommended levels, enabling the first Stone row gives 406,702 HP and 4,056 Ki. Stone +9 gives 607,708 HP and 5,304 Ki. These are two different ways to make that encounter harder.

## Evidence and rejection tests

* The cap and difficulty menu are described in [placement levels](enemy-placement-and-levels.md). In the Stone branch, `320AA0` and `2422F54` separately test the enable byte, stage and mission. The fixture covers 161 mission rows. The bit at `+40 & 00800000` in the mission record blocks this local path on 53 of them, including unlabelled rows. In the role sweep only roles 2 and 4 showed a change. The placed comparison uses role 4. The separate actor class at owner `+20` is 2 for both bosses.
* `6F5C9B`, `6F60A8`, `6F77F8`, `5383AC`, `315898`, `25893C`, `258184` and `6F9118` are separate replay boundaries. The placement carries values from `+84/+90/+88/+8C/+94` to the HP multiplier, Ki multiplier, attack adjustment after subtracting one, defense multiplier and a separate attack field. Non-default placement parameters bypass the default interpolation. The default reader uses `03/1346` with 43 sorted level knots. A caller-supplied additional encounter profile is absent here.
* The 48 rows in `03/1258` store 72 values each. `E9E498` reads physical positions **1, 3, 4, 2, 5, 6, …, 72** in logical selector order. Seven isolated marker rows established the order. The restored table passed all 3,456 comparisons. The fourth-difficulty selectors here are HP 1, Ki 2 for template mode 1, outgoing damage 4 and primary Ki damage 8. Reader values are divided by 10,000 and added to one. `59C114` accumulates increases and multiplies reductions separately.
* Six placement records × four selected increments × eleven Stone states give 264 rows. Each includes a second session-list control. Two entries activate an extra 0.8 term for marked sites in `1B4024A` and `1B40108`. This changes the marked sites' vitals independently of the online-mode tables. It does not reproduce online play.
* The companion sweep applied the same two endpoints, off and +9, to 8,657 resolved ordinary-builder placements with an empty objective history. It reports 8,561 changes in each limit. In 59 cases a separate status request was intercepted and recorded before application. These are pre-status controls. Resource 498/0 is a placeholder-only 1.1× HP test. Do not use it as an in-game example.

The portable records are `vitals.json`, `site-profiles.json`, `site-profile-scope.json` and the matching range receipts. The compact knowledge index includes the three named comparison sites. The scripts are `placed_enemy.py`, `vitals.py` and `site_profiles.py`.
