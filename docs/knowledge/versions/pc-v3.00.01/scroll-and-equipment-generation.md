# PC v3.00.01 scroll and equipment generation

Scoped to **PC v3.00.01** (`FILEVERSION 3.0.1.0`, Steam build `27377563`). Between PC `3.0.1.0` and PC `3.0.2.0` (`FILEVERSION 3.0.2.0`, Steam build `27435997`), `1,533 / 1,534` (`99.93%`) mapped `archive_03` tables (including all `48 / 48` pinned `resources.rs` generation tables and all `9 / 9` `optional_multiplier` shards) are SHA-256 byte-identical; only `ord 508` differs (`6` rows). On-disk `3.0.2.0` `.text` is SteamStub-encrypted, so executable instruction disassembly below is verified on `3.0.1.0` with byte-identical data tables on `3.0.2.0`. Implementation anchors are in `crates/nioh3-pc30001/src/`, `crates/nioh3-worker/src/pc30001/`, `crates/nioh3-protected/src/item_kinds.rs`, `crates/nioh3-save/src/character.rs`, and `research/native_pc3_search_abi.h`.

## 1. Revision 1 vs Revision 2 scroll rules

`assembly_revision(rev)` treats stored revision `0` as Revision `2` (`Revision::Expanded`) and preserves explicit `1` (`Revision::Original`) or `2`. The record's generation revision and difficulty are separate inputs (`crates/nioh3-pc30001/src/math.rs`).

| Resource / rule | Revision 1 (`Original`) | Revision 2 (`Expanded`) |
| --- | --- | --- |
| Rules table (`archive_03`, stride `28`) | Ordinal `1330`, `301` rows | Ordinal `220`, `367` rows |
| Terrain table (`archive_03`, stride `12`) | Ordinal `652`, `20` rows | Ordinal `1180`, `24` rows |
| Modes table (`archive_03`, stride `32`) | Ordinal `942`, `7` rows | Ordinal `888`, `7` rows |
| Enemy roster (`archive_03`, stride `24`) | Ordinal `879`, `487` rows | Ordinal `1383`, `550` rows |
| Challenge-attempt threshold keys (min / max) | `0x21B9` / `0x6B48` | `0x5893` / `0x8B2A` |
| Mode lottery threshold key | `0x3AA3` | `0x3BC3` |
| Empty-selector flag keys | `0x7B8F`, `0x6313`, `0xD1EE` | `0x005A`, `0x383E`, `0x0E39` |
| Wraith threshold key | `0xAE65` | `0x8442` |
| Rule lottery ticket | `index(total)` (single float32-scaled draw) | `((high_word() << 16) \| high_word()) % total` |
| Zero residual budget behavior | Stops immediately when `remaining == 0.0` | Continues looping |

Both revisions share the conflict table at `archive_03` ordinal `692` (`36` rows, stride `24`), where active conflict groups are gated by `flags & (1 << revision_index)`.

## 2. Playthrough mapping and Calamity (`0xD523`, `战界绘卷`) masks

Playthrough mapping (`scroll_engine::playthrough`): `0x1E82 → 1`, `0x516D → 2`, `0xE604 → 3`, `0xDD82 | 0xD523 → 4`. In search plans, UI NG5 Calamity scrolls map to native difficulty column `4`, not `5`.

| Mode | Trigger / condition | `mode_mask` | Assembly seed flags | Context bytes `+0x3D, +0x3E, +0x3F` |
| --- | --- | ---: | --- | --- |
| Ordinary scroll | `bit 26 (0x0400_0000)` clear or non-Calamity | `1` (`bit 0 (0x01)`) | `0x0000_0000` | `1, 0, 0` |
| Calamity NG5 normal | `0xD523` / `depth <= 20` | `2` (`bit 1 (0x02)`) | `0x1000_0000` (`bit 28 (0x1000_0000)`) | `0, 0, 1` |
| Calamity NG5 deep (extra) | `0xD523` / `depth > 20` | `4` (`bit 2 (0x04)`) | `0x3000_0000` (`bit 28 (0x1000_0000) \| bit 29 (0x2000_0000)`) | `0, 1, 0` |

Key distinctions verified in `scroll_engine.rs` and `equipment_rules.rs`:

