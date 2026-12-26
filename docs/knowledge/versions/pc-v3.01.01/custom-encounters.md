# Temporary custom scroll encounters on PC 3.1.1.0

This opt-in experiment changes the roster consumed during mission entry. It keeps the owned record, original scene, search pool, preview RNG, generation, transfer and installation paths intact. It is specific to the [pinned PC build](README.md). The editor still starts in Standard mode.

## Playing a challenge

1. Select a scroll in the desktop editor and open the temporary mission controls. Wait for its preview. If you changed the ID or journey, preview the target again.
2. Choose **Custom challenge**. Select a cell, search for an enemy in any supported language and choose a result. The pool label identifies its source. The named presets select the tested Shuten Doji duel or 25 Tokugawa Yoshinobu with a one-second stagger. The other Shuten Doji remains selectable with a disappearance warning. Duplicate, remove or move waves, fill all 25 slots from the selection, roll a 1-to-5 boss rush or shuffle the current filter. The roll is a visible, undoable draft. Applying sends the ordered keys once.
3. Leave the default enemy level blank to follow the mission or enter any integer from 1 to 1,000,000. Select a slot to give that occurrence a different level. **Use default** clears just that slot. **Use default for all** clears individual levels. The side panel groups the same enemy at different levels separately.
4. For a 300,000 duel, choose **Duel Shuten Doji**, select **Set 300,000**, then choose **Native growth** or **Full growth**. Optionally give all enemies Wraith status, space out reinforcements, skip the wait after clearing a wave or raise the mission's recommended level. Turn off custom waves to change only the mission level.
5. Apply outside the mission and enter the matching scroll. Stop the override and leave the mission to return to normal. A copied roster already registered in a running mission can outlive the override. A hit counts a matching call, never the number of actors on screen.

Use offline. Journeys 4 and 5 both pass difficulty 4. Matching copies can be affected together. The existing optional rule control matches the seed and the capacity control matches seed and revision. Leave them off to change only the encounter. The first wave has three eligible points, so five simultaneous enemies can overlap. Unusual variants may lack models, AI, events or completion conditions in a scroll. The single-player guidance is advisory. No online-session detection or multiplayer compatibility is claimed. See the limited playtest results below.

## Editor recovery

Previewing the same target keeps the other mode's draft. Use **Restore original content** to reset it. Standard enemy and rule changes require a matching preview, just like Custom. A delayed cursor lookup cannot switch away from a newly edited draft. If the old override stopped but the replacement is unconfirmed, check its status before trying again. Status and Stop remain accessible in the empty editor, including after an inventory failure.

The installed-catalog browser replay in `verify-scroll-encounters.mjs` covers all three locales with offline replies, including an unknown stop, a second stop, an empty inventory, mismatched Standard input, a late selection and a failed replacement. The `Preview`, `Invalidate`, `Status` and stop actions in `ScrollEncounter` correspond to the editor's freshness checks and strict replacement gate. Reading a status is informational. It cannot authorize replacement.

## Why change the consumer

REA and Ghidra identified two independent paths. Original instructions and the bounded native replay below check their argument flow. All addresses here are image-relative and all offsets are hexadecimal unless marked otherwise.

- Natural generation at `23731E4` selects mode, terrain, roster and rules. The budgets in ordinals 888 and 942 are costs. For example, the five budgets 3, 3, 4, 4 and 5 cannot admit five cost-4 Tokugawa entries each. The legacy temporary editor also writes only the first member and shrinks the inner vector. Neither limit applies to the per-occurrence registrar.
- Scene setup at `24BE614` sends the original difficulty, revision and seed to `2373D14`. This path and the descriptor's `2373D58` independently derive terrain. Scene setup resolves the variant at +09 of ordinal 652/1180 and, when needed, the load parameter at +08 of ordinal 271. A later edit of descriptor +1F alone can disagree with that scene. Task construction and the additional 3501 task also use terrain. This is a plausible explanation for [issue 29](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues/29). The missing shrine has no independently isolated cause. All product modes keep terrain read-only. Terrain search stays available.
- At `24C0ADA`, `237331C` expands the mission input into a descriptor. At `24C0AF1`, the original call to `1E45A40` receives a manager, a descriptor and a mission ID. On a match, that call borrows a private stack header and immutable vectors. It performs its own two-level copy to manager +2BF0. On a miss, the same call receives the original pointer. Both paths call it exactly once and resume immediately after it. There is no resize, free or lifetime transfer of the caller's storage.
- For an active scroll mission, the registrar walks every inner vector. The new task path uses `1E0E80C`, `1E42A18` and `1E2299C`. Existing task IDs can take a reuse path. Start from outside the mission. The scheduler at `1E3D69C` consumes the manager copy. It emits a 12-byte queue record per occurrence, sorts by wave and assigns the elapsed-time thresholds. All custom entries use the base occurrence class. This avoids relying on extra co-op slots.

