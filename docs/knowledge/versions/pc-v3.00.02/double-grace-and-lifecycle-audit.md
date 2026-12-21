# PC v3.00.02 double-Grace forensic audit, lifecycle, and state-machine verification

This document records the consolidated read-only forensic investigation of double-Grace equipment and scrolls, Stone of Penance escrow serialization, Shura defilement, scroll pool weights, and exhaustive state-machine verification across **PC v2.02 (`2.0.2.0`)**, **PC v3.00.01 (`3.0.1.0`)**, and **PC v3.00.02 (`3.0.2.0`)**.

## Evidence scope and pinned digests

- **PC `3.0.2.0` live-dumped sections:** `.text` SHA-256 `c255bb751b2336bc5a83b6a07c801a3ab0dcaf72918ea38c778c0effeef76704`, `.rdata` SHA-256 `202e35ebd7f2bc822772d093e452cdc4d64e1e314350425e46df507586cf1bb0`.
- **PC `3.0.2.0` `archive_03` tables:** `ord 901` (`3,997 × 216`) SHA-256 `cabf8044667c82aceecb9a6517b2450e1a92077ba97461c592561b518b61661d`; `ord 282` SHA-256 `b2ec71979b9df3bc4914a58d323b29d8b4a4ac0cecf04e5cf54111c3e940d6db`; `ord 329` SHA-256 `fd453582ac937d6d8adeef85aa334235913a412c9bdd5a19f86c3bdb990035b0`.
- **PC `2.0.2.0` historical `.text`:** SHA-256 `4cec8fb6ad867417a76df8201c1d4f54172443884910463c1953acad91ae6c29`.
- **RVA convention:** All instruction RVAs and record offsets are hexadecimal unless stated decimal. Default binary is PC `3.0.2.0`.
- **Claim grades:**
  - `[PROVEN_STATIC]` — verified directly against original x64 instructions and/or raw archive tables.
  - `[BOUNDED_NATIVE]` — executed via offline Unicorn emulation of original instruction bytes with controlled fixture stubs.
  - `[PROVEN_WITHIN_MODEL]` — verified to exhaustive BFS fixpoint (or TLC model checking) inside the declared abstraction.
  - `CONFIRMED_BINARY_BUG` — executed violation of an expected lifecycle property on original PC `3.0.2.0` machine code under fixture inputs.
  - `CONDITIONAL_ONLY` — requires an unproven historical, environmental, or anomalous-input precondition.
  - `[OPEN_OUTSIDE_MODEL]` — not excluded or closed by current static, emulated, or modeled evidence.

No private saves, account identifiers, or personal metadata are included in this document.

---

## 1. Executive verdict and four-case forensic summary

**Neither "all double-Grace items are cheated" nor "players always obtain them naturally" is supported by evidence.** No clean retail PC `3.0.2.0` sequence was found to produce a double-Grace weapon, armor piece, accessory, or scroll, yet genuine version-specific native defects and anomalous scroll transitions were confirmed.

| Case | Origin verdict | Strongest discriminator |
| --- | --- | --- |
| Borrowed tester helmets (`0701` / `0835`) | `LIKELY_MODDED` | Combine R3 forge traits (seed replay matches `0835` `[1]` `C341/88/99/00` exactly; `0701` roll `74` falls below the R4 promotion floor `90`) with R4 grade and a fifth Grace lacking `+0x0E & 0x02`. Provenance is unwitnessed. |
| Masked Appendix C rows (`001` / `002` / `014`) | `LIKELY_MODDED` | Fixed-set role bit (`+0x0E & 0x01`) sits on an unrelated ordinary effect at `[3]` while the actual template set sits unmarked at `[4]` (`0C/00`). Masked data prevents seed replay or writer attribution. |
| Community Black Fox Mask screenshots | `OPEN_UNPROVEN` | Displays Marici and Tsukuyomi across seven lines with a single Fukurokuju temper offer (consistent with normal one-draw `0x23576F0`). Screenshots cannot reveal `+0x0E` role bits or extra locks. |
| Confirmed PS5 Calamity scroll screenshot | `OPEN_UNPROVEN` | Owner-confirmed PS5 origin (no PC crossplay). Shows Lv.182 `3/4`, recommended `434`, lime-green title, two R5-only Deep Graces (`0x09DD` Oyamatsumi + `0x1D82` Takeminakata), and orange-star `奥义两立（刀）` (`0x079A` / `0xF9DD`) at line 7. All 22 weapon Mystic Dyads and all 36 Graces have `0` weight across all 64 `ord 901` columns in PC `3.0.2.0`; no PS5 binary or raw save is available. |