- `seed_mask(seed)` checks `bit 28 (0x1000_0000)` then `bit 29 (0x2000_0000)`, returning `1`, `2`, or `4`. `grace_mask(id, seed)` forces `bit 28 (0x1000_0000)` (`seed | (1 << 28)`) for `0xD523`, so Calamity always resolves to mask `2` or `4`.
- Grace mode-gate leaf `0xA18994` rejects `effect +0x1C` `bit 2 (0x0004)` for kind `1` (Ninja), `bit 3 (0x0008)` for kind `0` (Samurai), and `bit 11 (0x0800)` when `hell` is true, then tests `(mode_word & mask & 7) != 0`. `item_grace_kind` maps `school & 0x1800` as `0x0800 → 0`, `0x1000 → 1`, else `u32::MAX` (admitting both schools).
- Calamity marks the second **random request** (`req[1]`) as `special`.
- Special enemy key `0xBB7A1` (`战界修罗` / Deathblade Demon, Revision 2 `ord 1383` row `520`) passes the seed-bit gate only when assembled seed `bit 28 (0x1000_0000)` is set. **Passing the seed-bit gate does NOT admit `0xBB7A1` into standard scroll enemy pools:** static row `520` has `ng_mask = 0x00`, so the standard `(ng_mask >> (ng - 1)) & 1` roster filter rejects it; any separate special-roster path remains unverified (`[OPEN]`).
- Weight slot columns `59..=62`: default non-reveal uses item `+0x15C` (`59`), reveal uses `60`; when mode row `+0x11` `bit 0 (0x01)` is set, columns substitute `61 + u16::from(reveal)`.

## 3. R4 finalizer and stage-one pairing

Stage-one generation and finalized previews are kept strictly separate (`crates/nioh3-pc30001/src/scroll_engine.rs`, `crates/nioh3-worker/src/pc30001/generation.rs`).

- `completion_candidates` (`0x24FF4CC`) admits occupied slots (`word != 0`) that are unlocked (`s[13] & 0x40 == 0`, `bit 6 (0x40)` clear) and lack effect flags `bit 2 (0x04)` or `bit 1 (0x02)` (`s[14] & 0x06 == 0`).
- `prior_ids` excludes empty slots, raw placeholder ID `1`, and `u32::MAX`.
- `r4_fill`: when occupied count `< 6` and a slot has raw ID `1` (`未完成的杰作` / Unfinished Masterpiece), the finalizer temporarily promotes grade `4 → 5`, runs replacement into slot `target = n` (non-reveal column), and restores grade `5 → 4`.
- Calamity Path slots use slot `+0x14` bit 0. Native generation marks the second `0xD523` request at `0x202B3F` and copies the effect area with both tail words. Reroll preserves this bit at `0x24FF88A`–`0x24FF896` and compares it with candidate flags bit 10 at `0x24FFA8F`–`0x24FFA9B` independently of the stage star filter. Studio sets the bit during generation and reads it from existing slots during prediction. Predicted replacement records retain both tail words. Fused R4 Calamity search requires a device that advertises Path reveal support.
- Reroll seeding (`0x24FF7B7` in PC `2.x`; `0x24FF688` in PC `3.0.1.0`): `low32(d + c + rarity * c * (d >> 16) + 7 * (slot << 16) + sum(raw_id * min(roll, 100)))`, discarding `(slot + c) & 31` draws before conditional category allocation.

## 4. Star affix and Grace metadata bits

- In generated effect metadata (`generation.rs`), the star flag is derived from `(effect_row[32] >> 1) & 4` and stored at `bit 18 (0x0004_0000)` of the `u32` metadata word; Grace sets flag `2` at `bit 17 (0x0002_0000)`; the R3 empty placeholder (effect ID `1`) sets `0x84` in byte `+0x0E`.
- `alternatives` skips entries where `metadata & 0x0002_4000 != 0 || effect_id == 1`. During first-clear finalization, it stops and returns on the first completion candidate where `candidate.metadata & 0x0004_0000 != 0`.
- Raw star evaluation (`search.rs::raw_star`) explicitly excludes ID `1` and `0xFFFF_FFFF`, excludes Grace `bit 17 (0x0002_0000)`, and tests `effect_row[32] & 0x08 != 0` (`bit 3 (0x08)`).

## 5. Equipment rules and held consumable carry cap