## State and transitions

The draft has four explicit scopes, `empty`, `waves`, `level` and `both`. Each toggle preserves the inactive part's draft and changes only its own membership. Empty cannot be submitted. The wire omits inactive fields.

The [model](../../../../spec/scroll_encounter/ScrollEncounter.tla) abstracts one replacement attempt and the associated group. `Editor.tsx` owns the draft and the asynchronous checks. `encounter.rs` in the protected crate resolves the installed data. `RuntimeMutationHost` owns installation, restoration and recovery.

| Current state | Event | Guard | Next state | Outcome |
| --- | --- | --- | --- | --- |
| Standard | Select challenge | Installed build and tables, localized catalog and matching preview | Draft | Preserve complete groups or require a new selection |
| Draft | Edit, undo, redo | Valid cell or explicit replacement | Draft | Ordered duplicates preserved. No native operation |
| Draft | Preview or invalidate | Actual seed, type, revision, journey and current record | Draft or stale | Late reads lose ownership. Stale starts are rejected |
| Draft | Apply | Closed request, supported build, known actors and original terrain | Status or rejected | `SCROLL_ENCOUNTER_INVALID`, `SCROLL_ENCOUNTER_UNSUPPORTED` or `SCROLL_TERRAIN_LOCKED` on failure |
| Status | Reply | No error or pending call, known state | Stop prior or ready | An unconfirmed stop or unknown owner blocks replacement |
| Ready | Start | Same snapshot, draft and resource epoch, process identity and signatures | Installing | `SAVE_VIEW_STALE` on ownership change. Install rank first when requested |
| Installing | Install readers | Switch enabled and site write attempted | Verifying | The group owns every attempted site before readback |
| Verifying | Read back | All writes confirmed or an install failed | Armed or rollback | A failed readback blocks new starts and hit counts until recovery |
| Armed or observed | Enter | Mission, seed, revision, difficulty, mode and terrain match | Observed on hit, unchanged on miss | Single original call, replacement on hit only |
| Observed | Resolve rank | Exact table, requested rank, terminal pair and active manager match | Observed | Edit only the returned rank pair |
| Observed | Spawn | Published vector and verified task, actor and level | Observed | Adjust only the matched initializer argument. Null inherits the mission |
| Observed | Rebuild | Full growth, exact call sites, table and registered actor | Observed | Use the full rank for three base stats only |
| Installing, rollback, active or recovery | Stop | Confirmed closed switch for paired readers | Detaching or recovery | Retain all handles on failed disarm |
| Detaching | Restore | Original site bytes read back or process exit confirmed | Restored or recovery | Restore in reverse order. Keep conflicts for retry. Status is unknown until confirmed |
| Any | Other event | Unsupported in current state | Unchanged | No additional write |

The model maps Preview, Status, StopPrior and Start to the editor, InstallReaders and Readback to group installation, Enter to registration, Spawn to actor initialization and Rebuild to base stats. Before any site write, a private allocation can be released locally. After a group attempts a site write, a readback failure leaves that site owned by the group. Close disables the shared reader switch. Restore covers both normal stop and failed installation. A stale pointer may remain in a retired allocation, but neither reader can reuse it after Close. A stop failure retains an explicit fault and blocks replacement even if the counters remain readable. Twelve deliberate faults cover freshness, terrain, confirmed prior stop, mission, rank, ownership, duplicates, stale binding, actor identity, growth, disarming and local rollback before the shared switch closes. Calls already in flight and the lifetime of game-owned actors are outside this finite model.

## Bounds and admission