---

## 2. Equipment lifecycle and PC `2.02` vs PC `3.0.2.0` differences

### 2.1 Blacksmith forge cap (`[PROVEN_STATIC]`)

The traced retail Blacksmith forge UI caps selection at **R3** across all three binaries (`key 0xAA`, `SETNE AL; ADD AL, 2`):

| Build | Cap / init | Increment / commit | Transaction / check / construct |
| --- | --- | --- | --- |
| PC `2.0.2.0` | `0x115D9B0`, `0x2307A10–1E` | `0x22FDD2A–48`, `0x22EDB1E–2D` | `0x20C8870` / `0x20CD028` / `0x20C81E8` |
| PC `3.0.1.0` | `0x11EF9F0`, `0x2588091/9A` | `0x257E7AA–C8`, `0x256E62E–3D` | `0x23528DC` / `0x2357404` / `0x2352228` |
| PC `3.0.2.0` | `0x11F0C70`, `0x2589624–32` | `0x257FD42–60`, `0x256FBC6–D5` | `0x2353E08` / `0x2358930` / `0x2353754` |

The backend rejects `DL >= 5` (`0x20CD04D`, `0x2357429`, `0x2358955`), and `ord 66 +0x94` contains real material multipliers `[1, 2, 10, 50, 250, 0]` for R0–R5, so backend R4 construction exists even though the traced UI selector stops at R3. Older PC `2.02` documentation describing `0..4` as a UI menu range is overly broad.

### 2.2 Grace append guard: PC `3.0.2.0` vs PC `2.02` (`[PROVEN_STATIC]`, `[BOUNDED_NATIVE]`)

A direct `E8`/`E9` scan of PC `3.0.2.0` finds **36** direct callers of `0x202288` across **27** routines: **32** pass `r9b = 0` (fresh generation) and **4** pass `r9b = 1` (preserve/append: Shura `0x1EE4195`, Penance `0x241F8A3` / `0x241FE74`, and scroll local `0x25D6AA2`).

- **PC `3.0.2.0` (`0x20283F–854`):** Scans **all seven** `+0x0E` bytes for bit `0x02` (`test byte [rax], 2`) regardless of effect ID and skips Grace insertion if any slot is already marked.
- **PC `2.0.2.0` (`0x5581A5`):** Checks only whether the destination group word is empty, **lacking the 7-slot Grace guard**. In Unicorn on `0x55819B..5581C8` (and full `0x557F34` on accessory seed `0x00020001` carrying `BABD/02`), a second properly marked Grace (`CE68/02` / `16E2/02`) was successfully appended alongside the first.
- **Reachability limit (`CONDITIONAL_ONLY`):** The historical PC `2.02` accessory path runs through Stone of Penance (`0x1D688E7/F8` kind `0x2D32`, `0x218E3D5–44C`), which rejects R4 trials on cycles `2/3` and requires cycle `4` (gated by progression and entitlement bits `8` and `9`). Whether retail PC `2.02` players could satisfy cycle-4 unlock remains `[OPEN_OUTSIDE_MODEL]`. It applies only to accessories and cannot produce two Graces on helmets.

### 2.3 Shura defilement and purification (`[PROVEN_STATIC]`)

