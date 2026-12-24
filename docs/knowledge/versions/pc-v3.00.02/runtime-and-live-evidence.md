# PC v3.00.02 runtime and live evidence

Scoped to **PC v3.00.02** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, EXE SHA-256 `1756A19A31BAD186C96E5E2FBEFD4513AEAAA83A428CCA127B1E742ADA4C19F2`). The original baseline evidence in sections 1–6 comes from the packaged `0.8.18-beta.5` protected worker (`SHA-256 5b0955a245cdfd264741b21e0c4671037097f3344d062f1ba2b5f103b9e1f1ea`) against PID `31652` (creation FILETIME `134420738615162838`, module base `0x7FF72BF90000`) with compatibility consent (`nioh3-compatibility-consent/v1`) and verified save backups.

**Acceptance status: `ACCEPTED` (controlled live write + fresh-PID cold reload verified; `pc_v3_00_02_live_write_unaccepted` lifted for `3.0.2.0`).**

## 1. Read-only snapshot baseline

- Baseline RPC capture exercised `handshake`, `runtime.compatibility` (`inspect`), `runtime.status`, `runtime.character_snapshot`, and `runtime.inventory_snapshot` (plus rejected legacy `runtime.inspect`, which is absent from the packaged request schema).
- Postcheck read-only capture verified `reread_equal` across all `40` equipment pages covering every slot of the **`2,500`-slot held equipment array** (`0xF0`-byte records at manager offset `+0x10`). The two **scroll** containers (`ScrollAux` at `+0x1CA048` and `ScrollMain` at `+0x224A60`) are `400` slots each (`0xE8`-byte records).
- Runtime health returned `override_state: "stopped"`, `pending_remote_calls: 0`, and `safe_to_shutdown: true`.
- Owner backup hash (`75f2aca42b2fb45d6d00cfa1095aa160d289153300349672048c19e9617b5ba7`) matched before and after the run; the disk checkpoint inspected in postcheck had SHA-256 `58ffbdb3a7751157417d827cd3ab6cb4be2112e579ac8869189196d589c41c62`.

## 2. Live-write matrix and disk postcheck

Six permanent live writes succeeded immediately and returned `state: "verified"`; the temporary terrain override armed and stopped cleanly without an observed gameplay hit.

| Step | Operation | Target | Immediate live result | Later disk / memory postcheck |
| ---: | --- | --- | --- | --- |
| 1 | `runtime.character_edit` (currency) | Gold `+1` | **PASS** — `336,839,923 → 336,839,924` (Amrita unchanged `44,662,089,563`) | **Persisted** (`336,839,924` in live memory and disk save). |
| 2 | `runtime.character_edit` (item) | Held consumable `1434` Hozuki (`鬼灯果`, slot `53`) | **PASS** immediate write `5 → 6` (storage unchanged `9,328`); **carry-cap defect exposed** | Live and disk both read **`5`** (no overflow into storage; consistent with native clamp/consumption). |
| 3 | `runtime.character_edit` (equipment) | Slot `6` Bizen Osafune (`备前长船`, key `255670`, rarity `1`) | **PASS** — level `1 → 2` (`level_before_forge` remained `1`) | **Inconclusive** — slot `6` absent from later held inventory alongside `315` other keys (see §4). |
| 4 | `runtime.count_prepare` → `execute` → `status` | Scroll slot `0` (`0xE604`, seed `11`, serial `11329636`) | **PASS** — attempts `4 → 3`; only byte `+0x33` changed | **Persisted byte-exact** (flags `0x06800080`, state `04 04 00 03`). |
| 5 | `runtime.live_add_prepare` → `execute` → `status` | Scroll slot `4` (`0xE604`, seed `19028219`, serial `11370851`, level `180`, rarity `4`) | **PASS** — inserted with `4` attempts, count `24 → 25` | **Persisted byte-exact** (flags `0x06800082`, state `04 04 00 04`). |
| 6 | `runtime.equipment_add_prepare` → `execute` → `status` | Slot `452` Bizen Osafune (`备前长船`, key `255786`, serial `11370852`, level `3`, rarity `1`) | **PASS** insertion (`worn=false`, flags `0x00000082`); **preview bug** reported `worn=true` | **Inconclusive** — slot `452` absent from later held inventory (see §4). |
| 7 | `runtime.start_override` → `status` → `stop_override` | Scroll slot `4` terrain `251 → 163` | **PARTIAL** — armed (`armed_no_hit`) and stopped cleanly (`stopped`, `pending_remote_calls=0`, `safe_to_shutdown=true`) | In-game hit/terrain display and independent post-stop byte readback were not observed. |

## 3. Verified lifecycle findings

### Unrevealed scroll stage-one lifecycle (`0x06800082`)

