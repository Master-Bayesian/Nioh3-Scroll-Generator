# How worn effects become combat inputs

PC 3.01.01 · file version 3.1.1.0 · [Scope and evidence](combat-research.md) · [Clan example](clan-benefits-and-positive-effects.md) · [Reference data](combat-evidence.json).

## What changes a loadout decision

A set icon, a nonzero item template field and a counted piece are different observations. A collector may ignore the ordinary line mask for the first set marker, count only one of two identical fixed items, and admit only a subset of rewards from the inactive style. Reconstruct admission before summing any group values.

| Decision | Current result | Use in scoring |
| --- | --- | --- |
| Is every type-3 item armor? | 327 armor and **9 accessories** among 336 template rows with a nonzero set field | Subtype `+0x60 == 0x2D32` identifies accessories |
| Does every nonzero template marker count? | 415 declarations, **407** actual fixed members in active lists | Join item ID to the fixed-member array and require the live record's marker |
| Does the first raw value obey the cap? | A single 900 on group `0x00EC` or `0x5CCE` collects as **800** | Cap the first insert as well as a merge |
| Do two requirements reductions save two pieces? | The tier reader tests presence of group `0x38BA` once | One virtual piece per applicable style, including plus thresholds |
| Which items affect a tier's value? | The top `max(1,threshold − reduction)` levels, each clamped at 200 | Averages are floor division. Do not use the player level or all equipped levels |
| Does a higher PLUS level increase the level sent to a set? | `0x7161B4` uses the base level, independently of reinforcement | Ignore item `+0x0A` in this particular formula |

## Typed joins and excluded rows

The active archive keys and offsets below are decimal ordinals with hexadecimal field offsets. All joins use IDs. Row position is a separate index.

| Archive 03 | Shape | Fields used |
| --- | --- | --- |
| 282 | 3,785 × 416 | item `+0x152`, template marker `+0x154`, mode `+0x182`, armor subtype `+0x60`, school `+0xB0 & 0x1800` |
| 901 | 3,997 × 216 | effect ID `+0`, group `+2` |
| 329 | 1,260 × 112 | signed cap `+4`, side key `+8`, group ID `+0x0C`, label `+0x2C`, maximum-mode flag `+0x50 & 4` |
| 273 | 106 × 220 | side key `+4`, active marker `+0x0C`, member count `+0x10`, seven member IDs at `+0x18+4i`, seven rewards at `+0x34+0x18i` |
| 143 | 501 × 10 | five unsigned 16-bit coefficient columns per ordinary set level |

For instance `0x4CC3` is an **effect**. Its group is `0xF9DF`, its side key is `0x7B06`, and one reward group is `0xF2CA`. The group is never the lookup key of the workshop's marker-indexed `sets` object. The sort value at ordinal 273 offset zero is also unsuitable. All 103 active joins and their 635 reward definitions match the current generated [workshop data](../../../../apps/workshop/set-bonuses.json). The 501 coefficient rows match independently. Rows 0, 95 and 100 are inactive. Some disabled payloads are nonempty.

### Membership correction

The aggregate "336 armor, zero accessories" in the [earlier set notes](../pc-v3.00.01/set-bonus-and-set-bonus-plus.md) combines two equipment classes. On the current build, 71 melee, 8 ranged, 327 armor and 9 accessory templates declare a marker. Active fixed membership contains **68 melee, 8 ranged, 322 armor and 9 accessories**. The nine are visible in the item-level evidence. One example is `0xA9D8`, 弘法大师的念珠, in 弘法利生.

An independent collector test made a synthetic 185-level plus item with the template's own declared marker for each of the 415 IDs. Eight cases did not increment a piece count.

- `0xFD91`, `0x204F`, `0xACD3` point at `0xF6B6 → 0x7D73`, side key zero. No side entry is created.
- `0x5EF5`, `0xF210`, `0x0781`, `0xA6E2`, `0x3A12` (万两义贼之铠) resolve `0x619A → 0xCFF3 → 0x6D81`. An entry exists with count zero. These five IDs are absent from the six listed members of 绝景哉.

This result applies at the input of `0x316E5C`. It cannot establish how an upstream transformation, a special mode or an inventory record presented to the player maps to those raw IDs. Do not report these items as broken from this result. An alias rewrite before collection could change the outcome.

## Collection order and exceptions

`0x317030` orchestrates the rebuild. The weapon and equipment paths (`0x314F80`, `0x316354`) call `0x316E5C` for a supplied mask or `0x316D2C` for the reduced path before the set sweep `0x317D08`. A specific cross-style signal can repeat the weapon pass. `0x3143EC` and `0x31604C` appear later. State `+0x7D0` can block contribution. Item validity, ability requirements and per-slot weights are upstream decisions.

Each of seven record slots carries the effect ID at `+0x38+0x18i` and its raw value at `+0x3C+0x18i`. The empty ID is `0xFFFFFFFF`. `0x20016C` resolves with `0x201F2C` at manager `+0xC8`. `0x203164` returns the group row from manager `+0xA8`. The first nonzero side key is processed before the ordinary bit mask. The reduced path accepts that marker and group `0x38BA`. The ordinary path suppresses attack-performance group `0x8459` on weapon types 1–2 and defense-performance group `0xDA05` on type 3. A synthetic duplicate-marker test is a control for branch order, never permission to equip two Graces on one item.

