# Nioh 3 PC v3.00.02 knowledge base

This directory records compatibility, shifted runtime offsets, and live-write acceptance evidence scoped strictly to **PC v3.00.02**, executable `FILEVERSION 3.0.2.0`, Steam build `27435997`.

- Research profile: [`data/game_versions/pc_v3_00_02.json`](../../../../data/game_versions/pc_v3_00_02.json) (`approval_status: "candidate"`, `product_enablement_allowed: false`)
- Executable SHA-256: `1756A19A31BAD186C96E5E2FBEFD4513AEAAA83A428CCA127B1E742ADA4C19F2`
- Baseline profile: [PC v3.00.01 (`3.0.1.0`)](../pc-v3.00.01/README.md)
- Runtime constants anchor: `crates/nioh3-runtime/src/pc30001.rs`

## Relationship to PC v3.00.01 & parameter-table parity

PC `v3.00.02` retains the PC `v3.00.01` offline generation rules, compact revision offset (`+0x23`), context progress offset (`+0x28`), inlined immediate `46`, and archive-loaded parameter tables from the verified executable. Masked instruction matching and read-only live observation confirmed all `22` text sites, `5` `.rdata` constants, and `3` data pointers in `pc_v3_00_02.json`.

- **`archive_03` parity `[STATIC]`:** Between PC `3.0.1.0` and PC `3.0.2.0`, **`1,533 / 1,534` (`99.93%`)** mapped `archive_03` tables — including all generation, combat, curve, option, skill, set, and Grace tables (plus all `48 / 48` pinned `resources.rs` tables and `9 / 9` `optional_multiplier` shards) — are **SHA-256 byte-identical**. Only `ord 508` (`113 × 12`, `1,364` bytes, consumer `[OPEN]`) differs in `6` rows (`53, 54, 55, 106, 107, 108` vs `pc202 ord 423`).
- **Executable / `.text` scope:** On-disk PC `3.0.2.0` `Nioh3.exe` `.text` is SteamStub-encrypted, so instruction disassembly in the shared PC `3.0.x` mechanics and combat manuals below is verified on unencrypted PC `3.0.1.0` `.text` with byte-identical data tables on `3.0.2.0`. Table hashes establish identical pinned offline inputs and outputs under the same implementation; they do not independently prove unchanged executable code outside the `22` anchored sites in `pc_v3_00_02.json`. The equipment, Forge, Shura, Stone of Penance, and scroll lifecycle clusters in [double-grace-and-lifecycle-audit.md](double-grace-and-lifecycle-audit.md) were additionally verified directly against a live-dumped PC `3.0.2.0` `.text`/`.rdata` snapshot.
- Code and data RVAs shifted in the `3.0.2.0` executable; exact-version, hash-gated profiles are mandatory and PC `3.00.01` runtime addresses must never be applied directly to `3.00.02`.

## Scroll Paths

- [Player guide to all nine Paths](scroll-paths-player.md)
- [Effect IDs, modifier pools and guard calculation](scroll-paths.md)

## Shared PC 3.0.x mechanics & combat manuals

- [Scroll and equipment generation rules](../pc-v3.00.01/scroll-and-equipment-generation.md)
- [Scroll drops, painting, and lifecycle (`战界绘卷` / `画龙点睛` / `添画` / `合轴`)](../pc-v3.00.01/scroll-painting-and-rarity.md)
- [Ethereal weapons, gear rules, and Enhanced Martial Arts (`神宝` / `强化武技` / `地狱武技` / `八尺琼勾玉`)](../pc-v3.00.01/ethereal-weapons-and-gear-rules.md)
- [DLC2 endgame tables, Graces, Penance, and restricted skills (`恩宠` / `难行石` / `深层修罗`)](../pc-v3.00.01/dlc2-endgame-tables-and-graces.md)
- [Grace of Atago Gongen and Arts Proficiency damage (爱宕权现 / 琢技) — live Iai comparison](atago-gongen-iai.md)
- [Double-Grace forensic audit, equipment/scroll lifecycle & state-machine verification](double-grace-and-lifecycle-audit.md)
- [Soul Core two-star static RE (`FB-08`)](soul-core-two-star-re.md)
- [Combat and damage mechanics manual (`伤害公式` / `强化武技` / `地狱武技` / `精力伤害`)](../pc-v3.00.01/combat-damage-mechanics.md)
- [PC v2.02 → PC v3.00.01 / v3.00.02 combat and table diff](../pc-v3.00.01/pc202-to-pc30001-combat-diff.md)

## Shifted runtime addresses (3.0.1.0 → 3.0.2.0)

### Profiled text sites (`pc_v3_00_02.json`)