- Both persisted `0xE604` scroll records lack the first-reveal mask `0x09000000` (high-byte bits `0x01 | 0x08`) and the extra-slot outcome bit `0x20000000`.
- Slot `0` carries lifecycle word `0x06800080`; newly inserted slot `4` carries `0x06800082`, differing only in the new-item bit `0x02`. This matches the native stage-one pickup state and the owner's observation of 未揭秘. No post-insertion reveal or finalizer transition was observed in this run.

### Held consumable `+0x100` carry-cap guard

- During the `0.8.18-beta.5` run, `item_quantity_limit` returned `u32::MAX` for items carrying `+0x18` flag `0x0020_0000`, allowing `1434` (carry cap `5`) to be written to `6`.
- In this repository checkout, `crates/nioh3-protected/src/item_kinds.rs` reads the held carry cap (`u32` at item template row `+0x100`) from installed archive `03` member `282` (PC `3.x`) or the shipped PC `2.x` item table, and `crates/nioh3-save/src/character.rs::item_quantity_limit` caps `ItemQuantityBounds::Held` by `carry_cap.unwrap_or(0).min(width_limit)`. This fix still requires live re-verification in a packaged build.

### Equipment-add preview `worn` bug

- Step 6 committed a valid record with acquisition counter `255786 → 255787`, serial counter `11370852 → 11370853`, and `0x11, 0x11` in both set-position words (`+0xE8/+0xEC`), so the committed slot correctly reads `worn=false`.
- The preview decoded an uninserted builder record whose set words are `0, 0`; because `equipment_is_worn` treats any value other than `0x11` as worn, the preview reported a spurious `worn=true`.

## 4. Equipment persistence forensics and save-role CLI note

- Between Step 6 and the postcheck snapshot, held equipment dropped from `608` to `292` records (`316` absent keys: `7` R1, `25` R2, `15` R3, `269` R4; none worn or locked; no new keys). Over the same interval, seven held smithing materials increased simultaneously (wood `+22,620`, iron ingot `+30,860`, leather plate `+17,828`, tamahagane `+18,156`, leather cord `+19,284`, lacquer `+11,680`, iron plate `+16,100`) while Gold and Amrita were unchanged. This strongly favors bulk dismantling and prevents using that checkpoint to judge equipment persistence.
- The worker CLI's explicit `--game-file-version 3.0.2.0` save-role selector registered the backup and checkpoint copies but rejected reads with `"PC 3 save requires the matching installed build."` Opening the same copies through the `3.0.1.0` PC 3 reader context against the installed `3.0.2.0` executable succeeded.

## 5. Round-2 controlled write and fresh-PID cold reload

Round-2 ran against the fixed protected worker (`SHA-256 453bdfaa4a9a951d288edc1afb71d7d640c634104524a13492599ce66108f4d7`) on PID `31652` (creation FILETIME `134420738615162838`), followed by a normal game save (`SAVEDATA.BIN` SHA-256 `a2d219fb6a5b594884761f89b9d02ddac32a1317d7ca21fbc00760bdfd145431`, changed from pre-Round-2 baseline `58ffbdb3a7751157417d827cd3ab6cb4be2112e579ac8869189196d589c41c62`), full process exit, and fresh restart on **PID `4956`** (creation FILETIME `134420912003549286`, `cold_reload_status: "FRESH_PID_VERIFIED"`).

| Check | Target / input | Round-2 live result | Saved disk & fresh-PID `4956` cold reload |
| --- | --- | --- | --- |
| Save-role CLI selector | `--game-file-version 3.0.2.0` | **PASS** — resolved `pc-v3.00.02-installed` and read the isolated save copy cleanly | **PASS** — `save.inventory` read `25` entries / `375` empty slots on saved copy (`a2d219fb...`) |
| `+0x100` held carry-cap guard | Hozuki (`1434`, `鬼灯果`, held slot `53`, storage slot `7`, limit `5`) | **PASS** — over-cap write `6` rejected (`OPERATION_FAILED`, limit `5`); valid write `5 → 4` held + `9,328 → 9,329` storage verified | **PASS** — shrine auto-refill restored `5/5` held + `9,328` storage (total `9,333` conserved) across save and PID `4956` reload |
| Locked equipment edit | Item `62765` (`大目付忍装束　头巾`, slot `39`, key `200606`, rarity `4`, `+30`, `locked=true`, `worn=false`, seed `21637`) | **PASS** — `Lv.170 → 171`, `level_before_forge` remained `170` | **PASS** — survived save and PID `4956` reload byte-for-byte (`record_sha256 a17a3d25d4f763e7be0159ea5f3b4c2cd07900b878530867c4edbcd570978b3f`) |
| `equipment_add` + lock | Item `37792` (`备前长船`, slot `2`, key `255787`, `Lv.180 +0`, rarity `4`, `seed=1`) | **PASS** — preview reported `worn=false`; committed and locked (`locked=true`, `worn=false`), all `5` active effects verified | **PASS** — survived save and PID `4956` reload with zero auto-dismantle (`record_sha256 66601762e4af097bcbd3bc8c2bac5f2d91d58069372c559a70320bcda3e2d139` matching Round-2 `added_final` and PID `4956` read; all `5` effects identical) |
| Carry-over totals & scrolls | Held inventory, currencies, Round-1 scrolls | **PASS** — `equipment_count = 293`, `items_count = 648`, `gold = 336,839,924`, `amrita = 44,662,089,563` | **PASS** — zero deltas across save and PID `4956` reload; scrolls `seed=11` (slot `0`, attempts `3/4`) and `seed=19028219` (slot `4`, attempts `4/4`) intact on disk |