The [versioned request schema](../../../../packages/contracts/scroll-encounter.v1.schema.json) supplies limits to the editor, desktop broker, protected worker and runtime. It is added to the installed PC3 profile only. The base protocol digest and legacy session format stay unchanged. The runtime also checks the supported executable, installed table identity, PID, creation time and original site bytes. Experimental bounds below describe tested representations. They do not certify every encounter in game.

| Field and mode | LegalRange | EngineSafeModdedRange | StorageCeiling | Source | ErrorCode | Consumers |
| --- | --- | --- | --- | --- | --- | --- |
| Standard | Existing tier-filtered replacements | Unchanged except terrain lock | Existing profile | Standard editor and worker | Existing errors | Legacy temporary session |
| Custom waves | Natural seed, pool, budget and eligibility | 1–5 ordered waves of 1–5 installed named keys, repetitions allowed | u32 IDs, observed task range 3000–3500 | Schema and ordinal 1155 | `SCROLL_ENCOUNTER_INVALID` | Editor, broker, worker, registrar |
| Enemy options | Natural group timing and flags | Whole roster Wraith switch, 0/60/180 tick spacing, optional zero wait | u8 flag, u32 ticks, f32 wait | Schema, `1E3D69C`, `7390C0` | `SCROLL_ENCOUNTER_INVALID` | Same, waves required |
| Mission level | Last knot 2600 raw / 2350 displayed | 2350–3950 displayed, with or without waves | u16 at the narrowest consumer | Schema, ordinal 1346 | `SCROLL_ENCOUNTER_INVALID` | Same plus rank lookup |
| Enemy levels | Inherit the mission | 1–1,000,000 displayed or null for each occurrence, waves required | u32 raw initialization input | Schema, ordinal 1346, `1E2A5BB`, `6F5D66` | `SCROLL_ENCOUNTER_INVALID` | Editor, broker, worker, spawn |
| Growth | Native low word | Native or full for requested ranks above 65535 | u32 raw input to selected calculations | Ordinal 294, `315898`, `315CB1` | `SCROLL_ENCOUNTER_INVALID` or `SCROLL_ENCOUNTER_UNSUPPORTED` | Worker, scoped growth lookup |
| Terrain | Original only | No replacement | u8 in descriptor | Protected admission | `SCROLL_TERRAIN_LOCKED` | All temporary profiles |
| Compatibility | Existing standard support | PC 3.1.1.0 with matching installed data | Revision 1 or 2, difficulty 1–4 | Native profile and selector | `SCROLL_ENCOUNTER_UNSUPPORTED` | Editor, host and session |

The renderer provides no raw position, role, selector, addresses or native bytes. Custom and standard enemy lists cannot be combined. A missing wave list preserves the entire incoming vector. A missing mission level preserves both manager rank fields. Neither omission means zero. A missing enemy key or malformed roster is rejected. Catalog roles are metadata for the challenge picker only.

## Native evidence

