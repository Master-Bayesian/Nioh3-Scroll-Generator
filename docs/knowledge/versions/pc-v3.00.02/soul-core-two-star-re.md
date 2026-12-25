# PC v3.00.02 Soul Core Two-Star Complete Static RE (`FB-08`)

This note records the complete read-only static reverse-engineering proof on
**PC v3.00.02 (`FILEVERSION 3.0.2.0`)** for two-star Soul Core legality,
Shrine vs. Blacksmith tempering ownership, `word(record, 0x0C)` mutation rules,
R2 1-star temperability, empirical tester-save verification, and the resulting
Nioh3Studio Legal Edit (`合法修改`) fixes.

## Scope and Pinned Digests

- **PC `3.0.2.0` executable reference:** `Nioh3.exe` (`3.0.2.0`), 81,250,784 B, SHA-256 `1756a19a31bad186c96e5e2fbefd4513aeaaa83a428cca127b1e742ada4c19f2`
- **PC `3.0.2.0` live-dumped `.text` (`rva 0x1000`, 62,844,928 B):** SHA-256 `c255bb751b2336bc5a83b6a07c801a3ab0dcaf72918ea38c778c0effeef76704`
- **PC `3.0.2.0` live-dumped `.rdata` (`rva 0x3BF0000`, 12,531,712 B):** SHA-256 `202e35ebd7f2bc822772d093e452cdc4d64e1e314350425e46df507586cf1bb0`
- **PC `3.0.2.0` live-dumped `.pdata` (`rva 0x5198000`, 2,889,728 B, 240,772 records):** SHA-256 `7a288b795be84d42b97a16e1d35001bd8037a83d7dc00946805b3648d4ba47bf`
- **Installed game data archives:** `archive_03.bin` (`ord 66`, `ord 216`, `ord 282`, `ord 329`, `ord 483`, `ord 901`) and `archive_17.bin` (localized UI message bundles).
- **Decrypted player saves audited read-only:** `set1_SAVEDATA.dec` and `set2_SAVEDATA.dec` (`rev 0x03000001`, 579 Soul Cores and 1,358 non-Soul Core items combined).
- **Code under review:** `crates/nioh3-protected/src/pc30001_lifecycle.rs`, `crates/nioh3-protected/src/pc30001.rs`, `crates/nioh3-save/src/character.rs`, `apps/workshop/pc3-equipment-edit.ts`, `apps/workshop/CharacterEditor.tsx`.

## Definitive Static Verdict (`[PROVEN_IMPOSSIBLE_STATIC]`)

`2 stars + word(record, 0x0C) == 0` on a PC `3.0.2.0` Soul Core is statically
unreachable across every drop, purification, enhancement, tempering, and
mutation path in the game binary.

## Complete Binary Findings (`PC 3.0.2.0`)

### 1. Shrine Soul Core Tempering vs. Blacksmith Tempering

- **Menu ownership is strictly Shrine (`神社` -> Manage Soul Cores -> Soul Core Effect Tempering):**
  - UI object `0x1F99498` (factory `0x1F9E10C`, action handler `0x1FFDD44`, offer refresh helper `0x206DBB4`) is opened exclusively by the Shrine menu dispatcher (`0x2547DA8 -> 0x2538DC4 / 0x2547778 -> 0x253A6FC -> 0x1F9E10C`).
  - Confirmation prompt `0x057BBB55` (`0x1FFE15E`) spends **Soul Fragments (`常世的残思`)**, mutated via `0x23E3D4C` (`dword ptr [[4EB50D0] + 0x20]`).
- **Live offer-acceptance commit chain (`0x1FFDD44 -> 0x1FFE242 -> 0xF9E650 -> vtable 0x3DB14A0[+0x10] = 0xFFC610 -> 0xFE19C0 / 0xFE1AE4`):**
  - Even accepting an initial offer on a fresh `word(record, 0x0C) == 0` Soul Core without clicking Refresh runs `0xFE1AE4`:
    1. Resolves live Held (`0xF0` stride) or Storehouse (`0xE8` stride) record `rdi` by 64-bit serial (`0x0FE1B09..0x0FE2199`).
    2. Writes `effect_id`, clamped `roll <= 100`, and synchronizes `slot[+0x0E] & 4` directly from `effect[+0x20] & 8` (`0x0FE21D5..0x0FE2228`).
    3. Executes inlined whole-record renormalization (`0x0FE222C..0x0FE22D6`, `0x347604` -> `0x347908` across slots `0..6`) using `value_level = word[rdi + 6] + (grade >= 5 ? param(0x98FE)[10] : 0)`.
    4. **Unconditionally executes `0x0FE22D8: inc word ptr [rdi + 0x0C]`** before deducting Soul Fragments via `0x23E3D4C` (`0x0FE2353`).
  - Clicking Refresh (`0x1FFE2CA -> 0x235482C`) also executes `0x2354856: inc word ptr [rbx + 0x0C]` and deducts Soul Fragments (`0x2354865`).