- `Eligible` (`0x1EE3F6C` / `0x1EE3F88`): rejects `b10` already set, subtype `0x2D32` (accessories), and mode outside `{1, 2, 3}` (scroll mode `0x12` is rejected).
- `ManualDefile` (`0x1EE44A0`): sets **bit 10** (`0x400`) and **bit 30** (`0x4000_0000`) via `0x4B4B24`/`0x1EE4538` (bit 30 suppresses R5 Grace reroll on purification).
- `RandomDefile` (`0x59CF87 → 0x2505AA8`) and `ConstructDefiled` (`0xA50615 → 0x34762C`): set **bit 10** only; bit 30 remains unchanged.
- `ShuraPurify` (`0x1EE400C`) via `ResolveExit` (`0x2416490`): promotes rarity (`d < 4` clamps `[3,4]`, `d == 4` floors `4`, `d > 4` retains), runs `0x25015B8` + `0x202288(r9b=1)` (`0x1EE4195`) only on strict rarity increase, sets Set+ (`bit 19`) for fixed sets even when bit 30 is set (`0x1EE41D1–EF`), otherwise rerolls the first marked Grace slot via `0x2506DB4` only when bit 30 is clear.
- `ShuraAbortCleanup` (`0x1EE43EC`): clears bits 10 and 30 and recomputes bit 2 (`+0x0E & 0x04` presence) without clearing bit 19.

### 2.4 Stone of Penance escrow and active consumers (`[PROVEN_STATIC]`, `[BOUNDED_NATIVE]`)

- **Escrow codec:** Original (`0x240FCAC` / `0x23F9800`) and preview (`0x240FEB0` / `0x23F99E0`) expand and restore compact slots across both PC `2.02` and PC `3.0.2.0` with exact mapping `D' = D`, `E' = E & 0x6F` (preserving `0x01` Set, `0x02` Grace, `0x04` Star, `0x08`, `0x20`, `0x40` lock; dropping only `0x10` familiarity and `0x80`). Unicorn verified `7,168` slot roundtrips across all four writer/reader pairs.
- **Stage-up behavior:** `0x241F65C` increments stage and rebuilds from `ORIGINAL` (not from the preceding preview), calling `0x202288(r9b=1)` (`0x241F8A3` / `0x241FE74`) even on already-R5 accessories. PC `3.0.2.0` blocks a second Grace via `0x202846`.
- **Active carried-stone consumers:** Progress (`0x598AA8`), rarity factor (`0x59CB64` indirect to `0xA507B0`), level/plus (`0x59B2EC` called by scroll drop `0xAD3DDA`), and reward scaling (`0x59ADD9`). No direct `+0x7388/+0x7389/+0x738C` reads were found inside affix/Star/Grace/Shura/forge lottery bodies.

### 2.5 Lossy unpack, Revenant control, and non-mod native quirks

- **Lossy unpack paths (`[PROVEN_STATIC]`, `[BOUNDED_NATIVE]`):** `0x2479039 → 0x24764CC` (equipment) and `0x247902A → 0x247671C` (scrolls) rebuild records from packed `(ID, capped_roll)` pairs without running `0x25073E4` to reconstruct role bit `0x02`. Reaching a persistent player-owned bag record from a real Grace source through these writers remains `[OPEN_OUTSIDE_MODEL]`.
- **Live Revenant control:** In tester sampling of `6/6` R4 Grace weapons dropped by Bloody Graves, `0/6` lost `+0x0E & 0x02` before or after reload.
- **Generic flag setters:** `0x2411FCC` (bit 1), `0x2413BBC` (bit 0), and `0x240E6CC` (bit 3) have zero direct `E8`/`E9` or tested RIP-relative LEA callers in `.text`/`.rdata`.
- **Native quirks that must NOT be misclassified as edits:**
  - `0x59D0C0` (PC `2.02`: `0x627BA8`) `[PROVEN_STATIC]`, `[BOUNDED_NATIVE]`: native indexing bug that indexes the physical slot array directly by the RNG ordinal instead of the filtered unlocked list, setting `+0x0E |= 0x08` on locked slot `[0]`.
  - PC `2.02` `0x551340` `[PROVEN_STATIC]`, `[BOUNDED_NATIVE]`: leaves slot padding (`+0x02/+0x03`, `+0x0F`, upper `+0x10`) uninitialized from stack residue; historical forge fixtures show matching `[0]`/`[4]` tails and `0x8C3F...0000803F` patterns. PC `3.0.2.0` `0x348940` zeroes `+0x08..+0x17`.

