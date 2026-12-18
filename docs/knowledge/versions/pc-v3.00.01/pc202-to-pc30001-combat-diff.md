# PC v2.02 → PC v3.00.01 / v3.00.02 (DLC2) combat and data-table diff

> **Scope:** Byte-exact structural and semantic comparison of `archive_03` combat, curve, option, skill, equipment, set-bonus, and Grace tables across **PC `2.0.2.0`**, **PC `3.0.1.0`** (`FILEVERSION 3.0.1.0`, Steam build `27377563`), and **PC `3.0.2.0`** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, DLC2).
>
> **Verification Tags:** `[STATIC]` = verified directly from PC `3.0.1.0` `.text` and/or `archive_03` SHA-256 digests; `[OPEN]` = consumer or live PC `3.0.2.0` confirmation pending. On-disk PC `3.0.2.0` `.text` is SteamStub-encrypted; table parity does not prove unchanged executable code on `3.0.2.0`.

**Companion docs:** [combat-damage-mechanics.md](combat-damage-mechanics.md), [ethereal-weapons-and-gear-rules.md](ethereal-weapons-and-gear-rules.md), [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md), [scroll-painting-and-rarity.md](scroll-painting-and-rarity.md).

---

## 1. PC `3.0.1.0` vs PC `3.0.2.0` `archive_03` parity `[STATIC]`

| Check | Result |
| --- | --- |
| Total mapped `archive_03` ordinals | **`1,534`** |
| **Byte-identical SHA-256 (`3.0.1.0 == 3.0.2.0`)** | **`1,533 / 1,534` (`99.93%`)** |
| Differing ordinal | **`1`**: **`ord 508`** (`1,364` bytes, `113 × 12` bytes, `pc202 ord 423`), SHA-256 `4d9804ab5b1a…` → `a92f9eef7ece…` |
| All generation, combat, curve, option, skill, set, and Grace tables (`ord 66, 228, 273, 282, 329, 351, 455, 827, 901, 918, 1094, 1333`, all `9` option shards, and all `48` pinned `resources.rs` tables) | **100% SHA-256 byte-identical (`3.0.1.0 == 3.0.2.0`)** |

*Note on `ord 508` (`3.0.2.0` vs `pc202 ord 423`):* `6 / 113` rows differ (`rows 53, 54, 55, 106, 107, 108`), toggling float values between `2.0`, `3.0`, and `0.0` (e.g., `row 53: 2.0 → 3.0`, `row 54: 2.0 → 0.0`, `row 55: 0.0 → 2.0`; mirrored at `106..108`). Exact consumer of `ord 508` is `[OPEN]`.

---

## 2. Executive summary of PC `2.0.2.0` → PC `3.0.1.0 / 3.0.2.0` changes `[STATIC]`

