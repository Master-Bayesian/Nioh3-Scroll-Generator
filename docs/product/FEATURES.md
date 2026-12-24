# Product feature catalog

## [v0.8.23 local RC1](releases/v0.8.23.md) (unpublished)

- `LIVE-EQUIPMENT-ADD` (`FB-01`) automatically clears settled pending live-add locks (`verified` without `enhanced_skill_unverified`, `cancelled`, `rejected_before_dispatch`, `rejected_before_insertion`) and reconciles via read-only `runtime.equipment_add_status`, unblocking Loadout and Shura Blood Jade navigation while keeping active, uncertain, or unreadable locks fail-closed.
- `LEGAL-EQUIPMENT-GENERATION` (`FB-02`) refreshes both live character and save sources from the unified top Refresh control in `CharacterEditor` and omits the duplicate inner `SavePicker` reload button during live Universal Equipment Search.
- `EQUIPMENT-EDIT` (`FB-03`, `FB-08`) admits qualifying purified five-affix R5 Crucible weapons with preserved R4-only Graces (roll 0, clear defilement, exact Grace role bit) as `Natural` with slot 5 `Grace` role, a compact three-locale table pill, and the full explanation in the detail pane. Two-star Soul Cores with reroll counter `0` (`祟枭的魂核`) remain fail-closed (`unverified`) per [PC 3.0.2.0 static RE](../knowledge/versions/pc-v3.00.02/soul-core-two-star-re.md) pending live capture.
- Player Editor (`FB-04`) isolates Silabar Ingot container read/framing/flag failures into typed `ingot_ownership_state` and 6 closed `ingot_ownership_reason` values so Glory, Clans, and Soul Fragments stay editable while Silabar Ingot writes fail closed with localized reasons. Production `title_writer` remains `WriterCapability::Unavailable` while offline debug-session safety guards are hardened in `nioh3-runtime`.
- `LOADOUT-PRESETS` (`FB-05`, `FB-06`, `FB-07`) evaluates build-relevant equivalence, exposes 11 closed exclusion codes with localized per-row copy (zero raw enum keys), uses `武家` terminology in Chinese, and distinguishes `shortcut_counts_unavailable` from `unavailable_shortcuts` without per-slot unavailable noise on Shrine preset shortcuts.

## [v0.8.22](releases/v0.8.22.md) (published stable)

- Loadout supports inspection, export and import review for PC 3.0.2.0. Resolve ambiguous matches before preparing one item family in a backed-up save. Live inspection is read-only. Direct equip and preset apply/write are deferred. See the [loadout contract](../engineering/LOADOUT_AND_PRESETS.md).
- Player Editor keeps Title Progress read-only. Shura Blood Jade warns about stack-only changes and links to guarded synchronized gain. The [capture record](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md) documents the limits of live evidence.
- Equipment selection coalesces reads and limits diagnostic detail. R5 Grace guidance follows drop rules. Upgraded R3/R4 scrolls can retain inherited values.

- LEGAL-EQUIPMENT-GENERATION retains specified-item search by default. Under Add equipment, select universal search, choose a scope and generation settings, load available effects and start a bounded search. Set filters use localized names and piece counts. Continued passes can improve a result. Automatic continuation stops after eight passes or on no progress. Returning from review preserves settled results for the same source and query. Adopted groups retain all alternatives and mark matches. Recovered reviews show exact IDs when the original label scope cannot be verified. Display metadata never authorizes a write. Grace tier suggestions wait for equipment rule snapshots. Queued universal items require the verified owner at planning. A missing universal review permits status and cancellation only. Selecting a verified seed only populates the existing form. A separate queue action or native preview is required. Live preview requires mask 1 and matching stored fields. Hell routes, cores and unverified R5 weapon skill intent remain save-only. See [review and bounds](../../spec/affix_review/README.md). The isolated WebView2 workflow exercises the installed PC 3 catalog and a synthetic save. Live comparison and recovery have mock evidence only.

- Player Editor shows the remaining category budget before Prestige review and rejects unavailable or excessive amounts. Confirmation and uncertain-operation recovery are preserved. See `verify-prestige.mjs`.
- SCROLL-PREVIEW follows the highest observed played journey once per selected save. Level presets are heuristics. Manual and restored settings stay fixed until reset. Incompatible filters require explicit application. No unlock or Shura depth is inferred. See `scroll-defaults.test.ts` and `verify-pc30001-scroll-filters.mjs`. Packaged and live acceptance remain open.

## PC 3.00.01 / 3.00.02 compatibility

The [0.8.21 record](releases/v0.8.21.md) documents the published stable baseline.

### Changes in 0.8.21

- `SCROLL-ADD` clears stale assembly bytes on fresh PC 3 live records. `SCROLL-COMPLETION-PREDICTION` follows native prefix occupancy and checks the destination before painting. The read-only planner below shares the single-step transition and returns tied shortest paths within the selected limits.
- `EQUIPMENT-EDIT` and live equipment search share drop-rule diagnostics. Picker actions follow the equipment snapshots, preserve an eligible drop rule and never repeat dimmed rows. Before snapshots arrive, Grace names alone imply no specific drop rule. Offline coverage in `equipment-conflict-diagnostics.test.ts` and `wave-u4-equipment-ux.test.ts` excludes live-game acceptance.
- `EQUIPMENT-EDIT` distinguishes 32 Blacksmith Graces from natural pools. Legal mode rechecks fixed values before submission. Modded mode exposes raw values on seven slots. An item-local innate takes precedence over an unrelated Set with the same ID. See `pc3-equipment-edit.ts` and `pc30001_lifecycle.rs`.
- Player Editor combines read-only title progress and inline prestige review across nine categories. Skill Capacity places the five era tabs under Map and Exploration and provides an era dropdown for Mission Rewards. Title writes and One-Click Loadout remain deferred pending live evidence.

Earlier PC `3.0.2.0` work has accepted controlled live writes and fresh-PID cold-reload evidence for its tested operations, while PC `3.0.1.0` keeps its live-write warning and native scroll generation remains disabled on PC 3.x (`product_enablement_allowed: false`).
The PC 2.02 generation and live profiles remain isolated from the PC 3.x profiles.

## PC 3.0.2.0 offline corrections under review

- `EQUIPMENT-EDIT` and `LIVE-EQUIPMENT-ADD` share direct installed reads. One selection returns role pools, six comparison tiers and up to seven slot outcomes. Definition IDs and star membership are cached by role and resource revision. The legacy fallback has no compact call-count guarantee. A stale or unavailable result cannot establish legality. Generation, preview, confirmation and recovery retain their prior authority.
- `SCROLL-PREVIEW` and equipment pickers show one numeric interval, native color cues and stable ordinals for visually identical alternatives. Hidden search and editor controllers retain job and draft ownership. Inventory, backups and capacity reuse only matching session evidence. Refresh and protected writes bypass or invalidate display caches.
- Startup distinguishes a named archive 03 table failure from an unsupported executable. The two warnings may coexist. Unknown resource failures make no executable diagnosis. A qualifying Natural Crucible audit shows its localized five-affix explanation separately from pending findings.
- Offline verification uses `apps/workshop/verify-w2-perf.mjs`, the installed compact-selection regression and [read ownership model](../../spec/equipment_read_queue/README.md). Chromium fixtures cover six tabs and three locales. Native WebView2, packaged performance, live game behavior and comparative CPU measurements remain unverified.

