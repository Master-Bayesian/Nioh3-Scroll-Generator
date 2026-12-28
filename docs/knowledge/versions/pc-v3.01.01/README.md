# Nioh 3 PC v3.01.01 knowledge base

This directory records offline archive parity, save-format evolution, runtime offset shifts, and patch mechanics diffed strictly for **PC v3.01.01**, executable `FILEVERSION 3.1.1.0`, Steam build `27649325`.

- Research profile: [`data/game_versions/pc_v3_01_01.json`](../../../../data/game_versions/pc_v3_01_01.json)
- Executable SHA-256: `0C72E515813D2DA37F52497D124803A3172E9D3B2829075795505C81C40A5F06` (`81,269,216` B; `.text` `+16,896` B, `.rdata`/`.pdata` `+0x5000`, `.pdata` `+45` functions vs. `3.0.2.0`)
- Baseline profile: [PC v3.00.02 (`3.0.2.0`)](../pc-v3.00.02/README.md) and [PC v3.00.01 (`3.0.1.0`)](../pc-v3.00.01/README.md)
- Runtime constants anchor: `crates/nioh3-runtime/src/pc30001.rs`

See [Equipment in New Items](equipment-new-items.md) for the equipment marker, inventory refresh and recovery contract.

See [Temporary custom scroll encounters](custom-encounters.md) for the experimental mission-entry override and its evidence limits.

## Combat mechanisms and equipment optimization

Start with the [combat reference](combat-research.md), [optimizer migration checklist](optimizer-port.md) and [evidence index](combat-evidence.json). The [finite inventory](finite-loadouts.md) compares 384 physical choices. The [research tools](../../../../research/pc30101_combat/README.md) include an independent ranking check that runs without game files. These offline results apply to specified inputs and do not establish product or gameplay acceptance.

## Save format (`0x0301_0001`) and unchanged inventory offsets

- **Revision bump:** All 6 user/system save revision writer sites updated from `0x0300_0001` to **`0x0301_0001`** (`+0x08` header and `+0x15C` body). Save container framing (`0x9001B0` bytes, `0x158` header, `0x900058` body, magic `0x25111400`) is unchanged.
- **All 7 `UserLayout` fixed inventory offsets are unchanged (`+0 B`):**
  - `scroll_start`: `0x17_6F6E`
  - `storehouse_equipment`: `0x18_D9FA`
  - `equipment_start`: `0x27_0306`
  - `item_start(Held)`: `0x30_2AD2`
  - `item_start(Storage)`: `0x35_7A3E`
  - `inventory_key`: `0x36_E4C6`
  - `generation_serial`: `0x36_E4D2`
- **6 new TLV tags across 2 modified serializers** (`INV_ACTIVE_SAVE` `+36 B` appended after `0xAD86_91AB` / `0x7BF6_F8B4`, and `CHAR_SAVE` `+21 B`):
  - `INV_ACTIVE_SAVE` (`4 × 9 B` `u8` one-shot post-load migration flags at `I + 0x24629E..0x2462A1`):
    - `0x18ED_DBFB`: Crucible weapon migration (`0x11495B0` -> `0x1145A70`)
    - `0x55B6_FBC6`: Scroll `0xE618` Life effect renormalizer (`0x11496E0` -> `0x1146400`)
    - `0x2F68_115A`: Double-Grace save-load sanitizer (`0x1149F40` -> `0x11C2870`)
    - `0x40E5_7CFA`: Dual Hell-Skill + Enhanced-Skill cleaner (`0x1149E30`, clears `word[+0x12]` when `word[+0x10] != 0`)
  - `CHAR_SAVE` (`2` Shura Jade tags):
    - `0x23F0_34B1` (`u32`, `12 B` TLV after `0x6291_8096`): `merchant_spent` (`O + 0x5E7C`)
    - `0x1687_DC08` (`u8`, `9 B` TLV): one-shot Held Item `0x6A7F` sync flag (`O + 0x7397`, `0x114A080`)

## Runtime `Player` (`O`) struct shifts and Shura Jade `merchant_spent`

- **New `O` fields and shifted offsets:** Inserting `u32 merchant_spent` at `O + 0x5E7C` and `u8 shura_sync_done` at `O + 0x7397` shifts `O` offsets above `0x5E78`:
  - **`+0x08` shift:** `prestige_category_map` (`0x5ED0 -> 0x5ED8`), `prestige_bonus_map` (`0x5F10 -> 0x5F18`), `ctrl_lanes` (`0x6108 -> 0x6110`), `player_sequence` (`0x6338 -> 0x6340`), `player_glory` (`0x6344 -> 0x634C`), `current_clan` (`0x6348 -> 0x6350`), `clan_benefits` (`0x63A8 -> 0x63B0`).
  - **`+0x10` shift:** `player_level` (`0x6A50 -> 0x6A60`), Penance escrow fields (`0x7388/0x73A0/0x73C4/0x73E8 -> 0x7398/0x73B0/0x73D4/0x73F8`).
  - **Unchanged (`+0x00`):** `attrs` (`0x94`), `spirits` (`0x100`), `boon_spend_map` (`0x5E30`), `count_a` (`0x5E70`), `notification_pending` (`0x5E74`), `count_b` (`0x5E78`).
