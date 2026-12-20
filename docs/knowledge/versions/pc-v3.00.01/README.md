# Nioh 3 PC v3.00.01 knowledge base

This directory records offline reverse-engineering, archive extraction, parity, combat-mechanics, and GPU-acceleration evidence scoped strictly to **PC v3.00.01** (DLC2), executable `FILEVERSION 3.0.1.0`, Steam build `27377563`. Between PC `3.0.1.0` and PC `3.0.2.0` (`FILEVERSION 3.0.2.0`, Steam build `27435997`), **`1,533 / 1,534` (`99.93%`)** mapped `archive_03` tables (all generation, combat, curve, option, skill, set, and Grace tables; only `ord 508` differs in `6` rows) are SHA-256 byte-identical. On-disk `3.0.2.0` `.text` is SteamStub-encrypted, so instruction disassembly in these documents is verified on `3.0.1.0` with byte-identical data tables on `3.0.2.0`.

- Research profile: [`data/game_versions/pc_v3_00_01.json`](../../../../data/game_versions/pc_v3_00_01.json) (`approval_status: "candidate"`, `product_enablement_allowed: false`)
- Executable SHA-256: `C1FF753823564C55EFF9C5615737488EC62873B7BEEA64414E8E4A89508E2890`
- Subsequent build: [PC v3.00.02 (`3.0.2.0`)](../pc-v3.00.02/README.md)
- Historical pre-DLC2 baseline: [PC v2.02](../pc-v2.02/README.md), [PC v2.01](../pc-v2.01/README.md), [PC v2.00.02](../pc-v2.00.02/README.md)

## Key structural shifts from PC v2.02

PC `v3.00.01` cannot reuse PC `v2.02` code addresses, resource bundles, or descriptor layouts.

| Area | PC v2.02 | PC v3.00.01 | Notes |
| --- | --- | --- | --- |
| Code anchors | Baseline RVAs | All 22 text anchors relocated | 19 are `.pdata` starts; `effective_level` (`0x715854`) and `incomplete_record` (`0x250415C`) are leaves; `descriptor_complete` (`0x236E1FB`) is an in-body observation point. |
| `.rdata` constants | 6 float sites | 5 relocated, 1 inlined | `46.0` (`0x3C04474` in v2.02) is absent from `.rdata`; roll helper `0xA1D9A4` uses integer immediate `46` at `0xA1D9E5` and `0xA1D9EF`. |
| Runtime globals | `0x45B9E30` / `0x47514D0` / `0x4759910` | `0x48EB620` / `0x4EB3D40` / `0x4EBC120` | Parameter manager, playthrough selector, and mode pointer; validated read-only in session `20261217_01`. |
| Compact revision / context | `+0x22` / `+0x24` | `+0x23` / `+0x28` | Compact revision zero defaults to Revision `2`; context progress vector shifted to `+0x28`. |
| Playthrough selector arrays | `+0x48/+0x68/+0x88` | `+0x204/+0x224/+0x244` | Adds a fourth signed maximum entry in `playthrough_vector` (`0x2043C8`). |
| Stored / effective level cap | `180` (`0xB4`) | `200` (`0xC8`) | `bit 21 (0x0020_0000)` still forces effective level `0`. Grade `5` adds `+10` to value level (up to `210`). |
| Roster role source offset | `+0x1A` | `+0x15` | Source role byte inside 24-byte roster rows. |
| Enemy roster tables | Single 487-row table | `487` (Rev 1) / `550` (Rev 2) | `archive_03` ordinals `879` and `1383`, 24-byte stride. |
| Skill index (`0x130`) | `1,101` × `192` bytes | `1,191` × `196` bytes | `2,383` hash buckets observed live read-only; `50` restricted keys joined to `effect_group` (up from `44`). |
| Resource loading | Shipped PC 2.x bundles | Installed archive 03 / 17 | `crates/nioh3-pc30001` loads and hash-checks resources directly from the verified executable. |
| Container layouts | Relative to player root | Relative to `D = **(module + MANAGER)` | Equipment `0x10` (`2,500` × `0xF0`), Held `0x927D8` (`1,500` × `0xE8`), Storehouse `0xE7740` (`4,000` × `0xE8`), ScrollAux `0x1CA048` (`400` × `0xE8`), ScrollMain `0x224A60` (`400` × `0xE8`). |

