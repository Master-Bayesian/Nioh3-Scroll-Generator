# Which level does an enemy actually use? · PC 3.01.01

[Combat reference](combat-research.md) · [Evidence](combat-evidence.json) · [Base stats](enemy-stats-and-breakpoints.md) · [Stone and placement](stone-and-enemy-vitals.md)

In 空虚的学舍 (The Hollow Schoolhouse), the mission lists 174, 324, 544 and 1,000. The Yatsu-no-Kami placement at resource 1440, row 105 adds 16. The four static levels become **190, 340, 560 and 1,016**. On the fourth difficulty a setting of +25 takes this site to 1,041. Keeping the same template and changing the site can change the numbers again.

Use the resource ordinal and row together, or the numeric placement ID. A template or enemy name by itself cannot identify an encounter. A placement is an authored record. It may be inactive, conditional, a helper, or part of a pool.

## Reconstruct the source first

The captured route starts at `6F6FC0`. `6F7118` asks the active scene for a mission key. In the replay an external handle supplies the mission linked to that resource. The second external lookup supplies a loaded grid. The level decisions, region search, adjustments and clamp run in the captured instructions.

| First applicable source | How it is selected | Static sites | What changes on difficulty four |
| --- | --- | ---: | --- |
| Local objective | Placement `+114` selects a valid, nonzero `03/301` value | 713 | No global increment on this route |
| Mapped region | Mission kind 2, usable coordinates and a region row | 4,180 | Region base plus the global increment. The local zone adjustment drops out |
| Mission | Ordinary mission row with a level for that difficulty | 3,765 | 3,669 take the increment. Flag `00800000` excludes 96 |
| Active scene level | The mission reads a live session value | 270 | Supply the session's level first |
| Region fallback | 50 without a grid, 36 outside it, four without a matching region | 90 | Active mission and session state can supply a different base |

The last step adds the signed placement adjustment at `+D6` and floors the sum at one. It ranges from −4 to +64 in the linked files. The 8,658 static sites span 682 templates. Under the unforced controls, 4,909 have a first-difficulty result different from the number in the mission's first field. Region containers often store zero in that field. This count therefore cannot measure errors in the in-game UI.

Two priority tests illustrate why the fallback matters.

* At 551/0 the objective returns 1,000 even with a forced mission level of 321. When the session has a nonzero selected key and mode 2, `5EEC88` bypasses the objective. With the sample's selected mission the output is 1,025, or 321 under the force.
* At 34/0 the ordinary route returns 1,025 or 321. `597E70` checks the nonzero override at `+3A` first. Mission flags `01000000` and `04000000` then select the session's `+2C18` and `+3024` values respectively. For the region path, `5880CC` also checks active context flags before consulting a grid.

The base atlas keeps 360 inputs unresolved. All 270 session-level sites were replayed with 13 and 1,289 as controls. The 90 fallback sites were replayed both with no active mission and with the schoolhouse as an external context. Those 720 tests establish dependency, without assigning the synthetic results to real encounters.

## Region geometry

The lookup links 03/408 world and grid keys to 03/717, the name directory and archive 00. The five grids contain 20,480 scan lines and 115,855 encoded runs. Every row boundary, width and final byte was checked. The region directory in 03/720 has 42 rows and 114 distinct world and zone pairs.

| World key | Archive 00 member | Grid | Runs |
| ---: | ---: | ---: | ---: |
| 150 | 0 | 4,096 × 4,096 | 42,459 |
| 177 | 7 | 4,096 × 4,096 | 21,223 |
| 224 | 8 | 4,096 × 4,096 | 23,782 |
| 53 | 4 | 2,048 × 4,096 | 14,837 |
| 234 | 11 | 4,096 × 4,096 | 13,554 |

Scale the placement's X and Z coordinates from the world origin using single precision. The replay uses the flipped scan line and the first cumulative run boundary greater than or equal to X. Interior points also use the four neighbors. At 1184/149 the center code 2 becomes 4, at 1272/176 code 5 becomes 6, and at 1334/20 code 6 becomes 7. The region slot supplies a signed adjustment for difficulties one through three. At 388/0 the first result clamps to 1.

## How high can the setting go?

The menu for 提高建议等级 is under 战绘卷 in the shrine on 仁王的旅途. The localized help key is `042B1C95`. The cap reads the **highest cleared floor**. The display at `204561F` reads the same byte as `23FFFD0`, formats the first twenty floors directly and subtracts twenty for the 深处 label. The nearby counter at `+4C` is a different input.

| Highest cleared | Maximum increment |
| --- | ---: |
| Ordinary floors 1–20 | 0 |
| 深处 1 | 25 |
| 深处 2–79 | 25 + 20 × (depth − 1) |
| 深处 80 | 1,600 |

The final step is **15**, from 1,585 to 1,600. The reader uses the nonnegative difference between the selected 03/457 row and mission key `4A21`'s fourth value, 1,000. All 256 byte inputs were checked. Zero and out-of-table inputs returned zero in this fixture. A cap and the player's chosen value are separate inputs. The tested level routine consumes the latter. Item quality, cup frequency and actual floor selection require separate evidence.

## What the counts include

Of 161 rows of 03/478, one has no resource key. Nineteen nonzero keys used by 22 rows do not resolve through the pinned name map. A further 13 rows point to twelve empty resources. Rows 146 and 147 share empty member 917. The 125 nonempty resources yield 9,018 distinct placement IDs and 697 matched prototype keys.

| Mission labeling | Linked placements | Static level | Adjustable sites with the ordinary builder | Cross 1,000 within +4 |
| --- | ---: | ---: | ---: | ---: |
| Named in both languages | 4,037 | 3,767 | 3,649 | 102 |
| Placeholder label | 4,909 | 4,819 | 4,193 | 321 |
| Missing a binding | 72 | 72 | 6 | 1 |

The placeholder group includes all 4,180 successful regional lookups. A region can have a valid name even when the enclosing mission has a placeholder. Neither a name nor a grid proves that the player fights that actor. Report a specific mission or region in a guide and independently check the encounter on screen.

## Reproduce

Use `encounters.py`, `geography.py`, `encounter_levels.py`, `level_context.py` and `population.py` in the local research kit. The catalog joins `encounter-rows.json` and `placement-levels.json` on the first three fields, then `encounters.json` and `encounter-levels.json` for names and keys. The six exact comparisons per static placement cover difficulties 1–4 at +0 and difficulty 4 at +25 and +1,600. All **51,948** matched. The captures use an empty active override list except in the explicit priority tests. The two external handle substitutions do not simulate the world scheduler.