- **Unreferenced / LTCG-inlined copy `0x2354878`:**
  - Whole-binary scan confirms `0` direct calls, `0` `.rdata` pointer refs, and `0` RIP-relative `lea` refs to `0x2354878`. Its body (`0x2356D98` lookup, `0x2355044` cost, slot/star write, `0x347604` renorm, `0x2354929: inc word ptr [rdi + 0x0C]`, `0x23E3D4C`) is the out-of-line copy LTCG-inlined into `0xFE19C0`/`0xFE1AE4`.
- **Blacksmith Tempering (`0x25691A8 -> 0x256E5FC -> 0x2357328 -> 0x10FABF8`) excludes Soul Cores and never writes `+0x0C`:**
  - `0x25691A8` (`0x2569224..0x2569239`) restricts tempering strictly to `mode ∈ {1, 2, 3}` and rejects `mode == 9` Soul Cores.
  - Ordinary Blacksmith offers (`0x2357374`) reject all star effects at `0x2357542: test byte ptr [rbx + 0x20], 8; jne`.
  - Blacksmith commit (`0x10FABF8`) runs `0x347604`, spends Gold (`0x57F8E4`) and materials (`0x235717C`, `0x11C5278`), and never modifies `+0x42` (star bit) or `word(record, 0x0C)`.

### 2. Offer Generator (`0x2357FF4`), Discovery Gate (`0xA845B0`/`0x5832A0`), and Roll Lottery (`0xA1D9A4`)

- `0x2357FF4` seeds its RNG from `word [record + 0x0C] + dword [record + 0x20]` (`0x235832B..0x2358338`), rejects `effect[+0x1C] & 0x200 != 0` (`0x2358218`), and hard-caps stars at `2` (`0x2358242..0x2358254`).
- **Save-history discovery gate (`0xA845B0` / writer `0x5832A0`):** When `effect[+0x1C] & 0x100 == 0`, `0x2357FF4` calls `0xA845B0([4EB50D0], group_key)` (`0x2358235`) checking `byte [entry + 0x13] != 0` in `[[4EB50D0] + 0x68E0]`. `0x5832A0` marks `byte [entry + 0x13] = 1` for every slot's `group_key` whenever a Soul Core is acquired; all 118 Soul Core star rows (`+0x1C == 0x40`) are dynamically unlockable progression offers rather than static exclusions.
- **Weight columns & roll lottery:** Across all 126 `mode == 9` templates in `ord 282`, `item[+0x15C]` uses columns `54` (123 cores), `55` (Kappa), `56` (Mujina), and `57` (Gaki dummy), all sharing the exact same 288 nonzero effects (`118` star + `170` non-star, `0` membership diffs across `R0..R5`: `R0: 0`, `R1: 0`, `R2: 63`, `R3: 63`, `R4: 118`, `R5: 118`). Offer rolls are generated via `0x23583CD: call 0xA1D9A4(grade, 0)` (standard two-draw rarity roll window `[ord66+0x1C, ord66+0x20]`).

### 3. Exhaustive `+0x0C`, Soul Fusion, Purification, and Drop Proofs