| Table / System | PC `2.0.2.0` | PC `3.0.1.0 / 3.0.2.0` | Key Combat / Generation Impact |
| --- | --- | --- | --- |
| **Attack Curve `0x7982`** (`ord 228`) | `2300→4.1, 9300→11.1` | `2300→4.1, 3000→4.8, 4100→5.9, 7800→9.6, 11000→11.0` | **Soft-cap above `7,800` attack.** Marginal slope cut **`-56.25%`** (`0.001 → 0.0004375`). `9,300` atk loses **`-7.6%`** base damage. |
| **Curve `0xD6A4`** (`ord 228`, `flag_298`) | `250→5.5, 300→6.0` | `250→5.5, 300→6.5, 320→6.8` | Buffed **`+8.3%`** at `300`, extended cap to `320` (`6.8`). |
| **Curve `0x2A1F`** (`ord 228`) | Capped at `150→150.0` | Extended to `200→200.0` | Reflects DLC2 level/stat cap expansion past `150`. |
| **Curve `0x3428`** (`ord 228`) | Ends at `55→5.0` | Extended with `151→2.0` | Extends tail past `150`. |
| **Hell Low-HP `0xA784`** (`ord 228`, `mgr+0x720`) | `0:50, 30:20, 50:15, 80:10, 100:5` | **Identical** | Pre-existing mechanic (unchanged). |
| **Enhanced Martial Art flags** (`ord 351 +0x1C`) | `bit 20 (0x0010_0000) = 0`, `bit 21 (0x0020_0000) = 0`, `bit 15 (0x0000_8000) = 43` | **`bit 20 = 318`**, **`bit 21 = 89`**, `bit 15 = 43` | DLC2 introduced Enhanced Martial Arts (`record +0x12`). `0x0606` (`0x0000_8404 → 0x0010_8404`) and `0x6EB6` (`0x0000_8004 → 0x0010_8004`) gained `bit 20 (0x0010_0000)` while keeping `bit 15 (0x0000_8000)`, creating the `+0x29B`-preempted dead rolls. |
| **`optional_multiplier`** (`9` shards) | `2,954` keys | `3,120` keys (`+176 / -10 / ~14`) | Added **`0xB6EC = 1.50f`** (`bit 20 (0x0010_0000)`) & **`0x2D09 = 1.20f`** (`bit 21 (0x0020_0000)`). Changed `0x2566` (`5→2.5`, `0x06888CF`), `0x7242` (`1→0.6`, `0x0680521`), `0xD7C3` (`600→2635`, `0x24FDBA1`). |
| **`bonus_curve`** (`ord 1333`, `mgr+0x718`) | `131` keys (`662 × 84`) | `135` keys (`682 × 84`, `+4 / -0 / ~6`) | **All 6 reflection curves, `0xB3A8`, `0x4058`, `0x3464`, `0x6C67` unchanged.** Added `0x0B15, 0x1285, 0x312D, 0xBBD8`; modified `0x2F0E, 0x803B, 0x9DDB, 0xA959, 0xA95E, 0xD675`. |
| **Stat Scaling `power90`** (`ord 455`) | `1,000 × 32` | `1,000 × 32` (`842` rows differ) | **Only column `+0x0A` (Ninja Equip Load Capacity)** changed, starting at **`lvl 156`** (`265→266` up to `lvl 200: 273→281`, `lvl 999: 273→281`). |
| **Set Bonuses `side`** (`ord 273`) | `91 × 216` | `106 × 220` (`+15 / -0`) | `+4` byte field inserted at `+0x14` before reward array. `50` sets populated previously `0` reward IDs; **`2`** sets changed nonzero rewards (`0x9007`, `0xE7D4`). **Susano 7pc (`0xFB19`, `0xE2CD = 200`) unchanged.** |
| **Graces** (`effect ord 901`, `+0x1C` `bit 1 (0x0002)`) | `34` | **`36`** (`+4 / -2`) | Added **`0x29AF` (藏王权现 / Zao Gongen)**, **`0x4E98` (牛头天王 / Gozu Tenno)**, **`0x4EEF` (地藏菩萨 / Jizo Bosatsu)**, **`0xEDDE` (爱宕权现 / Atago Gongen)**; removed `0x5ABF` & `0xDC39` (blank placeholders in PC `2.0.2.0`); updated `mode_word` (`+0x50`) & NG4 weights on all `32` surviving Graces. |
| **Rarity Roll** (`ord 66`) | `6 × 248` | `6 × 248` (`R3..R5` changed) | Adjusted R3 (`+0x6C: 2000→2500`), R4 (`+0x7C: 130→50`, `+0x84: 1000→1500`, `+0xD8`), and R5 (`+0x7C: 130→50`, `+0x84: 100→1000`, `+0xD4/+0xD8/+0xDC`; scroll R5 star trial threshold dropped **`50.0% → 30.0%`**). |
| **Hell Skills** (`ord 827`) | `43 × 32` | `43 × 32` | **Byte-identical** (`ord 827 == pc202 ord 694`). |
| **Level Table** (`ord 918`) | `501 × 10` | `501 × 10` | **Byte-identical** (`ord 918 == pc202 ord 772`). |

---

## 3. Core `archive_03` table mapping & identity matrix `[STATIC]`

| Table Role | PC `2.0.2.0` Ord | PC `3.0.1.0 / 3.0.2.0` Ord | PC `2.0.2.0` Layout | PC `3.0.x` Layout | `2.02 == 3.0.x` | `3.0.1 == 3.0.2` |
| --- | ---: | ---: | --- | --- | :---: | :---: |
| `rarity_roll` | `58` | `66` | `6 × 248` | `6 × 248` | No | **Yes** |
| `curve_linear` (`mgr+0x720`) | `194` | `228` | `337 × 12` (`52` keys) | `570 × 12` (`67` keys) | No | **Yes** |
| `set_bonus` (`side`) | `227` | `273` | `91 × 216` | `106 × 220` | No | **Yes** |
| `item` | `235` | `282` | `3,362 × 416` | `3,785 × 416` | No | **Yes** |
| `effect_group` | `278` | `329` | `1,152 × 112` | `1,260 × 112` | No | **Yes** |
| `stone_table_130` (skills) | `294` | `351` | `1,101 × 192` | `1,191 × 196` | No | **Yes** |
| `power90` (stat curves) | `382` | `455` | `1,000 × 32` | `1,000 × 32` | No | **Yes** |
| `unknown_508` | `423` | `508` | `113 × 12` | `113 × 12` | No | **No** *(only diff)* |
| `hell_skills` | `694` | `827` | `43 × 32` | `43 × 32` | **Yes** | **Yes** |
| `effect` | `758` | `901` | `3,609 × 216` | `3,997 × 216` | No | **Yes** |
| `level_table` | `772` | `918` | `501 × 10` | `501 × 10` | **Yes** | **Yes** |
| `skill_names` | `917` | `1094` | `1,101 × 148` | `1,191 × 148` | No | **Yes** |
| `bonus_curve` (`mgr+0x718`) | `1119` | `1333` | `662 × 84` (`131` keys) | `682 × 84` (`135` keys) | No | **Yes** |
| `optional_multiplier` (`9` shards) | `512, 804, 855, 902, 1121, 1216, 1239` *(7 in `2.02`)* | `616, 934, 958, 1022, 1079, 1336, 1449, 1473, 1484` | `2,954` keys | `3,120` keys | No | **Yes** |

