# PC v3.00.02 runtime and live evidence

Scoped to **PC v3.00.02** (`FILEVERSION 3.0.2.0`, Steam build `27435997`, EXE SHA-256 `1756A19A31BAD186C96E5E2FBEFD4513AEAAA83A428CCA127B1E742ADA4C19F2`). All live evidence below comes from the packaged `0.8.18-beta.5` protected worker (`SHA-256 5b0955a245cdfd264741b21e0c4671037097f3344d062f1ba2b5f103b9e1f1ea`) against PID `31652` (creation FILETIME `134420738615162838`, module base `0x7FF72BF90000`) with compatibility consent (`nioh3-compatibility-consent/v1`) and verified save backups.

**Acceptance status: `ISSUES` — keep `pc_v3_00_02_live_write_unaccepted`.**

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

## 5. Remaining acceptance boundaries

Keep `pc_v3_00_02_live_write_unaccepted` until the following are closed or explicitly scoped out:

1. **Controlled equipment persistence:** Verify both an edited and a newly added item survive map travel and normal game save without intervening bulk dismantling.
2. **Fresh-process cold reload:** Close `Nioh3.exe` completely, relaunch `3.0.2.0`, reload the disposable save, and confirm all persistent edits survive.
3. **Terrain override gameplay check:** Observe an applied hit, changed terrain display, unaffected control scroll, and independent post-stop byte readback.
4. **Packaged fix checks:** Re-verify the `+0x100` held carry-cap guard and resolve the spurious `worn=true` equipment-add preview.
5. **Open research / CLI items:** Track the `--game-file-version 3.0.2.0` save-role selector error separately. B1 `3.0.2.0` live capture and a full-record replay adapter remain open (independent of live-write admission; keep native generation disabled on PC `3.x`).