The Round-1 bulk-dismantle gap (§4) is therefore resolved under controlled Round-2 conditions. Runtime health finished with `override_state: "stopped"`, `pending_remote_calls: 0`, and `safe_to_shutdown: true`.

## 6. Remaining open boundaries

Lifting `pc_v3_00_02_live_write_unaccepted` for `3.0.2.0` retains exact executable SHA-256 verification and all runtime safety checks (process identity, code/layout, ownership/bounds, verified backup, single writer, recovery receipts, and readback). The following boundaries remain open:

1. **Terrain override gameplay hit:** Armed and stopped cleanly only; an in-game drop hit with visible terrain change and independent post-stop byte readback was not separately triggered in gameplay.
2. **B1 `3.0.2.0` live capture and native generation:** Native scroll generation remains disabled on PC `3.x` (`data/game_versions/pc_v3_00_02.json` retains `product_enablement_allowed: false`).
3. **PC `3.0.1.0` status:** `pc_v3_00_01_live_write_unaccepted` remains in force for `3.0.1.0`.

## 7. PC 3.0.2.0 feature captures for the next release

These separate research receipts follow the read-only baseline on PID
`13120`, a normal game save and close, and a cold reload on PID `15144`.
They predate the integrated Workshop UI. The local capture set is
`v0822-live-captures`, receipts 01 through 06. Only redacted observations
are recorded here.

| Case | Live observation | Cold process observation |
| --- | --- | --- |
| E1 · Shura Blood Jade | Receipt 03 recorded +17. Both counters and statistic 330 went from 240 to 257. Held quantity was 137, paid 110 and available 147. The reported War Realm Boon screenshot is live UI evidence. Pending was still 1 immediately after the gain. | Receipt 06 retained 257, 137 held and 147 available. Notification pending cleared from 1 to 0. |
| E2 · Bug #5 | Receipt 04 verified one R5 level 200 scroll of type `0xD523` at slot 86. Occupancy went from 92 to 93. Both level fields read 200 and `val_9c=388`. The immediate receipt did not certify persistence. | Receipt 06 found the matching scroll at slot 86, both levels 200, rarity 5, `val_9c=388` and occupancy 93. The reported in-game challenge display remained 5/5. |
| E3 · Ordinary | Receipt 05 recorded the mode guard at `0x581910` and `0x5810E8` on key 805, 5 → 9 → 10 → 11 → 9 → 10. The first 10 awarded 59714 once. Lowering did not claw back the reward. Recrossing did not duplicate it. Category 41583 fame/rank/earned changed from 1185/23/1300 to 1215/24/1400. | Key 805 was 10. Claim 59714 remained acquired and 13368 absent. The same category totals persisted with spent 1270. |
| E3 · Defeat | Three `0xAE78E0` increments on existing key 38347 changed 17 → 20. Claims stayed at 466 until `0xA7F834` awarded 52438. Repeating evaluation left the total at 467. Category 29207 went from 1130/22/1200 to 1154/23/1300. | Key 38347 was 20 and 52438 acquired. The category retained 1154/23/1300 with spent 1174. The title reader reported 467 of 477 acquired. |
| E4 · Battle Preparation | Receipt 02 captured occupied Shrine preset 6 (zero-based index 5), level 639, seven attributes, two spirits and eight shared cores. | Receipt 06 compared the full `0x80D0` bytes and found **0 differing bytes**. This is one persistence observation. No Studio preset write or apply was exercised. |

Disk scope matters. `SAVEDATA00` and `SAVEDATA01` stayed unchanged.
The played slot `SAVEDATA02` changed. The game also updated
`SYSTEMSAVEDATA00` normally during save/close. The aggregate
`disk_saves_untouched` predicate was false. Runtime status was clean.

The [title policy](../../../engineering/TITLE_PROGRESS_EDIT.md) excludes 22
ordinary titles on eight side paths and keeps the production writer gated.
The [loadout contract](../../../engineering/LOADOUT_AND_PRESETS.md) permits
only reviewed single-family item creation in a selected save. Neither
research result establishes packaged UI acceptance.
