# Clan benefits and the positive-effect count

PC 3.01.01, file version 3.1.1.0 · Steam 27649325 · 2026-12-27 UTC. All addresses are RVAs in the pinned capture. [Evidence and scope](combat-research.md) · [Equipment and sets](equipment-group-and-set-pipeline.md) · [Machine-readable cases](combat-evidence.json).

## Decision

With no other `0xF2CA` source and at the same effective benefit step, **six qualifying statuses** first put Kuroda ahead of both Yamauchi at 999 familiarity and the eligible Shinsengumi attack component. At the top step the three components at six are **10.4%, 10.2%, 10.2%**. At five, Kuroda supplies 9.4%. At fourteen, it supplies 20.4%. These are additions to an eligible pool. Two percent figures can have very different resulting hit gains.

**If the active set already supplies grade 10, this recommendation changes.** At six counted objects, the grade-10 set alone gives 10.2 points. Adding top-step Kuroda raises the term to 10.6. Adding eligible top-step Yamauchi at 999 familiarity or Shinsengumi instead retains 10.2 and adds another 10.2. See the [fixed-loadout comparison](#fixed-loadout-comparison).

The comparison fixes one selected benefit, the same ladder progress and a hit that reaches the relevant branch for each alternative. It does not assert a top-three clan ranking, a practical buff rotation, an average over time, or exact displayed HP loss.

| Effective step | Kuroda grade | At 5 | At 6 | Yamauchi, 999 | Shinsengumi, attack | First strictly above both |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 4 | 8.0% | 9.0% | 8.8% | 7.5% | 6 |
| 1 | 5 | 8.2% | 9.2% | 9.0% | 8.0% | 6 |
| 2 | 6 | 8.4% | 9.4% | 9.2% | 8.4% | 6 |
| 3 | 7 | 8.6% | 9.6% | 9.4% | 8.8% | 6 |
| 4 | 8 | 8.8% | 9.8% | 9.6% | 9.2% | 6 |
| 5 | 9 | 9.0% | 10.0% | 9.8% | 9.6% | 6 |
| 6 | 10 | 9.2% | 10.2% | 10.0% | 9.9% | 6 |
| 7 | 11 | 9.4% | 10.4% | 10.2% | 10.2% | 6 |

## The complete ladder

Archive 03 ordinal 1365 starts at byte 8 with 51 records of 152 bytes, including the dummy. Retain the trailing area separately. The clan ID at `+4` joins the label key at `+0x0C` to archive 17 bundles 140 (Chinese) and 543 (English). Slots at `+0x30` and `+0x3C` contain a group ID, signed base and float increment. Resolve the group in ordinal 329 by `+0x0C`, then its text key at `+0x2C`. Fifty clans yield 100 benefits and 99 distinct groups. The two slots and the two weapon styles have separate storage.

1. `0x24919D8` uses the ten ascending u64 boundaries at `0x3F05020`. They are 0, 1,000, 3,000, 6,000, 10,000, 15,000, 21,000, 30,000, 42,500 and 60,000. The rank is the largest reached index from 0.
2. `0x2491D94` obtains contribution via `0x2B83050`. With the elapsed-time contribution absent in the fixture, `step = min(7, rank + current_member)`. Each raw benefit is `base + trunc_f32(increment × step)`. A current member can reach step 7 at 21,000 effective contribution, an unselected clan at 30,000. Step 0 is the non-member baseline. The fixture does not calibrate the clock contribution.
3. Selected benefits at player `+0x63B0` feed `0x319369..0x3193AD` in two records per style, stride 16. Model only the selected entries. Do not add the entire roster to the character.
4. `0x317F58` collects by group for the selected style. `0x317719..0x31775C` reads the collected base and duplicate increment and calls `0x6FDB28`. The group may also have a direct reader. The reference cases below cover both routes.

The offline ladder suite covers 30 boundary probes and 2,000 comparisons of the 100 raw benefits across ten boundaries and two membership conditions. The test roster and all computed grades are in `clans.json` in the reproducible local package.

## Kuroda · 黑田 · 伤害反映（正面效果数）

Group `0xF2CA`, clan 13 slot 0, grade `4 + step`. The dispatcher reaches the signed maximum at `0x6FDFC8` via cold code `0x1BE4B4F`, updating `D+0x2FC`. In the main calculation at `0x69A814`, packet `+0x289` gates the enclosing block at `0x69FF6E`. A negative grade skips the count. Count zero skips the curve. An attack satisfying `+0x288` alone does not establish the `+0x289` predicate.

- `0x230CDFC` walks the actor's status container at `actor+0x2DC0`, tree pointer `+0x368`, via `0x356014`. Each node holds the object at `+0x28`. Object `+0x14` bit 0 and the result of the object's virtual method at `vtable+0x78` must both be true. Count the objects the game accepts. A count of HUD icons, unique localized names, separate item effects or casts is insufficient.
- Constructor `0x22FD4B4` installs `0x3DD2608`. Its `+0x78` slot resolves to `0x2312750` using the retained pointer basis. This method selects descriptor `0x312` when `object+0xA8 >= 1.0`, or `0x9F` below one. `0x356180` reads ordinal 1275, key `+0x14`, flags `+0x08`, bit 3. These descriptors have flag words `0x1F8` and `0x1F0`. The comparison is specific to this class. The [source and timer study](status-sources-and-suppression.md) exercises the original ordered insertion. Two different strengths at the same key can count twice while one wins the ordinary multiplier. Equal comparison values can replace an earlier entry.
- The caller at `0x6A0023` obtains the term via `0x230D83C` and curve `0xB554`. Grade clamps to 17 in the 18-column matrix. This width does not imply that the clan can reach grade 17. Counts above fourteen remain on the final plateau in the tested grid.

For a nonnegative grade `g` and a positive integer count `n`, add `0.2 × min(17,g)` percentage points to the following base. The result is zero at count zero or without a grade. Float rounding is performed by the game code.

| Count | Base, percentage points | At grade 11 |
| --- | --- | --- |
| 1 | 2.2 | 4.4% |
| 2–6 | 2.2 + n | 6.4% through 10.4% |
| 7–10 | 8.2 + 1.5 × (n − 6) | 11.9% through 16.4% |
| 11–14 | 14.2 + (n − 10) | 17.4% through 20.4% |
| 15 and over | 18.2 | 20.4% |

The first two statuses add 4.4 and 2.0 points at grade 11. The steepest sustained interval is seven through ten. For example, keeping four more statuses after ten buys four points. This does not measure their activation costs.

### What a 20.4% entry changes

`0x59C114` accumulates factors at or above 1 by adding the excess. Factors below 1 multiply a separate lane. `0x6A0D17..0x6A0D54` merges the excess from `[rsp+0x70]` into the outgoing physical and elemental pairs at `+0x30` and `+0x38`. In the reached positive branch a physical pool of 1.600 becomes 1.804 (`+12.75%` relative), while an elemental pool of 1.200 becomes 1.404 (`+17.00%` relative). Later mitigation, integer conversion, component caps and specific target rules still apply.

### Can two sets stack with the clan?

The five-piece tiers of Ingenious Schemer (奇策百出, marker effect `0x4CC3`) and Suppression Force Commander-in-Chief (讨伐军总大将, `0xC43E`) both supply `0xF2CA`. With 200-level pieces each supplies raw 10. With the clan at 11, **one** additional source reaches grade 12 (20.6% at fourteen). Even a smaller lower-grade duplicate grants the same single increment when the stronger source is already present. Full armor does not produce 11 + 10 grades.

At four level-150 pieces without threshold reduction neither supplied the five-piece term. With a one-piece reduction the first supplied 8 and the second 10. Both moved the existing grade 11 to 12 and changed the fourteen-object term from 20.4% to 20.6%. The grade-10 comparison below therefore does not describe the lower standalone grade-8 source. Both collector fixtures supplied style 0 to isolate the arithmetic. They do not establish that either school can equip both lists.

Two injected contributions would yield grade 13 (20.8%). That is a negative control. Enumerating all 1,024 subsets of the two five-member lists gives only 324 within a relaxed single-style capacity, maximum six pieces total. The two reduced five-piece thresholds would require eight. Neither tier is cross-style. They also carry different school masks. No normal two-set recommendation follows from this synthetic grade.

## Fixed-loadout comparison

Hold one grade-10 set source fixed and vary only the named benefit. The test selects the top step, a present held weapon at familiarity 999 and packets that enable both terms. Each row shows the **combined addition in percentage points to the equipment pool**, relative to no such sources. The ordinary status factor is common within each row and is excluded from this table.

| Eligible objects | Set alone | Set + Kuroda | Set + Yamauchi | Set + Shinsengumi |
| ---: | ---: | ---: | ---: | ---: |
| 6 | 10.2 | 10.6 | 20.4 | 20.4 |
| 14 | 20.2 | 20.6 | 30.4 | 30.4 |

For a neutral initial equipment pool at six objects, the marginal effect of Kuroda over this set alone is `1.106 / 1.102 − 1`, about **0.36%**. The same calculation for Yamauchi is about **9.26%**. Other additions reduce both marginal percentages. Different equipment, availability and the other clan slot can reverse a recommendation. The 960 cases in `clan-switch.json` cover counts 0 through 14, the set source present or absent, eight steps and four choices. They supply the group after the independently tested set collection. They do not claim that a particular character owns these items.

## Yamauchi · 山内 · 伤害反映（爱用度）

Group `0x8A17`, clan 45 slot 0, grade `2 + step`. A direct group lookup (`0xA54D98`) feeds `0x230E684` and `0xDD41`. Both the held-weapon and slot-13 code ranges were exercised. The raw integer at item `+0x14` is divided by 100 with integer truncation. An empty record or item flag `+0x18` bit 23 suppresses the tested contribution.

| Familiarity (raw divided by 100) | 0 | 200 | 600 | 700 | 800 | 900 | 999 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Grade 9 term | 0.0% | 2.4% | 2.8% | 4.2% | 6.2% | 8.2% | 10.2% |

These are samples of the actual piecewise curve. Treating this entire range as a flat 10% misprices a newly acquired weapon.

## Shinsengumi · 新选组 · 不可违背武士道

Group `0xE890`, clan 50 slot 0, grade `1 + step`. The outgoing branch after packet `+0x288` reads `D+0xAFC` and key `0x00EF` at `0x69D23B..0x69D289`. Curve `0x00EF` stores permille values (`75..107`), and native `0x69D267` multiplies by `0.001f` (not `0.01f`): grade 8 adds `102 × 0.001 = +0.102` (+10.2% additive to the outgoing pool). The later target-side lookup at `0x6A2ADB` switches to the receiving state. `0x6A2D3B..0x6A2D8F` uses the same field, packet `+0x282` and `0x2311274` (`0x882C`, also multiplied by `0.001f` at `xmm10`) to add **50 points** (`+0.50`) to the received physical and elemental pairs at grade 8 when that packet byte is set. Clearing it removes the term. In 36 two-actor controls the outgoing term follows the attacker and `+0x288`, while the receiving term follows the other actor and `+0x282`. The two-actor test injects the bytes to isolate their effects. The [packet producer and prototype study](direction-and-attack-ownership.md) also calculates the direction from coordinates and applies the receiving term across the current descriptor table.

## Reproduction and decision boundary

The local replay uses `clans.py`, `contrast.py`, `clan_switch.py`, `sets.py`, `worn.py` and `compatibility.py`. The component tests cover 480 count/grade samples and 136 tree-to-pool runs, with separate branch, equipment and comparison fixtures. For a video, demonstrate a single same-target attack at counts five and six, then ten and fourteen. Bind the count to active objects, log the incoming pool and all other sources, and show the packet and final displayed result separately. The thresholds here can support a versioned explanation before footage is captured. A claim about practical uptime or optimal clan choice needs a build, rotation and encounter.
