# PC v3.00.01 / v3.00.02 scroll drops, painting, and lifecycle (`战界绘卷` / `画龙点睛` / `添画` / `合轴`)

**Version scope:** **PC v3.00.01** (`FILEVERSION 3.0.1.0`, Steam build `27377563`) and **PC v3.00.02** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, DLC2).

- **Parameter-table parity `[STATIC]`:** Between PC `3.0.1.0` and `3.0.2.0`, **`1,533 / 1,534` (`99.93%`)** mapped `archive_03` tables (including all `48 / 48` pinned `resources.rs` generation tables, all `9 / 9` `optional_multiplier` shards / `3,120` keys, and sorted `bonus_curve`) are **SHA-256 byte-identical**; only `ord 508` differs (`6` rows). Table hashes establish identical pinned offline inputs/outputs under the same implementation; they do not by themselves prove unchanged executable code on `3.0.2.0`. See [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#6-pc-3010-vs-3020-parameter-table-parity).
- **Executable / RVA scope `[STATIC]`:** Control flow and machine instructions below are **directly verified** against the unencrypted PC `3.0.1.0` `.text` image (SHA-256 `D411802DCE3CB16AAE3F8BAD61D4640FA342192620BD3037AD5FC42DFB80617D`). On-disk PC `3.0.2.0` `Nioh3.exe` `.text` is SteamStub-encrypted; `3.0.2.0` RVAs in the `0x236xxxx..0x250xxxx` scroll cluster are **inferred** via the `+0x152C` relocation delta confirmed for anchored sites in [`data/game_versions/pc_v3_00_02.json`](../../../../data/game_versions/pc_v3_00_02.json) (deltas are `+0x0` in `0x20xxxx`, `0x34xxxx`, `0x5Fxxxx`, and `0x71xxxx`).
- **Companion docs:** [scroll-and-equipment-generation.md](scroll-and-equipment-generation.md), [ethereal-weapons-and-gear-rules.md](ethereal-weapons-and-gear-rules.md), [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md), [evidence-register.md](evidence-register.md).

---

## 1. Scroll item templates and playthrough mapping (`战界绘卷` / Picture Scrolls)

All five Picture Scroll templates live in `archive_03` ordinal `282` (`item`, `3,785 × 416` bytes, `byte +0x182 == 18 / 0x12`). Each has `fixed_154 = 0`, `innate_158 = 0`, `innate_15A = 0`, `col (+0x15C) = 59`, and `school (+0xB0) = 0x0000_1800` (admitting both Samurai `0x0800` and Ninja `0x1000` Grace schools in `item_grace_kind`). `[STATIC]`

| Item ID (Hex / Dec) | `playthrough()` (`0x2370554`) | Row | `col (+0x15C)` | `school (+0xB0)` | zh-CN Name | en-US Name |
| --- | ---: | ---: | ---: | --- | --- | --- |
| `0x1E82` (`7810`) | `1` (NG1) | `3685` | `59` | `0x0000_1800` | 百境百怪绘卷 | Hundred Demon Realms Picture Scroll |
| `0x516D` (`20845`) | `2` (NG2) | `3686` | `59` | `0x0000_1800` | 百境百怪绘卷·将军 | (Shogun) Hundred Demon Realms Picture Scroll |
| `0xE604` (`58884`) | `3` (NG3) | `3687` | `59` | `0x0000_1800` | 百境百怪绘卷·顿悟 | (Enlightened) Hundred Demon Realms Picture Scroll |
| `0xDD82` (`56706`) | `4` (NG4) | `3688` | `59` | `0x0000_1800` | 百境百怪绘卷·仁王 | (Nioh) Hundred Demon Realms Picture Scroll |
| `0xD523` (`54563`) | `4` (NG5 Calamity) | `3689` | `59` | `0x0000_1800` | 百境百怪绘卷·战界 | (Calamity) Hundred Demon Realms Picture Scroll |

### Calamity (`0xD523`, `战界绘卷`) seed flags and mode masks `[STATIC]`

| Mode | Condition | `mode_mask` | Assembly Seed Flags | Context Bytes `+0x3D, +0x3E, +0x3F` | `grace_mask()` | `0xBB7A1` (`战界修罗`) Seed-bit Gate |
| --- | --- | :---: | --- | :---: | :---: | --- |
| Ordinary (`0xDD82` / non-Calamity) | `bit 26 (0x0400_0000)` clear | `1` (`bit 0 (0x01)`) | `0x0000_0000` | `1, 0, 0` | `1` | Blocked (`bit 28 (0x1000_0000)` clear) |
| Calamity `<= 20` (`0xD523`) | `depth <= 20` | `2` (`bit 1 (0x02)`) | `0x1000_0000` (`bit 28 (0x1000_0000)`) | `0, 0, 1` | `2` | **Passes seed only.** Standard roster rejects `ng_mask = 0x00`. Special path unverified. |
| Calamity `> 20` (`0xD523`) | `depth > 20` | `4` (`bit 2 (0x04)`) | `0x3000_0000` (`bit 28 (0x1000_0000) \| bit 29 (0x2000_0000)`) | `0, 1, 0` | `4` | **Passes seed only.** Standard roster rejects `ng_mask = 0x00`. Special path unverified. |

- `grace_mask(id, seed)` forces `bit 28 (0x1000_0000)` (`seed | (1 << 28)`) for `0xD523`, so Calamity scrolls always resolve to mask `2` (`bit 1 (0x02)`) or `4` (`bit 2 (0x04)`), never `1`.
- Calamity (`0xD523`) marks random slot request `req[1]` as `special` (`flags & 0x0400` / `bit 10 (0x0400)`).
- **Important roster distinction for `0xBB7A1` (`战界修罗` / Deathblade Demon):** Passing the `bit 28 (0x1000_0000)` seed-bit gate does **NOT** admit `0xBB7A1` into standard scroll enemy pools. Static row `520` in `archive_03` `ord 1383` has `ng_mask = 0x00`, so the standard `(ng_mask >> (ng - 1)) & 1` filter rejects it; any separate native special-roster path is `[OPEN]`.

---

## 2. Native scroll drop rarity clamps (`神宝` / Ethereal R5 drops)

**Direct native R5 (`神宝` / Ethereal) scroll drops do not exist in PC `3.00.01` / `3.00.02`.** `[STATIC]` Both `0xDD82` (NG4 ordinary) and `0xD523` (NG5 Calamity `战界绘卷`, `depth <= 20` and `depth > 20`) drop natively at **R4 maximum**. Legitimate R5 scrolls are obtained exclusively through:

1. **`画龙点睛` (Finishing Touches, `0x236DBAC` → `0x24FF100`)** on an R4 Revision 2 scroll carrying **`未完成的杰作` (Unfinished Masterpiece, effect ID `0x0001`)**.
2. **`合轴` (Scroll Transference, `0x236DDC8`)** using a material scroll carrying **`合轴可继承稀有度` (effect ID `0x56CE`)** whose rarity is already R5.

### 2.1 Drop entry and hard rarity clamp (`0xAD39F8` → `0x250511C`) `[STATIC]`

- **Caller chain (`3.0.1.0`):** `0x59C9B6` (within `0x59C4CC..0x59CFD7`) → `0xAD39F8` (`scroll_drop_ad39f8`).
- **Preconditions inside `0xAD39F8`:**
  1. Feature gate `0x217` enabled (`0xA01E4C(global, 0x217, 0)`).
  2. Dropper/table check `0x91F0748 > 1`, or `mission_type == 0x43` (guarantees a drop and sets the `未完成的杰作` bonus to `1.0f`).
  3. Primary drop lottery (`index(10000) < base + step * iVar6`; **note:** these are trial thresholds, not final item drop probabilities):
     - Normal: `0xE0B4 = 2%` base + `0xD226 = 2%` per step.
     - Boosted: `0x7C7F = 6%` base + `0xFC8D = 6%` per step.
  4. Secondary bonus drop (`10000`-draw at end of `0xAD39F8`): `0xA899 = 15%` (normal) or `0x39E8 = 35%` (boosted).
- **Hard clamp in `0x250511C` (`3.0.1.0: 0x250511C..0x2505164`; inferred `3.0.2.0: 0x2506648`):**
  - Calls `0xA507B0` to roll raw rarity `0..5` (checks progress bins and gate `0x7F`).
  - Reads journey byte `[playthrough_global + 0x08] + 0x10` (global at `0x4EB3D40`).
  - If `journey < 4` → returns **`3` (R3)**.
  - If `journey >= 4` and `raw >= 2` → returns **`4` (R4)**; otherwise returns **`3` (R3)**.
  - **Zero branch in `0x250511C` returns `5`.**

### 2.2 Item selection, Calamity override, and `assemble_scroll` clamp `[STATIC]`

1. **`0x236E070(ng, is_calamity)`** selects the scroll template (`0xAD39F8` passes `dl = 0`):
   - `ng == 1` → `0x1E82`; `ng == 2` (or default) → `0x516D`; `ng == 3` → `0xE604`; `ng == 4` → `dl != 0 ? 0xD523 : 0xDD82`; `ng == 5` → `0xD523`.
2. **Calamity override (`0xAD3D9F..0xAD3DC1`):** if runtime byte `*(global + 0x3026) != 0` and item is `0xDD82`, converts the drop to `0xD523` (`战界绘卷`) and sets `depth_flag = (*(u16*)(param_1 + 0x28) > 20)`. `assemble_scroll` (`0x24FD98C`) sets seed flags `0x1000_0000` (`bit 28 (0x1000_0000)`, `depth <= 20`, `grace_mask = 2`) or `0x3000_0000` (`bit 28 (0x1000_0000) | bit 29 (0x2000_0000)`, `depth > 20`, `grace_mask = 4`).
3. **`assemble_scroll` (`3.0.1.0: 0x24FD98C`; inferred `3.0.2.0: 0x24FEEB8`):** calls `gate9 = 0x58129C(9)` (`0x24FDA4D`), clamping `record[0x30]` to `[3, 4]` when `gate9 == false` or `[3, 5]` when `gate9 == true`. Gate `9` allows *storing* `grade = 5` after an upgrade (and gates R5 equipment in `0xA50A60` alongside gate `8` and `journey >= 4`), but does not make `0x250511C` drop R5.

### 2.3 Authored reward table (`archive_03` ordinal `483`) `[STATIC]`

- Table layout: `1,107 × 92` bytes (`0x5C` stride).
- Dynamic rows (`reward_row + 0x0C == 0x0A`) route through `0xE9D968` → clamped `0x250511C` (R3/R4 only).
- Literal rows pass `reward_row + 0x0C` directly to `0x24FD98C`.
- Full scan of `ord 483` finds **exactly `1` scroll entry**: `row 385`, `key = 8991`, `item = 0x1E82` (NG1), **`grade = 3` (R3)**, `seed = 1`, `fixed_flag = 0`. **Zero** R4 or R5 authored scroll rewards exist in `ord 483`.

### 2.4 Obtainability summary matrix `[STATIC]`

| Scroll Item | Context | Max Native Drop | Max Upgraded Rarity | Notes |
| --- | --- | :---: | :---: | --- |
| `0x1E82` (NG1) | `journey < 4` | **R3** | **R5** (Rev 2 + ID `1` or `合轴` `0x56CE`) | Authored reward `row 385` is R3 |
| `0x516D` (NG2) | `journey < 4` | **R3** | **R5** (same) | `journey < 4` clamped to R3 |
| `0xE604` (NG3) | `journey < 4` | **R3** | **R5** (same) | `journey < 4` clamped to R3 |
| `0xDD82` (NG4) | `journey >= 4` | **R4** | **R5** (via `画龙点睛` or `合轴`) | R4 when `0xA507B0() >= 2`; never native R5 |
| `0xD523` (NG5 Calamity, `<= 20`) | `journey >= 4` + Calamity | **R4** | **R5** (via `画龙点睛` or `合轴`) | `seed \|= 0x1000_0000` (`bit 28 (0x1000_0000)`), `grace_mask = 2` |
| `0xD523` (NG5 Calamity, `> 20`) | `journey >= 4` + Calamity | **R4** | **R5** (via `画龙点睛` or `合轴`) | `seed \|= 0x3000_0000` (`bit 28 \| bit 29`), `grace_mask = 4` |

---

## 3. Painting mechanisms: `画龙点睛` (Finishing Touches) vs `添画` (Revision)

On mission completion (`0x1FB83C7..0x1FB840C`), the result screen invokes three steps sequentially `[STATIC]`:

1. `0x236D808` (`completion_handler`): first-clear replacement, temporary `r4_fill`, attempt preservation/decrement.
2. If any slot holds effect ID **`0x0001`** (`未完成的杰作` / Unfinished Masterpiece) → **`0x236DBAC`** (`画龙点睛` / Finishing Touches).
3. **`0x236DB38`** (`添画` / Revision).

Official tutorial keys in `archive_17` (`ord 357` zh / `190` en / `285` ja): `画龙点睛` (`0x0414A4F1` / `0x0430ABDE`), `添画` / Revision / 補筆 (title `0x041E50F1`, description `0x0403A7DF`), `合轴` (`0x041D4EF1` / `0x043EADDE`).

### 3.1 Side-by-side specification `[STATIC]`

| Property | `画龙点睛` / Finishing Touches (Rarity Upgrade) | `添画` / Revision (Extra Affix Slot) |
| --- | --- | --- |
| Handler → Exec RVA (`3.0.1.0`) | `0x236DBAC` → `0x24FF100` | `0x236DB38` → `0x24FEF04` |
| Inferred `3.0.2.0` RVA (`+0x152C`) | `0x236F0D8` → `0x250062C` *(`[OPEN]`, encrypted `.text`)* | `0x236F064` → `0x2500430` *(`[OPEN]`, encrypted `.text`)* |
| Eligibility check | `!(flags & 0x1000_0000)` (`bit 28` clear) AND slot has ID `0x0001` (`未完成的杰作`) | `0x25040F8`: `occupied < (grade < 4 ? base : base + 1)` → **R3 `4`, R4 `6`, R5 `7`** |
| Outcome flag (`record + 0x18`) | **`bit 28 (0x1000_0000)`** via `0x240D640` | **`bit 29 (0x2000_0000)`** via `0x2505CF4` |
| Pity counter storage | **`slot[id==1] + 0x0C`** (roll byte, read clamped `0..100` by `0x2502510`) | **`record + 0x32`** (byte `0..255`) |
| Pity increment on failure | `0x24FE48C` (saturates at `255`; reader clamps at `100`) | `0x24FE4BC` (saturates at `255`) |
| RNG seed | **`+(seed & 0x0FFF_FFFF)`** | **`~(seed & 0x0FFF_FFFF)`** (bitwise NOT) |
| Draws consumed | `pity + 1` calls to `index(10000)`; uses last draw | `pity + 1` calls to `index(10000)`; uses last draw |
| `ord 1473` keys (base / step / cap) | `0x60CB = 20`, `0x32E1 = 10`, `0x3534 = 90` | `0xD56F = 30`, `0xAA65 = 15`, `0x3472 = 100` |
| Rarity mutation (`record[0x30]`) | `min(grade + 1, rev > 1 ? 5 : 4)` (Rev 2 allows R5; Rev 1 caps R4) | **None** |
| Slot mutation | Replaces ID `1` with Grace via `0x2504E44` | Generates slot at `target = occupied` (`reveal = false`) via `0x24FF688` |
| Roll percentile upgrade | **Only when reaching R5:** `0x250008C` (`[90, 100]`, keeps `max`) | **None** |
| `0xDD82` vs `0xD523` parity | Identical code & odds; only Grace mask differs (`1` vs `2`/`4`) | Identical code & odds; only NG4 column + Grace mask differ |
| Diff vs PC `2.02` params | Unchanged (`20 / 10 / 90`) | Unchanged (`30 / 15 / 100`) |

### 3.2 Exact IEEE-754 `f32` probability tables (`ord 1473`) `[STATIC]`

Both functions evaluate in IEEE-754 `f32`:
`pct(k) = f32(param(k)) * 0.01f`, `threshold = cvttss2si(minss(cap, base + f32(pity) * step) * 10000.0f)`, succeeding strictly when `draw < threshold` (`draw ∈ [0, 9999]`).

#### `画龙点睛` / Finishing Touches (`0x24FF100`: `20 / 10 / 90`, seed `+(seed & 0x0FFF_FFFF)`)

| Pity (`slot[id==1]+0x0C`) | Draws Consumed | Exact Threshold (`/ 10000`) | Exact Probability |
| ---: | ---: | ---: | ---: |
| `0` | `1` | `1999` | **`19.99%`** |
| `1` | `2` | `2999` | **`29.99%`** |
| `2` | `3` | `3999` | **`39.99%`** |
| `3` | `4` | `4999` | **`49.99%`** |
| `4` | `5` | `5999` | **`59.99%`** |
| `5` | `6` | `6999` | **`69.99%`** |
| `6` | `7` | `7999` | **`79.99%`** |
| `7` | `8` | `8999` | **`89.99%`** *(`f32`: `0.20f + 7 * 0.10f`)* |
| **`8+` (reader cap `100`)** | `pity + 1` | **`9000`** | **`90.00%` (never `100%`)** |

#### `添画` / Revision (`0x24FEF04`: `30 / 15 / 100`, seed `~(seed & 0x0FFF_FFFF)`)

| Pity (`record+0x32`) | Draws Consumed | Exact Threshold (`/ 10000`) | Exact Probability |
| ---: | ---: | ---: | ---: |
| `0` | `1` | `2999` | **`29.99%`** |
| `1` | `2` | `4500` | **`45.00%`** |
| `2` | `3` | `5999` | **`59.99%`** |
| `3` | `4` | `7500` | **`75.00%`** |
| `4` | `5` | `9000` | **`90.00%`** |
| **`5+` (byte cap `255`)** | `pity + 1` | **`10000`** | **`100.00%` (guaranteed)** |

### 3.3 Exact `画龙点睛` success mutations (`0x24FF100` → `0x2504E44` → `0x240D640` → `0x250008C`) `[STATIC]`

1. Locates the slot holding effect ID **`0x0001`** (`0x67F82C(record, 1)`).
2. Updates `record[0x30] = min(record[0x30] + 1, (record[0x0F] > 1) ? 5 : 4)`.
3. Calls `0x2504E44(record, id1_slot)`: seeds with `seed & 0x0FFF_FFFF` and invokes Grace picker `0x202034` with mask `1` (`bit 0 (0x01)`, non-`0xD523`), `2` (`bit 1 (0x02)`, `0xD523` with `bit 29 (0x2000_0000)` clear), or `4` (`bit 2 (0x04)`, `0xD523` with `bit 29 (0x2000_0000)` set). Writes the Grace ID with metadata `0x0082_0000` (`+0x0C = 0`, `+0x0D = 0`, `+0x0E = 0x82`: Grace `bit 1 (0x02)` | `bit 7 (0x80)`), then sorts via `0x347604`.
4. If `0x2504E44` succeeds (`al != 0`):
   - Calls `0x240D640(record)` to set **`bit 28 (0x1000_0000)`** in `record + 0x18`.
   - **If `new_grade >= 5`**, calls **`0x250008C(record)`**:
     - `d = seed & 0x0FFF_FFFF`, `g = 5`, `rng_seed = low32(((g + d) << 16) + g + (d >> 16))`.
     - Iterates slots `0..6`, skipping empty (`word[+0] == 0`) and Grace (`byte[+0x0E] & 0x02 != 0`, `bit 1 (0x02)`).
     - Draws `new_roll = roll(grade = 5, rng)` (`0xA1D9A4` → **`[90, 100]`**).
     - If `new_roll > old_roll`, stores `new_roll` and re-normalizes `slot.value` via `0x347908` at **`value_level = min(level, 200) + 10`** (cap **`210`**).
5. **Unchanged fields:** existing affix IDs (other than ID `1`), existing star flags (`slot + 0x0E & 0x04` / `bit 2 (0x04)`), `bit 29 (0x2000_0000)`, `pity (+0x32)`, and challenge attempts (`+0x33`, handled solely by `0x236D808`).

#### From an R4 masterpiece to seven R5 effects

The first clear, Finishing Touches and Revision use different paths. An unmodified revision 2 R4 masterpiece starts with five effects. All six effects are visible after the first clear. Only the effect inserted by Revision carries the Revision label, even though the Grace moves to the last slot.

1. At `0x236D8C9`, first clear temporarily raises the grade to 5. The old grade is 4, so `0x24FFF8B` branches to `0x24FFFFA`, retaining ID 1. For the empty sixth slot, `0x2500013` calls `0x24FF3B0` with the reveal flag clear. This wrapper replays eligible preceding replacements in order against the same source. It skips locked slots, Grace and ID 1. Each generated alternative contributes an exclusion group to later lotteries, including the fill. None of these preceding alternatives is applied.
2. On successful Finishing Touches, replace ID 1 with the R5 Grace and improve the five ordinary rolls as in §3.3 (preserving unchanged entries' group, flags, tails such as `SPECIAL_POOL_TAIL_BIT` on Calamity slot 2, and value unless `new_roll > old_roll`). The temporary fill also participates.
3. Revision starts its own pity at zero. On success, `0x24FF0AD` calls `0x24FF688` directly with an empty preceding list and zero-based target 6. Seed that replacement from the upgraded IDs, rolls and completion counter per §4.2. Place the new effect before the Grace for display.
4. The fresh-scroll prediction assumes no swaps, no extra clears and one counter step per attempt. It adds the two one-based success attempts to obtain the final counter. This is a route assumption. Other histories can change the last roll.

**Observed replay.** For Deep Calamity seed `1070826639`, Finishing Touches succeeds on attempt 2 and Revision on attempt 1 (saved counter 3), with Grace `20120` seventh. On a pre-Issue-#73 fixture (slot 2 `tail_1 = 0`), preceding alternatives `56096, 54421, 16193` yield `20781/97`, first-clear fill `45955/93`, and Revision `56096/96`. With Issue #73 `SPECIAL_POOL_TAIL_BIT` (`tail_1 = 1`) preserved on Calamity slot 2, slot 2 stays `35802/94` (`tail_1 = 1`), first-clear fill is `52762/97` (`68`), and Revision is `42813/95` (`408`). Both paths preserve unchanged entries' group, flags, tails, and values when `new_roll <= old_roll` (`46611/95/150` stays unchanged; `64974` and `40610` upgrade to `92/99` and `91/99`). The earlier exclusion list has expired by the time Revision selects the 7th slot.

### 3.4 Unfinished Masterpiece (`0x0001`, `未完成的杰作`) spawn check (`0x25052D0`)

**Eligibility and RNG position.** PC 3.0.1.0 calls this routine at `0x20300A` after generating the random slots. It returns without a draw when `grade > 3 + int(ctx.u32_38 > 1)`. The initial drop context at `0x348A80` sets this field to 2. The offline R4 model uses revision 2, a populated Grace pool, no preferred Grace and no player or mission bonus.

Number the draws from 1 after seeding the scroll stream with `seed & 0x0FFF_FFFF`. Each step updates `s = (69069 * s + 1) mod 2^32`. For the checks below use `index(n) = min(n - 1, trunc(float32((s >> 16) / 65536 * n)))`.

| R4 generation step | No shuffle | Shuffle |
| --- | ---: | ---: |
| Pick the initial Grace at `0x202814` | 1 | 1 |
| Test `index(10000) < 3000` at `0x59C2BC` | 2 | 2 |
| Seven swaps at `0x24FD830` on success | — | 3–9 |
| Four populated random slots, one weighted draw and two roll draws each | 3–14 | 10–21 |
| Unfinished Masterpiece at `0x25052D0` | **15** | **22** |

R3 supports both revisions. It skips the initial Grace pick, tests promotion on draw 1 (`index(10000) < 1000`) and generates four ordinary slots. The gate uses **draw 14**, or **draw 21** if seven swaps run (journey 3 or higher). A miss leaves slot 5 empty. In deep Calamity, seeds `805317065` and `805311075` both roll 998 on draws 14 and 21 respectively. Seeds `805317807` and `805435327` roll 999 on those same branches and miss.

The loop at `0x202C06` skips the occupied Grace slot. Consuming a fifth random slot before discarding it advances the stream by three extra steps. If an eligible preferred-Grace trial at `0x202108` fails, the ordinary Grace pick still runs. In that case draw 3 decides promotion and the gate moves to draw 16 or 23. An empty lottery or prefilled slots can also change the draw count.

**Strict comparison.** Compute `trunc((param(0xD254) * 0.01f + ctx.f32_20) * 10000.0f)` with a single-precision rounding after each operation. The gate accepts only when `index(10000) < threshold`.

| Drop context | Threshold |
| --- | ---: |
| Base, `param(0xD254) = 10`, zero bonus | 999 |
| `ng <= player_byte_44` at `0xAD3E0F`, bonus `param(0xA4C7) * 0.01f` | 1999 |
| Mission type `0x43`, bonus overridden to `1.0f` | 11000 |

On success the first Grace or empty slot receives ID 1, zero group and raw metadata `0x0080_0000`. Item normalization subsequently supplies its group and row flags. For an original grade of 4 the first-clear branch at `0x24FFF8B` jumps to `0x24FFFFA` and fills the next slot while retaining ID 1.

**Search semantics.** A combined Grace choice requires ID 1 on the original scroll and a reachable Finishing Touches success per §3.3. The upgrade restarts the masked seed and looks up the first draw in the next grade's pool for the same item and mode. R3 uses the R4 pool on either revision. R4 uses the R5 pool on revision 2. Current and future Grace selections form one OR group. Only the prediction carries the future ID. The original item keeps ID 1.

For example, deep Calamity ID `957651848` draws `836 < 999` at step 22. The first two Finishing Touches draws are 9255 and 2919, so the second attempt succeeds from zero pity. The restarted high word is **`60654`** (inside the Gozu Tenno interval `[59711, 62623]`), selecting `0x4E98` (Gozu Tenno). ID `805363025` also starts at high word `59711` but rolls `2859` at draw 15 and misses the R4 gate. These are offline replay examples. The search does not infer live bonuses or Grace preferences from the ID.

### 3.5 `合轴` (Scroll Transference, `0x236DDC8`) R5 upgrade path `[STATIC]`

When transferring a material scroll carrying **`0x56CE` (`合轴可继承稀有度`)** onto a base scroll with `base.rarity < material.rarity`:

- Sets `base.rarity = material.rarity` and calls `0x24FFE78(out, base, old_rarity, 0)` to fill missing slots up to the new rarity's base count (R4: `5`, R5: `6`).
- **Critical difference from `画龙点睛`:** when `param_4 == 0 && old_rarity < new_rarity && new_rarity > 4` (upgrade to **R5** via `合轴`), `0x24FFE78` **clears `bit 29 (0x2000_0000)` and resets `record + 0x32 = 0`**, enabling `添画` to roll a **7th** slot. It does **not** set `bit 28 (0x1000_0000)` and does **not** run `0x250008C` (so pre-existing R4 `[80..100]` rolls are not re-rolled to `[90..100]`).

---

## 4. R3 / R4 / R5 scroll lifecycle and PC `2.02` diffs

### 4.1 Per-rarity parameters (`archive_03` ordinal `66`, `rarity_roll`) `[STATIC]`

| Field (Offset) | R3 | R4 (`神器` / Divine) | R5 (`神宝` / Ethereal) | PC `2.02` Diff |
| --- | :---: | :---: | :---: | --- |
| Native drop (`0x250511C`) | Yes (`NG1–3`, or `NG4+` low roll) | Yes (`NG4+`, `0xA507B0() >= 2`) | **No (never drops)** | Unchanged |
| Roll range (`+0x1C..+0x20`) | `[60, 100]` | `[80, 100]` | `[90, 100]` | Unchanged |
| Base slot count (`+0x4C`) | **`4`** | **`5`** | **`6`** | Unchanged |
| Marked (`+0x44`) / Maybe (`+0x48`) | `1` / `3` | `1` / `4` | `1` / `5` | Unchanged |
| Max slots with `添画` (`0x25040F8`) | `4` *(no `+1`)* | **`6`** (`5 + 1`) | **`7`** (`6 + 1`, record max) | Unchanged |
| Star `promotion_trials` (`+0x58`) | **`1`** | **`1`** | **`1`** | Unchanged |
| Star `promotion_threshold` (`+0xDC`) | **`10.0%`** (`1000/10000`) | **`30.0%`** (`3000/10000`) | **`30.0%`** (`3000/10000`) | **R5 dropped `50.0% → 30.0%`** |
| Equipment star threshold (`+0xD4`, ref.) | `1.0%` | `3.0%` | `3.0%` | Separate field |
| Normalization `value_level` | `min(lv, 200)` | `min(lv, 200)` | `min(lv, 200) + 10` (max `210`) | Level cap `180 → 200` |
| Grace slot on generation | No (`grade <= 3`) | Yes (`grade > 3`) | Yes (`grade > 3`) | Unchanged |
| NG4 Grace pool rows (`m_ng4`) | — | `21` (all masks) | `20` (`mask 1`, shared) / `18` (`mask 2`) / `24` (`mask 4`) | DLC2 Graces added* |
| `bonus_count` (`0x3464` / `ord 1333`) | `30k/55k/75k/90k` → `1..4` | `30k/55k/75k/90k/99.9k` → `1..7` | `30k/55k/75k/90k/99.9k` → `1..7` | Verified in `ord 1333` |
| Attempt count range (`0x236E4E8`) | `4..7` | `4..7` | `4..7` | Unchanged |
| Recommended level cap (`0xD7C3`) | `2635` | `2635` | `2635` | **Raised `600 → 2635`** |

*\*Under `m_ng3` weights (`ng = 3`), R5 counts exclude the 4 DLC2-only `m_ng3 = 0` Graces (`0x29AF`, `0xEDDE`, `0x4E98`, `0x4EEF`), giving `18` (`mask 1`/`2`) and `22` (`mask 4`). Under `m_ng4` (used by both `0xDD82` and `0xD523`), scrolls (`school = 0x1800`, shared) see `20` (`mask 1`), `18` (`mask 2`), and `24` (`mask 4`). Full 36-Grace matrix in [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#1-grace-pool-matrix-恩宠池-36-graces).*

### 4.2 Star promotion (`0x59C2BC`), `r4_fill`, reroll seeding, and attempts `[STATIC]`

- **Scroll star promotion (`0x59C2BC`):** reads `rarity_row + 0x58` (`trials = 1`) and `rarity_row + 0xDC` (`10.0% / 30.0% / 30.0%`), **not** the equipment `3.0%` at `+0xD4`. Note these are trial thresholds, not final item probabilities.
  - `ctx.flags & 0x02` (`bit 1 (0x02)`): adds `optional_multiplier(0xA0D5) = +10.0%` (e.g., `30% → 40%`).
  - `ctx.flags & 0x01` (`bit 0 (0x01)`): multiplies by `playthrough_row + 0x58`.
  - `ctx.flags & 0x04` (`bit 2 (0x04)`): overrides threshold with `ctx + 0x10`.
  - Skips if already `>= 1` star slot (`+0x0E & 0x04` / `bit 2 (0x04)`). Allows promoting locked slots (`+0x0D & 0x40` / `bit 6 (0x40)`, unlike equipment) while still skipping Grace slots (`+0x0E & 0x03`).
- **Scroll effect pool (`ord 901`, `110` nonzero rows across columns `59..62`):** includes `20` star effects (`+0x20 & 0x08` / `bit 3 (0x08)`, all Ultimate stats + Dual Mastery pairs) and `9` Calamity-deep special effects (`+0x1C & 0x0400` / `bit 10 (0x0400)`).
- **Weight columns `59..62` (`ord 353` `selector_headers`, `7 × 20`):** modes with `row[17]` `bit 0 (0x01)` clear (`76, 72, 142, 98`) use `59` (non-reveal) / `60` (reveal); modes with `row[17]` `bit 0 (0x01)` set (`87, 111, 125`) use `61` (non-reveal) / `62` (reveal). All `4` columns contain the exact same `110` effects; **only the `20` star effects** differ in weight across `59 / 60 / 61 / 62`, every one using **`[60, 120, 80, 180]`** (full list in [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#5-scroll-weight-columns-5962-and-star-weights-战界绘卷)).
- **First-clear loop (`0x24FF4CC`):** walks slots `0..6`, skips empty (`word == 0`), locked (`+0x0D & 0x40`), star (`+0x0E & 0x04`), and Grace (`+0x0E & 0x02`); stops and returns on the first replacement that sets star `bit 2 (0x04)`.
- **`r4_fill` (`0x236D8B2..0x236D8EB` → `0x24FFE78`):** on first clear of an R4 scroll carrying ID `1` (`未完成的杰作`), temporarily sets `record[0x30] = 5`, fills toward `6` occupied slots (retaining ID `1` and filling via `0x24FF3B0`, see §3.3), then restores `record[0x30] = 4`. Does not permanently upgrade to R5.
- **Completion / reroll seed (`0x24FF688`, PC 2.x `0x24FF7B7`):** `d = seed & 0x0FFF_FFFF`; `c = u16(record + 0x0C)` (incremented by `1` on reroll apply at `0x236DC24`); `state = low32(d + c + rarity * c * (d >> 16) + 7 * (slot << 16) + sum(raw_id * min(roll, 100)))`. Discards `(slot + c) & 31` `high_word()` draws before conditional category allocation.
- **Attempt preservation (`0x2504288`):** on clear with `param_2 != 0`, `threshold = *(player + 0x2BC4) * 10`, `z = (seed & 0x0FFF_FFFF) + ((flags >> 27) & 1) + c`, `y = z * 9`, `s = ((y ^ (y >> 11)) * 0x8001) + (z >> 16)`. Discards one `index(10000)`, succeeds if the second `index(10000) < threshold` (keeps `+0x33`, clears `+0x0E`); otherwise decrements `+0x33` by `1`.
- **Effect roll formula (`0xA1D9A4`):** `j = index(46)`, `k = index(46)`, `sum = j + k + (j == k ? 10 : 0)`, `roll = trunc(lo + (hi - lo) * sum / 100.0f)`.

### 4.3 Revision 1 (`Original`) vs Revision 2 (`Expanded`) summary and `0xBB7A1`

`assembly_revision(rev)` maps stored `0 → 2` (`Expanded`) and keeps explicit `1` or `2`.

| Resource / Rule | Revision 1 (`Original`) | Revision 2 (`Expanded`) | Delta / Notes |
| --- | --- | --- | --- |
| Rules (`archive_03`, stride `28`) | Ord `1330`, `301` rows | Ord `220`, `367` rows | `+66` rules (`flag=1`: `42`, `flag=9`: `18`, `flag=3`: `6`) |
| Terrain (`archive_03`, stride `12`) | Ord `652`, `20` rows | Ord `1180`, `24` rows | `+4` terrains (keys `214, 7, 219, 106`) |
| Modes (`archive_03`, stride `32`) | Ord `942`, `7` rows | Ord `888`, `7` rows | Byte-identical SHA-256 |
| Enemy roster (`archive_03`, stride `24`) | Ord `879`, `487` rows | Ord `1383`, `550` rows | `+67` added / `-4` removed (`见越入道` candidates) |
| Conflict table (`archive_03`, stride `24`) | Ord `692`, `23` active | Ord `692`, `36` active | Shared `36` rows (`23` active in both) |
| Challenge attempts (`min` / `max`) | `0x21B9` / `0x6B48` → `4` / `7` | `0x5893` / `0x8B2A` → `4` / `7` | Effective range `[4, 7]` |
| Mode lottery threshold | `0x3AA3` → `2000` / `10,000` | `0x3BC3` → `2000` / `10,000` | `20.0%` class 2 |
| Empty-selector flag keys | `0x7B8F`, `0x6313`, `0xD1EE` (`500`) | `0x005A`, `0x383E`, `0x0E39` (`500`) | Compared vs `rng.index(10000)` |
| Wraith threshold key | `0xAE65` → `500` / `10,000` | `0x8442` → `500` / `10,000` | `wraith()` draw gate |
| Rule lottery ticket | `index(total)` | `((high_word() << 16) \| high_word()) % total` | Two-draw 32-bit modulo |
| Zero residual budget | Stops immediately | Continues looping | Up to `3` attempts |

- **Special Calamity enemy `0xBB7A1` (`767905`, `战界修罗` / Deathblade Demon):** Revision 2 only (`ord 1383`, row `520`, `candidate = 11157`, `cost = 4`, `role = 5`, `terrain_bad = 3`, `ng_mask = 0x00`; `ord 1155`: `raw_type = 1`, `subtype = 11028`). `roster_pools` rejects `0xBB7A1` when `bit 28 (0x1000_0000)` is clear. **Passing the seed-bit gate does NOT admit `0xBB7A1` into standard scroll enemy pools:** static row `520` (like `福河童` ×2, `猪头修罗`, `鸟翼修罗`, and `酒吞童子` in rows `518..526`) carries `ng_mask = 0x00`, so the standard `(ng_mask >> (ng - 1)) & 1` filter rejects it. Any separate native special-roster bypass remains unverified (`[OPEN]`).

---

## 5. Evidence boundaries

### `[STATIC]` Verified from binary and archive tables
- PC `3.0.1.0` `.text` control flow and machine instructions for drop/clamp/painting/reroll/attempt/star routines (`0x250511C`, `0x25050CC`, `0x236E070`, `0xAD39F8`, `0xE9D474`, `0x24FD98C`, `0x236DBAC`, `0x24FF100`, `0x24FE48C`, `0x2502510`, `0x240D640`, `0x250008C`, `0x2504E44`, `0x236DB38`, `0x24FEF04`, `0x24FE4BC`, `0x25040F8`, `0x2505CF4`, `0x25052D0`, `0x236D808`, `0x236DDC8`, `0x236DC24`, `0x24FFE78`, `0x24FF4CC`, `0x24FF3B0`, `0x24FF688`, `0x2504288`, `0x59C2BC`, `0x236E4E8`, `0x2370554`, `0xA50A60`, `0xA507B0`).
- PC `3.0.2.0` `archive_03` tables (`1,533 / 1,534` ordinals SHA-256 byte-identical to `3.0.1.0`, incl. `ord 66, 220, 282, 307, 329, 353, 483, 652, 692, 879, 888, 901, 934, 939, 942, 1180, 1330, 1333, 1355, 1383, 1473, 1484`) and `archive_17` tutorial keys (`ord 357/190/285`).
- PC `2.02` vs PC `3.0.2.0` parameter diffs: all `7` painting/spawn keys (`0x60CB`, `0x32E1`, `0x3534`, `0xD56F`, `0xAA65`, `0x3472`, `0xD254`) unchanged; R5 scroll `promotion_threshold (+0xDC)` dropped `50.0% → 30.0%`; `0xD7C3` raised `600 → 2635`.

### `[OPEN]` Unverified / open
- **PC `3.0.2.0` scroll-cluster RVAs:** inferred via the `+0x152C` delta confirmed in `pc_v3_00_02.json`; not directly disassembled due to SteamStub `.text` encryption on disk.
- **External / script / co-op reward overrides:** no authored R5 scroll exists in `archive_03` `ord 483`, and `0x250511C` hard-clamps normal drops to R3/R4, but external mission-script overrides or online copy-sharing edge cases were not exhaustively audited.
- **`0xBB7A1` special-roster path:** standard roster rejects `ng_mask = 0x00`; separate special-roster admission path is unverified.
- **Live gameplay acceptance:** no live PC `3.0.2.0` `画龙点睛` R4→R5 or `添画` R5 `6→7` save capture was performed in this read-only analysis.
- **Runtime state values:** `*(global + 0x3026)` (Calamity switch) and `*(player + 0x2BC4)` (attempt preservation factor) are read from live save/player state rather than static tables.
