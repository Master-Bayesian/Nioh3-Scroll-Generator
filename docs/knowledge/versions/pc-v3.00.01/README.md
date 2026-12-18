# Nioh 3 PC v3.00.01 knowledge base

This directory records offline reverse-engineering, archive extraction, parity, and GPU-acceleration evidence scoped strictly to **PC v3.00.01** (DLC2), executable `FILEVERSION 3.0.1.0`, Steam build `27377563`.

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
| Stored / effective level cap | `180` (`0xB4`) | `200` (`0xC8`) | Flag `0x200000` still forces effective level `0`. Grade `5` adds `+10` to value level (up to `210`). |
| Roster role source offset | `+0x1A` | `+0x15` | Source role byte inside 24-byte roster rows. |
| Enemy roster tables | Single 487-row table | `487` (Rev 1) / `550` (Rev 2) | Archive 03 ordinals `879` and `1383`, 24-byte stride. |
| Skill index (`0x130`) | `1,101` × `192` bytes | `1,191` × `196` bytes | `2,383` hash buckets observed live read-only; 50 restricted keys joined to `effect_group` (up from 44). |
| Resource loading | Shipped PC 2.x bundles | Installed archive 03 / 17 | `crates/nioh3-pc30001` loads and hash-checks resources directly from the verified executable. |
| Container layouts | Relative to player root | Relative to `D = **(module + MANAGER)` | Equipment `0x10` (`2,500` × `0xF0`), Held `0x927D8` (`1,500` × `0xE8`), Storehouse `0xE7740` (`4,000` × `0xE8`), ScrollAux `0x1CA048` (`400` × `0xE8`), ScrollMain `0x224A60` (`400` × `0xE8`). |

## Status and known limits

- **Offline generation & search:** Implemented in `crates/nioh3-pc30001` and `crates/nioh3-worker/src/pc30001/` with PC3 ABI v3 fused GPU search (`research/native_pc3_search_abi.h`) across CUDA and DirectCompute.
- **Bounded parity:** B1 passed `8,179` Unicorn comparisons across `60` groups; B2 passed `2,205` comparisons. Both GPU backends achieved `0` mismatches against the Rust oracle in differential suites.
- **Open limits:** Four full B1 entry calls and `21` full B2 attempts stopped in offline emulation due to unmapped allocator/object-graph globals (see [evidence-register.md](evidence-register.md)). Read-only and offline results do **not** establish native mutation, full save-layout compatibility, online propagation, or product release approval; all gates for parameter comparison, native parity, save layout, and product enablement remain `false` in `pc_v3_00_01.json`.

## Documents

- [Scroll and equipment generation rules](scroll-and-equipment-generation.md)
- [Evidence register and parity limits](evidence-register.md)