| Version | Field and byte or bit range | RVA or table evidence | Decoded meaning | Unknown outcome |
| --- | --- | --- | --- | --- |
| 3.1.1.0 | Input +00/+04/+06/+07, descriptor +1E/+1F/+30/+34 | `24BE614`, `24C0ACF`, `237331C`, `2373ED8` | Seed, raw u16 level, revision and difficulty. Compare mode, terrain, difficulty and seed on the descriptor. Mission must equal `CC96` | Pass through |
| Same | Descriptor +00..17 and +18..37 | `1E133A0`, `1E13344`, `1E132B0`, `EE60AC` | Three u64 vector pointers, then verbatim payload including rules, flags and original terrain. Only the vector and requested rank fields change | Preserve incoming bytes |
| Same | Group +00..17, +18, +1C, +20, +24..27, stride 28 | `2374B3C`, `2375147`, `1E0EE04`, `1E3D8CF`, `1E3D9AD` | Nested vector, u32 payload, f32 wait, u32 stagger, flag byte. Three padding bytes are ignored by native copy. Last linked ordinal 710 row supplies +00 and +06 bit 0. No link uses native -1 and clear flag. First wait is zero. Later waits use the preceding wave's first role 4/5 or ordinary default from parameters 2914/D13D/B042 | Reject invalid timing or unresolved parameter |
| Same | Entry +00, +04, +08, +0C, +0E, +0F, +10..13, stride 14 | `2374BAD..2374C90`, `2375438`, `EF6F40`, `1E0E80C`, `6F6680` | Sequential task ID from 3000, actor key, role, u16 mode selector, position, Wraith flag, base class 0 and three padding bytes. Ordinal 353 +10 selects the mode and +04 + 2 × wave index supplies the selector | Reject missing key, selector or position |
| Same | Role +15, position mask +00, terrain +02, point +03, exclusion +04 bit 0 | Ordinals 879/1383 and 159/855 | Prefer the current revision, then the other roster. A database-only actor uses an explicit ordinary role 0. Prefer least-used eligible points, then role compatibility. First wave uses points 1–3, later waves 1–8 | No inferred role from actor type. Reject unavailable layout |
| Same | Descriptor +28/+2C, manager +2C18/+2C1C/+2C38 | `237331C`, `5880CC`, `1E2A278`, `1E2A42C`, `6F5D66..6F5D89` | Raw and recommended dwords, active mission byte. Positive raw level reaches the combatant's +3A0 object at +34 | Preserve on missing level or identity mismatch |
| Same | Rank result +58..5B, 144 bytes total | Ordinal 1346, `586608`, `DD3B40`, `DD3DCF` | Raw/display u16 pair. The terminal lookup copies 2600/2350 for larger input. Replay the original store, then project just this pair on the caller's result if the active manager, request and source table match | All other requests keep the original result. No global table edit |

Ordinal 1155 has 1,163 rows. The two scroll rosters supply 554 distinct named keys. The challenge-only projection adds 541 named keys. Tokugawa Yoshinobu `41A50` has role 5. Shuten Doji `B68FA` has an expanded roster row with a zero difficulty mask. His other entry `65C66` is outside both rosters. A database name alone cannot establish spawnability.

The last two rank knots are (1000, 750) and (2600, 2350). Continuing that slope by one more interval gives a deliberately bounded experiment, raw = displayed + 250. A rank-only request never replaces enemies. Some attributes use separate coefficients read via `6F60A8`. Those coefficients remain at the last row. The level control makes no promise about proportional damage, loot, rewards, progression or menu labels.

## Combat level and growth

There are two independent settings. The temporary **mission level** changes the recommended value on entry and the manager's raw value together. It also affects enemies that inherit the mission level. **Enemy level** changes an individual actor during creation. A level 760 scroll can therefore host a level 300,000 challenge without passing a six-digit value to mission or reward consumers.

`enemy_levels` has one element per occurrence in wave order. Each integer is on the display scale. A null inherits the mission. The UI expands the roster default before sending the request. It omits an entirely blank list. The worker rejects an empty override, a missing roster or a length mismatch. A level follows the slot through a replacement and follows the copied enemy through a duplicate, duel or fill. A new preset or shuffle clears per-slot overrides and keeps the roster default. Changing the default preserves explicit overrides until **Use default for all** is selected.

Below 750, the installed display curve has gaps and plateaus. The worker finds the first positive raw rank reaching the requested display value. From 750 onward the raw rank is the requested level plus 250. Native growth uses the low 16 bits of the raw value for three base stats. A displayed enemy level of 65,285 still fits. The next one wraps to zero. For higher levels the UI shows both growth modes and the calculation input. It submits `growth: "full"` only when at least one requested rank exceeds 65,535. Native remains the default. One million is the upper experimental limit checked by the editor and bounded replay. It is not a claim of universal actor compatibility.

