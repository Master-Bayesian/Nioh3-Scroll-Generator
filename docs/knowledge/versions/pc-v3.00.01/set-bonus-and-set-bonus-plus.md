# Nioh 3 — Set Bonus vs. Set Bonus+ (`套装与套装+`) Reverse-Engineering Reference (PC `3.0.1.0` / `3.0.2.0`)

> **PC 3.01.01 follow-up, 2026-12-27.** See the [accessory and fixed-membership check](../pc-v3.01.01/equipment-group-and-set-pipeline.md#membership-correction) before reusing the class totals below. The 336 mode-3 declarations on the later build include 327 armor pieces and nine accessories. A declared marker alone does not prove a counted member. The historical analysis remains below.

> **Document Class:** RAG-ready static reverse-engineering specification for Nioh 3 Studio `v0.8.20` (paired with structured data [set-bonus-plus.json](set-bonus-plus.json)).
> **Hygiene:** Contains zero local filesystem paths, Steam IDs, or private save data. All references use game-relative archive ordinals, RVAs, struct offsets, and hex IDs.
>
> **Version Boundaries & Confidence Labels:**
> - **`proven_static`**: Directly verified from unencrypted PC `3.0.1.0` `.text`/`.rdata`/`.pdata` machine instructions (`.text` SHA-256 `D411802DCE3CB16AAE3F8BAD61D4640FA342192620BD3037AD5FC42DFB80617D`) and/or SHA-256-verified `archive_03` / `archive_17` payloads (and baseline PC `2.0.2.0` `ord 227` bytes).
> - **`inferred_302`**: PC `3.0.2.0` `archive_03` tables are byte-identical to PC `3.0.1.0` for all Set Bonus tables (below), so runtime behavior in PC `3.0.2.0` is inferred to match PC `3.0.1.0` `.text`. PC `3.0.2.0`'s encrypted `.text` was not directly disassembled.
> - **`unverified_live`**: Requires live-game observation in PC `3.0.2.0` (e.g., UI text/icon rendering, in-game mixed-piece display, or live save/drop verification).

---

## 1. Executive Summary (TL;DR for Automated Readers)

1. **Set Bonus+ is NOT a separate set ID.** It is a **per-piece boolean flag on the equipment instance (`record +0x18`, bit 19, mask `0x00080000`)** combined with a **`flags & 1` reward tier inside the same `ord 273` (`set_bonus`) row** `[proven_static]`.
2. **Only fixed Set Bonuses (`ord 273 +0x10 != 0`) have Set Bonus+ tiers.** Across all `106` rows in PC `3.0.x` `ord 273`:
   - **`67` active fixed sets** — **ALL `67`** have exactly **`1`** Set Bonus+ tier (`flags & 1`).
   - **`1` dummy fixed set** (`0xCE0C`, `flag_0x0c = 0`, no Set+ tier).
   - **`36` active Graces** (`+0x10 == 0`, `flag_0x0c = 1`) — **`0`** have Set+ tiers. Bit 19 is completely ignored for non-fixed sets (Graces).
   - **`2` inactive placeholder Graces** (`0x9FB1` Sakuyahime, `0xA0A4` Kushinadahime, `flag_0x0c = 0`, zero reward tiers) `[proven_static]`.
3. **Mixing base and `+` pieces (exact instruction logic at `0x0317DC8..0x0317DE4`):**
   - **Base tiers (`flags & 1 == 0`)** count **ALL** equipped distinct pieces of that set (`base + "+"`), plus `reduction` (`0` or `1` from group `0x38BA` / effect `0x53D4`).
   - **Set+ tiers (`flags & 1 != 0`)** count **ONLY** equipped distinct pieces that have **bit 19 (`0x80000`) set** (`special_count`), plus `reduction` (`0` or `1`).
   - **Set+ APPENDS alongside the base tier — it does NOT overwrite it.** Every Set+ tier (`67 / 67`) shares its threshold with at least one base tier (`flags & 1 == 0`), and `fn_0317C68` (`0x0317DA6..0x0317E40`) evaluates all `7` tier slots unconditionally without breaking or suppressing earlier tiers `[proven_static]`.
4. **R4 → R5 upgrades (`神宝` / Ethereal):** Both Purification/Conversion (`0x1EE2D8C`) and Stone of Penance/Crucible (`0x241E534`) check `rarity == 5 && item_row(+0x154) != 0` and set **bit 19 (`0x80000`) = `1`**. Generic creation/upgrade paths call `0x0A506F0(item_id, rarity)` (`0x0A506F0 → 0x1C472DC`) with the exact same rule. Soul Match (`0x2352670`) does **not** call either helper and merely preserves the existing `+0x18` flags word `[proven_static]`.
5. **DLC2 item level scaling cap raised `180 → 200`:** `fn_0715854` (`0x0715861`) clamps each piece's level to **`0xC8` (`200`)** for Set Bonus level averaging (PC `2.0.2.0` clamped to `180`) `[proven_static]`.
6. **PC `3.0.1.0` vs. PC `3.0.2.0` parity:** **`5 / 5`** Set Bonus-related `archive_03` tables (`ord 273, 329, 143, 282, 901`) are **100% SHA-256 byte-identical** between PC `3.0.1.0` and PC `3.0.2.0` `[proven_static]`.

---

## 2. PC `3.0.1.0` vs. PC `3.0.2.0` vs. PC `2.0.2.0` Table Parity

| Table Role | Manager Offset | PC `2.0.2.0` Ord | PC `3.0.x` Ord | Layout (`count × stride`) | SHA-256 (PC `3.0.1.0` == `3.0.2.0`) | Parity Status |
| :--- | :--- | ---: | ---: | :--- | :--- | :--- |
| `set_bonus` (`side`) | `mgr+0x138` | `227` (`91 × 216`) | **`273`** | `106 × 220` (`23,328` B) | `06c87d3508ec76e72300c2e43e57614420a552d08300d5a7a0cdf3821acd2482` | **Identical** (`proven_static`) |
| `effect_group` | `mgr+0xA8` | `278` (`1,152 × 112`) | **`329`** | `1,260 × 112` (`141,128` B) | `fd453582ac937d6d8adeef85aa334235913a412c9bdd5a19f86c3bdb990035b0` | **Identical** (`proven_static`) |
| `level_table` | `mgr+0x140` | `126` (`501 × 10`) | **`143`** | `501 × 10` (`5,018` B) | `71c6591deebb4eb8898b9bbb873765a987c2c833a4606dca732708f08fa1076f` | **Identical `2.0.2 == 3.0.1 == 3.0.2`** (`proven_static`) |
| `item` | `mgr+0x68` | `235` (`3,362 × 416`) | **`282`** | `3,785 × 416` | *(verified against B2 manifest)* | **Identical** (`proven_static`) |
| `effect` | `mgr+0xC8` | `758` (`3,609 × 216`) | **`901`** | `3,997 × 216` | *(verified against B2 manifest)* | **Identical** (`proven_static`) |

- **PC `2.0.2.0` `ord 227` baseline:** `19,664` bytes, `91 × 216`, SHA-256 `66deb6d3d39c9654a836a94ed87570fdb2e43a99713dbd57693259aad9888f3c` (`0 / 91` sets had any `flags & 1` nonzero reward row; the runtime engine already contained bit-19 & `flags & 1` support, waiting for DLC2 data).
- **Correction note vs. earlier R5 diff summary:** Earlier R5 text noted `50` sets populated from `0`, `2` nonzero edits (`0x9007`, `0xE7D4`), and cited `ord 918` as `level_table`. Direct byte-by-byte comparison of PC `2.0.2.0` `ord 227` vs. PC `3.0.2.0` `ord 273` and `mgr+0x140` proves:
  1. **`67` common sets** had at least one tier populated from `reward_group_id = 0` (`56` fixed sets gaining Set+ tiers + `11` Graces populated from empty placeholders).
  2. **`15` sets** were added in PC `3.0.x` (`11` fixed Set+ sets + `4` DLC2 Graces: `0x796E` Gozu Tenno, `0xF351` Atago Gongen, `0x1B55` Zao Gongen, `0x5C81` Jizo Bosatsu).
  3. **`4` common fixed sets** had **nonzero** tier modifications vs. PC `2.0.2.0` (listed in §4.2).
  4. The runtime Set Bonus scaling table at `mgr+0x140` (`0x0A1D8EF`) is **`ord 143`** (`501 × 10`, byte-identical to PC `2.0.2.0` `ord 126`).

---

## 3. Question 1 — Equipment Record & Special Effect Encoding `[proven_static]`

| Location | Type / Mask | Meaning | Verification |
| :--- | :--- | :--- | :--- |
| **Equipment instance `+0x18`** | `u32`, **bit 19 (`0x00080000`)** | **Is Set Bonus+ (`+`) piece.** Read via `(flags >> 19) & 1` (`0x0316D75..0x0316D7C`, `0x0316ED0..0x0316ED7`, leaf getter `0x1CB7440`) and `test dword [r+0x18], 0x80000` (UI suffix at `0x259FC7C`, `0x25A1ABC`). | `proven_static` |
| **Equipment instance `+0x18`** | `u32`, bit 21 (`0x00200000`) | **Zero-level side scaling flag.** When set, `fn_0715854` returns level `0` instead of `min(item_lvl, 200)`. | `proven_static` |
| **`ord 282` (`item`) `+0x154`** | `u16` | **Belongs to a fixed Set Bonus (`!= 0`).** Present on `415` items: `type 1` melee weapons (`71`), `type 2` ranged weapons (`8`), `type 3` armor (`336`). **`0`** accessories or scrolls have `+0x154 != 0`. | `proven_static` |
| **`ord 282` (`item`) `+0x152`** | `u16` | Canonical item key matched against `ord 273` fixed-member array (`+0x18 + 4*slot`). | `proven_static` |
| **Equipment special effect slots (`+0x38 + 0x18*i`, `i=0..6`)** | `u32 effect_id` | Resolved via `ord 901` (`mgr+0xC8`) → `group_id` (`+0x02`) → `ord 329` (`mgr+0xA8`, keyed by `+0x0C`). If `ord 329 +0x08 != 0`, that value is the **`side_key`** in `ord 273`. | `proven_static` |
| **Set Bonus Requirements `-1` (Yasakani Magatama)** | `effect_id 0x53D4` → **`group_id 0x38BA`** | `ord 901` row `1315` (`+0x00 = 0x53D4`, `+0x02 = 0x38BA`, `+0x24 = 4`). Explicitly matched by `cmp word [..], 0x38BA` at `0x0316D95`, `0x0317CDB`, and `0x1CB0AB6`. | `proven_static` |
| **UI `+` Suffix** | String ID `0x3FC2FA5` | When `item+0x18 & 0x80000`, `0x259FC85` / `0x25A1AC5` appends localized `'+'` / `'＋'` (`archive_17` `0x3FC2FA5`) to the set name format (`"{}"`). | `proven_static` |

**No separate Set+ ID exists:** A base set piece and its `+` variant share the exact same `item_id` (`+0x00`), the exact same `effect_id` in the set-bonus slot, the exact same `group_id` (`ord 329`), and the exact same `side_key` (`ord 273`).

---

## 4. Question 2 — `ord 273` Binary Layout & Linked Tables `[proven_static]`

### 4.1 Exact `ord 273` Row Layout (`count = 106`, `stride = 220` / `0xDC`)

Header: `8` bytes (`magic = 00 22 04 20`, `u32 count = 106`). Each row is `220` bytes (`+0x00..+0xDC`):

| PC `3.0.x` Offset | PC `2.0.2.0` Offset | Size / Type | Field Semantics | Observed Values / Notes |
| :--- | :--- | :--- | :--- | :--- |
| `+0x00` | `+0x00` | `u32` | `sort_id` | Monotonic UI/table sort order (`0x0000..0x07D6`). |
| `+0x04` | `+0x04` | `u32` | **`side_key`** | Hash-indexed lookup key (`fn_0314DAC → fn_0314D8C`); joins `ord 329 +0x08` (`105 / 106` rows; only dummy row `0` `0xCE0C` has no `ord 329` entry). |
| `+0x08` | `+0x08` | `u32` | `unk_0x08` | Monotonic internal ID (`0x07ED..0x1105`). Not directly referenced by `archive_17` set text. |
| `+0x0C` | `+0x0C` | `u32` | `flag_0x0c` | `1` = active set/Grace (`103` rows); `0` = dummy/placeholder (`3` rows: `0xCE0C`, `0x9FB1`, `0xA0A4`). |
| `+0x10` | `+0x10` | `u32` | **`fixed_piece_count`** | `> 0` (`4..7`) = fixed Set Bonus (`68` rows); `0` = non-fixed / Ethereal Grace (`38` rows). Gates the fixed-member vs. free-slot branch at `0x03149CD`. |
| **`+0x14`** | *(absent)* | **`u16` (+2B pad)** | **`unlock_id_0x14`** *(NEW `+4`B insertion!)* | Upper `u16` (`+0x16`) is `0` in all `106 / 106` rows. Read as `movzx edx, word [rax+0x14]` in `0x25582A8` and `0x2A8BEEF`, passed to `fn_0A846EC` (`mgr_global+0x68E0`, checking `byte [entry+0x12] != 0` — discovery/unlock tracker). Shifts all subsequent fields by `+4` bytes vs. PC `2.0.2.0`. |
| `+0x18..+0x33` | `+0x14..+0x2F` | `7 × u32` (`u16` key + pad) | **`fixed_items[7]`** | Allowed fixed `item_id`s (`ord 282 +0x152`). Checked at `0x0314B35`: `cmp si, word ptr [rdx + rax*4 + 0x18]`. |
| `+0x34..+0xDB` | `+0x30..+0xD7` | `7 × 24B` | **`tiers[7]`** | Reward tier array; indexed via `fn_0316C94`: `row + 0x34 + idx * 0x18`. |

**Each 24-byte `tiers[i]` entry (`+0x00..+0x18`):**

| Tier Offset | Type | Meaning |
| :--- | :--- | :--- |
| `+0x00` | `u32` | `threshold` — required piece count (`2..7`) after adding `reduction`. |
| `+0x04` | `u8` | **`flags` bitmask:**<br>• **`0x01` (bit 0) = Set Bonus+ tier:** checks `special_count` (`entry+0x06`, bit-19 pieces only) instead of `total_count` (`entry+0x04`).<br>• **`0x02` (bit 1) = Cross-style tier:** applies even when the bank's style (`entry+0x0C`) differs from the active Samurai/Ninja style (`r12d`).<br>• Observed flag bytes across all `67` Set+ tiers: **`0x01` (`66` sets)** and **`0x03` (`1` set: `0xCD36` Herald of Peace)**. |
| `+0x05..+0x07` | `3B` | `0x00` padding (unused in observed rows). |
| `+0x08` | `u16` | `reward_group_id` — joins `ord 329 +0x0C`. `0` = empty slot. |
| `+0x0C` | `u32` | `level_table_col` (`0..4`) — column in `ord 143` (`mgr+0x140`). |
| `+0x10` | `u32` | `base_value` — flat additive baseline. |
| `+0x14` | `u32` | `scale_per_1000` — scaling multiplier (`0` = flat, unaffected by item level). |

**Exact reward value formula (`fn_0A1D8D8`, `0x0A1D8D8..0x0A1D96C`):**
```c
int avg_lvl = min(coord_level, 500);                // from entry + 0x1C + 2 * (threshold - reduction)
uint16_t tbl = ord_143[avg_lvl][level_table_col];   // col 0 is always 1000
int value = ((int)(tbl * scale_per_1000)) / 1000 + base_value;
```
- Key `ord 143` values:
  - `lvl 0`: `(1000, 200, 0, 200, 0)`
  - `lvl 180` *(old PC `2.0.2.0` cap)*: `(1000, 2500, 3600, 2000, 1800)`
  - **`lvl 200`** *(new PC `3.0.x` cap)*: **`(1000, 2700, 4000, 2200, 2000)`**
  - `lvl 500`: `(1000, 5700, 10000, 5200, 9500)`

### 4.2 Nonzero Existing Set Changes (PC `2.0.2.0` → PC `3.0.x`) `[proven_static]`

| Side Key | Name | Tier Slot | PC `2.0.2.0` `(thr, fl, grp, col, base, scale)` | PC `3.0.x` `(thr, fl, grp, col, base, scale)` | Impact |
| :--- | :--- | ---: | :--- | :--- | :--- |
| `0x9007` | 伊贺忍者首领 / Head of the Iga Ninja | `5` | `(7, 0x00, 0x2026, 1, 100, 23)` | `(7, 0x00, 0x2026, 0, 100, 23)` | Changed `col 1 → 0` (now flat `123` = `+12.3%`, no longer scales with avg item level!). |
| `0xCD36` | 太平先驱 / Herald of Peace | `4` | `(6, 0x02, 0xCB4B, 1, 120, 0)` | `(5, 0x02, 0xCB4B, 1, 120, 0)` | Cross-style tier threshold lowered **`6pc → 5pc`**, matching its new **`5pc` cross-style Set+ (`0x03`)** tier! |
| `0xF110` | 显净土真实 / The True Pure Land | `3` | `(5, 0x02, 0x766B, 1, 260, 15)` | `(4, 0x02, 0x766B, 1, 260, 15)` | Cross-style tier threshold lowered **`5pc → 4pc`**. |
| `0xE7D4` | 里体舍流总帅 / Urataisha Leader | `3` | `(5, 0x00, 0xAB47, 0, 150, 0)` | `(5, 0x00, 0xAB47, 0, 0, 0)` | Base value zeroed (`150 → 0`). |

### 4.3 Special Threshold & Cross-Style Exceptions `[proven_static]`

- **Cross-style sets (`flags & 2`, `5` total):** `0xCD36` (Herald of Peace), `0xCC22` (General of Ruin), `0xA0CC` (The Tragic Hero), `0xF110` (The True Pure Land), `0x61D9` (Quick-Witted Courage).
- **ONLY `1` cross-style Set+ tier (`flags == 0x03`):** **`0xCD36` (太平先驱 / Herald of Peace)**, `5pc` (`奥义两立（全）` / `Mystic Dyad (All)`, `grp 0xAFD5`).
- **ONLY `2` Set+ tiers where `threshold != fixed_piece_count` (both are `fixed_cnt - 1`):**
  - `0xCD36` (太平先驱 / Herald of Peace): `6` fixed pieces, Set+ tier activates at **`5pc`**.
  - `0xEC3C` (射落悬针的狙击手 / Sagebari's Marksmanship): `7` fixed pieces, Set+ tier activates at **`6pc`**.

---

## 5. Question 3 — Runtime Mixed-Piece Counting, Activation & Edge Cases `[proven_static]`

### 5.1 Runtime State Struct (`0x44` = `68` bytes, up to `20` sets per style bank at `[bank + 0xC04]`)

| Offset | Type | Meaning |
| :--- | :--- | :--- |
| `+0x00` | `u32` | `side_key` |
| `+0x04` | `u16` | **`total_count`** — distinct equipped pieces of this set (base + `+`). |
| `+0x06` | `u16` | **`special_count`** — distinct fixed slots with `bit 19` (`0x80000`) set (`0` for all Graces). |
| `+0x08` | `u32` | `reduction` (`1` if group `0x38BA` / effect `0x53D4` is active in the bank, else `0`). |
| `+0x0C` | `u32` | `style_bank` (`0` = Samurai / `1` = Ninja, array `@ 0x3C91E68 = {0, 1}`). |
| `+0x10..+0x1D` | `7 × u16` | `levels[0..6]` (capped at `200` by `fn_0715854`, or `0` if `bit 21`). |
| `+0x1E..+0x2B` | `7 × u16` | `avg_levels[0..6]` — descending top-`k` average level (`fn_0314C98` sort desc). |
| `+0x2C..+0x39` | `7 × u16` | `item_keys[0..6]`. |
| `+0x3A..+0x40` | `7 × u8` | **`slot_is_plus[0..6]`** — per-fixed-slot dedupe byte preventing double-counting `+` on the same item key. |

### 5.2 Exact PC `3.0.1.0` Counting Logic (`fn_0314968`, `0x0314968..0x0314C72`)

Comparing directly against PC `2.0.2.0` `nioh3-loadout::pipeline::side_entry`, the logic is **identical** except for:
1. `fixed_items` moved from `ord 273 +0x14` → **`+0x18`** (`0x0314B35`).
2. `fn_0715854` item level cap moved from `180` → **`200`** (`0x0715861`).

```c
// Fixed set branch (ord_273[+0x10] != 0) @ 0x0314B2F..0x0314B95:
int slot = find_index_of(item_key, ord_273->fixed_items[0..6]); // +0x18 + 4*i
if (slot == -1) return;
uint16_t old_lvl = entry->levels[slot];
if (old_lvl == 0) {
    entry->levels[slot] = new_lvl;
    entry->item_keys[slot] = item_key;
    entry->total_count += 1;
    if (is_set_plus) {                     // bit 19 of item+0x18
        entry->special_count += 1;
        entry->slot_is_plus[slot] = 1;
    }
} else if (new_lvl > old_lvl) {            // NOTE: STRICT `>` (cmp eax, ebp; jge skip @ 0x0314B73)
    entry->levels[slot] = new_lvl;
    entry->item_keys[slot] = item_key;
    if (is_set_plus && entry->slot_is_plus[slot] == 0) {
        entry->special_count += 1;
        entry->slot_is_plus[slot] = 1;
    }
}
// Non-fixed / Grace branch (ord_273[+0x10] == 0) @ 0x03149D7..0x0314B2D:
// Inserts up to 7 pieces sorted by (level DESC, item_rank ASC). NEVER touches special_count!
```

### 5.3 Exact PC `3.0.1.0` Tier Activation Logic (`fn_0317C68`, `0x0317D5F..0x0317E40`)

```c
// Early out @ 0x0317D5F: checks TOTAL count + reduction (NOT special_count!)
if (entry->total_count + entry->reduction <= 1) continue;

for (int i = 0; i < 7; i++) {
    Tier* t = row + 0x34 + i * 0x18;       // fn_0316C94
    if (t->reward_group_id == 0) continue;
    // Cross-style gate @ 0x0317DBC..0x0317DC6:
    if (entry->style_bank != active_style && !(t->flags & 0x02)) continue;
    // Standard vs Set+ count selector @ 0x0317DC8..0x0317DE4:
    uint32_t effective_count = ((t->flags & 0x01) ? entry->special_count : entry->total_count)
                             + entry->reduction;
    if (effective_count < t->threshold) continue;
    // Level coordinate @ fn_0A5CBD8: avg_levels[max(1, threshold - reduction) - 1]
    int coord = max(1, (int)t->threshold - (int)entry->reduction);
    int value = eval_ord143(t, entry->avg_levels[coord - 1]);
    aggregate(bank, active_style, t->reward_group_id, value); // fn_0317EB8
    // NO break, NO override — Set+ tier APPENDS alongside same-threshold base tier!
}
```

### 5.4 R4 → R5 Upgrade & All Bit-19 (`0x80000`) Writers `[proven_static]`

Helper `fn_1EE31EC(item, bool)` calls `0x1C70974 → 0x04B4B24(&item->+0x18, 0x13, val)`. Exhaustive callers across all 62.8 MB of PC `3.0.1.0` `.text`:

| Path / Function RVA | Behavior on Bit 19 (`0x80000`) |
| :--- | :--- |
| **`fn_0A506F0` (`→ 0x1C472DC`)** | Canonical predicate: returns `1` iff **`rarity >= 5 && ord_282[item_id].+0x154 != 0`**, else `0`. Called by **`8`** generation/drop/forge functions (`0x0597300`, `0x0597EE4`, `0x0A4F890`, `0x0A4FCDC`, `0x0A5016C`, `0x0B065DC`, `0x0E9D474`, `0x2500DE0`). |
| **`fn_034762C` (`0x0347771`)** | Item initializer (`33` callers): copies builder struct flag (`[rdi+0x11]`) into bit 19 via `0x1EE31EC`. |
| **`fn_0597EE4` (`0x0598520`)** | Calls `0x0A506F0(item_id, rarity)` and writes result via `0x1EE31EC`. |
| **`fn_1EE2D8C` (`0x1EE2F0F..0x1EE2F4E`)** | **Purification / Conversion (R4 → R5):** If `rarity == 5 && ord_282[item_id].+0x154 != 0`, calls `0x1EE31EC(item, 1)`. Otherwise proceeds to Grace rolling (`0x1EE2F50`). |
| **`fn_241E534` (`0x241E973`)** | **Stone of Penance / Crucible (R4 → R5):** Inlines `if (rarity == 5 && ord_282[item_id].+0x154 != 0) bStack_317 = 1` before writing back `item+0x18`. |
| **`fn_2352670`** | **Soul Match:** Does **not** call `0x0A506F0` or `0x1EE31EC`; preserves the target item's existing `+0x18` flags word unchanged. |

### 5.5 Worked Mixed-Piece Examples (Assuming Fixed Set `0x9007`, `7` fixed items, `7pc` Base + `7pc` Set+)

| Scenario | Equipped Pieces | `total_count` | `special_count` | `reduction` (`0x53D4`) | Base `7pc` (`0x2026`, `>=7`) | Set+ `7pc` (`0xA93C`, `>=7`) |
| :--- | :--- | ---: | ---: | ---: | :---: | :---: |
| **Full R4, no Yasakani** | 7 base (`R4`) | `7` | `0` | `0` | **ON** (`7>=7`) | OFF (`0<7`) |
| **Mixed 6×R5(+) + 1×R4, Yasakani** | 6 `+` + 1 base | `7` | `6` | `1` | **ON** (`8>=7`) | **ON** (`6+1=7>=7`) |
| **Mixed 5×R5(+) + 1×R4, Yasakani** | 5 `+` + 1 base | `6` | `5` | `1` | **ON** (`6+1=7>=7`) | OFF (`5+1=6<7`) |
| **6×R5(+), no base, Yasakani** | 6 `+` | `6` | `6` | `1` | **ON** (`7>=7`) | **ON** (`6+1=7>=7`) |
| **Full 7×R5(+), no Yasakani** | 7 `+` | `7` | `7` | `0` | **ON** (`7>=7`) | **ON** (`7>=7`) |
| **1×R5(+) only, Yasakani** | 1 `+` | `1` | `1` | `1` | `2pc` ON (`2>=2`) | OFF (`2<7`) |
| **0×R5(+) + 1×R4, Yasakani** | 1 base | `1` | `0` | `1` | `2pc` ON (`2>=2`) | OFF (`1<7`) |

- **Note on append semantics:** In every row where Set+ is **ON**, **BOTH** the `7pc` base bonus (`0x2026`, `+12.3%`) **AND** the `7pc` Set+ bonus (`0xA93C`, `+30.0%`) fire simultaneously.
- **Note on `fn_1CB0A48` (`0x1CB0A48..0x1CB0BAF`):** The trophy/unlock check (`0x071D164(0x16, 1)`) inspects the highest threshold tier; if that tier has `flags & 1`, it also requires `special_count + reduction >= threshold`.

### 5.6 Edge Cases & Traps `[proven_static]`

1. **Duplicate fixed item key level trap (`0x0314B73`):** Equipping two copies of the same fixed `item_id` (e.g., dual-slot) only counts as **1** piece. If a **non-`+` copy with level `>=` the `+` copy** is processed first, `old_lvl >= new_lvl` skips the `+` update completely, leaving `slot_is_plus[slot] = 0` and **not** incrementing `special_count`.
2. **Accessories & Scrolls:** In `ord 282`, `0` accessories and `0` scrolls have `+0x154 != 0`. Yasakani Magatama (`0x4987`/`0xA05E`) provides `0x53D4` (`group 0x38BA`), reducing both base AND Set+ thresholds by `1` (even when `0` pieces are `+`, `total_count + 1` still unlocks base `2pc`).
3. **Samurai / Ninja bank separation:** Each style bank collects its own `entry` list (max `20` sets per bank at `[bank+0xC04]`). Standard (`flags & 2 == 0`) base and Set+ tiers only apply when `entry->style_bank == active_style`. Only the `5` sets with `flags & 2` (`0xCD36`, `0xCC22`, `0xA0CC`, `0xF110`, `0x61D9`) cross over, and **only `0xCD36` (Herald of Peace)** has a cross-style **Set+** tier (`flags == 0x03`, `5pc`).
4. **Achievement/unlock `unlock_id_0x14`:** `ord 273 +0x14` is a `u16` discovery/codex ID checked by `0x0A846EC`, NOT a Set+ bonus ID.
5. **Multiple Set+ tiers:** Zero sets in PC `3.0.2.0` have more than `1` Set+ tier (`flags & 1`), though the runtime loop in `fn_0317C68` natively supports up to `7` tiers with arbitrary `flags & 1` / `flags & 2` combinations.
6. **Item-level scaling cap vs. `avg_levels`:** `fn_0715854` caps each piece at `200`, while `fn_0A1D8D8` caps the table lookup at `500` (`ord 143` has `501` rows). For `0x9007` tier `5`, col changed `1 → 0`, stopping level scaling on that single tier.

---

## 6. Question 4 — Complete Trilingual Set Bonus+ & Grace Tables (PC `3.0.2.0`) `[proven_static]`

Full machine-readable export (all `106` sets, every tier `0..6`, all `fixed_items`, `zh-CN`/`en-US`/`ja-JP` names & descriptions, PC `2.0.2.0` diffs, and level-1/180/200 values): **[set-bonus-plus.json](set-bonus-plus.json)** (`884 KB`, `missing_reward_groups = 0`).

### 6.1 All `67` Active Fixed Sets with Set Bonus+ Tiers

| Side Key | 中文名 | English | 日本語 | Fix | Plus Thr (Flags) | Same-Threshold Base Tier(s) (avg lv200) | Set+ Tier (avg lv200) | Plus Grp | PC 2.02 Status |
| :--- | :--- | :--- | :--- | ---: | :--- | :--- | :--- | :--- | :--- |
| `0x9007` | 伊贺忍者首领 | Head of the Iga Ninja | 伊賀忍びの長 | `7` | `7pc` (`0x01`) | 忍术槽增加量（忍具术） (+12.3%) | {}造成的伤害 (+30.0%) | `0xA93C` | `modified_nonzero` |
| `0xC756` | 东国无双的荣耀 | Warrior of the East's Honor | 東国無双の誉れ | `6` | `6pc` (`0x01`) | 造成雷属性伤害时吸取体力 | 奥义两立（{}） | `0xFDDA` | `populated_from_zero` |
| `0x649D` | 怪童丸 | Kintaro | 怪童丸 | `6` | `6pc` (`0x01`) | 对伤害的反映（武） | 蓄力攻击伤害 (+10.0%) | `0x3172` | `populated_from_zero` |
| `0x3073` | 军神的明鉴 | The God of War Looks Down | 軍神の照覧 | `5` | `5pc` (`0x01`) | 被攻击时承受的伤害降低 (-4.0%) + 属性攻击伤害降低 (+45) | 刚之深奥 | `0x4329` | `populated_from_zero` |
| `0x9EA3` | 风流才智之士 | Exemplary Eye for Elegance | 風流の利発人 | `7` | `7pc` (`0x01`) | 幸运 (+60) | 打倒敌人时赋予幸运增加 | `0x61A9` | `populated_from_zero` |
| `0x9E0E` | 七难八苦 | Seven Misfortunes, Eight Hardships | 七難八苦 | `6` | `6pc` (`0x01`) | 转嫁负面效果（绝境） | 对负面效果敌人的精力伤害 (+15.0%) | `0x53FA` | `populated_from_zero` |
| `0x6C48` | 神之祝子 | Servant of the Gods | かみのはふり | `5` | `5pc` (`0x01`) | 使用御神水时赋予{} + 使用御神水时赋予{} | 阴阳术伤害 (+15.0%) | `0x89EA` | `populated_from_zero` |
| `0xF725` | 实行祓除者 | Purifying Presence | 祓をなすもの | `5` | `5pc` (`0x01`) | 使用御神水时赋予{} | 使役强击之法 (+15.0%) | `0x8298` | `populated_from_zero` |
| `0xF164` | 横行天下的倾奇者 | The Rightful Eccentric | 天下御免の傾奇者 | `6` | `6pc` (`0x01`) | 强攻击伤害 (+16.1%) | 多才多艺 | `0x8235` | `populated_from_zero` |
| `0x208D` | 屠妖者 | Yokai Annihilator | あやかしを屠る者 | `5` | `5pc` (`0x01`) | 近距离攻击伤害（地狱） (+10.0%) | 对妖战术 | `0x4C80` | `populated_from_zero` |
| `0x07DB` | 幻惑吞牛 | Master of Illusion | 幻惑呑牛 | `6` | `6pc` (`0x01`) | 忍术伤害吸取体力 (10) | 忍术槽增加量 (+15.0%) | `0xFFEC` | `populated_from_zero` |
| `0x9D95` | 三恶妄为 | Profligate Sinner | 三悪放縦 | `6` | `6pc` (`0x01`) | 追击和近身刺击伤害 (+30.0%) | 异常状态累积（毒·麻痹） (+20.0%) | `0x0D64` | `populated_from_zero` |
| `0x1CD6` | 百鬼化身 | Demon Incarnate | 百鬼化身 | `6` | `6pc` (`0x01`) | 地狱武器伤害 (+16.0%) | 恢复体力侵蚀时一并恢复体力 | `0xADA8` | `populated_from_zero` |
| `0x6ECD` | 一射专心 | Straight and True | 一射専心 | `6` | `6pc` (`0x01`) | 箭弹命中时施加承受伤害增加 (+40.0%) + 近距离攻击伤害 (+8.0%) | 弓伤害 (+20.0%) | `0x0F5D` | `populated_from_zero` |
| `0x7619` | 刚勇流离 | Valiant Wanderer | 剛勇流離 | `6` | `6pc` (`0x01`) | 全力张弓 | 不消耗箭弹 (+25.0%) | `0x75ED` | `populated_from_zero` |
| `0x6051` | 赖光四天王之首 | First of the Four Guardians | 頼光四天王筆頭 | `7` | `7pc` (`0x01`) | 对伤害的反映（武） | 刺击伤害 (+10.0%) | `0x53CA` | `populated_from_zero` |
| `0xA7D7` | 十一面观音的庇佑 | The Protection of Kannon | 十一面観音の加護 | `7` | `7pc` (`0x01`) | 伤害反映（毒抗性） | 格挡成功时赋予自动恢复体力 | `0x72AD` | `populated_from_zero` |
| `0xEDE3` | 弘法利生 | Devout Practitioner | 弘法利生 | `7` | `7pc` (`0x01`) | 对伤害的反映（咒） | 奥义两立（{}） | `0x5F71` | `populated_from_zero` |
| `0x8BBC` | 坂上党的骄傲 | Pride of the Sakanoue | 坂上党の誇り | `7` | `7pc` (`0x01`) | 攻防强化（{}） | 刺击伤害 (+15.0%) | `0x53CA` | `populated_from_zero` |
| `0xC4BF` | 风魔的威名 | Famed Fuma | 風魔の威名 | `6` | `6pc` (`0x01`) | 风属性伤害 (+30.0%) | 近距离攻击精力伤害 (+10.0%) | `0xBE5B` | `populated_from_zero` |
| `0x77BD` | 甲斐的副将 | Kai's Vice General | 甲斐の副将 | `5` | `5pc` (`0x01`) | 对伤害的反映（智） | 灵力 (+20) | `0x54FE` | `populated_from_zero` |
| `0xB6C9` | 赤备的骄傲 | Pride of the Crimson Army | 赤備えの誇り | `7` | `7pc` (`0x01`) | 近距离攻击伤害（无伤） (+15.0%) | 近距离攻击的精力消耗降低 (-12.0%) | `0x30A6` | `populated_from_zero` |
| `0xA46D` | 梦想一刀 | Single Sword's Reverie | 夢想の一刀 | `6` | `6pc` (`0x01`) | 犹如满潮 | 残心精力恢复量 (+15.0%) | `0xFDDE` | `populated_from_zero` |
| `0x7385` | 剑禅一致 | Sword and Zen as One | 剣禅一致 | `5` | `5pc` (`0x01`) | 攻防强化（{}） | 收刀状态下施展的武技伤害 (+15.0%) | `0xB208` | `populated_from_zero` |
| `0x59B7` | 自得院流枪术 | Master of the Spear | 自得院流槍術 | `4` | `4pc` (`0x01`) | 攻防强化（{}） | 闪避动作精力消耗降低 (-20.0%) | `0x93F0` | `populated_from_zero` |
| `0xB123` | 高岛流炮术 | Master of Gunnery | 高島流砲術 | `5` | `5pc` (`0x01`) | 不消耗枪弹与炮弹 (+22.5%) | 火属性伤害 (+20.0%) | `0xBF4A` | `populated_from_zero` |
| `0x2046` | 今川执权 | Imagawa Regent | 今川の執権 | `6` | `6pc` (`0x01`) | 吸收精华可恢复体力 (19) | 精华槽增加量 (+25.0%) | `0x3194` | `populated_from_zero` |
| `0xCD36` | 太平先驱 | Herald of Peace | 泰平の魁 | `6` | **`5pc` (`0x03`)** | 双灵庇佑 + 反映变化（忍者） | **奥义两立（全）** | `0xAFD5` | `modified_nonzero` |
| `0xCF8E` | 聪慧心鬼 | Cunning Spirit | 利発心鬼 | `6` | `6pc` (`0x01`) | 追击与近身刺击赋予{} | 攻防强化（{}） | `0x78F4` | `populated_from_zero` |
| `0xCC22` | 凋零勇将 | General of Ruin | 零落の勇将 | `6` | `6pc` (`0x01`) | 对伤害的反映（武） | 格挡反射远距离攻击 | `0xCD3C` | `populated_from_zero` |
| `0xA0CC` | 悲剧英雄 | The Tragic Hero | 悲劇の英雄 | `6` | `6pc` (`0x01`) | 对伤害的反映（心） | 攻防强化（{}） | `0x4674` | `populated_from_zero` |
| `0x8B2B` | 神君再临 | Advent of the Divine | 神君の再来 | `6` | `6pc` (`0x01`) | 水属性伤害 (+30.0%) | 对处于水状态敌人的守护灵技伤害 (+20.0%) | `0x218C` | `populated_from_zero` |
| `0x2F48` | 二心将领 | The Duplicitous General | 二心の将 | `6` | `6pc` (`0x01`) | 攻防强化（{}） | 武技伤害 (+18.0%) | `0xAF2C` | `populated_from_zero` |
| `0xFFC5` | 殿军名将 | Commander of the Rearguard | 殿軍の名将 | `5` | `5pc` (`0x01`) | 武技吸取体力 (+0.4%) | 近距离攻击伤害（无伤） (+15.0%) | `0x87D8` | `populated_from_zero` |
| `0xF9AC` | 风林火山 | Swift Silence and Daring Defense | 風林火山 | `7` | `7pc` (`0x01`) | 属性附武伤害 (+20.0%) | 属性攻击伤害 (+15.0%) | `0x7000` | `populated_from_zero` |
| `0xB2C1` | 一人当千之精锐 | Unmatched Warrior | 一人当千の兵者 | `6` | `6pc` (`0x01`) | 近距离攻击延长负面效果 | 异常状态累积 (+15.0%) | `0xF267` | `populated_from_zero` |
| `0x6377` | 武家政权之基石 | Founder of the Shogunate | 武家政権の礎 | `7` | `7pc` (`0x01`) | 伤害反映（灵力） | 风属性伤害 (+15.0%) | `0xA69E` | `populated_from_zero` |
| `0xF110` | 显净土真实 | The True Pure Land | 顕浄土真実 | `6` | `6pc` (`0x01`) | 对伤害的反映（智） | 以识破祓除常世 | `0xE4BB` | `modified_nonzero` |
| `0x0EF0` | 怨恨盖世 | Matchless Resentment | 怨憎蓋世 | `7` | `7pc` (`0x01`) | 灵力转炎 | 近距离攻击伤害（地狱） (+20.0%) | `0x7D73` | `populated_from_zero` |
| `0x28B3` | 薄命之剑 | Sword of Misfortune | 薄命の剣 | `6` | `6pc` (`0x01`) | 伤害反映（精华槽） | 以琢技攻击获得精华 | `0x2C6F` | `populated_from_zero` |
| `0x61D9` | 机智勇士 | Quick-Witted Courage | 機知の勇士 | `6` | `6pc` (`0x01`) | 体力归零时发动九十九化身 | 守护灵技命中时增加精华槽 (+10) | `0xE603` | `populated_from_zero` |
| `0x1557` | 命运一射 | The Fated Shot | 命運の一射 | `5` | `5pc` (`0x01`) | 对攻击力的反映（火枪伤害） | 火枪伤害 (+20.0%) | `0x90D7` | `populated_from_zero` |
| `0xDF98` | 狡狯忠臣 | Devious Loyalty | 奸智の忠臣 | `6` | `6pc` (`0x01`) | 对伤害的反映（技） | 奥义两立（{}） | `0x337B` | `populated_from_zero` |
| `0x6D81` | 绝景哉 | Picturesque Scenery | 絶景かな | `6` | `6pc` (`0x01`) | 空中攻击伤害 (+20.0%) | 攻击反映（获得金钱增加率） | `0x802B` | `populated_from_zero` |
| `0x8371` | 伊贺后裔 | Descendant of Iga | 伊賀の末裔 | `6` | `6pc` (`0x01`) | 对攻击力的反映（不易被敌人发现） | {}造成的伤害 (+30.0%) | `0xA93C` | `populated_from_zero` |
| `0x7B06` | 奇策百出 | Ingenious Schemer | 奇策縦横 | `5` | `5pc` (`0x01`) | 伤害反映（正面效果数） | {}造成的伤害 (+20.0%) | `0x9962` | `populated_from_zero` |
| `0x800F` | 肉户八重垣流 | Ultimate Defense | 宍戸八重垣流 | `6` | `6pc` (`0x01`) | 攻防强化（{}） | 奥义两立（{}） | `0x3B94` | `populated_from_zero` |
| `0xA253` | 幕府密探总管 | Chief of Imperial Secrets | 公儀隠密元締 | `7` | `7pc` (`0x01`) | 使用遁术时赋予{} | 攻防强化（{}） | `0x437D` | `populated_from_zero` |
| `0xC2F9` | 柳生表里剑 | Yagyu Double-Edged Sword | 柳生表裏剣 | `6` | `6pc` (`0x01`) | 对伤害的反映（技） | 格挡赋予精力恢复速度增加 | `0x1975` | `populated_from_zero` |
| `0xFFF5` | 才智卓越 | Extraordinary Intelligence | 才智卓越 | `7` | `7pc` (`0x01`) | 对伤害的反映（智） | 武技精力消耗降低 (-18.0%) | `0x0BF9` | `populated_from_zero` |
| `0x7575` | 加贺百万石的荣华 | Prosperity of One Million Koku | 加賀百万石の栄華 | `6` | `6pc` (`0x01`) | 获得金钱（绝境） (+25.0%) | 精力恢复速度（绝境） (+20.0%) | `0xD829` | `populated_from_zero` |
| `0xFA17` | 天下副将军 | Legendary Vice Shogun | 天下の副将軍 | `7` | `7pc` (`0x01`) | 攻防强化（{}） | 近距离攻击的精力消耗降低 (-15.0%) | `0x30A6` | `populated_from_zero` |
| `0xAFE2` | 烈火般的反骨 | Blazing Defiance | 烈火のごとき反骨 | `7` | `7pc` (`0x01`) | 攻防强化（{}） | 承受的伤害降低（攻击动作期间） (-13.0%) | `0xAC34` | `populated_from_zero` |
| `0x56CB` | 柳生的暗行者 | Clandestine Yagyu Ways | 柳生の影働き | `6` | `6pc` (`0x01`) | 背后攻击伤害 (+24.0%) | 不消耗忍术 (+15.0%) | `0x83BB` | `populated_from_zero` |
| `0x2714` | 伊贺越复仇的主导者 | Iga Escape Conspirator | 伊賀越仇討ちの立役者 | `5` | `5pc` (`0x01`) | 攻击反映（精力恢复速度） | 防御精力消耗降低 (-15.0%) | `0x4843` | `populated_from_zero` |
| `0xE7D4` | 里体舍流总帅 | Urataisha Leader | 裏タイ捨総帥 | `7` | `7pc` (`0x01`) | 近距离攻击伤害 (+18.3%) | 遁术的伤害 (+15.0%) | `0x291B` | `modified_nonzero` |
| `0x7669` | 岛原一揆军代表 | Shimabara Uprising Agent | 島原一揆勢総代 | `5` | `5pc` (`0x01`) | 攻防强化（{}） | 精力恢复速度 (+23.0%) | `0xD405` | `added_in_pc30x` |
| `0x9709` | 讨伐军总大将 | Suppression Force Commander-in-Chief | 討伐軍総大将 | `5` | `5pc` (`0x01`) | 伤害反映（正面效果数） | 格挡成功时赋予精力恢复速度增加 | `0x8010` | `added_in_pc30x` |
| `0xA8C5` | 南蛮画师忍者 | Western Painter's Resolve | 南蛮絵師の忍 | `7` | `7pc` (`0x01`) | 伤害反映（敌人异常状态数） | 幻术伤害 (+18.0%) | `0x68E6` | `added_in_pc30x` |
| `0xEC3C` | 射落悬针的狙击手 | Sagebari's Marksmanship | 下げ針の狙撃手 | `7` | **`6pc` (`0x01`)** | 对攻击力的反映（火枪伤害） | 火枪伤害 (+15.0%) | `0x90D7` | `added_in_pc30x` |
| `0x5B19` | 五州二岛的太守 | Goshu Nitoh's Protection | 五州二島の大守 | `7` | `7pc` (`0x01`) | 蓄力攻击伤害 (+28.0%) | 承受的伤害降低（攻击动作期间） (-12.0%) | `0xAC34` | `added_in_pc30x` |
| `0x47FA` | 二天一流 | Twin Blade Style | 二天一流 | `7` | `7pc` (`0x01`) | 多才多艺 | 精力恢复速度 (+12.0%) | `0xD405` | `added_in_pc30x` |
| `0xAA01` | 动荡中的奇人 | Mystery Among Mayhem | 激動の怪人物 | `6` | `6pc` (`0x01`) | 火伤害（常世内） (+50.0%) | 抗常世 (+15.0) | `0x1D38` | `added_in_pc30x` |
| `0x0CCF` | 帝国的荣光 | Empire's Glory | 帝国の栄光 | `6` | `6pc` (`0x01`) | 近距离伤害时蓄灵转炎 | 守护灵技的精力伤害 (+16.0%) | `0x7EB0` | `added_in_pc30x` |
| `0xEC03` | 梦想乱世者 | Appetite for Disruption | 乱世を夢想せし者 | `6` | `6pc` (`0x01`) | 守护灵技与使役符命中赋予灵怪连击 | 使役符精力伤害 (+13.0%) | `0x15DB` | `added_in_pc30x` |
| `0xE350` | 继承按针之名者 | Anjin's Heir | 按針を継ぐ者 | `6` | `6pc` (`0x01`) | 武技命中时蓄灵转炎 | 守护灵技命中可吸取体力 (23) | `0x6123` | `added_in_pc30x` |
| `0x584F` | 西国无双的荣耀 | Warrior of the West's Honor | 西国無双の誉れ | `7` | `7pc` (`0x01`) | 武技伤害 (+20.0%) | 敌人的雷状态累积 (+20.0%) | `0x18BB` | `added_in_pc30x` |

*Note:* `{}` tokens in group names (such as `0xA93C`, `0xFDDA`, `0x437D`) are parameterized by `ord 329 +0x14` / `+0x20` (weapon/skill/ninjutsu IDs); exact parameter IDs are preserved in [set-bonus-plus.json](set-bonus-plus.json) (`param_id_0x14`, `param_id_0x20`).

### 6.2 All `36` Active Graces (No Set+ Tiers)

| Side Key | 中文名 | English | 日本語 | 7pc Effect (avg lv200) | 7pc Grp | PC 2.02 Status |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `0x21AE` | 毘沙门天的恩宠 | Grace of Vaisravana | 毘沙門天の恩寵 | 对伤害的反映（武） | `0x99C7` | `unchanged` |
| `0x9138` | 弁才天的恩宠 | Grace of Benzaiten | 弁才天の恩寵 | 敏捷才艺 | `0x7618` | `unchanged` |
| `0xAB7B` | 惠比寿的恩宠 | Grace of Ebisu | 恵比寿の恩寵 | 道具掉落率 (+20.0%) | `0xB358` | `unchanged` |
| `0x024C` | 寿老人的恩宠 | Grace of Jurojin | 寿老人の恩寵 | 对伤害的反映（咒） | `0x83FD` | `unchanged` |
| `0xA6E8` | 大黑天的恩宠 | Grace of Daikokuten | 大黒天の恩寵 | 忍术威力 (+106) | `0x3AF1` | `unchanged` |
| `0xC28A` | 福禄寿的恩宠 | Grace of Fukurokuju | 福禄寿の恩寵 | 被攻击时承受的伤害降低 (-9.0%) | `0x4D1C` | `unchanged` |
| `0x72D3` | 布袋尊的恩宠 | Grace of Hotei | 布袋尊の恩寵 | 视自动恢复体力累积次数使造成伤害增加 | `0xF51E` | `unchanged` |
| `0x0347` | 稻荷神的恩宠 | Grace of Inari | 稲荷神の恩寵 | 属性附武伤害 (+18.0%) | `0x4705` | `unchanged` |
| `0x419F` | 八幡神的恩宠 | Grace of Hachiman | 八幡神の恩寵 | 弓伤害 (+30.0%) | `0x0F5D` | `unchanged` |
| `0xDB40` | 九头龙的恩宠 | Grace of Kuzuryu | 九頭龍の恩寵 | 不消耗使役符 (+20.0%) | `0x00EC` | `unchanged` |
| `0x9907` | 天照大神的恩宠 | Grace of Amaterasu | アマテラスの恩寵 | 承受的伤害减半（无伤状态） (50.0%) | `0xC765` | `unchanged` |
| `0xFB19` | 素盏呜尊的恩宠 | Grace of Susano | スサノオの恩寵 | 多艺真髓 | `0xE2CD` | `unchanged` |
| `0x16E3` | 月读的恩宠 | Grace of Tsukuyomi | ツクヨミの恩寵 | 发扬阴阳术 | `0x8505` | `unchanged` |
| `0x5401` | 建御雷的恩宠 | Grace of Takemikazuchi | タケミカヅチの恩寵 | 对处于雷状态敌人的近距离伤害 (+35.0%) | `0x3D3D` | `unchanged` |
| `0x7033` | 迦具土的恩宠 | Grace of Kagutsuchi | カグツチの恩寵 | 对处于火状态敌人的近距离伤害 (+35.0%) | `0x35E2` | `unchanged` |
| `0x1986` | 志那都彦的恩宠 | Grace of Shinatsuhiko | シナツヒコの恩寵 | 对处于风状态敌人的近距离伤害 (+35.0%) | `0x8B9E` | `unchanged` |
| `0x167A` | 大绵津见的恩宠 | Grace of Owatatsumi | オオワタツミの恩寵 | 对处于水状态敌人的近距离伤害 (+35.0%) | `0xAE4B` | `unchanged` |
| `0xB148` | 祸津日的恩宠 | Grace of Magatsuhi | マガツヒの恩寵 | 伤害反映（负面效果数） | `0x0A47` | `unchanged` |
| `0xF4CB` | 天钿女的恩宠 | Grace of Ame-no-Uzume | アメノウズメの恩寵 | 流连若舞 | `0x5E16` | `unchanged` |
| `0x97D7` | 摩利支天的恩宠 | Grace of Marici | 摩利支天の恩寵 | 化身灵延 | `0x2A24` | `unchanged` |
| `0x4AE2` | 不动明王的恩宠 | Grace of Acala | 不動明王の恩寵 | 坚若盘石 | `0xDD84` | `unchanged` |
| `0x079E` | 伊邪那岐的恩宠 | Grace of Izanagi | イザナギの恩寵 | 祓禊 | `0x891C` | `populated_from_zero` |
| `0x04E3` | 伊邪那美的恩宠 | Grace of Izanami | イザナミの恩寵 | 近距离攻击伤害（常世内） (+40.0%) | `0xCA38` | `populated_from_zero` |
| `0x9F82` | 大山津见的恩宠 | Grace of Oyamatsumi | オオヤマツミの恩寵 | 近距离攻击伤害 (+14.0%) | `0xEB7A` | `populated_from_zero` |
| `0x80C8` | 经津主的恩宠 | Grace of Futsunushi | フツヌシの恩寵 | 蓄力攻击伤害 (+25.0%) | `0x3172` | `populated_from_zero` |
| `0x6ACB` | 思兼神的恩宠 | Grace of Omoikane | オモイカネの恩寵 | 不消耗使役符 (+30.0%) | `0x00EC` | `populated_from_zero` |
| `0x7C31` | 大国主的恩宠 | Grace of Okuninushi | オオクニヌシの恩寵 | 属性附武伤害 (+15.0%) | `0x4705` | `populated_from_zero` |
| `0x2A9D` | 建御名方的恩宠 | Grace of Takeminakata | タケミナカタの恩寵 | 武技伤害 (+20.0%) | `0xAF2C` | `populated_from_zero` |
| `0xE534` | 天手力男的恩宠 | Grace of Tajikarao | タヂカラオの恩寵 | 空手攻击伤害 (+300.0%) | `0xB489` | `populated_from_zero` |
| `0xFA1A` | 少彦名的恩宠 | Grace of Sukunahikona | スクナヒコナの恩寵 | 神宝掉落率 (+30.0%) | `0xE538` | `populated_from_zero` |
| `0xC275` | 琼琼杵的恩宠 | Grace of Ninigi | ニニギの恩寵 | 绝妙追杀 | `0xDF2E` | `populated_from_zero` |
| `0xEF90` | 猿田彦的恩宠 | Grace of Sarutahiko | サルタヒコの恩寵 | 使役强击之法 (+35.0%) | `0x8298` | `populated_from_zero` |
| `0x796E` | 牛头天王的恩宠 | Grace of Gozu Tenno | 牛頭天王の恩寵 | 敌人陷入{0}时赋予{1} | `0xC82F` | `added_in_pc30x` |
| `0xF351` | 爱宕权现的恩宠 | Grace of Atago Gongen | 愛宕権現の恩寵 | 忍神之道 | `0x240B` | `added_in_pc30x` |
| `0x1B55` | 藏王权现的恩宠 | Grace of Zao Gongen | 蔵王権現の恩寵 | 武神之道 | `0x1D29` | `added_in_pc30x` |
| `0x5C81` | 地藏菩萨的恩宠 | Grace of Jizo Bosatsu | 地蔵菩薩の恩寵 | 武技伤害（非地狱武技） (+20.0%) | `0x2F6E` | `added_in_pc30x` |

### 6.3 Inactive / Placeholder Rows (`3`)

- `0xCE0C` (`fixed_set_dummy`, `flag_0x0c = 0`, `fixed_cnt = 5`, `unlock_0x14 = null`): unnamed internal prototype row.
- `0x9FB1` (`grace_placeholder`, `flag_0x0c = 0`, `fixed_cnt = 0`, `unlock_0x14 = 0x7BB0`): 开耶姬的恩宠 / Grace of Sakuyahime / サクヤヒメの恩寵 (empty tiers).
- `0xA0A4` (`grace_placeholder`, `flag_0x0c = 0`, `fixed_cnt = 0`, `unlock_0x14 = 0x77A9`): 奇稻田姬的恩宠 / Grace of Kushinadahime / クシナダヒメの恩寵 (empty tiers).

---

## 7. Open / `unverified_live` Items for PC `3.0.2.0` Acceptance

1. **PC `3.0.2.0` encrypted `.text` execution (`inferred_302` / `unverified_live`):** Confirm live in PC `3.0.2.0` that no patch hotfix altered `fn_0314968` (mixed-piece counting), `fn_0317C68` (append-not-overwrite), or `fn_0715854` (`200` cap) relative to PC `3.0.1.0`.
2. **Same-item duplicate trap (`unverified_live`):** In live gameplay, verify whether equipping a higher-level base weapon before a lower-level `+` copy of the same `item_id` suppresses `special_count` as predicted by `0x0314B73` (`cmp eax, ebp; jge skip`).
3. **Parameterized `{}` labels (`proven_static` IDs, `unverified_live` UI text):** Exact runtime string formatting for `ord 329 +0x14` / `+0x20` (weapon/skill/ninjutsu IDs inside `{}` for sets such as `0x9007`, `0xC756`, `0x6C48`, `0x796E`).
4. **R4 → R5 edge cases (`unverified_live`):** Confirm live that Stone of Penance (`0x241E534`) and Purification/Conversion (`0x1EE2D8C`) flip bit 19 (`0x80000`) on fixed-set gear while leaving Graces unaffected, and that Soul Match (`0x2352670`) cannot turn an existing R4/non-`+` item into `+`.
5. **Cross-style Set+ (`0xCD36` Herald of Peace, `unverified_live`):** Confirm live that `5` `+` pieces (`4` + Yasakani) of Herald of Peace in the inactive style bank still grant `奥义两立（全）` (`0xAFD5`) in the active style.
