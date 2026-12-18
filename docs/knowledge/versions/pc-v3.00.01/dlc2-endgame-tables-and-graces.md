# PC v3.00.01 / v3.00.02 endgame Graces, progression caps, Penance, and restricted skills (`恩宠` / `难行石` / `深层修罗`)

**Version scope:** **PC v3.00.01** (`FILEVERSION 3.0.1.0`, Steam build `27377563`) and **PC v3.00.02** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, DLC2).

- **Parameter-table parity `[STATIC]`:** Between PC `3.0.1.0` and `3.0.2.0`, **`1,533 / 1,534` (`99.93%`)** mapped `archive_03` tables — including all `48 / 48` pinned `resources.rs` generation tables, all `9 / 9` `optional_multiplier` shards (`3,120` keys), and sorted `bonus_curve` — are **SHA-256 byte-identical**; only `ord 508` differs (`6` rows, §6).
- **Executable / RVA scope `[STATIC]`:** Static parameter extraction was performed directly on installed PC `3.0.2.0` `archive_03` and `archive_17` archives and cross-checked against `crates/nioh3-pc30001/` (verified against unencrypted PC `3.0.1.0` `.text`). On-disk PC `3.0.2.0` `Nioh3.exe` `.text` is SteamStub-encrypted; table hashes establish identical pinned inputs and outputs under the same offline implementation, not unchanged executable code on `3.0.2.0`. Runtime offsets live in [`data/game_versions/pc_v3_00_02.json`](../../../../data/game_versions/pc_v3_00_02.json).
- **Companion docs:** [scroll-and-equipment-generation.md](scroll-and-equipment-generation.md), [scroll-painting-and-rarity.md](scroll-painting-and-rarity.md), [ethereal-weapons-and-gear-rules.md](ethereal-weapons-and-gear-rules.md), [combat-damage-mechanics.md](combat-damage-mechanics.md), [pc202-to-pc30001-combat-diff.md](pc202-to-pc30001-combat-diff.md), [evidence-register.md](evidence-register.md).

---

## 1. Grace pool matrix (`恩宠池`, 36 Graces)

Source: `archive_03` ordinal `901` (`effect`, `3,997 × 216` bytes, filter `+0x1C` `bit 1 (0x0002)` set), joined by `group = u16(+0x02)` to ordinal `329` (`effect_group`, `1,260 × 112` bytes, localized text `u32(+0x2C)`). All `36` Graces have `progress_need = 0` (`bin 0`) and `selector = 0`.

### 1.1 Gate and weight formulas (`0xA18994` / `Resources::grace_pool`)

- **`mode_word` (`u16` at `effect +0x50`):** passes when `(mode_word & mask & 7) != 0`.
  - **`bit 0 (0x01)`:** ordinary / non-Calamity (`bit 26 (0x0400_0000)` clear, e.g., `0xDD82` or normal missions).
  - **`bit 1 (0x02)`:** Calamity NG5 normal (`深层修罗 <= 20`, `0xD523` `depth <= 20`).
  - **`bit 2 (0x04)`:** Calamity NG5 deep (`深层修罗 > 20`, `0xD523` `depth > 20`).
- **School gate (`effect +0x1C`):** `item_grace_kind(school & 0x1800)` maps `0x0800 → 0` (Samurai), `0x1000 → 1` (Ninja), else `u32::MAX` (shared/unclassified, admits both schools — including Picture Scrolls `school = 0x1800`).
  - **`bit 2 (0x0004)`:** excludes Ninja (`kind == 1`) → **Samurai-only** (`0xEDDE` 爱宕权现 / Atago Gongen).
  - **`bit 3 (0x0008)`:** excludes Samurai (`kind == 0`) → **Ninja-only** (`0x29AF` 藏王权现 / Zao Gongen).
  - Both `0xEDDE` and `0x29AF` carry `mode_word = 1` (`bit 0 (0x01)`), so they **only** drop in ordinary `mask 1` pools (never in Calamity `mask 2` or `mask 4`).
- **Hell weapon exclusion (`effect +0x1C`):** **`bit 11 (0x0800)`** rejects `hell == true`. **Only `1 / 36` Graces** carries this bit: **地藏菩萨的恩宠 / Grace of Jizo Bosatsu (`0x4EEF`, `flags = 0x0902`)**.
- **Deep `> 20`-only (`mode_word = 4` / `bit 2 (0x04)`):** **6 Graces** (all R5-only, `r4 = 0`):
  - `4` legacy-tier (`m_ng3 = 1, m_ng4 = 1`): `0x09DD` 大山津见 / Oyamatsumi, `0xAE01` 思兼神 / Omoikane, `0xE121` 大国主 / Okuninushi, `0x1D82` 建御名方 / Takeminakata.
  - `2` DLC2-tier (`m_ng3 = 0, m_ng4 = 1`): `0x4E98` 牛头天王 / Gozu Tenno, `0x4EEF` 地藏菩萨 / Jizo Bosatsu.
- **Quarter-weight R5 Graces:** `0x1B54` 少彦名 / Sukunahikona and `0x5AC2` 琼琼杵 / Ninigi each have `m_ng4 = 0.5` and `r5 = 0.5`, yielding effective weight **`250`** (**1/4** of normal `1,000`).
- **Weight formula:** `floor(mult * rarity_weight[g] * selector_adjust * 1000)` (`ctx.ng`: `3 → +0x48 m_ng3`, `4 → +0x4C m_ng4` used by both `0xDD82` and `0xD523`, else `+0x44 m_def`). Because `selector == 0` for all `36` Graces, `selector_adjust = 1.0`.