## Status and known limits

- **Offline generation & search:** Implemented in `crates/nioh3-pc30001` and `crates/nioh3-worker/src/pc30001/` with PC3 ABI v3 fused GPU search (`research/native_pc3_search_abi.h`) across CUDA and DirectCompute.
- **Bounded parity:** B1 passed `8,179` Unicorn comparisons across `60` groups; B2 passed `2,205` comparisons. Both GPU backends achieved `0` mismatches against the Rust oracle in differential suites.
- **Open limits:** Four full B1 entry calls and `21` full B2 attempts stopped in offline emulation due to unmapped allocator/object-graph globals (see [evidence-register.md](evidence-register.md)). Read-only and offline results do **not** establish native mutation, full save-layout compatibility, online propagation, or product release approval; all gates for parameter comparison, native parity, save layout, and product enablement remain `false` in `pc_v3_00_01.json`.

## Documents

- [Scroll and equipment generation rules](scroll-and-equipment-generation.md) — Revision 1/2 rules, Calamity masks, R4 finalizer, GPU ABI v3, and updated §7 reconciling Enhanced Martial Arts (`map_0x38` + R4/R5 combat closure).
- [Scroll drops, painting, and lifecycle (`战界绘卷` / `画龙点睛` / `添画` / `合轴`)](scroll-painting-and-rarity.md) — native R3/R4 drop clamps, `画龙点睛` vs `添画` probability tables, `合轴` R5 reset, `0xBB7A1` seed-gate vs roster caveat, and R5 scroll star rate `50% → 30%`.
- [Ethereal weapons, gear rules, and Enhanced Martial Arts (`神宝` / `强化武技` / `地狱武技` / `八尺琼勾玉`)](ethereal-weapons-and-gear-rules.md) — all-gear green/star caps, static `0x1DBD9C4` (`map_0x38`) reversal (`353` legal arts across `16` melee families; `0x0606`/`0x6EB6` legal rolls vs combat dead rolls), R4→R5 upgrade paths, and 4-layer Enhanced vs Hell closure.
- [Set Bonus and Set Bonus+](set-bonus-and-set-bonus-plus.md) — fixed-set tiers, mixed-piece counting, and machine-readable tables.
- [DLC2 endgame tables, Graces, Penance, and restricted skills (`恩宠` / `难行石` / `深层修罗`)](dlc2-endgame-tables-and-graces.md) — 36-Grace matrix, level/`+value`/Penance tables, all `50` restricted accessory skills, held carry caps, scroll star weight columns, and `1,533 / 1,534` `archive_03` parity.
- [Combat and damage mechanics manual (`伤害公式` / `强化武技` / `地狱武技` / `精力伤害`)](combat-damage-mechanics.md) — `fn_068476C` output channels (`[r14+0x224]` Phys HP, `[r14+0x228]` Elem HP, `[r14+0x220]` Primary Ki, `[r14+0x250]` Yokai Max Ki), bucket stacking, `0xB6EC`/`0x2D09`/`0x4058`/`0xA784` (`ord 228`), and 16-family `bit 20`/`bit 21` breakdown.
- [PC v2.02 → PC v3.00.01 / v3.00.02 combat and table diff](pc202-to-pc30001-combat-diff.md) — `1,533 / 1,534` `archive_03` parity (`ord 508` sole delta), `0x7982` high-attack soft-cap, `0xD6A4`/`power90`/`set_bonus`/Grace/option diffs.
- [Evidence register and parity limits](evidence-register.md)