---

## 3. Scroll pools, same-seed Grace context, and confirmed PC `3.0.2.0` scroll bugs

### 3.1 Whole-binary weight pool census (`[PROVEN_STATIC]`)

PC `3.0.2.0` contains only three weighted random affix pools (`0x2045D4` has four callers total):
1. Ordinary / scroll 64-column matrix: `0x203430` (columns 59–62 for scrolls).
2. Grace pool: `0x202034` (plus Blacksmith temper `0x23576F0` single-offer Grace swap).
3. Hell pool: `0x2026CF → 0x20273F` (requires flag `0x10`).

Direct-ID tables (`ord 282` templates and `ord 483` authored rewards) bypass column weights, but across `ord 901` (`3,997` rows) all **22** weapon-specific Mystic Dyads, all **36** Graces, and all **277** rows with flags `0x0100`/`0x0120` have **zero** weight in all 64 columns. `ord 483` has only one scroll entry (row `385`, `0x1E82`, R3, `seed = 1`).

### 3.2 Same-seed preferred-Grace context proof (`[BOUNDED_NATIVE]`)

`0x2506370 → 0x202034` seeds exclusively from `seed & 0x0FFF_FFFF` (destination index is excluded) and checks preferred-Grace context (`0xB11A`):
- Synthetic R5 `0xD523`, `seed = 16867` (`0x2000_41E3`), 24 candidates (total weight `22,500`):
  - No preference → `0x09DD` (Oyamatsumi).
  - Preference `0xEB61` (Magatsuhi) with simulated `0xB11A = 150` misses `1500` (consuming one draw) → `0x1D82` (Takeminakata).

### 3.3 Three confirmed native PC `3.0.2.0` scroll bugs + load normalizer

1. **`R4 + ID 1 → Merge R5` leaves `ID 1` stuck on R5 (`CONFIRMED_BINARY_BUG`, 2 steps):**
   `0x236F2F4 → 0x25013A4` only invokes `0x2506370` when `old_grade == 3` (`0x25014B7`). Merging an R4 scroll carrying `ID 1` (`未完成的杰作`) with an R5 `0x56CE` donor raises `+0x30` from `04` to `05` while retaining `ID 1` and `bit 28 == 0` (Unicorn-verified for `rev1` and `rev2`).
2. **`1E82` / `516D` (`rev2`) R4 `ID 1 → Eye` empty-pool writeback (`CONFIRMED_BINARY_BUG`):**
   `0x250062C` raises `+0x30` from `04` to `05` at `0x25007C2` before calling `0x2506370`. Because early templates have an empty R5 Grace pool in `0x202034` (`AL = 0`), `0x236F118` unconditionally writes the mutated R5 record back with `ID 1` intact, `bit 28 == 0`, and pity incremented (`0 → 1`). Subsequent `Add_Revision` can push `ID 1` to slot 7 (`+0xC8`); retries only increment pity.
3. **`rev1` R4 `ID 1 → Merge R5 → Eye` downgrades R5 back to R4 (`CONFIRMED_BINARY_BUG`):**
   `0x25007A4..BD` clamps `Eye`'s target grade to `min(old + 1, 4 + (item+0x0F > 1)) = 4` for `rev1`, so executing `0x250062C` lowers `+0x30` from `05` to `04` while converting `ID 1` to R4 Grace `0x8CCC` (`+0x42 = 0x82`, `bit 28 = 1`).