### 1.2 Complete 36-Grace table

| ID (Hex / Dec) | Group | zh-CN | en-US | `mode_word` (1/2/4) | School (`+0x1C`) | Hell OK? | `m_def / m_ng3 / m_ng4` | `r4 / r5` | NG4 R4 w | NG4 R5 w | Share (M4 R5 non-Hell) | Tier |
| --- | --- | --- | --- | :---: | --- | :---: | :---: | :---: | ---: | ---: | ---: | --- |
| `0x23E5` (`9189`) | `0x03F2` | 毘沙门天的恩宠 | Grace of Vaisravana | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x2AE6` (`10982`) | `0x0849` | 弁才天的恩宠 | Grace of Benzaiten | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x4FA3` (`20387`) | `0x0DCF` | 稻荷神的恩宠 | Grace of Inari | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x5012` (`20498`) | `0x154E` | 大黑天的恩宠 | Grace of Daikokuten | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x590C` (`22796`) | `0x0978` | 布袋尊的恩宠 | Grace of Hotei | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x7BEA` (`31722`) | `0x0521` | 福禄寿的恩宠 | Grace of Fukurokuju | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x8CCC` (`36044`) | `0x0CA0` | 惠比寿的恩宠 | Grace of Ebisu | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0xB1E9` (`45545`) | `0x1226` | 八幡神的恩宠 | Grace of Hachiman | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0xB24F` (`45647`) | `0x10F7` | 寿老人的恩宠 | Grace of Jurojin | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0xE8EB` (`59627`) | `0x2B02` | 九头龙的恩宠 | Grace of Kuzuryu | `7` (Y/Y/Y) | Shared | Yes | `1 / 1 / 1` | `1 / 0` | `1000` | `0` | — | R4-only |
| `0x16E2` (`5858`) | `0xA602` | 迦具土的恩宠 | Grace of Kagutsuchi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x4192` (`16786`) | `0xEBD1` | 志那都彦的恩宠 | Grace of Shinatsuhiko | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x47EC` (`18412`) | `0x752B` | 大绵津见的恩宠 | Grace of Owatatsumi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x4FE4` (`20452`) | `0x51ED` | 天钿女的恩宠 | Grace of Ame-no-Uzume | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x6553` (`25939`) | `0xB991` | 天照大神的恩宠 | Grace of Amaterasu | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x71F6` (`29174`) | `0x186C` | 不动明王的恩宠 | Grace of Acala | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x7ECE` (`32462`) | `0xE3CD` | 摩利支天的恩宠 | Grace of Marici | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0xBABD` (`47805`) | `0xA1B1` | 月读的恩宠 | Grace of Tsukuyomi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0xCE68` (`52840`) | `0xA953` | 素盏呜尊的恩宠 | Grace of Susano | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0xEB61` (`60257`) | `0xCFA6` | 祸津日的恩宠 | Grace of Magatsuhi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0xEEEA` (`61162`) | `0xD1C0` | 建御雷的恩宠 | Grace of Takemikazuchi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `1 / 1` | `1000` | `1000` | `4.44%` | R4 + R5 |
| `0x0124` (`292`) | `0xDFD9` | 猿田彦的恩宠 | Grace of Sarutahiko | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5-only (all) |
| `0x0140` (`320`) | `0xEE61` | 伊邪那岐的恩宠 | Grace of Izanagi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5-only (all) |
| `0x66AA` (`26282`) | `0x7EFE` | 伊邪那美的恩宠 | Grace of Izanami | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5-only (all) |
| `0x78F6` (`30966`) | `0xA8F7` | 经津主的恩宠 | Grace of Futsunushi | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5-only (all) |
| `0xF20A` (`61962`) | `0x2A1E` | 天手力男的恩宠 | Grace of Tajikarao | `7` (Y/Y/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5-only (all) |
| `0x1B54` (`6996`) | `0x7056` | 少彦名的恩宠 | Grace of Sukunahikona | `7` (Y/Y/Y) | Shared | Yes | `0 / 0.5 / 0.5` | `0 / 0.5` | `0` | `250` | `1.11%` | R5-only (1/4 weight) |
| `0x5AC2` (`23234`) | `0x9396` | 琼琼杵的恩宠 | Grace of Ninigi | `7` (Y/Y/Y) | Shared | Yes | `0 / 0.5 / 0.5` | `0 / 0.5` | `0` | `250` | `1.11%` | R5-only (1/4 weight) |
| `0x09DD` (`2525`) | `0x02C3` | 大山津见的恩宠 | Grace of Oyamatsumi | `4` (·/·/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (legacy) |
| `0x1D82` (`7554`) | `0xECC4` | 建御名方的恩宠 | Grace of Takeminakata | `4` (·/·/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (legacy) |
| `0xAE01` (`44545`) | `0x7444` | 思兼神的恩宠 | Grace of Omoikane | `4` (·/·/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (legacy) |
| `0xE121` (`57633`) | `0x4FB9` | 大国主的恩宠 | Grace of Okuninushi | `4` (·/·/Y) | Shared | Yes | `0 / 1 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (legacy) |
| `0x4E98` (`20120`) | `0x821E` | 牛头天王的恩宠 | Grace of Gozu Tenno | `4` (·/·/Y) | Shared | Yes | `0 / 0 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (DLC2) |
| `0x4EEF` (`20207`) | `0x0294` | 地藏菩萨的恩宠 | Grace of Jizo Bosatsu | `4` (·/·/Y) | Shared | **NO** | `0 / 0 / 1` | `0 / 1` | `0` | `1000` | `4.44%` | R5 deep `> 20` (DLC2) |
| `0x29AF` (`10671`) | `0xAF91` | 藏王权现的恩宠 | Grace of Zao Gongen | `1` (Y/·/·) | Ninja only | Yes | `0 / 0 / 1` | `0 / 1` | `0` | `1000` | — | R5 `mask 1` only (DLC2) |
| `0xEDDE` (`60894`) | `0xF9FE` | 爱宕权现的恩宠 | Grace of Atago Gongen | `1` (Y/·/·) | Samurai only | Yes | `0 / 0 / 1` | `0 / 1` | `0` | `1000` | — | R5 `mask 1` only (DLC2) |

### 1.3 NG4 Grace pool totals (`ctx.ng = 4`)

| Mode Mask | Rarity | School (`kind`) | Hell Weapon | Eligible Graces | Total Weight |
| --- | :---: | --- | :---: | ---: | ---: |
| Ordinary (`mask 1` / `bit 0 (0x01)`, e.g., `0xDD82`) | R4 | Any (Samurai / Ninja / Shared) | No / Yes | **`21`** | **`21,000`** |
| Ordinary (`mask 1` / `bit 0 (0x01)`, e.g., `0xDD82`) | R5 | Samurai (`0x0800`) | No / Yes | **`19`** | **`17,500`** *(includes `0xEDDE`, excludes `0x29AF`)* |
| Ordinary (`mask 1` / `bit 0 (0x01)`, e.g., `0xDD82`) | R5 | Ninja (`0x1000`) | No / Yes | **`19`** | **`17,500`** *(includes `0x29AF`, excludes `0xEDDE`)* |
| Ordinary (`mask 1` / `bit 0 (0x01)`, e.g., `0xDD82`) | R5 | Shared / unclassified (incl. scrolls) | No / Yes | **`20`** | **`18,500`** *(includes both)* |
| Calamity `<= 20` (`mask 2` / `bit 1 (0x02)`, `0xD523`) | R4 | Any | No / Yes | **`21`** | **`21,000`** |
| Calamity `<= 20` (`mask 2` / `bit 1 (0x02)`, `0xD523`) | R5 | Any | No / Yes | **`18`** | **`16,500`** *(excludes all `6` deep + `0xEDDE` + `0x29AF`)* |
| Calamity `> 20` (`mask 4` / `bit 2 (0x04)`, `0xD523`) | R4 | Any | No / Yes | **`21`** | **`21,000`** |
| Calamity `> 20` (`mask 4` / `bit 2 (0x04)`, `0xD523`) | R5 | Any | No | **`24`** | **`22,500`** *(excludes `0xEDDE` + `0x29AF`)* |
| Calamity `> 20` (`mask 4` / `bit 2 (0x04)`, `0xD523`) | R5 | Any | Yes | **`23`** | **`21,500`** *(also excludes `0x4EEF`)* |

---

## 2. Progression caps and Penance (`难行石`) probability tables `[STATIC]`

### 2.1 Level, `+value`, shrine, direct drop, Penance floor, and familiarity caps

- **Stored level cap (`STORED_LEVEL_CAP`):** `200` (`0xC8`). `bit 21 (0x0020_0000)` on equipment preserves stored level on writes and forces `effective_level = 0`.
- **R5 value-level bonus (`RARITY5_VALUE_LEVEL_BONUS`, param `0x98FE`):** `+10` → maximum effective value level **`210`** during R5 seven-slot normalization (`Grade::value_level`). Tempering passes effective level without `+10`.
- **Familiarity caps (`FAMILIARITY_CAPS`, verified against `bonus_curve 0x6C67 * 100`):** applies to weapons (`item[386] ∈ {1, 2}`) and non-secondary R4/R5 armor (`item[386] == 3 && grade >= 4 && !secondary`); otherwise `0`.

| Grade (Rarity) | R0 | R1 | R2 | R3 | R4 | R5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Familiarity Cap | `30,000` | `55,000` | `75,000` | `90,000` | **`99,900`** | **`99,900`** |
| Roll Range (`rarity_roll +0x1C..+0x20`) | `0–30` | `30–50` | `50–80` | `60–100` | `80–100` | `90–100` |
| Stage Slot Count (`+0x4C`) | `3` | `3` | `3` | `4` | `5` | `6` |
| Promotion Trials (`+0x50`) | `0` | `0` | `0` | `1` | `1` | `1` |
| Star Threshold (`+0xD4`) | `0%` | `0%` | `0%` | `1%` | `3%` | `3%` |
| Hell Progress Gate (`+0x10`) | `0` | `0` | `0` | `1150` | `6500` | `9999` |
| Soul Base Price (`+0xC8`) | `5,000` | `10,000` | `15,000` | `15,000` | `15,000` | `15,000` |

| Journey (`ng`) | `+Value` Cap (`PLUS_CAPS`) | Shrine Increase Cap (`SHRINE_INCREASE_CAPS`) | `DIRECT_BASE` (`+10` if inc) | `PENANCE_FLOORS` (`+10` if inc) | Penance Target |
| :---: | ---: | ---: | ---: | ---: | :---: |
| `0` *(special)* | — | — | `160` (`170` inc) | `0` (`10` inc) | None |
| `1` | **`5`** | **`0`** | `150` (`160` inc) | `0` (`10` inc) | R5 |
| `2` | **`15`** | **`5`** | `160` (`170` inc) | `160` (`170` inc) | R4 |
| `3` | **`30`** | **`15`** | `170` (`180` inc) | `170` (`180` inc) | R4 |
| `4` | **`100`** | **`100`** | `190` (`200` inc) | `190` (`200` inc) | R5 |
| `5` | **`120`** | **`100`** | `200` (`210` inc) | `200` (`210` inc) | R5 |

### 2.2 Penance (`难行石`) exact evaluated tables (`optional_multiplier`)

- `0x69B9 = 20`: rarity gap penalty per `(3 - g)`
- `0x77CD = 10`: rarity bonus per penance level `n`
- `0xB6D0 = 20`: upgrade bonus per penance level `n`
- `0x6495 = 10`: upgrade penalty per existing `+plus`

#### Penance rarity promotion (`penance_rarity(g, ng, n)` → `0..100%`)

Formula: `x = 20 * (3 - g)`, `y = 10 * n`. For `ng = 2 && n > 2`: `100 - x`; for `ng ∈ {2, 4}`: `80 + y - x`; for `ng = 3`: `100 + y - x`; for `ng ∈ {1, 5}`: `100`. Clamped to `min(chance, 100)`. Returns `—` (`None`) for `g = 5`, or `g = 4 && ng ∈ {2, 3}`.

| `ng` | `g` | `+0` | `+1` | `+2` | `+3` | `+4` | `+5` | `+6` | `+7` | `+8` | `+9` |
| :---: | :---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `1` | `0..4` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `2` | `0` | `20%` | `30%` | `40%` | `40%` | `40%` | `40%` | `40%` | `40%` | `40%` | `40%` |
| `2` | `1` | `40%` | `50%` | `60%` | `60%` | `60%` | `60%` | `60%` | `60%` | `60%` | `60%` |
| `2` | `2` | `60%` | `70%` | `80%` | `80%` | `80%` | `80%` | `80%` | `80%` | `80%` | `80%` |
| `2` | `3` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `3` | `0` | `40%` | `50%` | `60%` | `70%` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` |
| `3` | `1` | `60%` | `70%` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `3` | `2` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `3` | `3` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `4` | `0` | `20%` | `30%` | `40%` | `50%` | `60%` | `70%` | `80%` | `90%` | `100%` | `100%` |
| `4` | `1` | `40%` | `50%` | `60%` | `70%` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` |
| `4` | `2` | `60%` | `70%` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `4` | `3` | `80%` | `90%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `4` | `4` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |
| `5` | `0..4` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` | `100%` |

#### Penance `+value` upgrade (`penance_upgrade(ng, n, plus)` → `10..200`)

Formula: `v = base + 20 * n - 10 * plus`, clamped to `[(n + 1) * 10, 200]`. Returns `—` (`None`) when `plus >= limit`.
- `ng = 3`: `limit = 30`, `base = 200`
- `ng = 4`: `limit = 100`, `base = 300`
- `ng ∈ {1, 2, 5}`: `limit = 15`, `base = 100`

*(Exact native integer outputs are listed; values `> 100` represent overflow past a single guaranteed step toward `+2` in native scaling.)*

| `ng` | `n` | `+0` | `+5` | `+10` | `+14` | `+15` | `+20` | `+29` | `+30` | `+40` | `+50` | `+99` |
| :---: | :---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `1/2/5` | `0` | `100` | `50` | `10` | `10` | — | — | — | — | — | — | — |
| `1/2/5` | `1` | `120` | `70` | `20` | `20` | — | — | — | — | — | — | — |
| `1/2/5` | `2` | `140` | `90` | `40` | `30` | — | — | — | — | — | — | — |
| `1/2/5` | `5` | `200` | `150` | `100` | `60` | — | — | — | — | — | — | — |
| `1/2/5` | `7` | `200` | `190` | `140` | `100` | — | — | — | — | — | — | — |
| `1/2/5` | `9` | `200` | `200` | `180` | `140` | — | — | — | — | — | — | — |
| `3` | `0` | `200` | `150` | `100` | `60` | `50` | `10` | `10` | — | — | — | — |
| `3` | `1` | `200` | `170` | `120` | `80` | `70` | `20` | `20` | — | — | — | — |
| `3` | `2` | `200` | `190` | `140` | `100` | `90` | `40` | `30` | — | — | — | — |
| `3` | `5` | `200` | `200` | `200` | `160` | `150` | `100` | `60` | — | — | — | — |
| `3` | `7` | `200` | `200` | `200` | `200` | `190` | `140` | `80` | — | — | — | — |
| `3` | `9` | `200` | `200` | `200` | `200` | `200` | `180` | `100` | — | — | — | — |
| `4` | `0` | `200` | `200` | `200` | `160` | `150` | `100` | `10` | `10` | `10` | `10` | `10` |
| `4` | `1` | `200` | `200` | `200` | `180` | `170` | `120` | `30` | `20` | `20` | `20` | `20` |
| `4` | `2` | `200` | `200` | `200` | `200` | `190` | `140` | `50` | `40` | `30` | `30` | `30` |
| `4` | `5` | `200` | `200` | `200` | `200` | `200` | `200` | `110` | `100` | `60` | `60` | `60` |
| `4` | `7` | `200` | `200` | `200` | `200` | `200` | `200` | `150` | `140` | `80` | `80` | `80` |
| `4` | `9` | `200` | `200` | `200` | `200` | `200` | `200` | `190` | `180` | `100` | `100` | `100` |

---

## 3. All 50 restricted accessory skills (`stone_table_130` ⋈ `effect_group` ⋈ `ord 1094`)

Source: `archive_03` ordinal `351` (`1,191 × 196` bytes, up from `1,101 × 192` in PC `2.x`; `r[185] == 2` and key in `effect_group[+20]`), joined with ordinal `1094` (`1,191 × 148`, text ID `+0x0C`), effect templates from ordinal `329`, and parent edges from skill trees `0x0113` (ord `418`, `61` nodes) and `0x23A1` (ord `1076`, `38` nodes). Grant flags at `+0x7C`: `0 = Open`, `1 = Eight`, `2 = Nine`, `3 = Both`.

All **`6` new DLC2 keys** (`0x2DE6`, `0x52FB`, `0x5B04`, `0x7D8D`, `0x7EE9`, `0x8CAE`, up from `44` restricted keys in PC `2.x`) sit exclusively in skill tree **`0x0113`** as roots and require **`Grant::Nine` (`2`)**.

| # | Key | DLC2? | zh-CN Name | en-US Name | Effect Templates | Grant (`+0x7C`) | `route / journal / rank` | Parents (`tree: key name`) |
| ---: | --- | :---: | --- | --- | --- | --- | --- | --- |
| `1` | `0x2DE6` | **NEW** | 召唤千千古 | Chijiko Summoning | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Nine` (`2`) | `4 / 0 / 1` | `0x0113`: *(root)* |
| `2` | `0x52FB` | **NEW** | 蜻蜓回身 | Returning Dragonfly | 的持有上限 / 计量槽增加量 | `Nine` (`2`) | `4 / 0 / 1` | `0x0113`: *(root)* |
| `3` | `0x5B04` | **NEW** | 炎祓阵 | Cleansing Fire Formation | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Nine` (`2`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `4` | `0x7D8D` | **NEW** | 龙卷阵 | Whirling Winds Formation | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Nine` (`2`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `5` | `0x7EE9` | **NEW** | 冰滑阵 | Frozen Land Formation | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Nine` (`2`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `6` | `0x8CAE` | **NEW** | 雷缚阵 | Binding Shock Formation | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Nine` (`2`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `7` | `0x0C56` | — | 散弹苦无 | Storm Kunai | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x5D92` 苦无; `0x23A1`: `0x5D92` 苦无 |
| `8` | `0x0E60` | — | 撒菱 | Caltrops | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xFF57` 霞; `0x23A1`: `0x346D` 手里剑 |
| `9` | `0x1A53` | — | 震地术 | Trembling Earth | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: `0xB84C` 雉子跳跃 |
| `10` | `0x1C80` | — | 冰蚀祸 | Glacial Calamity | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 39908 / 1` | `0x0113`: `0xF78B` 怪水, `0xAE65` 怪风; `0x23A1`: `0xF78B` 怪水, `0xAE65` 怪风 |
| `11` | `0x1F00` | — | 苍波 | Azure Wave | 的持有上限 / 计量槽增加量 | `Eight` (`1`) | `4 / 0 / 1` | `0x0113`: `0x005F` 踩踏 |
| `12` | `0x29E3` | — | 空蝉 | Cicada Shell | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xFF57` 霞; `0x23A1`: `0x805C` 闪电一足 |
| `13` | `0x2B3E` | — | 短筒火枪 | Quick Burst | 计量槽增加量 / 造成的伤害 | `Eight` (`1`) | `4 / 39908 / 1` | `0x0113`: *(root)* |
| `14` | `0x2C06` | — | 火药镖 | Fire Shuriken | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `15` | `0x2F53` | — | 雷电祸 | Thundering Calamity | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 39908 / 1` | `0x0113`: `0x70E0` 怪雷, `0x3222` 喷火; `0x23A1`: `0x70E0` 怪雷, `0x3222` 喷火 |
| `16` | `0x3222` | — | 喷火 | Flame Breath | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x6C2F` 怪火; `0x23A1`: `0x6C2F` 怪火 |
| `17` | `0x346D` | — | 手里剑 | Shuriken | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `18` | `0x3714` | — | 暴风祸 | Tempestuous Calamity | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 39908 / 1` | `0x0113`: `0xAE65` 怪风, `0x3222` 喷火; `0x23A1`: `0xAE65` 怪风, `0x3222` 喷火 |
| `19` | `0x40EE` | — | 埋火·水母 | Paralytic Groundfire | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `20` | `0x4632` | — | 埋火·地胆 | Toxic Groundfire | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 57740 / 1` | `0x0113`: `0xA098` 埋火; `0x23A1`: `0xA098` 埋火 |
| `21` | `0x4A65` | — | 棘猫变身 | Pufferpuss Form | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `22` | `0x5CA4` | — | 埋火·秽土 | Noxious Groundfire | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 57740 / 1` | `0x0113`: `0xA098` 埋火; `0x23A1`: `0xA098` 埋火 |
| `23` | `0x5D92` | — | 苦无 | Kunai | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x346D` 手里剑; `0x23A1`: `0x346D` 手里剑 |
| `24` | `0x63D2` | — | 菱钉弹 | Caltrop Ball | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `25` | `0x6C05` | — | 猛炎祸 | Infernal Calamity | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 39908 / 1` | `0x0113`: `0x3222` 喷火; `0x23A1`: `0x3222` 喷火 |
| `26` | `0x6C2F` | — | 怪火 | Uncanny Flame | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `27` | `0x70E0` | — | 怪雷 | Uncanny Bolt | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x6C2F` 怪火; `0x23A1`: `0x6C2F` 怪火 |
| `28` | `0x714C` | — | 大焙烙弹 | Enhanced Shrapnel Bomb | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `29` | `0x805C` | — | 闪电一足 | Lightning Step | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `30` | `0x86D2` | — | 影舞 | Shadow Dance | 的持有上限 / 计量槽增加量 / 造成的伤害 | `Eight` (`1`) | `4 / 0 / 1` | `0x0113`: `0xEAFE` 土遁 |
| `31` | `0x87A9` | — | 缝影 | Shadowstitch | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `32` | `0x99D8` | — | 土墙 | Earthen Wall | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `4 / 57740 / 1` | `0x0113`: `0x1A53` 震地术; `0x23A1`: `0x1A53` 震地术 |
| `33` | `0x9B3B` | — | 巨猫变身 | Great Scampuss Form | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `34` | `0xA098` | — | 埋火 | Groundfire | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xFF57` 霞; `0x23A1`: `0xFA50` 火药弹 |
| `35` | `0xAE65` | — | 怪风 | Uncanny Breeze | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x6C2F` 怪火; `0x23A1`: `0x6C2F` 怪火 |
| `36` | `0xB236` | — | 麻痹手里剑 | Paralysis Shuriken | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xD48F` 风车手里剑; `0x23A1`: `0xDDD0` 毒手里剑 |
| `37` | `0xB84C` | — | 雉子跳跃 | Pheasant Leap | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: `0x805C` 闪电一足 |
| `38` | `0xB9BB` | — | 焙烙弹 | Shrapnel Bomb | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xFA50` 火药弹; `0x23A1`: `0xFA50` 火药弹 |
| `39` | `0xBE2E` | — | 罗汉币 | Rakansen Coin | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `40` | `0xC580` | — | 破魔裂风刃 | Exorcist Blades | 计量槽增加量 / 造成的伤害 | `Eight` (`1`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `41` | `0xD48F` | — | 风车手里剑 | Pinwheel Shuriken | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 55129 / 1` | `0x0113`: `0x346D` 手里剑; `0x23A1`: `0x346D` 手里剑, `0x5D92` 苦无 |
| `42` | `0xDDD0` | — | 毒手里剑 | Poison Shuriken | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0xD48F` 风车手里剑; `0x23A1`: `0xD48F` 风车手里剑 |
| `43` | `0xE469` | — | 影分身 | Shadowself | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `44` | `0xE7E2` | — | 火炎龙 | Flame Dragon | 计量槽增加量 / 造成的伤害 | `Eight` (`1`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `45` | `0xE816` | — | 毒雾 | Poison Mist | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `46` | `0xEAFE` | — | 土遁 | Burrow | 的持有上限 / 计量槽增加量 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `47` | `0xF6C0` | — | 盲目弹 | Blinding Shell | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `0 / 0 / 1` | `0x0113`: *(root)*; `0x23A1`: *(root)* |
| `48` | `0xF6F8` | — | 暗极重波弹 | Umbral Bullet | 计量槽增加量 / 造成的伤害 | `Eight` (`1`) | `0 / 0 / 1` | `0x0113`: *(root)* |
| `49` | `0xF78B` | — | 怪水 | Uncanny Bubble | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x6C2F` 怪火; `0x23A1`: `0x6C2F` 怪火 |
| `50` | `0xFA50` | — | 火药弹 | Gunpowder Bomb | 计量槽增加量 / 造成的伤害 | `Open` (`0`) | `4 / 0 / 1` | `0x0113`: `0x346D` 手里剑; `0x23A1`: *(root)* |

---

## 4. Held consumable carry caps (`+0x100`) and storage wide-count rules

In `archive_03` ordinal `282` (`item`, `3,785 × 416` bytes), the little-endian `u32` at **`+0x100`** defines the **held carry cap**. Enforced in `crates/nioh3-save/src/character.rs::item_quantity_limit`:

- **`width_limit`:** `u32::MAX` (`4,294,967,295`) if record `+0x18` has **`ITEM_WIDE_COUNT_FLAG` (`bit 21 (0x0020_0000)`)**, otherwise `u16::MAX` (`65,535`).
- **`ItemQuantityBounds::Held`:** `carry_cap.unwrap_or(0).min(width_limit)` (reports `0` to disable edits when unresolved).
- **`ItemQuantityBounds::Storage`:** uses **`width_limit` only** (not capped by `+0x100`).
- Records with `ITEM_SINGLE_FLAG` (`bit 23 (0x0080_0000)`) or `ITEM_OWNED_FLAG` (`bit 7 (0x0000_0080)` without `bit 21 (0x0020_0000)`) return no editable stack count (`None`).

### 4.1 Verified consumable and material caps

| Item ID (Dec / Hex) | Mode / Cat | zh-CN | en-US | Held Carry Cap (`+0x100`) |
| --- | :---: | --- | --- | ---: |
| `1434` (`0x059A`) | `4 / 27` | 鬼灯果 | Lantern Plant Fruit | **`5`** |
| `1511` (`0x05E7`) | `4 / 27` | 仙药 | Elixir | `8` |
| `63105` (`0xF681`) | `4 / 27` | 神曲 | Herbal Remedy | `10` |
| `37248` (`0x9180`) | `4 / 27` | 一朵彼岸花 | Red Spider Lily | `3` |
| `14378` (`0x382A`) | `4 / 27` | 御神水 | Sacred Water | `6` |
| `32418` (`0x7EA2`) | `4 / 27` | 净化过的笔 | Sacred Brush | `5` |
| `49143` (`0xBFF7`) | `4 / 27` | 忍者工具箱 | Shinobi Box | `5` |
| `38154` (`0x950A`) | `4 / 29` | 召唤土铃 | Clay Bell of Beckoning | `9` |
| `16218` (`0x3F5A`) | `4 / 29` | 招灵蜡烛 | Summoner's Candle | `10` |
| `32780` (`0x800C`) | `4 / 29` | 六道轮回之书 | Book of Reincarnation | `10` |
| `25876` (`0x6514`) | `4 / 27` | 解毒药 | Antidote | `20` |
| `52290` (`0xCC42`) | `4 / 28` | 刚力丹 | Power Pill | `20` |
| `23121` (`0x5A51`) | `4 / 28` | 烟雾弹 | Smoke Ball | `20` |
| `35393` (`0x8A41`) | `4 / 28` | 盐 | Salt | `10` |
| `29359` (`0x72AF`) | `4 / 29` | 灵石 | Spirit Stone | `99` |
| `40669` (`0x9EDD`) | `4 / 29` | 磨刀石 | Whetstone | `99` |
| `51708` (`0xC9FC`) | `5 / 26` | 良木灵石炭 | Quality Umbracite | `9,999` |
| `9743` (`0x260F`) | `5 / 26` | 名木灵石炭 | Fabled Umbracite | `9,999` |

### 4.2 All `11` smithing materials and Soul Ores (`99,999,999` carry cap)

| Item ID (Dec / Hex) | Mode / Cat | zh-CN | en-US | Held Carry Cap |
| --- | :---: | --- | --- | ---: |
| `44701` (`0xAE9D`) | `5 / 26` | 玉钢 | Tamahagane | **`99,999,999`** |
| `5982` (`0x175E`) | `5 / 26` | 木材 | Wood | **`99,999,999`** |
| `16113` (`0x3EF1`) | `5 / 26` | 铁铸块 | Ingot | **`99,999,999`** |
| `45963` (`0xB38B`) | `5 / 26` | 漆 | Lacquer | **`99,999,999`** |
| `44715` (`0xAEAB`) | `5 / 26` | 皮绳 | Leather Cord | **`99,999,999`** |
| `39143` (`0x98E7`) | `5 / 26` | 皮甲片 | Leather Platelet | **`99,999,999`** |
| `52758` (`0xCE16`) | `5 / 26` | 铁甲片 | Iron Platelet | **`99,999,999`** |
| `34616` (`0x8738`) | `5 / 26` | 黄魂矿 | Yellow Soul Ore | **`99,999,999`** |
| `40887` (`0x9FB7`) | `5 / 26` | 翠魂矿 | Viridian Soul Ore | **`99,999,999`** |
| `11158` (`0x2B96`) | `5 / 26` | 碧魂矿 | Azure Soul Ore | **`99,999,999`** |
| `41777` (`0xA331`) | `5 / 26` | 紫魂矿 | Amethyst Soul Ore | **`99,999,999`** |

---

## 5. Scroll weight columns `59..62` and star weights (`战界绘卷`)

Selected by `Resources::weight_slot(item_id, mode, reveal)` from `selector_headers` (`archive_03` ordinal `353`, `7 × 20` bytes):
- Modes with `row[17]` `bit 0 (0x01)` clear (`76, 72, 142, 98`): non-reveal uses **`59`**, reveal uses **`60`**.
- Modes with `row[17]` `bit 0 (0x01)` set (`87, 111, 125`): non-reveal uses **`61`**, reveal uses **`62`**.
- Across all **`110`** nonzero scroll candidate effects (`flags & 0x40` / `bit 6 (0x40)`, `9` special `flags & 0x0400` / `bit 10 (0x0400)`, `20` star `row[32]` `bit 3 (0x08)`), all `4` columns share the exact same `110` effects. **Only the `20` star effects** differ across `59 / 60 / 61 / 62`, every one using **`[60, 120, 80, 180]`**:

| Effect ID (Pair A / Pair B) | zh-CN | en-US | Col `59` | Col `60` | Col `61` | Col `62` |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| `0xDAC2` / `0x821B` | 体之深奥 | Ultimate Constitution | `60` | `120` | `80` | `180` |
| `0xB613` / `0xA146` | 心之深奥 | Ultimate Heart | `60` | `120` | `80` | `180` |
| `0x23E8` / `0x5CE4` | 刚之深奥 | Ultimate Stamina | `60` | `120` | `80` | `180` |
| `0xDFF0` / `0xAB98` | 武之深奥 | Ultimate Strength | `60` | `120` | `80` | `180` |
| `0xAE5A` / `0x3097` | 技之深奥 | Ultimate Skill | `60` | `120` | `80` | `180` |
| `0x6AAF` / `0x6DEA` | 智之深奥 | Ultimate Intellect | `60` | `120` | `80` | `180` |
| `0x2B06` / `0xCCD4` | 咒之深奥 | Ultimate Magic | `60` | `120` | `80` | `180` |
| `0x512D` / `0xCA6E` | 精髓并存（武士） | Dual Mastery (Samurai) | `60` | `120` | `80` | `180` |
| `0xEA74` / `0xCC9F` | 精髓并存（忍者） | Dual Mastery (Ninja) | `60` | `120` | `80` | `180` |
| `0xF9BE` / `0xCB25` | 精髓并存（共通） | Dual Mastery (Common) | `60` | `120` | `80` | `180` |

*(For Revision 1 vs Revision 2 scroll rules, Calamity masks, and `0xBB7A1` `战界修罗` / Deathblade Demon — noting that passing `bit 28 (0x1000_0000)` does NOT admit it into standard rosters due to `ng_mask = 0x00` — see [scroll-painting-and-rarity.md](scroll-painting-and-rarity.md#43-revision-1-original-vs-revision-2-expanded-summary-and-0xbb7a1).)*

---

## 6. PC `3.0.1.0` vs `3.0.2.0` parameter-table parity

| Check | Result | Digest (SHA-256) |
| --- | :---: | --- |
| All mapped `archive_03` ordinals | **`1,533 / 1,534` (`99.93%`) byte-identical** | Only `ord 508` (`113 × 12`, `1,364` bytes) differs in `6` rows (`53, 54, 55, 106, 107, 108` vs `pc202 ord 423`) |
| Pinned `archive_03` tables (`Table::read` in `resources.rs`) | **`48 / 48` match** | Subset of the `1,533` matching ordinals |
| Pinned `optional_multiplier` shards (`read_options_checked`) | **`9 / 9` match** | Subset of the `1,533` matching ordinals |
| Joined `optional_multiplier` (`3,120 × 32`) | **Identical** | `47bc6f8103e9b9dd372602a1de1f916e45a2d73cc942242c745b37c6c5a79338` |
| Sorted `bonus_curve` (`682 × 84`) | **Identical** | `57fefb955ee54b34ed073c1ce1bbb5b6fefff08a2b386180b80a51771183a917` |
| Installed `3.0.2.0` `archive_03` composite digest | Reference | `b9d673c9fe3539c3e8ec70bd9e6cdf26e50aa32cf6f0cfbae9df9938653223d6` |
| Installed `3.0.2.0` `archive_17` composite digest | Reference | `f631c913605d3e986fff9b472ac319979bf37f378be3640936c47496ab6cb400` |

Key individual `3.0.2.0` table digests matching `3.0.1.0` (prefix): `item` (`282`, `b2ec71979b9df3bc…`), `effect` (`901`, `cabf8044667c82ac…`), `effect_group` (`329`, `fd453582ac937d6d…`), `category` (`307`, `d241b12ad80d134e…`), `category_count_multiplier` (`1355`, `b2e7fd2aceae4b49…`), `rarity_roll` (`66`, `30ba98fea0346f11…`), `bonus_curve` (`1333`, `daaabef646a30354…`), `rarity_weights` (`939`, `8c3013ed1e004dee…`).

Under the same offline implementation, pinned generation rules, drop weights, Grace pools, Penance formulas, restricted accessory skills, carry caps, and scroll parameter tables yield matching inputs and outputs between PC `3.0.1.0` and PC `3.0.2.0`. Because on-disk `3.0.2.0` `.text` is SteamStub-encrypted, table hashes alone do not establish unchanged executable formulas on `3.0.2.0`.

---

## 7. Evidence boundaries

- **`[STATIC]` Verified:** Static extraction from installed PC `3.0.2.0` `archive_03` / `archive_17` and `1,533 / 1,534` SHA-256 confirmation against PC `3.0.1.0` (incl. all `48 / 48` `resources.rs` tables and `9 / 9` option shards), cross-checked with `crates/nioh3-pc30001/` and `crates/nioh3-save/src/character.rs`.
- **`[OPEN]` Open / unverified:** Live in-game acceptance of Calamity `> 20` Grace drops, `0xBB7A1` (`战界修罗` / Deathblade Demon) special-roster bypass (`ng_mask = 0x00` in static row `520`; passing the `bit 28 (0x1000_0000)` seed gate alone does not admit it into standard rosters), the consumer of `ord 508`, and online/server-side restrictions remain outside this static archive analysis.