Collector `0x317F58` uses `store + 0x35D4 + 0x1158 × style`. The first 256 entries have stride 12. Count is at `+0xC00`. A full table still merges a known group and rejects a new 257th. `0x3182E0` maps seven requirement groups (`F8B5, ECC5, 4329, 3711, 89DE, 35BE, B51B`) to the seven values at `store+0x14`. An above-threshold raw value fails admission.

For the nonnegative synthetic inputs exercised, normal accumulation sums contributions with the row's nonnegative cap when present. A maximum-mode group stores the largest raw and separately increments its duplicate field. Dispatch uses their sum. `0x38BA` keeps the maximum without a duplicate increment. Both orders `[11,10]` and `[10,11]` on `0xF2CA` yield 12. Seven threshold groups, 123 non-threshold maximum-mode rows and 1,129 other nonzero rows were checked. Four rows have a nonnegative cap. The null key is tracked separately. A no-write probe in a cleared fixture may be a direct lookup such as `0x8A17` or require contextual state.

## Fixed sets, Graces and plus pieces

`0x314898` reserves at most 20 side entries per style. The array begins at `+0xC04`, stride `0x44`, count at `+0x1154`. `0x3149C8` updates a single entry. The stored side key is followed by total and plus counts at `+4/+6`, one reduction at `+8`, style at `+0x0C`, seven levels at `+0x10`, seven prefix averages at `+0x1E`, seven item IDs at `+0x2C` and per-member plus marks at `+0x3A`.

**Fixed membership.** Each item must match a member slot. The first positive-level occurrence increments the count. A repeat must be strictly stronger in the level coordinate to replace it. For the tested member, ordinary 120 followed by plus 119 or 120 leaves the plus count at zero. Plus 121 raises it to one. A stronger ordinary piece after a marked plus raises level without clearing that plus mark. Entry order matters for ties. Bit 19 of the equipment flags at `+0x18` supplies the plus state. Bit 21 makes the set level zero. Test that transformed representation separately from normal positive levels.

**Grace membership.** Seven positive levels occupy free positions and are sorted. A later piece can overwrite the last occupied position even if weaker. A synthetic sequence ending in `[... 133]` changed its weakest value to 10 when the eighth input was 10. The count stayed at seven. A simple top-seven algorithm would differ in this controlled case. Natural eligibility and the actual equipment traversal order still matter.

**Tier sweep.** There are 67 fixed sets and 36 Graces. The 635 active tiers use 354 reward groups. Of these tiers, 67 use the plus count and six permit an inactive-style source. Group `0x38BA` is detected by presence. Repeated raw values `(1,1)` or `(9,2)` still yield one reduction. Presence with synthetic raw zero is an explicit edge test. Evaluate each reward in the following order.

1. Require total count plus reduction greater than one and a matching style or cross-style flag. Select the plus count only when tier flag bit 0 is set. Require this count plus reduction to meet the threshold.
2. `0xA5E8D8` selects the prefix for `threshold − reduction`, at least one. Prefixes use the descending nonzero piece levels of the entry. Even a plus-only gate selects from the shared prefix array. Flag bit 1 permits a cross-style contribution to the active style.
3. `0xA1EFA8` clamps the **lookup** to 500. The ordinary path feeding it clamps each piece to 200. Compute `base + truncTowardZero(scale × coefficient[level][column] / 1000)` using the tier's signed fields, then insert through `0x317F58`. The 300 and 500 rows in the lookup tests are deliberately outside the ordinary reachability bound.
4. Foreign rewards `0xD7BF` into style 0 or `0xCB4B` into style 1 can set the repeat-pass byte at `state+0x7D1`. Among the six current foreign tiers only `0xCB4B` matches a rescan key. None supplies `0xD7BF`.

The six cross-style tier instances are 太平先驱 twice (`0xCB4B`, `0xAFD5`), 凋零勇将 (`0x4843`), 悲剧英雄 (`0x93F0`), 显净土真实 (`0x766B`) and 机智勇士 (`0x6F28`). Only these flagged tiers pass the tested foreign-style check.

## Checks and limits

- `groups.py` checks 1,303 collection cases and 4,083 inputs. Both probes per descriptor run the pinned dispatcher. Neither the numerical probes nor the cleared actor fixture gives a ranking of available effects.
- `sets.py` checks 12,065 level evaluations, 3,390 local and 1,648 foreign-style configurations, 309 reduction controls and 103 disabled-state cases. The synthetic counter grid includes purposely impossible states to isolate predicates.
- `worn.py` checks all 3,996 nonzero aliases through the effect resolver, 23,346 normal-line cases, 112 mask boundaries, 886 set-marker cases, 1,628 fixed member prefixes and 268 full fixed-set chains, plus duplicate, overflow and clan fixtures. Three modeled jump-table entries for 4/8/12-byte overlapping moves route to the original copy instructions. Independent overlap controls cover these and the native 16/20/24-byte path. No score logic is replaced.
- `compatibility.py` checks both armor subtype and member identity. The 1,024-subset counterexample for the two positive-status five-piece rewards is in the [clan notes](clan-benefits-and-positive-effects.md).
