# PC v3.00.01 / v3.00.02 ethereal gear rules, Enhanced Martial Arts, and Hell weapons (`神宝` / `强化武技` / `地狱武技` / `八尺琼勾玉`)

**Version scope:** **PC v3.00.01** (`FILEVERSION 3.0.1.0`, Steam build `27377563`) and **PC v3.00.02** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, DLC2).

- **Parameter-table parity `[STATIC]`:** Between PC `3.0.1.0` and `3.0.2.0`, **`1,533 / 1,534` (`99.93%`)** mapped `archive_03` tables — including all `11` core equipment tables (`item` `282`, `effect` `901`, `effect_group` `329`, `category` `307`, `category_count_multiplier` `1355`, `level_curve` `918`, `rarity_roll` `66`, `bonus_curve` `1333`, `hell_skills` `827`, `stone_table_130` `351`, `rarity_weights` `939`) plus combat tables `ord 228` and `ord 616` — are **SHA-256 byte-identical**; only `ord 508` differs (`6` rows). Table parity establishes identical pinned offline inputs/outputs under the same implementation; executable disassembly below is verified on `3.0.1.0`. See [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#6-pc-3010-vs-3020-parameter-table-parity).
- **Executable / RVA scope `[STATIC]`:** All RVAs below are **directly verified** against the unencrypted PC `3.0.1.0` `.text` image (SHA-256 `D411802DCE3CB16AAE3F8BAD61D4640FA342192620BD3037AD5FC42DFB80617D`) and `.pdata` unwind bounds. On-disk PC `3.0.2.0` `Nioh3.exe` `.text` is SteamStub-encrypted; `3.0.2.0` RVAs outside anchored sites in [`data/game_versions/pc_v3_00_02.json`](../../../../data/game_versions/pc_v3_00_02.json) are not directly disassembled.
- **Companion docs:** [scroll-and-equipment-generation.md](scroll-and-equipment-generation.md), [scroll-painting-and-rarity.md](scroll-painting-and-rarity.md), [combat-damage-mechanics.md](combat-damage-mechanics.md), [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md), [pc202-to-pc30001-combat-diff.md](pc202-to-pc30001-combat-diff.md).

---

## 1. All-gear green-tier (`effect +0x24 == 4`) and star affix caps (`神宝` / `八尺琼勾玉`) `[STATIC]`

In `rarity_roll` (`archive_03` ordinal `66`), **R4 and R5 share identical `promotion_trials` and star promotion thresholds**. The star promoter `0x59C2BC` counts existing star slots (`entry +0x0E & 0x04`, `bit 2 (0x04)`), skips immediately if count `>= promotion_trials`, and promotes **at most `1`** eligible random slot.

| Gear Category | `promotion_trials` Field | Star Threshold Field | R4 Value | R5 Value |
| --- | --- | --- | :---: | :---: |
| Equipment (weapons, armor, accessories) | `+0x50` | `+0xD4` | `1` trial @ **`3.0%`** | `1` trial @ **`3.0%`** |
| Soul Core (`魂核`, `mode = 9`) | `+0x54` | `+0xD8` | `1` trial @ **`15.0%`** | `1` trial @ **`15.0%`** |
| Picture Scroll (`战界绘卷`, `mode = 18`, ref.) | `+0x58` | `+0xDC` | `1` trial @ **`30.0%`** | `1` trial @ **`30.0%`** *(was `50.0%` in PC `2.02`)* |

*(Note: these percentages are single-trial promotion thresholds, not final item drop probabilities.)*

Across every non-scroll gear slot, **every random-pool green-tier (`+0x24 == 4`) affix is a Star affix (`+0x20` `bit 3 (0x08)`, `+0x1C` `bit 9 (0x0200)`)**:
- **Double-Star is impossible on every gear slot** (because `promotion_trials == 1`).
- **Double-Green is possible only on Hell Melee weapons** (`1` innate Hell-pool green + `1` random Star-green) **and Yasakani Magatama (`八尺琼勾玉`)** (`1` fixed innate `0x53D4` + `1` random Star-green).
- Sanity check across weapon pools: melee `176` + ranged `98` − overlap `24` = **`250`** Star-green weapon effects.

### 1.1 Complete R4 / R5 gear affix cap matrix

| Gear Slot (`mode`, `wcol`, `sub`) | Random Non-Star Green (`+0x24 == 4`) | Random Star-Green (`+0x20` `bit 3 (0x08)`) | Hell-Pool Green (`+0x1C` `bit 4 (0x0010)`) | Max Star-Green | Max Total Green | Double-Green? | Double-Star? |
| --- | ---: | ---: | ---: | ---: | ---: | :---: | :---: |
| **Melee Weapon — Ordinary** (`1`, `0..7,12..15,17,58`) | `0` | `176` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Melee Weapon — Hell** (`1`, `0..7,12..15,17`) | `0` | `176` | `14` *(innate slot 0)* | **`1`** | **`2`** *(1 Hell + 1 Star)* | **YES** | **NO** |
| **Ranged Weapon** (`2`, `20,21,22,58`) | `0` | `98` | `0`¹ | **`1`** | **`1`** | **NO** | **NO** |
| **Head Armor** (`3`, `24,25,26`, `0x0DF9`) | `0` | `114` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Torso Armor** (`3`, `27,28,29`, `0x2B2F`) | `0` | `102` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Arms Armor** (`3`, `30,31,32`, `0x07B7`) | `0` | `105` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Legs Armor** (`3`, `33,34,35`, `0x403B`) | `0` | `70` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Feet Armor** (`3`, `36,37,38`, `0x09A9`) | `0` | `63` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Accessory — Standard** (`3`, `39,40`, `0x2D32`) | `0` | `89` | `0` | **`1`** | **`1`** | **NO** | **NO** |
| **Accessory — Yasakani Magatama (`八尺琼勾玉`)** (`0x4987`/`0xA05E`) | `0` *(+1 innate `0x53D4`²)* | `89` | `0` | **`1`** | **`2`** *(innate `0x53D4` + 1 Star)* | **YES** *(fixed + Star)* | **NO** |
| **Soul Core (`魂核`)** (`9`, `54..57`) | `0` | `118` | `0` | **`1`** | **`1`** | **NO** | **NO** |

### 1.2 Edge-case footnotes

1. **Ranged `item +0xB0` `bit 1 (0x02)` placeholders:** Four unnamed/empty `mode = 2` rows (`0xE05C`, `0x286F`, `0x5342`, `0x7565`, all `text_id = 0x0110475F`, `wk = 0`, `b154 = 0`) carry `item +0xB0` `bit 1 (0x02)`, but `hell_pool` effects (`+0x1C` `bit 4 (0x0010)`) only populate weight columns `0..7, 10..17` (zero on `20, 21, 22`). Ranged weapons cannot roll Hell-pool green affixes.
2. **Yasakani Magatama (`八尺琼勾玉`, `0x4987` & `0xA05E`):** Across all `item` rows in modes `1, 2, 3, 9, 18`, **only** these two rows carry an innate (`+0x158`) `effect +0x24 >= 4` affix: `0x53D4` (`t = 4`, `fl = 0x01E0`, `nf = 0x00`, `组合效果的所需装备数` / Reduced Set Bonus Requirements). Because it is fixed (non-star), it pairs with `1` random Star-green affix without violating the `1`-Star cap.
3. **Grace bonuses (`恩宠`, `+0x1C` `bit 1 (0x02)`, `36` rows):** Separate tier from random/Hell green affixes — `10` R4-only Graces have `+0x24 == 4` and `26` R5 Graces have `+0x24 == 5` (Ethereal/Orange). See [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#1-grace-pool-matrix-恩宠池-36-graces).
4. **Unused `wcol 41` (`16` rows):** Sixteen non-star/non-hell/non-grace `t = 4` rows occupy `wcol 41` (`rw = [0, 0, 0, 0, 0, 1.0]`, `{}` Gauge Charge / `{}` Damage / Max `{}` Stock). No `item` row in modes `1, 2, 3, 9, 18` references `wcol 41`.
5. **Picture Scrolls (`mode = 18`, `wcols 59..62`):** Separate system with `50` non-star `t >= 4` and `20` star `t >= 4` effects (`110` nonzero candidates total).

---

## 2. Enhanced Martial Arts (`强化武技`, `record +0x12`) vs Crucible/Hell Arts (`地狱武技`, `record +0x10`) `[STATIC]`

DLC2 introduces a `u16` Enhanced Martial Art ID at equipment **`record +0x12`** for ordinary (non-Hell) Ethereal (`R5`) melee weapons. Hell weapons keep `record +0x12 = 0` and store their Crucible/Hell Art (`地狱武技`) at **`record +0x10`**.

### 2.1 Native picker eligibility (`0x2504408`, PC `3.0.1.0`)

`0x2504408` (`0x2504408..0x2504579`) admits a skill row from `stone_table_130` (`archive_03` ordinal `351`, `1,191 × 196` bytes, registered by `0x1D4F61C` with key `0x187C`) if and only if:

1. Item mode `item +0x182 == 1` (melee weapons only), `hell_skill == 0`, `record +0x18` `bit 20 (0x0010_0000)` clear, and `rarity >= 5`.
2. `*(i8*)(row + 0xAC) == weapon_family_index` (`0..15`, mapped via `0x31ACF8` + `0x1B57C10`).
3. `(*(u32*)(row + 0x1C) & 0x0030_0000) != 0` — i.e., `bit 20 (0x0010_0000)` **OR** `bit 21 (0x0020_0000)` (mutually exclusive across all `1,191` rows: `0` rows set both).
4. **`0x1DBD9C4(mgr + 0x130, *(u16*)(row + 0x18)) == 0`** (not a derived/child art in static `map_0x38`).

### 2.2 Static `map_0x38` parent-child map (`0x1D8017C` → `0x1DBD9C4`)

- **Builder chain:** `0x1D8017C` (`0x1D8017C..0x1D80337`) constructs `*(manager + 0x130)` and populates `std::map<u16, u16>` at `+0x38` via `0x1D802C1` → `0x1D27028` → `0x1CD72B0` (`std::map::emplace`, first-wins on duplicate keys):
  ```c
  // archive_03 ord 351 (stone_table_130, 1,191 rows x 196 bytes)
  for (row in ord_351) {
      u16 parent_id = *(u16*)(row + 0x18);
      for (u32 off : { 0x70, 0x74, 0x78 }) {
          u16 child_id = *(u16*)(row + off);
          if (child_id != 0) {
              map_0x38.emplace(child_id, parent_id); // first-wins
          }
      }
  }
  ```
- **Exact map size:** **`60` unique keys** (`82 + 26 + 1 = 109` raw slots; `49` duplicate child insertions ignored by first-wins `emplace`). Of those `60` keys, **`53`** carry `0x0030_0000` inside melee families `0..15` (`48` `bit 20 (0x0010_0000)` + `5` `bit 21 (0x0020_0000)`); the other `7` (`0x277B`, `0x2C67`, `0x549E`, `0x970E`, `0x981E`, `0xB539`, `0xDA3A`) lack `0x0030_0000`.
- **Lookup:** `0x1DBD9C4` (`0x1DBD9C4..0x1DBDA09`) calls `0x1CDBF84` → `0x1CDC448` (`lower_bound`), returning `word ptr [node + 0x1C]` (parent `u16 skill_id`) if found, else `0`. Direct callers: `0x6FC526`, `0x1B75A4E`, and `0x25044C3`.
- **Gameplay purpose:** Enhancing a base Martial Art automatically covers its linked follow-up/transformed variants (`贰` / `叁`, `重·十字斩`, `乱迅剑`, `晨影脚`, `白虎连爪`, etc.) via `fn_03F3100` in combat evaluation (`fn_092E630` at `0x092ECAB`).

### 2.3 Native admission vs combat dead-roll status of `0x0606` (`旭光`) and `0x6EB6` (`地杀`)

Cross-checking `hell_skills` (`archive_03` ordinal `827`, `43 × 32`) against `stone_table_130` (`ord 351`):
- `ord 351 +0x1C` **`bit 15 (0x0000_8000)`** marks all `43` Crucible/Hell skills (`43 / 43` exact match, `0` false positives).
- **`0x2504408` does NOT test `bit 15 (0x0000_8000)` and does NOT consult `ord 827`.**
- In DLC2 (`PC 3.0.x`), exactly two Hell skills gained **`bit 20 (0x0010_0000)`** (in PC `2.0.2.0` they only carried `bit 15 (0x0000_8000)`) and neither appears in `map_0x38`:
  - **`0x0606`** — `旭光` / Morning Light (`idx = 1`, Ninja Sword, `+0x1C = 0x0010_8404`, `in_hell_skills = true`, `in_map_0x38 = false`)
  - **`0x6EB6`** — `地杀` / Arise (`idx = 9`, Hatchets, `+0x1C = 0x0010_8004`, `in_hell_skills = true`, `in_map_0x38 = false`)
- The other `41` `hell_skills` lack `0x0030_0000` and are never considered by `0x2504408`.
- **Parity & combat closure:** Both skills are **natively legal rolls** on `record +0x12`, **yet 100% dead rolls ("废词条") in combat math**:
  - When executed, `fn_092E630` sets both `+0x29B = 1` (`bit 15 (0x0000_8000)`) and `+0x29C = 1` (`record +0x12` match).
  - Inside `fn_068476C` (`0x068E059`), the `+0x29B` branch runs **first**, applies the Hell familiarity curve `ord 1333` `0x4058` (`1.50x → 2.10x` on R5) to `[rbp+0x20] → [r14+0x224]` (**Physical HP Damage**), and jumps unconditionally to `0x068E15A`, **completely skipping `+0x29C` (`0x068E099`)**.
  - Because `+0x29B` and `fn_25026C8` never check `record +0x10` or `record +0x18` `bit 20 (0x0010_0000)`, both skills already get `1.50x → 2.10x` on **any** R5 weapon (ordinary or Hell) once usable; rolling them on `record +0x12` adds **`+0.0%`**. See [combat-damage-mechanics.md](combat-damage-mechanics.md#2-weapon-flag-semantics-main0x29a-0x29b-0x29c).

### 2.4 Exact counts across all 16 melee weapon families (`353` legal = `269` `bit 20` + `84` `bit 21`)

- Total `ord 351` rows with `(+0x1C & 0x0030_0000) != 0`: **`407`** (`406` in melee `0..15`, plus `1` unreachable row `0xEC73` = `空手夺白刃` / Composure at `idx = 23` with `bit 20 (0x0010_0000)`).
- Excluded by `map_0x38`: **`53`** (`48` `bit 20 (0x0010_0000)` + `5` `bit 21 (0x0020_0000)`).
- **Exact legal `0x2504408` pool (`0..15`): `353`** (`406 - 53`) = **`269` `bit 20 (0x0010_0000)`** (`267` effective `+50%` Phys+Elem HP + `2` dead rolls `0x0606`/`0x6EB6`) + **`84` `bit 21 (0x0020_0000)`** (`+20%` Ki/Max-Ki, `+0%` HP).
- Only **`2`** legal entries lack localized strings in `ord 1094`: `0xCCF6` (`idx = 0`, `flag = 0x0010_0404`, `sub_0x24 = 0x7883`) and `0x5E25` (`idx = 14`, `flag = 0x0010_1404`, `sub_0x24 = 0x99AF`).

| `idx` | `item +0x58` | Weapon Family (zh-CN / en-US) | Melee Items | Pre-excl | Excl (`map_0x38`) | Legal Total | Legal `bit 20` (`+50%` HP/Elem) | Legal `bit 21` (`+20%` Ki) | Sample Legal Enhanced Arts |
| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `0` | `0x1909` | 太刀 (武士) / Sword (Samurai) | `64` | `32` | `6` | **`26`** | `21` | `5` | 居合 (`0x91B3`), 踢击 (`0xB953`, Ki), 水影 (`0x5CCF`) |
| `1` | `0x5FFF` | 忍者刀 (忍者) / Ninja Sword (Ninja) | `27` | `16` | `0` | **`16`** | `13`\* | `3` | 胧 贰 (`0x0CE7`), **旭光 (`0x0606`\*)**, 落饭纲 (`0x7370`) |
| `2` | `0x6E73` | 双刀 (武士) / Dual Swords (Samurai) | `40` | `29` | `7` | **`22`** | `19` | `3` | 十字斩 (`0x4972`), 野风 (`0x19D8`), 风神 (`0x4226`, Ki) |
| `3` | `0x5455` | 双忍者刀 (忍者) / Dual Ninja Swords (Ninja) | `21` | `16` | `1` | **`15`** | `9` | `6` | 水形剑 (`0xBFFE`), 月影 (`0xD2AF`, Ki), 双头斩 (`0x8196`) |
| `4` | `0x5095` | 枪 / Spear | `53` | `28` | `3` | **`25`** | `19` | `6` | 枪体变 (`0x0C7A`), 风车 (`0x9EDC`), 捕缚 (`0x4F07`, Ki) |
| `5` | `0x1C17` | 斧 / Axe | `53` | `25` | `3` | **`22`** | `14` | `8` | 凶陀螺 (`0xCE12`), 天地 (`0x0D9B`, Ki), 拨云 (`0x2983`, Ki) |
| `6` | `0x2D3F` | 锁镰 / Kusarigama | `36` | `28` | `5` | **`23`** | `17` | `6` | 黑藤 (`0x3BB6`), 蛇咬 (`0x2078`), 薮斩 (`0x9D10`) |
| `7` | `0x72B1` | 大太刀 / Odachi | `54` | `30` | `1` | **`29`** | `23` | `6` | 轰雷 (`0x93C3`, Ki), 呼子鸟 (`0x8101`), 拔即斩 (`0x9837`) |
| `8` | `0x5E1B` | 旋棍 / Tonfa | `26` | `25` | `4` | **`21`** | `15` | `6` | 鬼舞 (`0x86B3`), 泰山崩 (`0xA60C`), 虎颚破 (`0x22A9`, Ki) |
| `9` | `0x027C` | 手斧 / Hatchets | `31` | `39` | `6` | **`33`** | `26`\* | `7` | 贪狼 (`0x2DDC`), 太山发止 (`0x7AB9`), **地杀 (`0x6EB6`\*)** |
| `10` | `0x0D2F` | 薙刀镰 / Switchglaive | `47` | `33` | `2` | **`31`** | `26` | `5` | 慈悲裁 (`0xDDB5`), 涅槃裁 (`0x1A6B`), 众生裁 (`0x5DF3`) |
| `11` | `0x17D6` | 机关棍 / Splitstaff | `36` | `24` | `4` | **`20`** | `13` | `7` | 跃钓瓶 (`0xD1E3`), 双龙乱舞 (`0x9BCD`), 缭乱棍 (`0xA66A`) |
| `12` | `0x04E6` | 手甲 (武士) / Cestuses (Samurai) | `31` | `26` | `6` | **`20`** | `15` | `5` | 无极 (`0x0519`), 手刀击 (`0x70C6`, Ki), 驱钟馗 (`0x2074`, Ki) |
| `13` | `0x2552` | 手甲钩 (忍者) / Talons (Ninja) | `27` | `22` | `5` | **`17`** | `14` | `3` | 伏地 (`0x4EDF`), 落饭纲 (`0xC449`), 无间 (`0xC1A3`) |
| `14` | `0x1302` | 盾矛 (武士, DLC2) / Hoko & Shield (Samurai) | `28` | `19` | `0` | **`19`** | `14` | `5` | 金城突刺 (`0xFE76`), 破竹 (`0x3111`), 岩打 (`0x5695`, Ki) |
| `15` | `0x33C9` | 盾矛 (忍者, DLC2) / Hoko & Shield (Ninja) | `22` | `14` | `0` | **`14`** | `11` | `3` | 飞圆 (`0xB56B`), 螺旋突刺 (`0x1307`), 蹴闪 (`0xBB03`, Ki) |
| **Total** | | **16 Melee Families** | **`596`** | **`406`** | **`53`** | **`353`** | **`269`** *(267 eff.)* | **`84`** | |

*\*`0x0606` and `0x6EB6` carry `ord 351 +0x1C` `bit 15 (0x0000_8000)` (`ord 827 hell_skills`) AND `bit 20 (0x0010_0000)`, are absent from `map_0x38`, and are dead rolls (`+0.0%` extra) in combat math.*

### 2.5 Notable excluded transformed / follow-up arts (`map_0x38`)

Representative exclusions from the `53` melee entries (`48` `bit 20 (0x0010_0000)` + `5` `bit 21 (0x0020_0000)`) mapped to a parent via `ord 351 +0x70/+0x74/+0x78`:

- **Sword (`idx = 0`, 6):** `0xC95E` 居合 贰 & `0xD850` 居合 叁 (← `0x91B3` 居合); `0xC9E4` 水影 贰 (← `0x5CCF`); `0x6CE4` 胧 贰 (← `0xD1AA`); `0x454C` 乱迅剑 (← `0x60C7` 剑气); `0x6CB8` 暗影朗月 (← `0x5646` 暗影剑).
- **Dual Swords (`idx = 2`, 7):** `0xD4AA` 重·十字斩 & `0x9AED` 十字斩 贰 (← `0x4972`); `0xF2EB` 野风 贰 (← `0x19D8`); `0x40A6` / `0x8978` 风神 贰 / 叁 *(both `bit 21 (0x0020_0000)`)* (← `0x4226`); `0x2E74` 水形剑 贰 (← `0x98CF`); `0x0528` 流·人 贰 (← `0x58C4`).
- **Kusarigama (`idx = 6`, 5):** includes `0xA109` 缠击 贰 *(excluded `bit 21 (0x0020_0000)`)* (← `0x8CB3` 缠击).
- **Splitstaff (`idx = 11`, 4):** includes `0x7ECF` 压胫 贰 *(excluded `bit 21 (0x0020_0000)`)* (← `0xDFC8` 压胫).
- **Hatchets (`idx = 9`, 6):** `0x23EF` 群狼 & `0xF771` 群狼 贰 (← `0x7AB9` 太山发止); `0x5E32` 群星发止 贰 (← `0x3BA1`); `0xFB98` 破八阵 贰 (← `0x4323`); `0xCFF6` 蜻蜓 贰 (← `0x3554`); `0x2F27` 翻越御山 贰 (← `0x1CB0`).
- **Cestuses (`idx = 12`, 6):** `0x96E6` 讨恶鬼 *(excluded `bit 21 (0x0020_0000)`)* (← `0x2074` 驱钟馗); `0x185C` 柊 贰 (← `0xAF4A`); `0xB06C` / `0x21C3` 卷落 贰 / 叁 (← `0x6BFD`); `0x46D3` 伏地 贰 & `0x45BB` 晨影脚 (← `0x0679` 伏地).
- **Talons (`idx = 13`, 5):** `0xD6C8` 伏地 贰 & `0x31A7` 晨影脚 (← `0x4EDF` 伏地); `0x0B61` 白虎连爪 (← `0xFD02` 弓势拳); `0x5BB3` 柊 贰 (← `0xB5C1`); `0xF563` 回波斩 (← `0x1A98` 胧扫斩).

---

## 3. All R4 → R5 equipment upgrade and creation paths `[STATIC]`

Exhaustive scan of PC `3.0.1.0` `.text` confirms **`0x2504408` has exactly `2` direct callers**: `0x3477A2` (inside constructor `0x34762C`) and `0x1EE2FF2` (inside purification `0x1EE2D8C`).

| Path | RVA (`3.0.1.0`) | Rolls `record +0x12` (`0x2504408`)? | Existing Hell Weapon Behavior |
| --- | --- | :---: | --- |
| **New drop / Forge / Record builder** (`33` callers) | `0x34762C` (`0x34778C..0x3477AB`) | **YES** if `hell_skill == 0 && rarity >= 5 && mode == 1` | Writes `+0x10 = hell_skill` and skips `0x2504408` (`+0x12 = 0`). |
| **Defilement / Crucible Purification** (`常世/地狱净化`, `record +0x18` `bit 10 (0x0000_0400)`) | `0x2414F64` → `0x1EE2D8C` (`0x1EE2FD0..0x1EE2FF7`) | **YES — ONLY existing-item upgrade path!** If `bpl != 0` (success), `new_rarity == 5`, `mode == 1`, `bit 20 (0x0010_0000)` clear, and `+0x12 == 0` | Explicitly skips `0x2504408` when `bit 20 (0x0010_0000)` is set; preserves `+0x10`, keeps `+0x12 = 0`. On failure (`bpl == 0`), `0x1EE3160` clears `bit 10 (0x0000_0400)` without upgrading. |
| **Stone of Penance (`难行石`)** | `0x241E534` (caller `0x1FBE20A`) → `0x241DAD4` + `0x202288` | **NO** (does not call `0x2504408` or `0x34762C`) | Promotes rarity via `0x241DAD4` (R4 → R5 at journey `4`/`5`) and rerolls effects via `0x202288`; copies the rest of the `0xF0` record intact. |
| **Soul Match (`合魂`)** | `0x2352670` (caller `0x1FCA9C6`) | **NO** (never touches `+0x10`, `+0x12`, or `+0x30` rarity) | Adjusts level and `+value` only; preserves `+0x10` and `+0x12`. |
| **`convert_to_hell`** | `0xA4FCDC` (caller `0xA4F5DA`) → `0xA508FC(4)` → `0x34762C` → `0x548DD0` → `bit 20 (0x0010_0000)` → `0xA4FF6C` | **NO** in practice (`0xA4FD1E` passes `cl = 4`, so `0xA508FC(4)` returns `<= 4 < 5`) | Writes `bit 20 (0x0010_0000)` (`0xA4FF24`) and `+0x10 = hell_skill` (`0xA4FF31`). *Latent detail:* `0xA4FE72` leaves `param_2[10] = 0` and `0x548DD0` copies `+0x12` verbatim (`0x548E1C..0x548E20`); only the `cl = 4` cap prevents rolling `+0x12`. |
| **Item-ID evolution / transform** | `0xA4F890` (`0xA4FB14` → `0x34762C` → `0x548DD0`) | **YES** if evolving an already-R5 non-Hell melee weapon (`param_2[10] = 0`, keeps old rarity) | Does not set `bit 20 (0x0010_0000)` or write `+0x10`. |

### 3.1 Verified `optional_multiplier` (`manager +0x230`) constants for purification `[STATIC]`

- Rarity upgrade chance when `rarity < 5` (`0x1EE2D8C`): **`0x767B = 50`** (`50%`).
- Ordinary-weapon star checks use `record +0x0E` as the defilement level. The purification branch at `0x1EE2EB2..0x1EE2EEE` loads ordinal 1473 thresholds for levels 1–3: `0x4FAF = 500` (5%), `0x380C = 2500` (25%), and `0x8840 = 5000` (50%). These override the default `300 / 10000` (3%) at `0x59C2BC`. Grace replacement at `0x2505888` receives no star-check context.
- `bit 10 (0x0000_0400)` marking (`0x250457C`, caller `0x59CF87`, excludes accessories `0x2D32` via `0x1EE2CEC`): base `0xDFC4 = 10`, `+0xE28C = 80`, `+0xB01A = 30`.
- All `5` callers of `0x2414F64`: `0x1E4EFC2`, `0x2022B43`, `0x202363B`, `0x20243BF`, `0x24BC61E`.

### 3.2 Defilement and purification rules verified for Issue #68 [STATIC]

The observations in [Issue #68](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues/68) were checked against PC `3.0.1.0` instructions. PC `3.0.2.0` retains the cited ordinal 1473 values. The purification entry and level-3 selector are at `0x1EE400C` and `0x1EE4145` in that build, compared with `0x1EE2D8C` and `0x1EE2EC5` in PC `3.0.1.0`.

- Append mode scans `ord 66[rarity][+0x34] + fixed_count` effect slots. The base window is 4 for R4 and 5 for R5. An entry counts as fixed when `group != 0 && (entry[0x0D] & 0x40) != 0`. An R4 Crucible weapon with five occupied slots and no fixed entries therefore has a five-slot scan window when promoted to R5.
- When `record +0x18` has bit 30 (`0x4000_0000`) set, purification skips R5 Grace replacement.
- Defilement level-up at `0x2506034` uses ordinal 1473 thresholds `0xF26A = 150` (1.5% for regular enemies), `0x62C7 = 4000` (40% for area bosses `3510..3519`), and `0xCE1D = 1200` (12% for WaveBattle completion). Floor boss `3520` passes a zero threshold (0%).
- The R5 promotion reroll helper `0x250008C` uses a roll range of `[90, 100]` and retains the greater of the existing and newly drawn rolls for eligible effect slots.
- Fixed-level flag `0x0020_0000` sets the effective level to zero. Drop recalculation adds 10 to the R5 `value_level`. Ordinary and Grace blacksmith tempering (`0x2355E48` / `0x23561C4`) and fixed rewards (`0x2474FA0`) use the effective level directly.

---

## 4. Enhanced vs Hell weapon combat summary (4-layer closure) `[STATIC]`

*(Full register-level proof, curves, and bucket rules in [combat-damage-mechanics.md](combat-damage-mechanics.md).)*

| Mechanism | Trigger / Bit | Table Constant | `[rbp+0x20] → [r14+0x224]` (Phys HP, cap `999,999`) | `[rbp+0x48] → [r14+0x228]` (Elem HP, cap `999,999`) | `[rbp+0x98] → [r14+0x220]` (Primary Ki → `+0x250` Yokai Max Ki, cap `9,999`) | Familiarity Scaling (`+0x14`) |
| --- | --- | --- | ---: | ---: | ---: | :---: |
| **Enhanced Martial Art (HP type)** | `+0x29C == 1` & `bit 20 (0x0010_0000)` (`267` eff.) | `ord 616` `0xB6EC` (`15 × 0.1f`) | **`1.50x` (`+50%`)** | **`1.50x` (`+50%`)** | `1.00x` (`+0%`) | **None** (fixed `0..99,900`) |
| **Enhanced Martial Art (Ki type)** | `+0x29C == 1` & `bit 21 (0x0020_0000)` (`84` legal) | `ord 616` `0x2D09` (`12 × 0.1f`) | `1.00x` (`+0%`) | `1.00x` (`+0%`) | **`1.20x` (`+20%`)** | **None** (fixed `0..99,900`) |
| **Hell Martial Art** | `+0x29B == 1` (`bit 15 (0x0000_8000)`, `43` skills) | `ord 1333` `0x4058` (step matrix) | **`1.50x → 2.10x`** (R5) | `1.00x` (`+0%`) | `1.00x` (`+0%`) | **Yes** (`0..549`→`1.50x`, `999`→`2.10x`) |
| **`record +0x12 = 0x0606 / 0x6EB6`** | Both `bit 15 (0x0000_8000)` & `bit 20 (0x0010_0000)` | Preempted by `+0x29B` branch | **`+0.0%` extra** | **`+0.0%` extra** | **`+0.0%` extra** | Dead roll (`废词条`) |
| **Hell Low-HP Bonus** | `+0x29A \|\| +0x29B` (`fn_0683FB4`) | `ord 228` `0xA784` (`mgr+0x720`) | **`+5%..+50%`** (`100%→0%` HP) | Separate `[rbp-0x08]` bucket | — | None (unchanged from PC `2.02`) |

### Editor behavior vs native rule
- **Existing records:** editing preserves `record +0x12` verbatim.
- **Newly synthesized ordinary R5 melee records:** current editor synthesis emits `record +0x12 = 0` until the static `map_0x38` picker is integrated. Do not mistake that editor default for a native exclusion rule.

### `[OPEN]` Remaining open boundaries
- Live PC `3.0.2.0` gameplay confirmation (encrypted `.text` on disk) of the `0x068E059` branch order, `0x068E61A` Yokai Max Ki behavior, and `0x0606`/`0x6EB6` behavior in online/co-op validation.