- `SCROLL-PREVIEW` uses the stored level for fresh assembly. Replacement levels and R4 stage-one pairing remain separate. The installed synthetic save test covers seed 0x1912B0F0, stale review rejection and readback. E2 and E4 document one live insertion and cold reload on PC 3.0.2.0.
- `EQUIPMENT-EDIT` synchronizes fixed markers on changed identities only. A clean five-affix Crucible append window can be Natural with an informational note. This describes compatibility, without certifying an item's history. See the protected purification and Set movement regressions.
- Prestige reads the shared 26-rank title schedule for all nine categories. Only the earned budget remains editable. Runtime memory fixtures cover ranks, missing nodes and stale reviews. Index discrepancies still refuse equipment additions.

## Installed Scroll Search and Editor

The read-only shortest-path planner requires a verified PC 3.x context and installed resources. PC 2 retains single-step prediction. A plan belongs to one record, context, target set, lock mask and set of search limits. Changing inputs hides the result and invalidates queued work. Restorable painting residuals defer static exclusions to search. Search limits count discovered states including the root.

The picker keeps exact effect identities across filtering and folding. Left and Right collapse and expand variants. Worker candidate ranges take precedence. Installed fallback ranges cap the stored level at 200 before adding 10 for R5 and apply obtainable rolls and familiarity caps without changing the header. The installed and synthetic over-cap cases live in `pc30001.test.ts` and `effect-disambiguation.test.ts`. Light cards use the normal tier inks and the color switch also controls dots. Regression anchors include `scroll_route.rs`, `verify-scroll-completion.mjs` and `verify-font-scale.mjs`. Planner browser jobs are scripted. Packaged WebView2 and live-game acceptance remain pending.

PC 3.x Scroll Search and Editor identify distinct effect IDs with the same localized name in the picker scope using inline playthrough eligibility and native ID. Known installed effect tiers use a small color marker with an accessible label. Effects without a recognized tier have no marker. Ordinary Calamity generation reserves Slot 2 for Guidance. Search checks this position in the chooser and worker. Restricted Graces stay visible with an explanation based on the installed maps. The Editor preserves the original IDs in existing records. Special Rule values follow the native dispatch by qualifier, and terrain labels describe the installed variant's effects while keeping the exact variant ID for overrides.

The installed worker protocol and three-locale catalog checks cover the generation and presentation inputs. Packaged and live-game display acceptance are pending. See the [Scroll Paths notes](../knowledge/versions/pc-v3.00.02/scroll-paths.md) for the Slot 2 evidence.

## Skill capacity

The **Skill Capacity** tab reads the selected character save and shows capacity, held notes and scrolls, unexplained note units, map collectibles, exploration rewards, mission first clears, and Sudama exchanges. Its catalog and map calibration are adapted from co-author Saber_Li's PR #66. Entries follow the save revision and each catalog entry's minimum version. Translated location and mission names are descriptive where the installed translation catalog has no matching name.

The map and exploration workspace groups targets by era, region, and source. Its era progress counts map points and exploration reward entries. Three verified main-mission stages have selectable groups outside the exploration score. Overworld points use their unique same-era calibrated rectangle when available and the nearest same-era region center otherwise. The map and list share selection and filters. Changing the region scope clears an out-of-scope selection. At content widths of 810 CSS pixels or less, activating a point in the List pane opens the Map pane and focuses its pin. Returning to List restores focus to the originating row while the point remains selected. Mission Rewards displays the three named Shimabara encounters and their locations with claim status from the save. Sudama Exchanges groups eligible offers by playthrough and item using the contributor’s display rules. Both views use the Missing only control and keep rows with unknown status visible. A same-save refresh retains the previous report while reading and marks it stale if the read fails.

Skill Capacity opens the bundled WebP map for each era. The map header switches between the real map and a high-contrast schematic. Both views use the same calibrated coordinates, zoom and pins. The five maps are resized from RUAAVICTOR/Nioh3-Scroll-Generator PR #66 (1f5be61142d40fa9e0a6fb437c738c205ea8be2b).

Live markers require the verified PC 3.0.2.0 executable and an existing marker group for the selected era. The runtime clears only slots written and read back in its current game session. Marker placement targets only the selected point in the current map scope and filters. The owned marker list keeps the clear action available across region scopes, filters, and tabs, including after collecting the item and refreshing the save report. The desktop browser scenario in [skill-capacity.test.ts](../../apps/desktop/tests/skill-capacity.test.ts) covers both region controls and the narrow-pane focus transition with a mock bridge. If a write becomes uncertain, the runtime refuses further marker writes for that process instance. The TLA+ model in [spec/skill_capacity_markers](../../spec/skill_capacity_markers) covers the marker session's inspect, write, and readback transitions. The model refuses clearing a slot the session does not own and writing again after an uncertain readback. Synthetic worker and mock slot tests provide offline evidence. Live marker acceptance remains open.

## Historical catalog

Status: **published baseline v0.8.2; v0.8.3 is an unpublished candidate with
source/runtime/UI follow-up gates passed; final TypeScript/npm reruns passed.** See the
publication record and
[current 0.8.3 engineering record](releases/v0.8.3.md).

Status updated: 2026-10-02. The historical catalog is not fully reconciled with
the Rust migration; unchanged historical implementation anchors and entries
below are not current acceptance claims. This update reconciles only the
affected compatibility, installation, save-plan and live-addition slice.

This file is the durable index of shipped product behavior. It is deliberately compact: detailed technical and reverse-engineering evidence stays in `docs/knowledge/`, while planning state stays in the shared spreadsheet.

The initial entries below are grounded in the current player README and current handoff. They cover the primary shipped workflows but have not yet been reconciled screen by screen against the published v0.7.4 release. Future product work should verify and improve the affected entries rather than treating this bootstrap list as exhaustive.

## Shipped capabilities

