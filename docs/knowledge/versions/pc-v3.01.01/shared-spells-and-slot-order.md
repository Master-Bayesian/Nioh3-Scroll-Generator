# Which core determines a shared talisman's attack?

PC 3.01.01, build 27649325 · [Reference](combat-research.md) · [Evidence](combat-evidence.json) · [Passive effects and flat contributions](soul-core-contributions.md) · [Projectiles](projectile-programs.md)

## A controlled swap

Take two Yin slots and Water Shot Talisman (水弹符). Keep the hand input at 2,542, the Onmyo stat at 558, all active status effects fixed and the same neutral defender. Put Lesser Umi-bozu (小海坊主, A) and 妖蟹 (B) at rarity index 5, no special level flag. Lists are read in ascending physical slot order. The two sources share spell key `0x0f9f`. One accepted contact uses global row 520.

| A | B | Ranking A / B | Chosen source | Spell component | Packet attack | HP channel |
| --- | --- | --- | --- | ---: | ---: | ---: |
| 180 +30 first | 200 +28 second | 489 / 489 | A | 2,487 | 2,514 | 1,759 |
| 180 +30 second | 200 +28 first | 489 / 489 | B | 2,517 | 2,529 | 1,785 |
| 181 +30, either position | 200 +28, either position | 490 / 489 | A | 2,492 | 2,517 | 1,764 |
| 200 +99 first | 197 +100 second | 1,199 / 1,199 | A | 5,007 | 3,774 | 3,520 |
| 200 +99 second | 197 +100 first | 1,199 / 1,199 | B | 5,022 | 3,782 | 3,528 |
| 200 +99 | 196 +100 | 1,199 / 1,198 | A, either order | 5,007 | 3,774 | 3,520 |
| Empty | 196 +100 | — / 1,198 | B | 5,017 | 3,779 | 3,525 |

**Order only breaks equal scores.** On this target, moving B to the front gains 26 damage in the first pair. Raising A by one level then loses 21 from that better order. In the second family, a 196 +100 B can deal five more on its own than with A also equipped. The change is downstream of a single-key selection. No duplicated passive or charge count is needed.

The table uses diagnostic level combinations. A score calculation cannot establish that any particular item drops at that level with that upgrade, that its slots are available or that enough charges exist. Both placements are synthetic and the stat page is held fixed. Proof of a permitted natural drop, a complete loadout and footage of the same hit are separate requirements for a player-facing demonstration.

## Why both outcomes are possible

1. **Slot writes.** `3482c4` copies a core through `3485e0`. The current lookup `316b7c` and `346b80` choose the u16 item key at `03[216]+18` in slots 0–1, or `+1c` in slots 2–7. Offsets here and below are hexadecimal. Each key is cached at `STORE+7c0+2*i` next to eight records beginning at `STORE+80`, stride `e8`. `STATE+7d8` points to the store. The harness checks 96 × 8 writes and reads, followed by clears.
2. **Selection.** `2311a8c` asks `1cb9a4c` for each cached key. Matching slots are scored by `71fddc`. At `2311aff`, a current score greater than **or equal** to the new score skips the replacement. Starting at zero matters. A miss yields level 1 and +0. A zero key is outside this query domain because empty slots also have zero keys.
3. **Level.** `7161b4` uses zero with record `+18` bit 21 set, otherwise the lesser of the unsigned level and 200. Add the rarity-row `03[66]+18` value (0, 1, 2, 3, 4 or 9) to get `x`. `716204` clamps the upgrade to get `y`. The tested rule inputs 1, 2, 3, 4 and 5 cap at 5, 15, 30, 100 and 120. Input 5 is a branch test with no progression claim. The examples use 4.
4. **Ranking.** The cold path `1be7e98` makes the score `x + 10×min(y,99) + 3×max(y−99,0)`. A +100 is worth three more points than a +99. Rarity and level belong to the same winning record as the upgrade.
5. **Power read.** `230ed68 → 1dcef84` sums the u16 fields in `03[1359]` at `min(x,210):+46` and `y:+48`. The latter helper also caps at stage limit plus option `aeac` (3), already above the selected value. `230ce8c → 1dcefe0` separately sums `+4a/+4c` and scales by 0.001. That second value stays at 1.0 over the evaluated ordinary nonzero levels. `230cec8` is a different reader.
6. **Projectile.** For player-owned class 4 on this route, `4ef231..4ef334` combines the hand reader `abb50c` with that component. Options `6f83` and `690d` each contribute 0.5. The sum truncates before the prototype percentage. A zero percentage field becomes 100. The other field uses curve `9663` at the actor's `+1c4` times the second value above. It stays at approximately 1.33425 in this table. One complete `69a814` calculation produces each HP result. [Attack and defense](attack-defense-and-motion.md) explain why the difference does not pass through linearly.