- The consumer at `1E2A5BB` calls `6F5790` with the actor, task, null and raw rank. The ordinary call's argument reaches R12D at `6F57BA`, then the positive-level branch at `6F5D66` stores the dword at actor → +3A0 → +34. A request never changes the mission rank to carry an enemy-only value.
- The registrar invalidates its old binding on entry. Only a matching copy publishes manager +2BF0 after the original call. Spawn requires the active manager, mode, terrain, difficulty, seed, matching vector, incoming manager rank, mission CC96, both copies of the task ID and the expected actor key. The task index selects the requested occurrence even for identical enemies. A missing rank passes through.
- At `315898`, the game loads the full rank through `6FC830` and `6FC818`. The HP, weapon attack and defense paths narrow that value at `69A35A`, `315C26` and `3142D2`. The opt-in consumer at `315CB1` restores the full input only for those nested calls to columns 2, 3 and 4 of ordinal 294. It checks all three return addresses, table holder, stride, header, active manager and vector, registered actor, key, stats owner, exact rank and incoming low word. Other calls keep the native input. The original lookup extrapolates beyond row 3533 at `1AEA8E2` using the last two rows.
- HP at panel +18 reaches the maximum at stats +50 via `25893C` and `25887C`. Panel +24/+28 form a pair of base attack values in each of six 0x40-byte records. Panel +1C8 supplies defense. The attack pair is not added together to predict hit damage. The narrow rank lookup at `6F6209` and other coefficients can still use the native curve. No direct damage multiplier is applied.

## Single-player observations

The following trials used the same scroll on PC 3.1.1.0 with its original terrain. The first four used the original PR build. The final two used development workers. The fifth used an earlier single-value input. The sixth used the per-occurrence array and full growth. All six stopped cleanly, and the original instruction bytes were read back. No multiplayer, all-wave clear, reward or settlement result is inferred.

| Trial | Observation | Limit |
| --- | --- | --- |
| Outside-roster Shuten Doji, `65C66` | Visible briefly. The task lost its actor after about 2.8 seconds | The first observer tracked the task's pointer only. The cause of removal remains unknown |
| Expanded Shuten Doji, `B68FA` | The player locked on and fought for over ten seconds. This is the duel preset | Only this variant and scene were confirmed |
| Tokugawa Yoshinobu, `41A50`, 5 × 5, 60 ticks | The game registered 25 tasks. Five first-wave actors were linked concurrently. The player saw multiple enemies attacking together | Later waves have scheduler replay evidence only |
| Recommended level 3000 | The active manager held 3250/3000. The linked actor retained 3250 | No evidence of proportional damage scaling |
| Enemy level 300,000, native growth | Actor rank 300,250. Growth input 38,106. Maximum HP 4,153,239 | A respawn after stopping in the same mission returned to rank 1010 and 289,562 HP |
| Enemy level 300,000, full growth | Actor rank and growth input 300,250. Maximum HP 31,416,214, base attack 784,790, defense 305,301. Six readings across 10.1 seconds agreed with the fixed-row replay | The mission stayed at 1010/760 in both enemy-only trials |

The player reported a club hit falling from tens of thousands to about 2,000 on the ordinary respawn and one hit above 170,000 in full mode. These are individual observations. There was no controlled comparison of move, defense, buffs or hit location.

## Reproducing the evidence

Use PowerShell 7, the project test environment with Unicorn, installed PC 3.1.1.0 files, and a private, fresh evidence directory. Set `NIOH3_BUILD_ROOT`, the shared `CARGO_TARGET_DIR`, `NIOH3_PC30001_EXECUTABLE` and test temp paths as in the repository gates. The script accepts an existing private post-loader section export. Its `manifest.json` must identify `file_version_text` and contain `sections` entries with name, hexadecimal RVA and filename. Both section digests are pinned by the script. No executable sections, labels, saves or session bytes are included in this repository.

```powershell
$env:NIOH3_REQUIRE_PC30001_TESTS = '1'
$env:NIOH3_ENCOUNTER_EVIDENCE = Join-Path $env:NIOH3_BUILD_ROOT ('deliverables/encounters-' + [guid]::NewGuid().ToString('N'))
$out = $env:NIOH3_ENCOUNTER_EVIDENCE
New-Item -ItemType Directory -Path $out
cargo build --locked --offline --manifest-path crates/nioh3-worker/Cargo.toml --bin nioh3-readonly-worker
cargo run --locked --offline --manifest-path crates/nioh3-pc30001/Cargo.toml --example check_catalog -- $env:NIOH3_PC30001_EXECUTABLE "$out/locales"
node --import tsx --test apps/desktop/tests/scroll-encounters.test.ts
node apps/workshop/verify-scroll-encounters.mjs
$env:NIOH3_ENCOUNTER_EDITOR_PROFILES = "$out/editor/profiles.json"
cargo test --locked --offline --manifest-path crates/nioh3-protected/Cargo.toml --lib encounter
./tools/check_models.ps1 -Model ScrollEncounter -Evidence "$out/tla"
./tools/run_python_tests.ps1 -ScriptPath tools/verify_scroll_encounters.py -ScriptArgument @($env:NIOH3_PRIVATE_SECTIONS,$out,"$out/rank.private.bin","--editor")
```