- **Value / level rules:** Stored level cap is `200` (`0xC8`); grade `5` adds `+10` to value level (`210` max) for normalization (`equipment_rules.rs`). Plus caps for journeys `1..=5` are `[5, 15, 30, 100, 120]`; shrine increase caps are `[0, 5, 15, 100, 100]`; familiarity caps are `[30000, 55000, 75000, 90000, 99900, 99900]`.
- **Restricted skills (`stone_table_130`):** `archive_03` ordinal `351` (`1,191 × 196` bytes, up from `1,101 × 192`). Joining with `effect_group` recovers `50` restricted keys (up from `44`). The six new keys (`0x2DE6`, `0x52FB`, `0x5B04`, `0x7D8D`, `0x7EE9`, `0x8CAE`) occur in skill tree `0x0113` (ordinal `418`). Full table: [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#3-all-50-restricted-accessory-skills-stone_table_130--effect_group--ord-1094).
- **Held consumable carry cap (`+0x100`):** In both the shipped PC `2.x` item table and installed PC `3.x` `archive_03` member `282`, the little-endian `u32` at item template row `+0x100` stores the held carry cap (`crates/nioh3-protected/src/item_kinds.rs`).
  - `nioh3-save/src/character.rs::item_quantity_limit` enforces `carry_cap.unwrap_or(0).min(width_limit)` for `ItemQuantityBounds::Held` (reporting `0` to disable edits when unresolved).
  - `ItemQuantityBounds::Storage` uses only `width_limit` (`u32::MAX` when record `+0x18` has `ITEM_WIDE_COUNT_FLAG` `bit 21 (0x0020_0000)`, otherwise `u16::MAX`).
  - Verified template caps in `item_kinds.rs` tests: Hozuki (`1434`, `鬼灯果`) = `5`; seven smithing materials (`5982`, `16113`, `39143`, `44701`, `44715`, `45963`, `52758`) = `99,999,999`. Full list (incl. four Soul Ores): [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md#4-held-consumable-carry-caps-0x100-and-storage-wide-count-rules).

## 6. PC3 ABI v3 GPU-fused search

`research/native_pc3_search_abi.h` defines a PC3-specific ABI (`PC3_SEED_SEARCH_ABI = 3`) alongside the untouched legacy PC `2.x` CUDA ABI 2 and DirectCompute ABI 1 exports.

- **Exports:** CUDA exposes `pc3_seed_search_abi_version`, `pc3_seed_search_probe`, `pc3_seed_search_collect`, and `pc3_seed_search_filter`; DirectCompute exposes the corresponding `*_d3d11` symbols.
- **Plan layout:** One little-endian `uint32_t` buffer (`PC3_MAX_PLAN_WORDS = 4,194,304`, `PC3_SECTION_COUNT = 21`) holding config, pivot families, promotion ranges, optional 65,536-entry Grace map, optional Primary lookup tables, effects, categories, dense 46×46 roll tables, modes, terrain, enemies (`PC3_MAX_ENEMY_ROWS = 4,096`), enemy traits, rules (`PC3_MAX_RULE_ROWS = 1,024`), blocked keys, positions, criterion groups, alternatives, and optional R5/reveal weight overlays.
- **Windowing & safety:** Windows and filter batches cap at `PC3_MAX_WINDOW_TRIALS = 1,048,576` (D3D11 dispatches chunk at `65,536`). Overflow (`Pc3Overflow`) discards the partial buffer so the caller splits/replays; evaluation faults (`Pc3EvaluationFault`) record the earliest `flat + 1` rather than silently rejecting. Returned hits are always replayed and verified on CPU in Rust before publication.
- **Coverage:** Supports Revision 1 (`487` enemy rows) and Revision 2 (`550` enemy rows), Calamity masks `2` (`bit 1 (0x02)`) and `4` (`bit 2 (0x04)`), R3/R4 finalized preview/R5, star filter flag `PC3_QUERY_FLAG_REQUIRE_STAR_EFFECT`, and Solo occurrence groups.

## 7. Ethereal (`rarity 5`, `神宝`) vs Hell weapons and Enhanced Martial Arts (`record +0x12`, `强化武技`)

> Full 4-layer specifications, per-family tables, and combat math live in [ethereal-weapons-and-gear-rules.md](ethereal-weapons-and-gear-rules.md) (§2.1–§2.4) and [combat-damage-mechanics.md](combat-damage-mechanics.md) (§2–§3).

- **Table parity (`3.0.1.0` vs `3.0.2.0`):** All `11` core `archive_03` equipment tables (`item` `282`, `effect` `901`, `effect_group` `329`, `category` `307`, `category_count_multiplier` `1355`, `level_curve` `918`, `rarity_roll` `66`, `bonus_curve` `1333`, `hell_skills` `827`, `stone_table_130` `351`, `rarity_weights` `939`) plus combat option shard `616` and curve table `228` are SHA-256 byte-identical between PC `3.0.1.0` and `3.0.2.0` (part of the `1,533 / 1,534` matching ordinals). Executable disassembly below is verified on `3.0.1.0`.
- **Green-tier affix (`effect +0x24 == 4`) caps:** Across the `514` valid weapon random-pool effects, green-tier rows comprise exactly `14` Hell-pool (`+0x1C & 0x0010` / `bit 4 (0x0010)`, `star = false`) + `250` Star-pool (`+0x20 & 0x08` / `bit 3 (0x08)`, `+0x1C & 0x0200` / `bit 9 (0x0200)`) + `0` non-star non-Hell rows. In `rarity_roll` (`archive_03` ordinal `66`), both R4 and R5 set `promotion_trials (+0x50) = 1` (`3.0%` threshold at `+0xD4`).
  - **Ordinary Ethereal weapons (`R5, !hell`):** Roll at most **1 Star-green** affix (never roll `hell_pool`).
  - **Hell Ethereal weapons (`R5, hell`):** Draw `1` non-star Hell-green affix from the `14`-row `hell_pool` plus at most `1` Star-green affix (double green, never double Star-green).
- **Enhanced Martial Arts (`record +0x12`, `强化武技`) `[STATIC]`:** DLC2 adds a `u16` skill ID at equipment `record +0x12` for non-Hell R5 melee weapons (`item +0x182 == 1`, `hell_skill == 0`, `record +0x18` `bit 20 (0x0010_0000)` clear, `rarity >= 5`), populated exclusively via `0x2504408` in record construction (`0x34762C` at `0x34778C..0x3477A7`) and Defilement/Crucible purification R4→R5 promotion (`0x1EE2D8C` at `0x1EE2FD0..0x1EE2FF7`). Hell weapons keep `record +0x12 = 0` and store their Crucible Art (`地狱武技`) at `record +0x10`.
- **Static `map_0x38` parent-child filter (`0x1D8017C` / `0x1DBD9C4`) `[STATIC]`:** Full PC `3.0.1.0` reversal proves `*(manager + 0x130 + 0x38)` (`map_0x38`) read by `0x1DBD9C4` is **100% static** — a first-wins `std::map<u16, u16>` (`child_id -> parent_id`) built by `0x1D8017C` from `ord 351` (`stone_table_130`) columns `+0x70`, `+0x74`, `+0x78` (`109` raw insertions minus `49` collisions = **`60` unique keys**).
  - Across `ord 351`, `407` rows carry `bit 20 (0x0010_0000) | bit 21 (0x0020_0000)` (`0x0030_0000`): **`406`** in melee families `0..15` plus **`1`** unreachable row outside melee (`idx = 23`, `0xEC73` `空手夺白刃` / Composure).
  - `map_0x38` excludes **`53`** melee child/transformed variants (the other `7` map keys lack `0x0030_0000`), leaving **`353` legal skills** across all `16` melee families (`596` melee items).
  - **`0x2504408` does NOT test `bit 15 (0x0000_8000)` (`ord 827 hell_skills`)**: both `0x0606` (`旭光` / Morning Light, `idx = 1`, `+0x1C = 0x0010_8404`) and `0x6EB6` (`地杀` / Arise, `idx = 9`, `+0x1C = 0x0010_8004`) are natively admitted into the `353`-skill picker pool. Neither `ord 827` membership nor the current editor synthesis default rules them out of native generation.
- **Recovered combat multipliers (`fn_068476C` / `fn_092E630`) `[STATIC]`:** Contrary to official tutorial text `0x0412E356`, Enhanced Martial Arts (`record +0x12`, flag `+0x29C`) have **zero familiarity scaling** (`0..99,900` identical) and split by `ord 351 +0x1C` bit:
  - **`bit 20 (0x0010_0000)` (`269` legal = `267` effective + `2` dead rolls `0x0606`/`0x6EB6`):** fixed **`1.50x` (`+50%`, `ord 616` key `0xB6EC`)** to `[rbp+0x20] → [r14+0x224]` (**Physical HP Damage**, cap `999,999`) AND `[rbp+0x48] → [r14+0x228]` (**Elemental HP Damage**, cap `999,999`).
  - **`bit 21 (0x0020_0000)` (`84` legal melee skills):** fixed **`1.20x` (`+20%`, `ord 616` key `0x2D09`)** to `[rbp+0x98] → [r14+0x220]` (**Primary Ki Damage**, jointly clamped to `9,999` with `[r14+0x22c]`, feeding `[r14+0x250]` **Yokai Max Ki Damage**) and **`+0%` HP damage**.
  - **Hell Martial Arts (`bit 15 (0x0000_8000)`, flag `+0x29B`):** discrete familiarity step curve **`ord 1333` key `0x4058`** (`1.50x → 2.10x` on R5) to `[rbp+0x20] → [r14+0x224]` (**Physical HP Damage** only; does not touch Elemental HP or Ki). Because `0x068E059` checks `+0x29B` first and jumps past `+0x29C` unconditionally, rolling `0x0606` or `0x6EB6` on `record +0x12` is a **dead roll (`+0.0%` extra)**.
- **Editor synthesis behavior vs native rule:** Existing records preserve `record +0x12` when edited; newly synthesized ordinary R5 melee records currently emit `record +0x12 = 0` until the static `map_0x38` picker is integrated into synthesis. Do not confuse this editor default with native legality.
- **Open boundaries (`[OPEN]`):** Live PC `3.0.2.0` gameplay verification (on-disk `.text` is encrypted) for `0x068E059` branch order, `0x068E61A` Yokai Max Ki behavior, and online/server validation of `0x0606`/`0x6EB6` on `record +0x12` remains open.