- **Shura Jade authoritative formula (`0x1E49780` / `0x23FBD9C`):**
  - Available War Realm Boon and Shura Merchant spendable balance is now `max(0, i32(count_a - merchant_spent - sum(boon_spend)))`.
  - Both Shura merchant spend paths (`0x24A2760`, `0x2506914`) increment `O + 0x5E7C` via `0x11495A0`; War Realm Boon upgrade (`0x1E4911C`) now deducts only the incremental delta (`new_cost - old_cost`) from Held Item `0x6A7F`; one-shot `0x114A080` (`0x1687_DC08`) syncs existing Held Item `0x6A7F` quantity to `available` on load.

## Offline archive diff (`archive_03.bin` & `archive_17.bin`)

- **`archive_03.bin` (`1,534` members, `lfm_order_03.bin` byte-identical):** `1,521 / 1,534` (`99.15%`) byte-identical to `3.0.2.0`; `63 / 66` repo-pinned tables (`resources.rs` + `catalog.rs` + `title_progress_30002.json`) are byte-identical, `0` schema/size changes, and **3 pinned tables** have same-schema data changes:
  - **`ord 282` (`item`, `9 / 3,785` rows):** Enables drop mask (`+0x84: 0x0 -> 0x380`), clears R0–R3 tier slots & `item_range`, and sets `+0xB0` bit 5 (`0x20`) on Samurai (`0x5C5F`) and Ninja (`0x1521`) `Yata Mirror`; clears `+0x84` bit 0 on 7 ammunition rows (`1834..1840`).
  - **`ord 901` (`effect`, `1 / 3,997` row):** Row `3950` (`0xE618`, Ethereal Scroll `Life`, tier 4): `base 50 -> 400`, `lo 45 -> 17`, `hi 43 -> 28`. Zero Grace, star, Hell, or Soul Core weight rows changed.
  - **`ord 1241` (`forge_recipes`, `2 / 1,063` rows):** Fixes parent-recipe link (`+0x14`) and Smithing Text ID (`+0x5C`) between Samurai (`0xE80E`) and Ninja (`0x4836`) `Aggrieved Sword & Shield`.
- **`archive_17.bin` (`920` members, `lfm_order_17.bin` byte-identical):** `30 / 33` catalog control bundles byte-identical; only the 3 `interface` bundles (`321`, `866`, `882`) changed with identical entry count (`4,322`). **0 diffs** across all resolved 3-locale game catalogs (items, effects, skills, enemies, scroll rules, soul cores, titles, guardians, hell skills, terrain names).

## Patch mechanics (`0x11C25A0` Double-Grace & Crucible 5-affix fix)

- **Double-Grace sanitizer (`0x11C25A0` + wrapper `0x11C2870`, 8 call sites):** Synchronizes `+0x0E & 0x02` against authoritative `ord 901` (`+0x1C & 0x02`) across all 7 slots; when `grace_count > 1`, deletes excess Graces in reverse slot order (`6 -> 0`, preserving the first Grace) and calls `0x202288(r9b=1)` to backfill if occupied count is below budget (or leaves purely deleted if above budget). Wired into `ShuraPurify`, Penance Stage 1/2/Receive/Preview/UI, Crucible migration, and one-shot save-load sanitizer `0x1149F40` (`0x2F68_115A`).
- **Crucible R5 5-affix fix:** `ShuraPurify` (`0x1EE8360`) now sets `AffixCtx+0x18 = 3` for Crucible weapons (`+0x18 & 0x100000`), and `affix_gen` (`0x202288` at `0x20252F..0x20254F`) counts slot `[0]` toward `locked_count` on non-set Crucible items (`template+0x154 == 0`), raising the append budget from `5` to `6`. One-shot `0x11495B0 -> 0x1145A70` (`0x18ED_DBFB`) migrates pre-existing Crucible weapons on load.
- **Locked-item manual defile:** UI-only filter change in 3 Shura UI functions (`0x1FFBE90`, `0x200BC84`, `0x208E714`); backend `ManualDefile` and `purified_r4_grace` (`bit 30`) remain unchanged.

## Verified `norm_eq=True` subsystem invariance

Whole-binary `.pdata` alignment (`240,772` vs `240,817` functions -> `109` true diff hunks) and normalized instruction diffing across `0x200000..0x2520000` (`23,768` equal-size functions) confirm **`norm_eq=True`** (semantically identical, aside from routine `O`-struct/RVA shifts) for:

- **Shrine Presets:** `PRESET_SAVE` (`0x113C120`), `PRESET_LOAD` (`0x11241A0`), `preset_write_slot` (`0x240F780`), `preset_apply_main` (`0x2406700`) — `20 × 0x80D0` layout and stamp `0x25061800` unchanged.
- **Soul Cores:** `core_temper_commit` (`0x0FE1DE4`), `core_temper_offer` (`0x235BBB8`), `core_purify` (`0x241A1E4`), `equip_core` (`0x241861C`).
- **Scroll Engine & Temper/Reroll:** `record_builder` (`0x03476C8`), `slot_normalizer` (`0x03479A4`), `scroll_finalizer` (`0x250456C`), `stage_one` (`0x2504844`), `grace_pool` (`0x202034`), `effect_roll` (`0x203420`), `bs_grace_temper` (`0x235B2B4`), `bs_commit` (`0x10FB508`), `grace_reroll` (`0x250AAA8`), `role_reconstruct` (`0x250B0D8`).

## Scope & acceptance boundary

All findings above are established by offline archive decoding and static binary differential analysis of the live-dumped `3.1.1.0` executable. Automated tests, synthetic saves, and offline parity do not constitute live-game write or cold-reload acceptance; live write verification on `3.1.1.0` remains tracked separately.