---

## 4. Detailed deltas `[STATIC]`

### 4.1 `optional_multiplier` — all `14` modified keys (`PC 2.02 → PC 3.0.x`)

| Key | PC `2.0.2.0` `(i32, scale)` | PC `3.0.x` `(i32, scale)` | Effective Value Delta | Known PC `3.0.1.0` `.text` Site |
| --- | --- | --- | --- | --- |
| `0x0ECD` | `(5, 0.001)` | `(1, 0.001)` | `0.005 → 0.001` | `0x10D0915` |
| `0x1887` | `(13, 0.1)` | `(1, 1.0)` | `1.3 → 1.0` | `0x1095F1E` |
| `0x2383` | `(25, 0.0001)` | `(1, 0.001)` | `0.0025 → 0.001` | `0x10D0907` |
| **`0x2566`** | **`(5, 1.0)`** | **`(25, 0.1)`** | **`5.0 → 2.5`** | **`0x06888CF`** *(inside `fn_068476C`)* |
| `0x2F1A` | `(6, 0.1)` | `(21, 0.01)` | `0.6 → 0.21` | `0x1212275` |
| `0x303C` | `(5, 0.001)` | `(1, 0.001)` | `0.005 → 0.001` | `0x0F91DD8`, `0x10D091C`, `0x132A588` |
| `0x542F` | `(2, 0.01)` | `(1, 0.001)` | `0.02 → 0.001` | `0x2317C62` |
| `0x5EA1` | `(25, 0.01)` | `(22, 0.01)` | `0.25 → 0.22` | `0x1095C4E` |
| `0x6171` | `(6, 0.1)` | `(22, 0.01)` | `0.6 → 0.22` | `0x0A04D6B`, `0x121226E` |
| **`0x7242`** | **`(1, 1.0)`** | **`(6, 0.1)`** | **`1.0 → 0.6`** | **`0x0680521`, `0x0680545`** |
| `0x881E` | `(15, 0.1)` | `(5, 0.1)` | `1.5 → 0.5` | `0x1095F2C` |
| `0xAD5E` | `(5, 0.1)` | `(21, 0.01)` | `0.5 → 0.21` | `0x1095C55` |
| **`0xD7C3`** | **`(600, 1.0)`** | **`(2635, 1.0)`** | **`600 → 2635`** | **`0x24FDBA1`, `0x24FEBA8`** *(scroll gen)* |
| `0xFCAD` | `(13, 0.1)` | `(8, 0.1)` | `1.3 → 0.8` | `0x1095F25` |

- **Removed (`10` keys):** `0x0275, 0x1048, 0x1E7D, 0x3903, 0x4543, 0x779F, 0x7EE9, 0xCEFC, 0xDA38, 0xEAEB`.
- **Notable added combat keys (among `176` added):** **`0xB6EC`** (`15 × 0.1 = 1.50f`, Enhanced Martial Art `bit 20 (0x0010_0000)`), **`0x2D09`** (`12 × 0.1 = 1.20f`, Enhanced Martial Art `bit 21 (0x0020_0000)`).
- **Unchanged core combat keys:** `0xFE0A = 999999`, `0x254F = 999999`, `0x98FE = 10` (R5 `+10` value level), `0xB98F = 2.0`, `0xCCC1 = 1.5`, `0x80BD = 1.1`, `0x0E11 = 1.05`, `0xA50E = 0.65`, `0xEB07 = 0.85`, `0xFFE9 = 4.0`, `0xBD9F = 1.4`, `0x074F = 2.5`, `0x70FA / 0xD0DE / 0xAB6B = 0.1`.

### 4.2 `bonus_curve` (`ord 1333`, `mgr+0x718`) — added & modified keys