- The installed Rust tests project all named actors across both revisions and all four internal difficulty values. The fake process verifies the exact group installation and stop paths, failed rollback ownership, retry after failed readback, an invalid switch and foreign bytes during stop. Paired faults fail the readback of the spawn, growth or registration site and the first switch close. They verify that all attempted sites remain attached until a retry disables both readers. The worker exports private test fixtures for the rank and growth tables and the fixed actor row only when the evidence directory is set. The base request rejects the extension.
- The [browser check](../../../../apps/workshop/verify-scroll-encounters.mjs) uses the built read-only worker's real catalog and preview. The save and operations are fixtures. It writes screenshots, a JSON receipt and the four submitted profiles. The installed test feeds those profiles through the real request schema and resolver, verifies the preview identity and roster order, then exports the resulting session fixtures. The native replay uses the protected test's actual emitted session code and pinned game instructions inside a bounded emulator with synthetic inputs.
- The [native check](../../../../tools/verify_scroll_encounters.py) covers 54 cases with the editor receipts. Seventeen rosters or levels each run with empty and reusable destination vectors. Six identity mismatches each run for three profiles. Two disabled groups exercise same-address reuse. The 25-member cases include normal, Wraith, 60-tick and 180-tick reinforcement lineups. Each activated 25 independent tasks. A mixed 3/1/2 roster includes both Shuten variants. Native wait, launch and advance run at `738AE0`, `7390C0` and `738C04`. A synthetic no-actor completion flag drives each clearance. Each case reaches the end callback once.
- Rank controls at 2601, 3250 and 4200 all returned 2600/2350 without projection. With projection the display values were 2351, 3000 and 3950, including repeated queries. Wrong manager, descriptor fields, rank or source table kept the terminal row. The original table and the other 140 result bytes stayed intact.
- The stat check uses the installed Shuten Doji row as a fixed input for every synthetic actor and a controlled 1.3 HP factor calibrated against the first two HP observations. It executes the native base-stat calculation through the defense store, checks all six attack pairs and the maximum HP update, and compares the results with a separate float32 calculation. The third live result agreed exactly. A copied key on an unrelated actor, inactive manager, stale group, unrelated column or caller and disabled readers preserve the native input.
- Stub boundaries include natural roster generation, heap services, database lookup, task storage, presentation, secondary decorators and completion. The scene check stops at the independent selector. The positive combatant assignment runs in isolation. These checks do not simulate gameplay, actor asset loading, a network session, repeated retries in the same scene, shrine creation, or mission rewards.

### Player experience parity

This is an owner request with no outside contributor scenario.

| Scenario | Intended visible behavior | Integrated result | Locale and evidence |
| --- | --- | --- | --- |
| Repeated boss | Select one actor and fill five full waves | 25 visible cells and 25 ordered request entries | Chinese, English and Japanese browser receipt |
| Non-roster variant | Find both names, distinguish their source and mix them | Separate high-pool and outside-scroll entries | Same locales, installed catalog |
| Mixed levels | Give position 8 of 25 level 3000, use 300,000 elsewhere, choose full growth | 3250 in the selected slot and 300250 in the other 24, native and full preview checked, undo preserves the level | Same locales and native replay |
| Level only | Disable waves and preserve native formation | No wave, Wraith or timing fields sent | Same locales, request assertions |
| Stale preview or status | Keep a pending or failed operation out of the success state | Stale or mismatched previews and inconclusive replies rejected | Same locales, delayed replies and synthetic inventory refresh |
| Terrain | Inspect original scene only | No editor write control and non-null requests rejected | All modes and protected admission test |

For live acceptance, first enter the unchanged scroll offline. Check the shrine, terrain, starting roster and exit. Repeat with one selected variant before filling the board. Check actual spawns, targetability, wave transitions, the last kill, settlement and a return to the unmodified mission after stop. Compare rank reads during entry, reinforcement and retry. Record a nonmatching mission as a control. Keep these checks separate from emulator evidence.
