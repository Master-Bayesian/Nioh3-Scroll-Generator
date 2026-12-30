# Which scroll line helps this hit? · PC 3.01.01

**A weapon swing can use the Beast route.** On Kurama's Slicer (鞍马之妙剑), the first eight entries of `common.7 / 59 / 17168` use the level-based replacement. The first entry goes from **538 to 699** with Path of the Beast. Path of the Ruthless leaves it at 538. A Cyclone Kick (蹴闪) entry that uses unarmed attack goes from **398 to 478** with Ruthless. Beast leaves that entry at 398. Identify the individual damage row before choosing a scroll.

[Research index](combat-research.md) · [Attack sources](which-attacks-scale.md) · [Scroll assembly](equipment-assembly-and-scrolls.md) · [Earlier scroll investigation](../pc-v3.00.02/scroll-paths.md) · [Evidence](combat-evidence.json)

## Keep the scroll equipped on both sides of the comparison

The controlled profile uses a level 180/+0 R4 Calamity scroll (`D523`) in active slot 15, a level 200/+30 weapon (`39D9`), selector 1, style 1, six status objects, a direct owner and a fixed target. It changes only the second line on the scroll. The reference has no path. An earlier [weapon comparison](which-attacks-scale.md) used a different loadout with no active scroll. Its 367 for Cyclone Kick is a separate denominator. Slot 5 has an input of 2,442 in that study and 2,524 here. Comparing 367 with 478 would credit part of the scroll's base value to the path.

Each of the three builds runs the original weapon writer, the four ownership fields and the complete hit for 12,505 direct and 877 resolved global entries. Use the current provenance sequence at `0x931795..0x931878`. Keep the bytes of the original motion entry. Do not count five references that require an earlier collision as independent attacks.

| Line | Standard route, 13,144 entries | Replacement route, 238 entries |
| --- | --- | --- |
| 畜生道 · Path of the Beast | No changes | 232 HP results and 230 Ki results changed |
| 修罗道 · Path of the Ruthless | 9,325 HP results and 2 exit codes changed. Ki stayed fixed. | No changes |

No input attack number changed. The comparison checks every entry against its own control. An unchanged total may come from a zero channel, truncation or a separate branch. Entry counts are **not** usage rates. The Cyclone Kick key above is `0x6000000FD / 325 / 25050 / 0`. Kurama's Slicer entries 8 and 9 on the quoted parameter give zero HP in all three runs. This test says nothing about how many entries connect.

## Which side owns the risk?

Read the following as isolated coefficients before the two HP channels truncate independently. The attacker line was built through the original stat path. A receiver control turns on one corresponding flag directly in the target bank. The two sides are independent.

| Side and gate | Parameter and route | Controlled result (physical + elemental) |
| --- | --- | --- |
| Attacker `D+76F`, standard route with packet `+288` | `3CE1` stores `20.0` (percentage points) and native `0x69DCD2` multiplies by `0.01f` (`+0.20` additive to the tested pool near `0x69DCA6`) | 608 + 352 = 960 becomes 729 + 422 = 1,151 |
| Same, with 60 points already at `D+154` | Pool goes from 1.60 to 1.80 | 973 + 563 = 1,536 becomes 1,094 + 634 = 1,728, a 12.5% increase |
| Attacker `D+76E`, replacement route with `+296` | `446F` gives ×1.30 HP, `855D` gives ×1.20 Ki near `0x6A19A6` | 322 + 162 = 484 becomes 418 + 210 = 628. Ki rises from 122.99 to 147.59. |
| Receiver `D+76F` | `344C` gives ×1.30 HP at `0x6A3629` on both routes | 960 becomes 1,248. Ki stays at 122.99. |
| Receiver `D+09` (色界) | `1614` gives ×1.15 Ki | 960 stays 960. Ki rises to 141.44. |
| Receiver `D+08` (无色界) | `E9D9` and `8B5B` give ×1.25 HP and Ki near `0x6A3672` | 960 becomes 1,200 and Ki rises to 153.74. |

The 800 mixed-channel controls cross both styles, both ownership branches, ten attacker choices, ten receiver choices and two starting bonuses. The attack uses 26 physical and 14 elemental motion with a prescribed elemental input. The unrounded values are observed at `0x6A43D0`. The 20-point line does **not** imply 20% more final damage on every hit. At the synthetic target's 1,200 HP, 960 returns 2, while both 1,200 and 1,248 return 0. At 1,201 HP the 1,200 result returns 2 again. All 30 threshold controls keep the initial packet intact, with no rescue effect. These are the damage routine's outputs before the caller changes HP.

## Reproduce the path selectors

| Effect | Group | Bank byte | Name |
| --- | --- | --- | --- |
| 5A80 | 18AF | 76C | 地狱道 · Path of the Demon |
| E2E1 | 0432 | 76D | 饿鬼道 · Path of the Ravenous |
| A153 | 1A00 | 76E | 畜生道 · Path of the Beast |
| CF2B | 8048 | 76F | 修罗道 · Path of the Ruthless |
| BA1C | C652 | 770 | 人道 · Path of the Avaricious |
| 8BDA | 3787 | 771 | 天道 · Path of the Gods |
| C21E | 8881 | 0A | 欲界 · Steered to Desire |
| CB6E | 5EAA | 09 | 色界 · Steered to Form |
| 1FCF | B709 | 08 | 无色界 · Steered to Formlessness |

On a controlled `E604` scroll, 1,008 collector checks vary the nine aliases, seven line positions, active style, line mask (0 or 127), disable byte and owner bank. Only the enabled active scroll submits a group. A zero ordinary mask still permits the line. Disabling the lines retains the base scroll value. The 40 corresponding builds using `D523` at index one and `E604` at the same index match in submitted groups, flag vector and attack input. The E604 experiment isolates the reader. It does not imply the ordinary generator offers these lines at every position or on that scroll.

No inference is made here about status duration, elixir recovery, guard cost, generation weight or the chance of an encounter. An effect without a direct HP change may be useful through a different mechanic. See `scroll-paths.json` and `path-comparison.json` for the case keys and `path-comparison-rows.json` for all 40,146 contacts.