| ID | Capability and player outcome | Entry point | Essential contract | Primary anchors |
| --- | --- | --- | --- | --- |
| `SCROLL-SEARCH` | Search for scrolls that match effects, values, grace, enemies, rules, terrain, level, capacity, type, playthrough, rarity, and (where supported) Crucible Wraith state. | Search workspace | Version 0.8.10 adds DirectCompute seed/auxiliary acceleration when CUDA is unavailable, preserving explicit CPU opt-in and exact continuation. On PC 3.x, fused PC3 ABI v3 search supports CUDA and DirectCompute. The 0.8.20 CUDA optimization restores CUDA-first `Auto`, with DirectCompute as the GPU fallback. R4 Primary and dense queries retain fused evaluation, with one bounded retry of an overflowed window before publishing a replay-verified prefix. The qualified search plan binds continuation across backend choices. NG3 enemy filtering uses the ordinary solo roster. The UI exposes an iOS-style `Crucible Wraith` switch only for identities with a native-table-eligible low-pool variant; arbitrary low-pool enemies never receive the option. Curse (中文一难) and Expedition/常世同行 are not user-facing filters. Enemy conditions use a compact single-line layout; the selected-conditions panel has increased vertical space, and its help entry is in the selected-conditions title bar. The native labels are zh-CN `地狱附身`, en-US `Crucible Wraith`, and ja-JP `地獄憑き`. Installed PC 3.x search offers an optional, worker-advertised filter for at least one starred ordinary effect in the finalized preview. Structural preflight can report proven absence for the chosen type and rarity. The filter remains part of the submitted query when a search resumes. In installed search, each complete exact terrain-effect group is one removable condition. A restored partial group shows its selected variant codes and preserves those exact IDs in the submitted query. The playthrough picker distinguishes NG4 Standard Battle Scroll from NG5 Calamity Scroll, with Normal Shura through floor 20 and Deep Shura from floor 21. The worker regression and three-locale Playwright fixture cover search and continuation. Packaged PC 3.x UI acceptance is pending. | `apps/workshop/verify-pc30001-scroll-filters.mjs`; `crates/nioh3-worker/tests/pc30001.rs`; `crates/nioh3-worker/src/pc30001/search.rs`; `apps/workshop/native-search.ts`; `nioh3_scroll_editor/search_application.py`; `nioh3_scroll_editor/search_worker.py`; `nioh3_scroll_editor/enemy_state_search.py` |
| `SCROLL-PREVIEW` | Preview generated results and known scroll IDs before selecting an operation. | Search results and preview cards | Published v0.8.11 preserves a known base enemy roster when detailed state data is unavailable; explicit detailed/base-only/empty/unknown states keep Crucible Wraith uncertainty separate. Old cached results without names should be refreshed by ID or searched again. Full extended packaged acceptance and the exact signed outer-EXE native gate pass. Known-ID generation shows its effective settings and distinguishes search-only inputs. A changed ID or relevant setting makes the preview stale; additions wait for a refreshed preview. The preview must represent the exact candidate transferred to later actions. NG3 previews use the ordinary solo roster and show Crucible Wraith occurrences immediately after the enemy name with compact localized labels: zh-CN `附身`, en-US `Wraith`, and ja-JP `憑き`. The short label is center-aligned while its tooltip and accessible label retain the full official term. The former top explanatory banner is removed and its explanation is incorporated into the equipment and mission columns. There are no user-facing Solo/Expedition selectors or Curse controls. R4 display uses the finalized record while installation retains its matching stage-one record. Installed result and known-ID cards label the actual NG4/NG5 record type and known Calamity tier and mark starred ordinary effects, including an occupied seventh slot. Changing the star filter leaves a current known-ID preview current. Bounded installed replay checks final, stage-one, and reroll row-bit projection. The three-locale Playwright fixture covers labels, accessible stars, and preview staleness. Packaged PC 3.x UI acceptance is pending. | `apps/workshop/ScrollCard.tsx`; `apps/workshop/presentation.ts`; `apps/workshop/presentation-jsx.ts`; `apps/workshop/desktop-bridge.ts` |
| `SCROLL-COLLECTIONS` | Save candidates as favorites, compare them in the cart, and select an exact subset for addition. | Favorites and cart | Favorites and cart each cap at 50. Selection must retain broker-owned candidate identity across searches and pagination. Favorite cards use the same fixed geometry as the main preview card and support local search over scroll ID and visible card metadata. Since v0.8.4 favorites is a sidebar page like the other sections, not a dialog. | `apps/workshop/collections.ts`; `apps/workshop/CartActions.tsx`; `apps/workshop/ScrollCard.tsx` |
| `SCROLL-ADD` | Add the current result directly or add a selected cart subset, either live or through a supported save path. | Preview actions and cart | Every write requires explicit confirmation, compatibility checks, an automatic verified backup, exact readback, and no-replay recovery. | `apps/workshop/CartActions.tsx`; `apps/workshop/prepared-live-batch.ts`; `apps/workshop/desktop-bridge.ts` |
| `SCROLL-EDIT` | Discover owned scrolls and edit persistent base fields and effect slots. | Scroll editor | The player reviews the selected save entry before mutation. Values matching a lower rarity down to R3 are marked as retained while the range and picker stay at the current rarity. Maintenance source binds drafts, live overlays and reviewed writes to the exact save snapshot and record. The shared effect picker supports composition-safe keyboard selection. Local effect combinations are not claimed to be canonical or seed-propagating. | `apps/workshop/Editor.tsx`; `apps/workshop/save-workspace.ts` |
| `SCROLL-COUNT` | Change the remaining challenge attempts for an owned scroll. | Scroll editor | The current count and requested count remain distinct. Temporary overrides must not be confused with persistent count edits. | `apps/workshop/CountEditor.tsx`; `apps/workshop/Editor.tsx` |
| `SCROLL-DELETE` | Delete a selected owned scroll. | Scroll editor | Deletion uses the protected save transaction and automatic backup path and remains available at the title screen. | `apps/workshop/Editor.tsx`; `apps/workshop/save-workspace.ts` |
| `MISSION-OVERRIDE` | Temporarily override enemies, terrain, special rules, or challenge capacity for the active scroll mission. | Scroll editor temporary controls | Overrides are runtime-only, visibly marked as temporary, and provide explicit stop and recovery behavior. They do not rewrite permanent scroll data. | `apps/workshop/Editor.tsx` |
| `SAVE-BACKUP` | Browse, verify, restore, open, or recycle application-created backups. | Backup workspace | Restore creates a new pre-restore checkpoint and retains save identity and protected-operation checks. Since v0.8.4 the list shows each backup directory's local modification time, newest first; the backup id remains the tooltip. The page is named 存档管理 / Saves and adds 存档改签: a natively picked SAVEDATA.BIN replaces the selected slot through the ordinary backup/commit path, with the header Steam id (+0x10) and the scrolls the source account owned rebound to the slot's account; shared scrolls keep their owner. Synthetic and save-copy E2E only; in-game load acceptance pending. | `apps/workshop/BackupManager.tsx`; `apps/workshop/save-workspace.ts` |
| `APP-UPDATE` | Update and replace the install-free application executable through the signed update flow. | Update UI and Settings | After updater startup readiness, each launch checks once and prompts once when a newer update is available; the prompt is deferred while another dialog is open (and ordered with the startup notice on beta/early-stable builds `0.8.18`/`0.8.19`; suppressed on `0.8.20+`). Starting with `0.8.19`, updated clients on the `beta` channel accept newer `stable` manifests automatically (older `0.8.18-beta.x` builds manually set to `beta` should switch back to `stable` or download `0.8.19` directly). Settings retains a manual `Check for updates` action. The update is verified before replacement, waits for the running process, supports rollback, and cleans bounded caches after successful startup. | `apps/workshop/Updates.tsx`; `apps/workshop/BetaStartupNotice.tsx`; `apps/workshop/main.tsx`; `apps/launcher/`; `apps/tauri/src-tauri/src/update.rs` |
| `SUPPORT-DIAGNOSTICS` | Copy a bounded support log when an operation fails or when the player requests diagnostics, and manage opt-out anonymous daily usage stats. | Settings and automatic failure handling | Logs are size-bounded and rotated; copied diagnostics include enough operation context for support without proving a root cause. Candidate source maps process-open and module-snapshot access denial to the same conditional recovery: restart this tool elevated when the game is elevated, or disable the game's administrator setting and restart both before retrying the read. Different privilege levels are a possible cause, not a measured token state; the full technical error remains in diagnostics. This is an explanation fix, not live-game acceptance. Since `0.8.19`, Settings also exposes an opt-out anonymous daily usage heartbeat (at most once per UTC day and app version; sends only a SHA-256 hash of a random per-install UUID, app version, channel, UI locale, and sanitized numeric game version; honors `NIOH3_DISABLE_TELEMETRY=1`). | `apps/workshop/main.tsx`; `apps/workshop/telemetry.ts`; `apps/workshop/public-errors.ts`; `apps/tauri/src-tauri/src/telemetry.rs` |
| `LOCALIZATION` | Use the desktop UI in Simplified Chinese, English, or Japanese. | Settings | Language choice applies to shipped product surfaces; native-speaker review remains separate acceptance. The separate interface-font-size setting has been removed; preview label/value typography is fixed and bounded by the current UI acceptance. | `apps/workshop/ui-locales.json`; `apps/workshop/ui-translations.tsv` |
| `APPEARANCE` | Use the Light Workshop interface with selectable accent and surface presets. | Settings -> Appearance | Version 0.8.21 added persisted live font scaling (80%–150% in 5% steps) and a default-on switch for six native affix rarity colors. Since 0.8.20, Dark Mode and the theme switch are temporarily removed pending full UI stabilization; the interface stays locked to Light mode with default `vermilion` + `workshop` presets. Settings -> About & safety states the free/official-source/read-write/network scope without claiming scan results. | `apps/workshop/arc.css`; `apps/workshop/Appearance.tsx`; `apps/workshop/theme.ts` |