4. **DLC2-gate load normalizer (`0x23E9E64 → 0x250000C`, `CONDITIONAL_ONLY`):**
   - Full disassembly resolves an earlier static ambiguity: `0x250003F` checks `row+0x182 == 0x12`, so valid scrolls **skip** the `0x516D516D` rewrite (only corrupt non-scroll rows are overwritten).
   - When `0x58129C(9)` (DLC2 / R5 entitlement) returns `false`, `0x23E9E64` loops over `400` records (`0x250000C` called `800` times vs `0` when `true`) and `0x25000A5` clamps `+0x30` from `05` down to `04` **without deleting slot 7**, natively creating a **7-slot R4 scroll**. If `ID 1` was still stuck on that scroll and one-shot `MigrationA` (`0x1148120`) had not yet run, `MigrationA` subsequently converts `ID 1` into one R4 Grace (not two Graces unless a preexisting Grace was already alongside `ID 1`).

---

## 4. Exhaustive state-machine verification and reproduction

The offline Python BFS verifier and companion TLA+ specification are checked into this repository:

- Exhaustive Python BFS model: [research/pc3_double_grace_state_machine.py](../../../../research/pc3_double_grace_state_machine.py)
- Regression test suite: [tools/tests/test_pc3_double_grace_state_machine.py](../../../../tools/tests/test_pc3_double_grace_state_machine.py)
- Formal TLA+ specification & negative controls: [spec/pc3_grace_scroll_lifecycle/README.md](../../../../spec/pc3_grace_scroll_lifecycle/README.md)

| Run | States | Transitions | Max depth | Fixpoint | Violated properties |
| --- | ---: | ---: | ---: | :---: | --- |
| `A 302 base` | `19,998` | `91,338` | `7` | yes | none |
| `A 202 base` | `21,276` | `95,866` | `8` | yes | none |
| `A 302 fault` | `24,420` | `110,864` | `19` | yes | `302 DOUBLE` (2-step control: `FreshDrop accessory_plain R4 → PenanceDeposit`) |
| `A 302 probe` | `71,434` | `358,002` | `9` | yes | `302 UNMARKED`, `302 DOUBLE` (`CONDITIONAL_ONLY`) |
| `A 202 probe` | `70,372` | `352,634` | `10` | yes | `302 UNMARKED`, `302 DOUBLE` (`CONDITIONAL_ONLY`) |
| `A 202 cycle4` | `25,272` | `115,794` | `20` | yes | `202 DOUBLE`, `302 DOUBLE` (`CONDITIONAL_ONLY`) |
| `B 302 base` | `5,814` | `35,182` | `9` | yes | `302 STUCK`, `302 DOWN`, `302 OVER` (`DOUBLE`/`UNMARKED`/`BOTH`: 0) |
| `B 202 base` | `2,480` | `14,704` | `10` | yes | `302 STUCK`, `302 DOWN`, `302 OVER` (`DOUBLE`/`UNMARKED`/`BOTH`: 0) |
| `B 302 fault` | `6,870` | `40,590` | `9` | yes | `302 STUCK`, `302 BOTH`, `302 DOUBLE` (2-step control), `302 DOWN`, `302 OVER` |
| `B 302 probe` | `20,256` | `126,838` | `10` | yes | `302 STUCK`, `302 UNMARKED`, `302 BOTH`, `302 DOWN`, `302 DOUBLE`, `302 OVER` |
| `B 202 probe` | `7,704` | `48,644` | `11` | yes | `302 STUCK`, `302 UNMARKED`, `302 BOTH`, `302 DOWN`, `302 DOUBLE`, `302 OVER` |