- **Whole-binary `+0x0C` census:** Across 62.8 MB `.text`, `inc/dec word ptr [... + 0x0C]` occurs only 8 times (`0x0FE22D8`, `0x2354856`, `0x2354929` for Soul Cores; 5 scroll reroll sites). Across all 526 functions referencing the 12 core record accessors, **0** post-birth functions reset, clear, or decrement `word(record, 0x0C)` (only birth constructors `0x34762C` and `0xA50BAC` zero-initialize new records).
- **No Soul Fusion / Affix Inheritance:** PC `3.0.2.0` has only three Shrine Soul Core operations — Level/`+Value` Enhancement (`0x2353B9C`, calls `0x3475DC -> 0x347604`, never touches affixes/stars/`+0x0C`), Effect Tempering (`0x1FFDD44`/`0xFE19C0`), and Resting Rites (`0x23542A8`).
- **Soul Core Purification (`0x24165E0`) vs. Shura Purification (`0x2416490 -> 0x1EE400C`):**
  - `0x2416490` explicitly skips `mode == 9` at `0x241650B..0x2416519`, so `0x1EE400C` never runs on Soul Cores.
  - Defiled Soul Cores (`flags & 0x400`, `mode == 9`) are purified solely by `0x24165E0`, which only clears defiled bit 10 (`0x4B4B24`) and updates max-seen Soul Core level/`+value` stats (`0x240577C`), never altering affixes, stars, or `+0x0C`.
- **Fresh drops (`0x202288`, `0x59C2BC`, `ord 483`):** All 4 append-mode (`r9b = 1`) callers of `0x202288` exclude `mode == 9`; `0x59C2BC` caps fresh Soul Core stars at `ord 66 + 0x54` (`0` for `R0..R2`, `1` for `R3..R5`); `0 / 126` Soul Core templates have a star innate and `0 / 16` Soul Core rows in `ord 483` declare `>= 2` stars.

### 4. R2 1-Star Soul Core Temperability

- `0x2054B50`, `0x20915F4`, and `0x1FFDD44` impose no `grade >= 3` filter on Soul Core tempering, and `0x2355004`/`0x2355044` explicitly price `R2` (`11,250` refresh / `15,000` accept).
- An `R2` Soul Core has 3 occupied slots (`slot[0..1]` innates blocked by `0x1FFDF45: cmp eax, 2; jb`, leaving `slot[2]` temperable) and 63 star effects in `ord 901` with `rarity_weight[2] = 0.5 > 0.0`.
- Therefore an `R2` Soul Core can legally hold **at most 1 star** via Shrine tempering (`word(record, 0x0C) > 0` + `shrine_offer(2)`), never on a fresh `+0x0C == 0` drop, and never `2` stars; `R0`/`R1` have 0 temperable slots and `0` eligible star effects.

### 5. Empirical Player Save Verification (`set1` & `set2`, 579 Soul Cores)

- **`set1_SAVEDATA.dec` (348 Soul Cores):** `5 / 5` (100%) two-star Soul Cores have `word(record, 0x0C) > 0` (`73, 109, 138, 199, 422`); `0` two-star Soul Cores have `+0x0C == 0`; `7` `< 2`-star Soul Cores have `+0x0C > 0` (including three with `rc = 1`); `0 / 1,157` non-Soul Core items have `+0x0C > 0`.
  - `[Held#1040]` (`0xD7A6` Demon of Pride, R5 Lv189 `+41`, `rc = 109`, 2 stars) stores innate `slot[0]` (`0x89CB`, `roll = 100`) at `val = 21` = `renorm(199)` (vs. `birth(189) = 20`), empirically confirming whole-record renormalization (`0x0FE222C..0x0FE22D6`).
- **`set2_SAVEDATA.dec` (231 Soul Cores):** `0` two-star Soul Cores, `3` rerolled 1-star Soul Cores (`rc ∈ {15, 20, 30}`), `0 / 201` non-Soul Core items with `+0x0C > 0`.

## Nioh3Studio Legal Edit Fixes & Auditor Disposition