| Site | 3.0.1.0 RVA | 3.0.2.0 RVA | Change |
| --- | ---: | ---: | --- |
| `canonicalize` | `0x236E394` | `0x236F8C0` | Shifted |
| `completion_finalizer_wrapper` | `0x24FF3B0` | `0x25008DC` | Shifted |
| `descriptor_complete` | `0x236E1FB` | `0x236F727` | Shifted |
| `init_descriptor` | `0x1D7D4A8` | `0x1D7E728` | Shifted |
| `build_descriptor` | `0x236E0C4` | `0x236F5F0` | Shifted |
| `destroy_descriptor` | `0x1DA38D0` | `0x1DA4B50` | Shifted |
| `init_compact` | `0x1D7E630` | `0x1D7F8B0` | Shifted |
| `reset_compact` | `0x1DCF520` | `0x1DD07A0` | Shifted |
| `incomplete_record` | `0x250415C` | `0x2505688` | Shifted |
| `assemble_scroll` | `0x24FD98C` | `0x24FEEB8` | Shifted |
| `completion_loop` | `0x24FF4CC` | `0x25009F8` | Shifted |
| `per_effect_finalizer` | `0x24FF688` | `0x2500BB4` | Shifted |
| `effective_level`, `init_generation_context`, `generate_effects`, `playthrough_vector`, `effect_lookup`, `category_allocator`, `effect_weight`, `normalize_slot`, `bonus_count`, `lcg` | Unchanged | Same as 3.0.1.0 | `lcg` signature disp updated (`61 50 8C 04` → `61 60 8C 04`) |

### `.rdata` constants and data pointers (`pc_v3_00_02.json`)

| Site | 3.0.1.0 RVA | 3.0.2.0 RVA |
| --- | ---: | ---: |
| `one_over_65536` | `0x3EF6294` | `0x3EF72D4` |
| `hundred` | `0x3EF563C` | `0x3EF667C` |
| `twenty` | `0x3EF5168` | `0x3EF61A8` |
| `one_over_100` | `0x3EF5680` | `0x3EF66C0` |
| `one_over_1000` | `0x3EF5220` | `0x3EF6260` |
| `parameter_manager_pointer` | `0x48EB620` | `0x48EC640` |
| `playthrough_selector_pointer` | `0x4EB3D40` | `0x4EB4D40` |
| `mode_pointer` | `0x4EBC120` | `0x4EBD120` |

### Runtime globals and menu hooks (`crates/nioh3-runtime/src/pc30001.rs`)

| Constant | 3.0.1.0 RVA | 3.0.2.0 RVA |
| --- | ---: | ---: |
| `MANAGER` | `0x4EB3DA0` | `0x4EB4DA0` |
| `PLAYER` / `PLAYER_VTABLE` | `0x4EB40C0` / `0x4356FA8` | `0x4EB50C0` / `0x4357FE8` |
| `DISPATCH_OWNER` | `0x4EBC160` | `0x4EBD160` |
| `ENTITLEMENT` | `0x4EBC970` | `0x4EBD970` |
| `EQUIPMENT_MODE` | `0x4A3BB80` | `0x4A3CB80` |
| `CAPACITY_GETTER` | `0x236E4E8` | `0x236FA14` |
| `menu_detail_read` | `0x2525DC7` | `0x25272F3` |
| `menu_owner_slot` | `0x48F9F90` | `0x48FAFA0` |
| `menu_registry` / `menu_registry_vtable_slot` | `0x48FAC90` / `0x48FAC80` | `0x48FBC90` / `0x48FBC80` |
| `menu_registry_vtable` | `0x435F978` | `0x43609A8` |
| `menu_vtable` / `menu_parent_vtable` | `0x4336230` / `0x434ABF8` | `0x4336B80` / `0x434BFB8` |
| `menu_parent_vt_128` / `menu_parent_vt_b0` | `0x325140` / `0x21C50D4` | `0x325140` / `0x21C6600` |

## Current status

PC `v3.00.02` (`3.0.2.0`) has **accepted** controlled live-write and fresh-PID cold-reload evidence; **`pc_v3_00_02_live_write_unaccepted` has been lifted for `3.0.2.0`** while exact executable SHA-256 verification and all runtime safety gates remain enforced. Read [runtime-and-live-evidence.md](runtime-and-live-evidence.md) for the Round-1 forensics, Round-2 persistence and cold-reload matrix, and remaining open boundaries:

- Terrain override gameplay hit has not been separately triggered in gameplay (armed/stopped cleanly only).
- Native scroll generation remains disabled on PC `3.x` (`data/game_versions/pc_v3_00_02.json` retains `product_enablement_allowed: false`); B1 `3.0.2.0` live capture remains open.
- PC `v3.00.01` (`3.0.1.0`) retains `pc_v3_00_01_live_write_unaccepted`.