- **Added (`4`):**
  - `0x0B15` (`0x092C647`, `0x230BFED`): `x = [0, 1, 1000, 20000, 100000, 1000000]`, `g0..g17` linear scaling (`1.04..1.72` at `x=1` → `1040..1720` at `x=1M`).
  - `0x1285` (`0x1B38B42`, `0x230C2BD`): `x = [0, 50, 60, 80, 100]`, `g0..g17` (`6.2..13.5` at `50` → `26.2..33.5` at `100`).
  - `0x312D` (`0x230BF6D`): `x = [0, 1, 1000, 20000, 100000, 1000000]`, `5×` `0x0B15` (`5.2..8.6` at `x=1` → `5200..8600` at `x=1M`).
  - `0xBBD8` (`0x06B54E7`, `0x230C697`): `x = [0, 2000, 10000]`, `g0..g17` (`0.5..9.0` at `2000` → `2.5..11.0` at `10000`).
- **Modified (`6`):** `0x2F0E` (`0x230C573`), `0x803B` (`0x230C6B7`), `0x9DDB` (`0x23091BB`), `0xA959` (`0x2308E32`), `0xA95E` (`0x230C53F`), `0xD675` (`0x230C5A7`).
- **Unchanged (all verified identical):** `0x8E2D` (Weight), `0x4F75` (Ninjutsu), `0x5731` (Onmyo), `0x4354` (Agility), `0xF361` (Enemies Defeated), `0xDD41` (Familiarity), `0xB3A8` (Backwater), `0x4058` (Hell Martial Art step matrix), `0x3464` (Familiarity tier thresholds), `0x6C67` (Familiarity caps).

### 4.3 `curve_linear` (`ord 228`, `mgr+0x720`) — added & modified keys

- **Added (`15`):** `0x0329, 0x276A, 0x2B55, 0x407B, 0x58B7, 0x5F11, 0x6971, 0x6E40, 0x8735, 0x9F6E, 0xADFE, 0xC824, 0xCD26, 0xDB31, 0xEA3C`.
- **Modified (`4`):** `0x2A1F` (extended `150→200`), `0x3428` (added `151→2.0`), **`0x7982`** (high-attack soft-cap above `7,800`), **`0xD6A4`** (`300: 6.0→6.5`, added `320→6.8`).
- **Unchanged:** **`0xA784`** (Hell low-HP, `ord 228`), `0xEACD` (Arts Proficiency), `0x1C32` (Soul Purge attack), `0x8978` (Soul Purge Luck), `0x3CAE`, `0x90C5`, `0x9663`.

### 4.4 `set_bonus` (`ord 273`) — `15` added sets & `2` nonzero existing changes

- **Added set keys (`15`):** `0x0CCF`, `0x1B55`, `0x47FA`, `0x584F`, `0x5B19`, `0x5C81`, `0x7669`, `0x796E`, `0x9709`, `0xA8C5`, `0xAA01`, `0xE350`, `0xEC03`, `0xEC3C`, `0xF351`.
- **Nonzero existing set changes (`2`):**
  - `0x9007`, tier 5 (`7pc`): `(7, 0, 8230, 1, 100, 23)` → `(7, 0, 8230, 0, 100, 23)` (flag `1 → 0`).
  - `0xE7D4`, tier 3 (`5pc`): `(5, 0, 43847, 0, 150, 0)` → `(5, 0, 43847, 0, 0, 0)` (value `150 → 0`).
- **Placeholder population (`50` sets):** Had `effect_id = 0` in PC `2.0.2.0`, now populated in PC `3.0.x`.

### 4.5 Graces (`effect ord 901`, `+0x1C` `bit 1 (0x0002)`) — `34 → 36`

- **Added (`4` DLC2 Graces):** `0x29AF` (藏王权现 / Zao Gongen, Ninja-only, `mode_word = 1` / `bit 0 (0x01)`), `0xEDDE` (爱宕权现 / Atago Gongen, Samurai-only, `mode_word = 1` / `bit 0 (0x01)`), `0x4E98` (牛头天王 / Gozu Tenno, Calamity deep `mode_word = 4` / `bit 2 (0x04)`), `0x4EEF` (地藏菩萨 / Jizo Bosatsu, Calamity deep `mode_word = 4` / `bit 2 (0x04)`, `bit 11 (0x0800)` excludes Hell weapons).
- **Removed (`2` PC `2.0.2.0` placeholders):** `0x5ABF` (`group 0x77A9`), `0xDC39` (`group 0x7BB0`) — both had zeroed mode/weight fields in PC `2.0.2.0`.
- **Updated (`32` surviving Graces):** Received DLC2 `mode_word` (`+0x50`) bitmasks (`7` vs `4` for Calamity deep) and NG4 drop weights (`+0x3E..+0x4F`).