## All shared Yin keys

The 96 records have 95 distinct nonzero Yang keys and 82 distinct nonzero Yin keys. The two domains do not overlap. There are 69 single-source and 13 double-source Yin keys. Snowclops (雪入道, row 33) has neither. Row numbers below address `03[216]`, never the localized name table.

| Yin item | Key | First source in table | Second source in table |
| --- | --- | --- | --- |
| 禁水符 · Waterstop Talisman | `0x8f92` | 狱卒鬼（八寒） (1) | 油伞妖 (43) |
| 斩冲符 · Cutting Blast Talisman | `0x5c8e` | 夜行兵 (6) | 马头鬼 (56) |
| 发气符 · Ki Burst Talisman | `0x69a6` | 山彦 (7) | 姑获鸟 (40) |
| 封气符 · Lifeseal Talisman | `0x8ccc` | 饿鬼 (13) | 棘饿鬼 (14) |
| 刚力符 · Power Talisman | `0x729d` | 妖鬼 (16) | 怨灵鬼 (65) |
| 克金符 · Weakness Talisman | `0xed03` | 狂骨 (19) | 赤河童 (67) |
| 水弹符 · Water Shot Talisman | `0xf9f` | 小海坊主 (25) | 妖蟹 (29) |
| 金刚符 · Steel Talisman | `0xaffd` | 猿鬼 (31) | 泥墙 (70) |
| 结界符 · Barrier Talisman | `0xbbeb` | 惧鬼 (50) | 阴摩罗鬼 (64) |
| 修罗符 · Carnage Talisman | `0x10de` | 茨木童子 (51) | 血刀修罗 (66) |
| 迟钝符 · Sloth Talisman | `0x3363` | 女郎蜘蛛 (62) | 大太法师 (77) |
| 开运符 · Luckbringer Talisman | `0x1440` | 河童 (68) | 福河童 (88) |
| 减气符 · Dissipation Talisman | `0xad5` | 蛤蟆附身 (79) | 铁鼠 (80) |

The table means these sources refer to the same item. Only the tested attacks establish a particular damage path. Some items apply an effect without a projectile. Two records named 召雷符 (Lightning Talisman) illustrate the reverse problem. With 鬼火（雷） in a tested Yin slot at 200 +100, `03[282][1864]` key `f450` reads 209 +100 and component 5,037. The other item `[1957]` key `d61c` falls back to 1 +0 and 73. The display strings cannot identify the binding.

## Reproduction and limits

- `core_keys.py` compares 3,120 native reader trials across levels, flags, rarities, upgrade boundaries and stage inputs. Its lookup controls include 180 +30 in Yang only (no Water Shot match) and in either the first or last Yin slot (same component). Passive gates and item use remain independent. A missing-key packet is a diagnostic, not permission to cast.
- `spell_order.py` rechecks the two axes in the original readers before combining them. The 180–200, +0–30 rectangle has 651 points and 321 different scores. Of those scores, 301 have multiple powers, 304 admit a weaker winner than some lower score. These counts overlap. They are not frequencies in player inventory. At exactly level 200 and one rarity, +0–100 yields 101 distinct scores with no reversal.
- Read `core-keys.json`, `spell-ranking.json`, `spell-order.json` and `spell-packet.json` in the local research bundle. Each extremal pair is checked alone, in both orders and against the same neutral receiver. `shot-bridge.json` also carries the +99/+100 controls through the real script and the attack builder. World overlap and live HP loss are outside that comparison.