1. **Bug A fixed (`crates/nioh3-save/src/character.rs`, `crates/nioh3-protected/src/pc30001.rs`):** `EquipmentPatch` carries an internal `reroll_count: Option<u16>` written to `+0x0C` by `patch_equipment()` (zero change to frozen wire JSON schemas). Whenever PC `3.x` `Equipment::patch()` (shared by Save and Live edit paths) performs a substantive edit on any Soul Core random slot (`mode == 9`, `index >= 2`, effect ID/value/roll changed — excluding lock/favorite/marker/level-only edits), it sets `patch.reroll_count = Some(word(record, 0x0C).saturating_add(1))`, mirroring `0x0FE22D8`.
2. **Bug B fixed (`crates/nioh3-protected/src/pc30001.rs`):** Whenever PC `3.x` `Equipment::patch()` performs a substantive random-slot edit or changes `level`/`rarity` on a Soul Core (`mode == 9`), it renormalizes all other valid occupied slots (`existing_id` known in `ord 901`, `existing_roll <= 100`) to `grade.value_level(level.min(STORED_LEVEL_CAP))` while preserving `effect_id`, `roll`, `role`, `star`, `fixed_marker`, `group`, `category`, and `skill_slot` (skipping out-of-range/unknown modded slots), matching `0x0FE222C..0x0FE22D6` so fresh R5 `CoreBirth` Soul Cores cleanly transition to `WholeRecordRenormalization` without mixed-lane `value_not_natural` findings.
3. **Bug C fixed (`crates/nioh3-protected/src/pc30001_lifecycle.rs`, `apps/workshop/pc3-equipment-edit.ts`, `apps/workshop/CharacterEditor.tsx`):**
   - `core_stars()` rejects stars on `R0`/`R1` (`StarBelowRarity`), accepts 1-star `R2` Soul Cores when `valid && all_offers && word(record, 0x0C) > 0` (`ShrineCoreReroll` -> `natural`), rejects 1-star `R2` with `word(record, 0x0C) == 0` (`StarBelowRarity`), and rejects Soul Cores exceeding their rarity's star cap (`R2` with `>= 2` stars, or `R3–R5` with `>= 3` stars) with `Finding::SoulCoreStarsExceedLimit` (`code: "soul_core_stars_exceed_limit"`, keeping `Finding::MultipleStars` for non-Soul Core equipment and PC 2.x legacy paths).
   - Frontend `maxStarMarkers(isPc30001, soulCore, rarity)` enforces rarity-aware PC `3.x` Soul Core caps (`R0/R1 => 0`, `R2 => 1`, `R3+ => 2`) with localized `0`-star limit copy across `zh-CN`, `en-US`, and `ja-JP`.
4. **Finalized strict auditor policy (Wave 3C — `crates/nioh3-domain/src/equipment.rs`, `crates/nioh3-protected/src/pc30001_lifecycle.rs`, `crates/nioh3-protected/src/equipment_rules.rs`, `apps/workshop/CharacterEditor.tsx`):**
   - `R3–R5` Soul Cores with `2` valid Shrine-offer stars and `word(record, 0x0C) == 0` are now strictly adjudicated as **`unnatural`** (`natural: false`, `unverified: []`) via `SoulCoreStarTransition::MissingRerollCounter`, emitting the single root-cause finding `Finding::SoulCoreTwoStarsWithoutReroll` (`code: "soul_core_two_stars_without_reroll"`).
   - `shrine_admits` matches `SoulCoreStarTransition::ShrineCoreReroll | SoulCoreStarTransition::MissingRerollCounter` so valid Shrine star offers do not emit spurious `NotInPool` noise alongside `soul_core_two_stars_without_reroll`.
   - Both `SoulCoreTwoStarsWithoutReroll` and `SoulCoreStarsExceedLimit` are hard invariant violations (`is_invariant_violation == true`), never downgraded to `unverified` by any `OpenHeldRoute`, conform to frozen `protected-response.schema.json` (`{ "code": string <= 64 }` with `additionalProperties: false`), and carry dedicated localized root-cause copy across `zh-CN`, `en-US`, and `ja-JP`.
5. **Soul Core crafting parity (Wave 3C — `crates/nioh3-save/src/character.rs`, `crates/nioh3-protected/src/equipment_rules.rs`, `crates/nioh3-protected/src/save_app/loadout.rs`):**
   - Internal `NewEquipment.reroll_count: u16` is written to `+0x0C` by `build_equipment_record()` (zero change to frozen wire JSON schemas).
   - `new_equipment_for()` sets `reroll_count = 1` for PC `3.x` Soul Cores whose random slots (`index >= 2`, valid `ord 901` star rows, no extra star flags) are in a Shrine-reroll-only star state (`(rarity >= 3 && star_count == 2) || (rarity == 2 && star_count == 1)`), and `0` otherwise.
   - Because `new_equipment_for()` already computes slot values via `Equipment::values(..., rarity, level, false)` (`grade.value_level(level)`, matching `WholeRecordRenormalization`), freshly crafted 2-star `R3–R5` Soul Cores and 1-star `R2` Soul Cores are byte-consistent with native Shrine-rerolled Soul Cores and audit as `natural` (`findings: []`, `unverified: []`) across both **Add New Equipment** (`save_app.rs`) and **Loadout Create Missing Items** (`save_app/loadout.rs`, whose `equivalent()` check ignores `+0x0C`).