**`[PROVEN_WITHIN_MODEL]`** Zero clean retail sequences inside either baseline (`A 302 base`, `A 202 base`, `B 302 base`, `B 202 base`) reach `DOUBLE`, `UNMARKED`, or `BOTH` (`Grace + ID 1`). Both deliberate fault controls fail in exactly two steps. Every double-Grace witness requires an external/conditional precondition (historical PC `2.02` cycle-4 Penance on accessories, an already-unmarked Grace, a non-compact hole before a Grace entering `0x25067FC`, or an anomalous preexisting R3 Grace).

### Reproduction commands

```powershell
# Standalone BFS summary and expected-metric checks
./tools/run_python_tests.ps1 -ScriptPath research/pc3_double_grace_state_machine.py -MinimumFreeGiB 0

# Regression tests
./tools/run_python_tests.ps1 -TestPath tools/tests/test_pc3_double_grace_state_machine.py -MinimumFreeGiB 0

# TLA+ model and all 3 declared negative controls
./tools/check_models.ps1 -Model Pc3GraceScrollLifecycle
```

---

## 5. Product engineering implications (`Nioh3Studio`)

1. **`[P1]` Equipment role-bit sync (`patch_equipment` / `gear_patch`):** `crates/nioh3-save/src/character.rs` (`patch_equipment`, lines `1468–1549`) and `crates/nioh3-protected/src/pc30001.rs` (`gear_patch`, lines `527–574`) update `effect_id`, `group`, and `category` without updating `+0x0E` bits `0x01` (Set) and `0x02` (Grace) as native `0x25073E4` does. Writing a Grace onto an empty or ordinary slot produces an unmarked Grace (`0C/00` or `4C/00`), allowing in-game Shura/Penance (`0x202846`) to append a second Grace and routing tempering to the ordinary pool; overwriting a Grace/Set slot with an ordinary effect leaves stale `0x02`/`0x01` bits. Any change should go through the Explicit Contracts Engineering Gate (distinguishing natural vs unrestricted edit modes).
2. **`[P2]` Legality audit additions and false-positive guards (`crates/nioh3-protected/src/pc30001_lifecycle.rs`):**
   - Consider auditing role-bit consistency (unmarked Grace, stale `0x01`/`0x02` on ordinary rows, multiple Grace IDs).
   - **Must avoid false positives** on: locked slot `[0]` `+0x0E |= 0x08` (`0x59D0C0` / PC `2.02` `0x627BA8` native bug), PC `2.02` `0x551340` uninitialized slot padding (`+0x02/+0x03`, `+0x0F`, upper `+0x10`), and Shura bit `30` (`0x4000_0000` manual vs random defilement).
3. **`[P3]` Scroll lifecycle edge cases and prediction notes:**
   - Scroll audits and UI should tolerate `R5 + ID 1 (bit 28 == 0)`, `rev1` `R5 → R4` downgrade after `Eye`, and `7-slot R4` scrolls produced when `0x58129C(9)` is false.
   - `0x2506370` Grace outputs depend on the active preferred-Grace context (`0xB11A`) for the same seed (`16867`: `0x09DD` vs `0x1D82`).
   - Blacksmith forge documentation should reflect the R3 UI cap (`2.02`/`3.0.1`/`3.0.2`).

---

## 6. Open boundaries (`[OPEN_OUTSIDE_MODEL]`)

- **Big Sudama (`大魑魅`) exchange** — no unique player-item exchange handler bound statically (`.rdata` string hits map to `GetDiscoverDistanceSudama` and `ExchangeEnemyDropID` script helpers only).
- **`0x244D584` feature owner** — full-slot `0xA8`-byte importer writing to a separate `2 × 9` (`+0x98`) container; bag reachability is unproven.
- **PS5 executable and data tables** — specifically how the confirmed PS5 Calamity scroll obtained orange-star sword Mystic Dyad (`0x079A` / `0xF9DD`, zero weight in PC `ord 901`) below two R5-only Deep Graces on a green-titled scroll.
- **Indirect virtual dispatch, memory corruption/races, and online serialization anomalies.**
- **Historical PC `2.02` cycle-4 Stone of Penance unlock reachability** and **complete live drop-to-disk traces**.