## In-development capabilities (not shipped)

### Player Editor

The desktop Player Editor reads and edits existing prestige budgets, stored Amrita, Soul Fragments, spendable Glory, and clan ranks on the pinned PC 2.0.2.0 and PC 3.0.2.0 executables. The runtime checks native signatures and independent player roots, binds each review to the process lifetime, and records an attempt before writing. Glory requires matching balance mirrors and sequence markers. Recovery only reads game state. Older executable builds and modified binaries fail closed.

Prestige points support ranks through 22 and fame through 1100 on PC 2.0.2.0, and ranks through 25 and fame through 1250 on PC 3.0.2.0. The editor identifies an invalid prestige state, an unloaded character, an incompatible executable, and a pending operation that needs recovery. Edits continue to affect only the selected category’s earned budget. Confirmation requires the current snapshot, category and draft amount to match the review. Title reads are independent and late responses from earlier snapshots are discarded.

On verified PC 3.0.2.0, the Player Editor also displays **read-only** progress for all 9 categories and 477 titles (`runtime.title_progress_snapshot`, `editable: false`, adapted from PR #74 with official `archive_17.bin` zh-CN/en-US/ja-JP names and conditions). Title writes remain closed pending controlled threshold, defeat, and reload verification.

**Unreleased Title Progress UI (T2).** The existing category panel accepts an optional paired live snapshot. Eligible unclaimed titles open one inline increase editor. The worker supplies limits and the complete shared-counter reward preview. Review requires explicit consent for awards. Points and title drafts are exclusive. A retained operation or a pending worker record blocks competing live writes until reconciliation. A missing status alone cannot clear the UUID. Explicit recovery can seal an unadmitted operation against late dispatch. Recovery checks the original operation without resubmitting it. Legacy, save and unavailable-writer views stay read-only. The production writer remains disabled. The [engineering contract](../engineering/TITLE_PROGRESS_EDIT.md) distinguishes observed native threshold crossings from product enablement. [Model tests](../../apps/desktop/tests/title-progress-model.test.ts) and the [three-locale Chromium fixture](../../apps/workshop/verify-prestige.mjs) cover the UI. Native WebView2, packaged, live and reload acceptance of this flow remain open.

Implementation and offline regression coverage live in [nioh3-runtime](../../crates/nioh3-runtime/src/player_resources.rs), [prestige](../../crates/nioh3-runtime/src/prestige.rs), [title_progress](../../crates/nioh3-runtime/src/title_progress.rs), and the [protected contract tests](../../crates/nioh3-protected/tests/player_resources_contract.rs). Live write and in-game persistence acceptance are pending.

### Shura Blood Jade and Cumulative Boon

Editing Shura Blood Jade under Items changes only stack quantities. The Shura Blood Jade notice opens the synchronized gain editor in the originating mode. Drafts, queued changes, plans and pending recovery block this shortcut. Normal Player Editor navigation still opens Prestige. See `verify-character-draft.mjs` for offline coverage.

In the Player Editor, select the Shura Blood Jade tab and read the current save or the pinned PC 3.0.2.0 process. The default Gain Shura Blood Jade flow previews the same positive increment to the held stack, Boon budget, cumulative acquisitions, and acquisition statistic. Gain requires an existing stack, verified spending, and readable statistic and notification fields. Advanced mode retains the four independent absolute editors. Inventory quantity uses an existing stack in the range 0–9999. The War Realm Boon balance equals the budget minus verified spending. Budget edits require a verified ledger and a value at least as large as the amount spent. Cumulative acquisitions determine the 100 Cumulative Boon tiers, the next threshold, and Attack and Defense bonuses. The advanced cumulative acquisition range is 0–9999. Gain preserves the raw cumulative value above the maximum tier. The independent acquisition statistic accepts decimal unsigned 64-bit values. Gain sets a clear War Realm Boon notification flag. The flag has no direct editor. Changing the selected save clears the Jade draft and review. Save review uses the prepared host values. Live writes verify each field in sequence and fence uncertain operations for read-only recovery.

Save Gain validates that every target is disjoint from the spend ledger, including an already-set notification, and preserves the ledger bytes. Save edits use the ordinary verified backup and transaction receipt. Live editing checks the same process and both snapshots and shares the player edit admission lock. Its internal receipt records the ordered byte plan, the prefix marked for attempted dispatch, and the prefix confirmed by immediate readback. Earlier receipts can have unknown progress. Read-only recovery reconciles the full observed image. The [ShuraJadeGain model](../../spec/shura_jade_gain/ShuraJadeGain.tla) maps RecordIntent to the synced receipt, CompareNext and WriteNext to the runtime guard and field write, Verify to full readback, and Recover to receipt reconciliation. Interference between comparison and write can leave a mixed image fenced as uncertain. The [SaveCommit model](../../spec/save_commit/SaveCommit.tla) covers the reused disk transaction.

Implementation is in [save](../../crates/nioh3-save/src/shura_jade.rs), [runtime](../../crates/nioh3-runtime/src/shura_jade.rs), and [Workshop](../../apps/workshop/ShuraJadeEditor.tsx). Acceptance in a running game remains pending.

The entries below mix historical development evidence with the stated version
scope. Their individual status is authoritative: v0.8.2 editing is shipped,
while new v0.8.3 additions remain unpublished. No current-source test or old
package result alone promotes a candidate capability to shipped behavior.

| ID | Capability and intended outcome | Entry point | Essential bound | Primary anchors |
| --- | --- | --- | --- | --- |
| `VISUAL-SDR` | Configure the optional RenoDX native SDR add-on from Studio. | Eye Comfort Mode tab after Skill Capacity (in development) | Imports ReShade and RenoDX or verifies the RenoDX release digest. Installation and restoration require the game to be closed. Studio keeps a hash-checked recovery journal and an independent settings file. The add-on reads the file at startup and acknowledges received settings through the Windows mapping while the game runs. Live rendering acceptance is pending. | `apps/tauri/src-tauri/src/visual_addon.rs`; `apps/workshop/VisualAddonPanel.tsx`; `packages/renodx-nioh3-sdr/README.md` |
| `EQUIPMENT-READ` | Browse owned equipment records and read their raw fields. This is the read stage of the single equipment/soul-core browsing-and-editing feature, not an independent product; soul-core field coverage is unverified. | In-development, read-only experimental equipment page | Read-only; no hidden developer-mode flag is required. Reuses the protected `runtime` read path (`runtime.inventory_snapshot`); adds no write, no new IPC write route, and no bundled catalog. Names come from shipped resources only, with an exact-ID fallback when a name is unknown. Internal browser continuation now clears stale state, anchors pages to process identity/container count, and rejects mixed sessions; the bounded E2E artifact records 48 checks. A private P3 slot-0/save record is byte-correlated as a candidate only. This remains one page of one debug session, not a whole-inventory capacity claim, not a write, not the one-file build, and not shipped or user-facing. Stable owner/key identity remains a gate for live-process edits and create; it is separate from the save-file candidate tracked under `EQUIPMENT-EDIT`. This source remains internal and not release-validated. | `crates/nioh3-data/src/equipment_catalog.rs`; `crates/nioh3-runtime/src/inventory.rs`; `crates/nioh3-protected/src/runtime_app.rs`; `apps/workshop/EquipmentBrowser.tsx`; `apps/workshop/desktop-bridge.ts`; `apps/tauri/verify-equipment-browser.mjs`; `D:/Nioh3_v080_deliverables/deliverables/v081-integration-continuation-20260921/browser-triage/REPORT.md`; `D:/Nioh3_v080_deliverables/deliverables/v081-integration-continuation-20260921/save-correlation/REPORT.md` |
| `CATALOG-LOCAL-IMPORT` | Read a user-selected `items_little_endian.json` file as raw bytes for offline name lookup. | **Internal implementation complete; no release entry point** | Not bundled and never a game/save write. The adapter retains source/hash/version/locale/ID-namespace provenance and keeps unknown IDs numeric. The bounded native catalog run is a separate debug acceptance (60 checks, 696 locale messages), not packaged or live-game acceptance. This is a selected-file local-read path only: not an arbitrary-directory, CT, or 7z importer, and not permission to bundle supplied vendor catalogs. A user-provided local file does not require a redistribution grant; bundling vendor data does. | `crates/nioh3-data/src/equipment_catalog.rs`; `apps/workshop/LocalCatalogImport.tsx`; `D:/Nioh3_v080_deliverables/deliverables/v081-local-catalog-20260921/ui/REPORT.md`; `D:/Nioh3_v080_deliverables/deliverables/v081-local-catalog-20260921/native/native-v081-evidence.json` |
| `LEGAL-EQUIPMENT-GENERATION` | Generate equipment records with the game's seed-driven generator and search seeds that yield requested effects; queue generated results for a character save. | **v0.8.3 candidate implementation; unpublished; package acceptance pending** | `runtime.equipment_seeds` searches the complete 16-bit seed domain for the zero-context item-grant route; enemy/region drop variants are excluded and no-match claims are route-specific; `save.prepare_character_edit` regenerates and adds records through the encrypted-save transaction using save-derived progress and played-difficulty checks. The new generator evidence targets PC v2.02 (file version 2.0.2.0); no older-version parity is claimed. Offline evidence: 900-record whole-record parity, exhaustive 65,536-seed accounting, a 1,000+ case replay audit, synthetic PC v2.02 seeded-add readback, the repaired group-key mutation host regression (47.80 s before / 48.19 s after), and UI typecheck, 1,115-message locale audit, and 45/45 route-scoped mocked-bridge browser checks. This does not drive live natural drops or write to live-game inventory. Real-save/game validation, in-game reload, native Tauri/package acceptance, and publication remain open; the historical 1,013/1,318 selected-field owner-save replay predates the group-key repair and is diagnostic only. | `crates/nioh3-domain/src/equipment_generation.rs`; `crates/nioh3-protected/src/equipment_seeds.rs`; `crates/nioh3-protected/src/save_app.rs`; `apps/workshop/CharacterEditor.tsx`; `D:/Nioh3_v080_deliverables/deliverables/codex-v083-handover-20260929/backend/REPORT.md`; `D:/Nioh3_v080_deliverables/deliverables/codex-v083-handover-20260929/backend/repair-group-key/REPRODUCER.md`; `D:/Nioh3_v080_deliverables/deliverables/codex-v083-handover-20260929/ui-scope/verify-seed-equipment-scope-verified.md`; `docs/knowledge/V083_EQUIPMENT_SEED_GENERATION_RESEARCH_20260929.md` |
| `EQUIPMENT-EDIT` | Edit, remove, or add equipment in a selected character save. Since v0.8.4 owned and add lists filter by class, then weapon type / armor slot / accessory kind (armor also by samurai/ninja), and scroll instead of paging. Owned pieces can be starred as equipment favorites and shared as `N3E1-` loadout codes (one piece, the worn loadout or all favorites); a pasted code is checked against the shipped tables and saved as favorites. On PC 3.x (`0.8.19`), rarity 5+ non-Hell weapons support `record +0x12` Enhanced Martial Arts (`353` legal skills across 16 melee families) in editing, favorites, and loadout codes, with verified physical/elemental HP `+50%`, Ki damage `+20%`, and Hell-override `+0%` hints. | **Character Editor: v0.8.2 shipped editing; v0.8.3 candidate add/remove; v0.8.19 PC 3.x Enhanced Martial Arts** | `save.character` reads equipment and `save.prepare_character_edit` patches occupied records, removes occupied records, and adds new items through the save transaction. Seeded additions use `LEGAL-EQUIPMENT-GENERATION`. The PC v2.02 inventory checks source and post-generation witnesses across all seven slots. The [affix research](../knowledge/versions/pc-v2.02/equipment-affix-reachability.md) records the eligibility gates for rewards, tempering and soul-core re-rolls. PC 3.x Enhanced Martial Arts rules are documented in [ethereal-weapons-and-gear-rules.md](../knowledge/versions/pc-v3.00.01/ethereal-weapons-and-gear-rules.md) and [combat-damage-mechanics.md](../knowledge/versions/pc-v3.00.01/combat-damage-mechanics.md). The synthetic PC v2.02 host E2E checks an existing-record patch, removal, ordinary addition, seeded generated-record bytes, and inventory counters. The UI run uses a scripted bridge. Historical live removal has an owner-confirmed save/title/reload sample; see V083_CC_CONTEXT_RECONCILIATION_20260929.md. PC `3.0.2.0` controlled live edits and `equipment_add` + lock persistence are accepted in [runtime-and-live-evidence.md](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md). | `crates/nioh3-protected/src/save_app.rs`; `crates/nioh3-pc30001/src/equipment_rules.rs`; `apps/workshop/enhanced-skill.ts`; `apps/workshop/CharacterEditor.tsx`; `apps/workshop/loadout-code.ts` |
| `LOADOUT-PRESETS` | Equipment & Items → Loadouts. Inspect current equipment or occupied Shrine presets, export redacted v1 JSON, and review missing items. | Unreleased PC 3.0.2.0 candidate | Edit stays default. Live is inspection/export only. A selected save can receive equipment and cores or scrolls in separate, confirmed backup transactions. Changing family clears selection. Inactive and reserved equivalents cannot trigger replacement. No auto-equip or preset application. Three-locale scripted Chromium evidence only. Native and packaged acceptance pending. | [Contract](../engineering/LOADOUT_AND_PRESETS.md), [browser verification](../../apps/workshop/verify-loadout.mjs), [model](../../spec/loadout/README.md) |
| `EQUIPMENT-BATCH` | Filter Bag and verified Storehouse equipment and explicitly review protection and favorite changes. | PC3 source candidate | Selection spans filters within one container. Hidden items require opt-in. Grace and Set filters use exact IDs. All Bag actions exclude equipped items by default. Only unlock also excludes favorites by default. Policy changes require fresh review and confirmation. Live pre-write refusals are final. Lost replies trigger a receipt lookup without replay. Save supports all four mark actions through a reviewed plan. Live supports unlock only and requires a unique automatic checkpoint source. Storehouse details are read-only. Synthetic controls and Chromium component checks do not establish in-game persistence. | `apps/workshop/EquipmentBatchBar.tsx`, `spec/equipment_batch/EquipmentBatch.tla`, `crates/nioh3-save/src/character/equipment_batch.rs` |
| `EQUIPMENT-UNLOCK` | Review and clear protection in the Bag and Storehouse from the Equipment tab in Save or Live mode. | Wave 3 source candidate | The preview separates unequipped Bag records, currently equipped records, and Storehouse records. Both verified containers are selected by default, equipped records are excluded, and favorites are preserved unless requested. Storehouse layout or capacity failures disable its selection. Save confirmation uses the reviewed save transaction and verified backup. Live confirmation requires a fresh same-process review and verified save checkpoint. An interrupted batch reports the first failed slot, the localized failure reason, and how many targets remain unverified. Closing a live batch result invalidates the editor snapshot. A fresh read is required before further edits, and an open draft stays blocked until discarded. Shrine saving persists live changes. Synthetic save and simulated live coverage are in-tree. In-game acceptance is pending. | `apps/workshop/EquipmentUnlockModal.tsx`; `crates/nioh3-protected/tests/host_character_edit.rs`; `crates/nioh3-runtime/src/character/equipment_unlock.rs` |
| `INVENTORY-LEGALITY-AUDIT` | Independently scan owned scrolls and equipment (soul-core coverage explicit and unverified until captured) for impossible effect combinations and other validated rule violations. | **In progress; bounded backend/UI/native debug evidence complete; no release entry point** | The bounded slice has synthetic protected dispatch with snapshot/source SHA/context proof, a UI six-row fixture accepted by 28 focused checks, TypeScript and 682-message locale audit across zh-CN/en-US/ja-JP, and a corrected native debug route that reaches `save.inventory`, `save.operations`, and `save.audit_scrolls`. All six current rows remain `INSUFFICIENT_DATA`; packaged/release acceptance and actual normal-input-domain evidence remain open. Replay matches are diagnostic only. R5, equipment and soul-core hard rules remain unsupported (`equipment_hard_terminal_rules_enabled = 0`). Mismatch, timeout, missing Seed/context, or version drift never becomes an illegal verdict. No write, repair, anti-cheat claim, or whole-record history proof is enabled. | `D:/Nioh3_v080_deliverables/deliverables/v081-integration-continuation-20260921/scroll-audit/e2e-audit-result.json`; `D:/Nioh3_v080_deliverables/deliverables/v081-integration-continuation-20260921/scroll-audit-ui/REPORT.md`; `D:/Nioh3_v080_deliverables/deliverables/v081-integration-remaining-20260921/handoff/evidence/continuation/native-summary.json`; `V081_INTEGRATION_CONTINUATION_20260921.md` |

Current source after v0.8.15 restores the `合法` / `合法修改` (Legal) and `魔改` (Modded) modes in `EQUIPMENT-EDIT` on top of the closed PC v2.02 legality rules: `0x0002_0000` is recognized as the inventory favourite mark rather than an alternate route, `runtime.equipment_rules` and `runtime.effect_values` apply exact `0x5518A8` familiarity scaling and 5-column level curves (`0x551B40`), and `save.character` extracts `admitted_skills` from the save's learned skills, mission journal, and DLC 8 grant so all 52 skill-restricted accessories support full 7-affix seed search in both `EQUIPMENT-EDIT` (`合法`) and `LIVE-EQUIPMENT-ADD` (falling back to grace-only or `魔改` only when a legacy save payload lacks `admitted_skills`). Legal mode filters candidates to natural slot choices and rejects rule-violating edits while permitting metadata-only (`保护` / `喜好项目` / `+值`) updates on items already audited natural; Modded mode allows arbitrary affixes, values, and manual 7-slot queueing (retaining explicit slot indexes across empty entries). The existing edit checks, save review and live preview confirmations still apply.

PC 3.x equipment audits use the same advisory verdict in save and live views. Exact authored registry rewards, coherent Soul Core values, and eligible dual-star Cores with an advanced Shrine counter can pass the held-state compatibility check. The audit checks effect identity and cached group before considering a route. Conditional R5 append layouts, missing fixed Set Bonus+ flags, active gear defilement, and unresolved Storehouse tails report pending verification. The two +0% Enhanced Martial Arts display an informational note. Installed table and plaintext snapshot verification are documented in [PC3 equipment lifecycle](../../spec/pc3_equipment_lifecycle/README.md).

Owned Legal edits use the active version's effect definitions. Unchanged fixed effects keep their stored values. A changed fixed effect requires a resolved value and roll. On PC 3.x, a Blacksmith-only Grace requires an unlocked Grace slot and writes zero, roll 99 and no star. The draft badge follows the current selection. Re-selecting an effect preserves manual values. Save and Live share this policy. Scripted browser and offline record tests do not establish in-game persistence.

PC 3.x Legal equipment editing shows the legal numeric ranges and checks changes to level, original level, reinforcement, rarity, and familiarity. Modded owned edits accept levels 1–65,535, reinforcement 0–65,535, raw familiarity 0–2,147,483,647, and rarity 0–5. The equipment audit remains independent. PC 3.x Save Add and Live Add derive Set Bonus+ from final rarity 5 and a fixed set. The owned editor can repair a missing flag or clear it in Modded mode. A downgrade below rarity 5 clears the flag and the review shows the change. Live Add uses the native preview and requires insertion readback to match the flag.

The installed PC 3 catalog resolves the skill, item, and melee weapon family names in 223 parameterized equipment affixes. The Enhanced Martial Arts picker displays localized base names and customization modifiers for the two eligible variants with empty direct names. Read-only PC 3.0.2.0 catalog tests exercise all three supported locales and the 353-entry pool.

October 2 test11 follow-up for `EQUIPMENT-EDIT`: clicking an already-maximal
effect or bulk maximum preserves an unchanged draft and cursor following.
Restoring the source value clears its edit metadata. Existing equipment and
quantity drafts show a localized unapplied/unchanged status; real edits still
pause following and retain inputs. The production-bundle scripted browser
checks pass 43/43 across three locales, including conflict refusal before any
write dispatch. Matching-package and live-game acceptance remain separately
recorded in the current candidate delivery report.

Issue [#57](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues/57)
prompted a cross-equipment validity pass for PC v2.02. Generation and auditing
share slot exclusion and capacity transitions across weapons, armor,
accessories, and soul cores. Item and rarity drive category limits and effect
values. The editor rejects wrong-role and conflicting drafts in natural mode
and keeps alternate routes pending without a positive witness. The
[affix legality model](../../spec/equipment_affix_legality/README.md) maps
the verified guards, negative controls, and supported context. The follow-up
uses the original PC v2.02 forge and enemy-drop paths and independently checks
the soul-core candidate and marker transitions. Ordinary accessory slots use
the item's own column. A saved entry marked for the skill lottery uses its
separate pool. Legal-mode apply checks a shared runtime environment and can
edit ordinary slots while retaining a skill entry. A change to the skill
entry requires skill evidence. Selecting the highest value sends its
matching roll, using only responses for the current equipment and draft.
On PC v2.02 the inventory and edit preview first check slot eligibility,
group and category occupancy, and the normalized value for each stored roll.
An ordinary record that passes these checks can receive a natural verdict
without reconstructing its acquisition. Exceptional records use their native
writer when the existing evidence supports it. A proved slot or capacity rule
still applies when other parts of a record are uncertain. Explicit seeded
generation retains exact candidate and replay checks. The
[equipment lifecycle study](../knowledge/versions/pc-v2.02/equipment-record-lifecycle.md)
records the native rules and authored exceptions. The offline encrypted-save
path checks the verdict without a write. Gameplay and packaged acceptance remain open.

### In progress: equipment legality generation and inventory audit

October 2 admission follow-up affects `GAME-INSTALLATION`, `SCROLL-ADD`,
`LIVE-EQUIPMENT-ADD`, `SCROLL-COUNT`, `MISSION-OVERRIDE` and native search/preview.
Known live scroll/equipment addition validates the operation's registered
binding and transaction evidence without global compatibility consent. Code,
layout, identity, ownership, bounds, backups, receipts and readback remain
mandatory. Equipment uses a source/backup checkpoint bound to the reviewed
operation and rechecked at execution. Generation resources load only for
operations that consume them; control/status/recovery do not depend on their
startup availability. Other compatibility-consent paths retain their reviewed
plan, unchecked confirmations and durable verified-backup audit. The owner-
approved modal choice is enter compatibility mode or close the tool: X, Esc
and outside click use the normal native shutdown path. The original operation
can be resumed without consent only after an exact-reference result. Close
failures remain explicit and late replies cannot dismiss a pending shutdown.
Since v0.8.4 the dialog offers "don't show again for this game version"
(owner decision 2026-10-03): it remembers the accepted game version and
executable fingerprint locally; later requests for that fingerprint prepare
a fresh verified backup and accept the plan without the dialog, and any
block, failed backup or different fingerprint shows the dialog again.
The verified 2.02 inventory-menu reader now distinguishes an open menu with
no selected item from a closed menu. Code/vtable, open/closed flags, ownership
and slot alignment are preserved. The owner-confirmed 0x3336 Sudama core now has its catalog name and retains
its exact ID and grouping. Other unlisted IDs retain existing-record fields;
no item legality is inferred from a name.
The tester environment's actual menu/profile cause remains unverified.

Primary current coverage is 2.0.2.0; retain evidenced 2.0.1.0 scroll/count/native
bindings and the existing 2.0.0.2 offline scope. Older native seeded equipment
insertion and Ver2.00.01 with missing samples/bindings remain unsupported.
Unknown structure matches do not authorize writes. Existing support code,
mappings, runtime data and regressions must survive each new adaptation.
Completed source gates: runtime 207/207, policy 21/21, checkpoint 2/2, bootstrap
2/2, parser 5/5, offline prediction 1/1, Tauri packaged-resolution unit tests
11/11 plus offline-session 1/1, and npm 91 pass / 1 skip. Frozen browser tests
pass equipment 66/66 and compatibility 146/146 with 1,312 locale messages.
Actual-error mapping is covered by the final browser run and public-errors
17/17; no-game stored-receipt status/cancel passes 4/4. Actual recovery retains
process identity checks. Runtime again passes 207/207; protected all-target
Clippy and three format targets pass. Final TypeScript, the 1,312-message locale audit, and full npm (91 pass / 1 skip) pass; their logs are operation-final-typecheck.log and operation-final-npm.log. Test10 follows a clean commit;
its exact outer-package identity and acceptance belong in the external receipt.
No current packaged/game acceptance or publication is claimed. These changes
are absent from test9. See the [engineering record](releases/v0.8.3.md) for logs
and the external `TEST_PLAN.md` for acceptance cases.

October 2 source follow-up for the shared save-plan workflow and compatibility
backup confirmation: a canonical host-expired plan invalidates the review
without leaving an unknown-write fence; explicit backup retries copy current
sources while retaining previous copies. Lost acknowledgements still require
receipt recovery, and backup/consent checks remain. This is isolated source-only
acceptance, absent from test9.

`EQUIPMENT-EDIT` follow-up (September 30): the save-plan confirmation and
write/discard actions stay in a fixed card footer while details scroll. Explicit
changed-save/no-write refusals invalidate the plan and reload the save without
a phantom uncertainty fence; other failures keep existing receipt recovery.
Bounded UI/SaveSession/native/package evidence is recorded in
`docs/research/V083_PLAN_FOOTER_ACCEPTANCE_20260930.md`. Seed/effect values and
save backup/write contracts are preserved.

The complete September 30 v0.8.3 candidate additionally implements these
owner-requested entries; earlier seed-only test7 artifacts do not contain them.

| ID | Behavior | Status | Boundary | Evidence |
| --- | --- | --- | --- | --- |
| `LIVE-EQUIPMENT-ADD` | Equipment & items -> Add new equipment -> Live editing: native seeded preview, reviewed confirmation and one insertion, with durable status/cancel/recovery. | Source integration in verification; unpublished | PC 2.0.2.0 and supported PC 3.x item-grant bindings. On PC 3.x, ordinary rarity 5 melee weapons can preview a selected Enhanced Martial Art. The reviewed plan binds the requested field. The runtime verifies the insertion, then verifies the selected field separately. Recovery reports an unconfirmed field with the inserted slot and cannot insert the item again. Optional effect search reads the selected save progress and requires explicit seed selection. Reload the selected save from the live form after saving at a shrine; search requires matching inventory and character-read source digests. Confirmation and execution require the game preview to satisfy every requested group. Status, recovery and cancellation still use the recorded UUID when the saved constraints are invalid. The manual seed remains available. The operation requires a verified source/backup checkpoint covered by its plan and rechecked before execute, plus same-process/code/owner/container/counter checks and receipt recovery. Maintenance source flushes the encrypted checkpoint before publishing its manifest and keeps decrypted bytes in memory. 2.01/2.00.02 seeded insertion is unsupported. Current matching-package and in-game persistence acceptance are pending; save addition remains available within its supported scope. | `crates/nioh3-runtime/src/mutation/equipment_add.rs`; `crates/nioh3-protected/src/runtime_backup.rs`; `crates/nioh3-protected/tests/equipment_checkpoint.rs`; `apps/workshop/LiveEquipmentAdd.tsx`; `docs/product/releases/v0.8.3.md` |
| `SCROLL-COMPLETION-PREDICTION` | Scroll editor -> Reroll & extra-painting prediction: ordinary-completion replacement choices, decline and branch simulation up to five rounds. | Candidate implemented; unpublished | PC 2.0.2.0, NG3 0xE604 R4 only; unsupported semantics reject. Deferred offline prediction loads its explicit 2.02 context without a running game or replacing live-generation state; host_scroll_completion passes 1/1. Revelation trigger/automatic slot and replacement-combination search remain unknown/outside this panel. Read-only simulated records cannot be installed. | `crates/nioh3-domain/src/scroll_completion.rs`; `crates/nioh3-protected/tests/host_scroll_completion.rs`; `apps/workshop/ScrollCompletion.tsx` |
| `SCROLL-EXTRA-PAINTING-PREDICTION` | The same panel shows the painting trigger and effect after the selected completion decision. | Candidate implemented; unpublished | On installed PC 3.0.2.0, successful painting refreshes all seven known prefixes and tracks the inserted effect through exchange sorting. Unknown residual IDs reject that prediction. Other branches preserve untouched slots. Retained native projections and binary32 thresholds; supported ordinary-completion scope only. Game confirmation of this new UI remains separate from historical native evidence. | `docs/knowledge/V083_SCROLL_COMPLETION_REPLACEMENT_RESEARCH_20260928.md`; `docs/knowledge/V083_MISSING_FEATURE_INTEGRATION_20260930.md` |
| `GAME-INSTALLATION` | Automatically locate the sole running image, or select a game executable on disk from Settings/startup recovery. | Source integration in verification; unpublished | Actual FILEVERSION and operation-specific bindings determine support; invalid selection never silently falls back. Host diagnostics remain available for unsupported startup. Runtime control/status/recovery construction is independent of optional generation resources; consuming operations still validate them. No multi-PID picker is implemented. Earlier test8-r2 checks are historical; current native chooser and matching-package acceptance remain pending. | `apps/tauri/src-tauri/src/game_install.rs`; `crates/nioh3-protected/src/runtime_app.rs`; `crates/nioh3-protected/tests/runtime_operation_admission.rs`; `apps/workshop/GameInstallation.tsx`; `docs/product/releases/v0.8.3.md` |

Owner-requested scope recorded 2026-09-21. Browsing and editing owned
equipment/soul-core records remain one feature: the read-only page above is
the in-development read stage, while `EQUIPMENT-EDIT` retains shipped v0.8.2 editing and adds an unpublished
v0.8.3 save-file candidate slice for existing-record edits, additions, and
removals. Historical live removal is separately documented; new seeded-add acceptance remains bounded. Two separate
features build on one shared, versioned generation/rule dataset:

- `LEGAL-EQUIPMENT-GENERATION` now has a v0.8.3 candidate for seeded record
  generation, exhaustive seed search, replay, and adding generated records
  through the save-file transaction. Backend parity and synthetic-save checks,
  plus the mocked-bridge browser flow, passed. Native natural-drop generation,
  live inventory insertion, real-save/game validation, and packaged acceptance
  remain open; see the table row for evidence and limits.
- `INVENTORY-LEGALITY-AUDIT` performs an independent read-only scan and reports
  a limited verdict only: proven reachable, a known rule violation with a
  precise reason, no violation found within documented checks, or insufficient
  data. It keeps structural memory validity, incomplete rule coverage, and
  proven PRNG reachability separate, and never accuses provenance, guarantees
  anti-cheat safety, or edits inventory.

Scroll rules and replay remain the first target for
`INVENTORY-LEGALITY-AUDIT`. The protected dispatch, bounded UI acceptance, and
corrected native debug route are complete for that diagnostic slice; all
current rows remain `INSUFFICIENT_DATA` pending packaged acceptance and actual
normal-input-domain evidence. Equipment rules have zero enabled hard-terminal
rules. The save-file edit path under `EQUIPMENT-EDIT` is separate from this
read-only audit and does not establish legality for custom records or enable
audit-driven repair. Neither legality feature is a v0.8.1 shipping commitment,
and no full rules engine is implemented by this record.

### v0.8.1 continuation record (2026-09-21)

The compact disposition and evidence map is maintained in
`V081_INTEGRATION_CONTINUATION_20260921.md`.
It records the completed browser-session repair and 48-check artifact, the
private 240-byte P3/save candidate correlation, the catalog local-read option,
the source-family remaining gates, and the scroll-only legality audit status.

## Known reconciliation work

- The enemy-state search and preview implementation is packaged and published in v0.7.4. Its acceptance did not add a live-game write, save mutation, or persistence claim; keep its bounded PC v2.01 / NG3 scope visible.
- Preview cards now use paired label/value typography for the recommendation level and challenge-count fields; the English title overflow case is covered by the native WebView2 acceptance.
- The current UI micro-tuning shipped in v0.7.4 and is covered by a native WebView2 bounded acceptance. Local evidence is recorded at `deliverables/v074-ui-acceptance-short-labels-20260914/verification.json`: all tested views fit at normal and maximized geometry, the selected-conditions and compact enemy layouts remain reachable, localized Wraith labels are centered inline, and favorites match the fixed preview geometry with local metadata search. This does not establish live-game, save, or persistence acceptance.

- Reconcile every v0.7.4 packaged screen against this catalog before the next broad UI migration is declared complete.
- Add focused regression and acceptance links when an entry is next changed; do not perform a repository-wide evidence backfill during an unrelated fix.
- Keep intentionally unavailable or coming-soon tools separate from shipped capabilities until their workflows and safety boundaries are accepted.

### Local launcher diagnosis (not published)

Critical one-file IO errors now include the operation, affected runtime path
and native source; cached read refusals retain the cache rather than initiate
repair. Known corrupt/missing-file repair, lease/process ownership and profile
separation are preserved. IO guidance offers the matching full ZIP in a new
empty writable folder without automatic elevation, ACL changes or data deletion.
See `docs/research/V083_LAUNCHER_FEEDBACK_20261003.md`. Actual tester startup
and remaining inventory-menu acceptance await the new diagnostic evidence.


October 3 menu/system feedback follow-up: the 4f93766 tester log retains five
closed menu responses, not NoSelection. Closed cursor responses now add exact
observations (null global versus raw flag pair) with the running 2.0.2.0 profile;
signature, vtable and owned-record guards remain. Actual tester menu acceptance
is pending. The system-save refusal (235896 versus the legacy 235384 bytes) is
resolved in v0.8.4: the system save is only fingerprinted, backed up and
restored, so its read bound is 1 MiB; see docs/product/releases/v0.8.4.md. Deferred terrain conversion can
intermittently prevent enemy spawning; tracked separately in Issue #29.
Evidence: docs/research/V083_MENU_SYSTEM_FEEDBACK_20261003.md.
