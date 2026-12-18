# PC v3.00.01 evidence register

Scoped to **PC v3.00.01** (`FILEVERSION 3.0.1.0`, Steam build `27377563`, EXE SHA-256 `C1FF753823564C55EFF9C5615737488EC62873B7BEEA64414E8E4A89508E2890`, `.text` SHA-256 `D411802DCE3CB16AAE3F8BAD61D4640FA342192620BD3037AD5FC42DFB80617D`).

## 1. Bounded offline emulation (Unicorn)

| Track | Result | Scope and notes |
| --- | --- | --- |
| B1 scroll core (`B1_UNICORN_PROOF.json`) | `8,179 / 8,179` passed (`60` groups) | Executes original PC `3.0.1.0` instructions against pinned section dumps and fixture registers; target `.text` compared byte-for-byte before and after. Does not prove full end-to-end record generation. |
| B1 full-call blocks | `4` attempts blocked (`3` unique entries) | Synthetic control fixture (`0xD523`, level `200`, Rev `2`, seed `0x1000000B`, grades `3/3` or `4/4`). See table below. |
| B2 equipment core (`B2_UNICORN_PROOF.json`) | `2,205 / 2,205` passed; `21` full calls blocked | Covers value/level caps, normalization, Grace/Hell predicates, restricted skill joins, smith/shrine/penance bounds. Negative control forcing cap `180` fails at effective level `181`. |

### Constrained B1 full-call attempts

All four blocked full calls faulted on RIP-relative reads of the unmapped game allocator global `0x4E36620` (followed by `+0x3F95F8` null-guarded loads when populated). The offline Unicorn fixture intentionally does not stub the game's allocator or object graph.

| Case ID | Function | 3.0.1.0 RVA | 3.0.2.0 RVA | 3.0.1.0 stop RVA | Cause |
| --- | --- | ---: | ---: | ---: | --- |
| `descriptor` | `build_descriptor` | `0x236E0C4` | `0x236F5F0` | `0x565E8` | Roster/rules path reaches allocator getter reading `0x4E36620`. |
| `canonicalize_r3` | `canonicalize` | `0x236E394` | `0x236F8C0` | `0x11BE55D` | R3 fixture reaches inlined allocator lookup reading `0x4E36620`. |
| `canonicalize_r4` | `canonicalize` | `0x236E394` | `0x236F8C0` | `0x11BA5F5` | R4 fixture reaches a second inlined allocator lookup reading `0x4E36620`. |
| `per_effect` | `per_effect_finalizer` | `0x24FF688` | `0x2500BB4` | `0x565E8` | Call at `0x24FF7B2` enters `build_descriptor`, hitting the same allocator getter. |

## 2. Read-only live table observation (`session_20261217_01`)

- All `43` profiled code windows and the three relocated data pointers (`0x48EB620`, `0x4EB3D40`, `0x4EBC120`) were confirmed read-only.
- Live manager table snapshots confirmed:
  - `0x130` skill index: **`1,191` rows/keys**, **`2,383` hash buckets**, SHA-256 `232aceb0297bc3982ae1f796e2f57e51b2f5f52d82c92ead0871534b5b31d672`.
  - `0x68` items: `3,785` rows; `0xC8` effects: `3,997` rows; `0x230` optional multiplier index: `3,120` rows; `0x718` bonus curve: `682` rows; `0x9B0` rarity table: `6` rows; `0x5A8` Hell skills: `43` rows.
  - `0xA80` Rev 1 enemy roster: `487` rows; `0xAA8` Rev 2 enemy roster: `550` rows.
  - `0xA90` / `0xAB8` positions: `160` / `192` rows; `0xAE8` modes: `7` rows; `0xAF0` rules: `367` rows.

## 3. PC3 ABI v3 GPU differential parity and benchmark

Tested offline on Windows `10.0.26200.0`, AMD Ryzen 7 7800X3D, NVIDIA GeForce RTX 4070 Ti SUPER (driver `596.36`, compute `8.9`), CUDA `13.3.73`, and FXC `/T cs_5_0 /O3 /Gis`.

- **Native self-test (`NATIVE_SELFTEST.json`):** `pass: true` (`750 ms`) covering legacy ABI 2/1 exports, ABI 3 probe for both ticket revisions, roster tails `487`/`512`/`513`/`550`/`4096`, blocked bits `31`/`32`/`63`/`64`, star/empty-bonus/R3-placeholder/R4-fill/branch-0/1/2/Wraith cases, exact overflow and capacity-zero handling, terminal flat `0xFFFFFFFF`, invalid-flag rejection, and earliest evaluation fault reporting.
- **Differential parity vs Rust oracle (`pc3_gpu_fused_differential`):** `0` mismatches across all `18` cells of `10,005` seeds (with Star off and on), `65,536`-trial raw sweeps, and `256`-seed composed witnesses (`62` mismatch-check lines per backend):
  - CUDA raw filter: `5 passed; 0 failed` (`116.41 s`); full evaluator: `5 passed; 0 failed` (`184.20 s`).
  - DirectCompute raw filter: `5 passed; 0 failed` (`92.76 s`); full evaluator: `5 passed; 0 failed` (`165.06 s`).
- **Benchmark (`BENCHMARK_REPORT.json`, `all_hit_hashes_and_cursors_match: true`, `9` cases):**
  - `cpu`: total median `1,895.77 ms` (`8,198` candidates sent to Rust).
  - `legacy-cuda`: total median `2,040.64 ms` (`0.93×`, `8,198` candidates).
  - `legacy-directcompute`: total median `1,990.78 ms` (`0.95×`, `8,198` candidates).
  - `cuda` (PC3 ABI v3 fused): total median `1,736.48 ms` (`1.09×` overall, `1,033` candidates); hard selective cases `A`, `B`, `C`, `rev1-A`, `rev1-B`, `mask2-A`, `mask2-B` achieved **`3.23×–3.50×`** speedup; `R4` was `0.22×` and `dense` (`1,026` hits) was `0.20×`.
  - `directcompute` (PC3 ABI v3 fused): total median `1,135.19 ms` (`1.67×` overall, `1,033` candidates); hard selective cases achieved **`22.31×–31.49×`** speedup; `R4` was `0.32×` and `dense` was `0.23×`.

## 4. Bounded scope limits

- Offline Unicorn blocks, differential GPU checks, and read-only memory captures do **not** prove live-game mutation safety, save-serialization equivalence, online shareability/propagation, or player acceptance.
- `pc_v3_00_01.json` keeps `parameter_tables_compared`, `native_parity_validated`, `save_layout_validated`, and `product_enablement_allowed` at `false`.
- For live-write evidence and remaining acceptance boundaries on the subsequent patch, see [PC v3.00.02 runtime and live evidence](../pc-v3.00.02/runtime-and-live-evidence.md).
