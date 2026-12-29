# Loadouts and Shrine Battle Preparation

Shipped on PC 3.0.2.0 in v0.8.22, refined in v0.8.23, extended in v0.8.24 (Module A)
with save-mode Shrine Battle Preparation preset writes (`save.prepare_loadout_preset`),
and extended in v0.8.26 (Module B Scope 1) with save-mode Direct Active Equip for
equipment and scrolls (`save.prepare_loadout_equip`) on PC 3.0.2.0 and PC 3.1.1.0.
The Workshop keeps Loadouts inside the Equipment & Items section (`3` section cards:
Edit stays first, Add second, Loadouts third) with `7` global topbar buttons and zero new
navigation items. Module B Scope 2 (opt-in 30-slot Direct Soul Core overwrite, `0xAB0E9943`
+ `0xBBFB81A6` Prepared Onmyo + `0xB4801375` seen items via `equip_scope: "equipment_scrolls_and_cores"`),
service-first 4-state legality (`verified_native`, `verified_rules`, `unknown_legality`, `illegal_modded`),
framed offline share codes (`N3L1-START:...:N3L1-END` and `N3I1-START:...:N3I1-END`), and
PC 3.1.1.0 Set/Grace bonus aggregation (`ord 273`, localized via `archive_17.bin`) ship in v0.8.28.
PC 3.1.1.0 live reload of a Scope 2 Yang/Yin swap (`SAVEDATA02`, slots `0 <-> 2`) was confirmed in-game.

## Compact offline codes

Copy chooses a lossless text representation locally. Hold Shift when clicking Copy or pressing Enter
to create a code for 0.8.28. Pasting an older code requires no conversion. JSON import and export
continue to use the same schema. A code contains portable values, with no dependence on remote storage
or an equipment table shared by the sender and recipient.

| Family | Default copy | Older readers | Import destination |
| --- | --- | --- | --- |
| Entire loadout | `N3L2:<body>:END` | `N3L1-START:<body>:N3L1-END` | Loadouts. All positions, repeated references, coverage and configuration survive. |
| One item | `N3I2:<body>:END` | `N3I1-START:<body>:N3I1-END` | Loadouts. Review just the given item. Direct equip and preset writes remain unavailable. |
| Equipment | Shortest of `N3E1-`, `N3E2-` and `N3E3-` for up to 64 pieces, then V3 up to 100 | V1 or V2, at most 64 pieces | Add new equipment / Saved. Preserve order, pre-forge level, the appropriate skill and all effect positions. Identical entries count once. Reject collection overflow before adding anything. |

- The full and single-item writers validate the V1 shape first. V2 has a version byte,
  layout and compression flags, and a big-endian CRC32 over those two bytes followed by the
  uncompressed body. The body identifies its kind. The writer compares row order and packed
  columns, tries raw and raw DEFLATE storage, and selects the smallest complete body. Full
  loadouts can also group effects by slot. Both forms share the original shape checks.
- Equipment V3 extends the six-bit count at 63, encodes the pre-forge level relative to the
  current level, and groups effects by piece or slot. It uses the existing 16-bit checksum
  with the family and version included. Single values and unsigned columns use bounded widths.
  The column writer compares direct values, offsets from the minimum, signed modular differences
  and a nonzero mask. Both layouts retain vacant slots and nonzero values.
- The reader rejects mixed full/item frames, incomplete markers, bad checksums, unsupported
  versions, counts outside the schema, trailing data and nonzero padding. Full/item text and
  inflated bytes remain bounded at 64 KiB and 256 KiB. Equipment text is limited to 16 KiB
  after removing whitespace. A checksum catches copy errors. The normal local review remains
  responsible for availability, identity, eligibility and write permissions.
- Regression coverage lives in `apps/desktop/tests/{loadout-share-code,loadout-code,packed-series}.test.ts`,
  `apps/workshop/verify-loadout.mjs` and `apps/workshop/verify-character-draft.mjs`.
  Check both click modes and the manual copy fallback. Compare decoded values and complete
  character counts, including markers. Sample lengths depend on the configuration.

## State and transitions

| State | Event and guard | Outcome |
| --- | --- | --- |
| Edit or Add | Enter with no dirty draft, queue, plan, recovery or pending edit | Suspend cursor polling. Leaving resumes the same owner's preference. Mode changes follow the existing owner reset. |
| Reading | `save.loadout_index` or `runtime.loadout_index`, then matching `save.loadout_detail` or `runtime.loadout_detail` | Show the selected generation only. Refuse stale source or unsupported data. Save index advertises `prepare_preset` and `prepare_equip`; runtime advertises `inspect` and `export` only. |
| Selecting and exporting | Active, preset or editable draft | The selected row owns the visible package. An outstanding preset is unavailable for export or copying. Switching to a draft, deleting it or replacing the source invalidates the pending preset. The JSON filename, origin, full share code and single-item code use the same selection. Attribute calculator inputs stay local to the display. |
| Saving local drafts | New, rename, replace, delete or retry | The v1 cache retains exact standalone JSON once and rebuilds the package on read. Verify persistence by readback. A failed edit stays in the window across panel changes and guards exit. Retry keeps previously unreadable rows when storage returns. An observed concurrent change blocks overwrite. See [LoadoutWorkspace](../../spec/loadout_workspace/README.md). |
| Viewing | Export with capability | In Tauri desktop, opens a native Save-As dialog (`review:export-loadout`, validated `<= 1 MiB` `nioh3-loadout/v1` JSON, sanitized `.json` filename), writes only the detail package (`LoadoutV1`), shows an inline saved-path confirmation banner, and offers one-click Explorer reveal (`review:reveal-exported-loadout` using host-stored `last_exported_loadout` via `reveal_item_in_dir`, never accepting a caller-supplied path). Browser/demo fallback downloads via `<a download>` and shows the Downloads-folder notice. No source path, preset name, account, identity, binding, write readiness, or review metadata crosses the package boundary. |
| Viewing | Import with a selected save and current inventory | `save.loadout_review` checks original UTF-8 JSON and returns closed `write_readiness` (empty slots, local bank counts, lock counts, `preset_ready`, `preset_blockers`, `equip_ready`, `equip_blockers`). Live has no import or preparation route. |
| Reviewing | Choose an equivalent local candidate | Replace the opaque choice token, recheck all choices and keep only selected references that are still eligible with the same audit and legality, plus the preset draft. Ignore stale responses. |
| Reviewing | Switch write mode (`items` / `preset` / `equip`) or edit preset slot/name | Stay within the review (`items`, Module A `preset`, or Module B Scope 1 `equip`). Defaults to `preset` when `preset_ready` and `counts.eligible === 0`, `equip` when `equip_ready` and `counts.eligible === 0` (when `preset` is not ready), and `items` when missing items exist. |
| Reviewed (Items) | Select any eligible missing records, no ambiguity | The page always reviews scope `all` and lists gear, cores and scrolls together. `nextBatch` takes 1–16 references of one family, gear before scrolls. `save.prepare_loadout_items` consumes one review. Unresolved choices return `LOADOUT_AMBIGUOUS`. Compare returned family, count, and references. |
| Reviewed (Preset, Module A) | `write_readiness.preset_ready`, empty slot in `empty_preset_slots`, valid UTF-16LE name `<= 32` units, `lock_referenced_items: true` | `save.prepare_loadout_preset` consumes one review and prepares one `PlanKind::Edit` (`kind: "edit"`) plan with server-echoed `preview.loadout_preset`. Refuses occupied slots, full 20/20 slots, missing/ineligible items, partial coverage, or Storehouse-capacity violations fail-closed. |
| Reviewed (Direct Equip, Module B Scope 1) | `write_readiness.equip_ready`, all equipment in `Held` (`0x938A61DD`) and scrolls in `ScrollMain` (`0xD73A7C7F`) | `save.prepare_loadout_equip` consumes one review and prepares one `PlanKind::Edit` (`kind: "edit"`) plan with server-echoed `preview.loadout_equip` (`positions_written`, `equipment_changed`, `scrolls_changed`, `hell_bindings_updated`, `active_melee_clamped`, `soul_cores_untouched: true`). Refuses Storehouse items (`LOADOUT_ITEM_IN_STORAGE`), style/slot mismatches (`LOADOUT_EQUIP_INCOMPATIBLE`), missing/ineligible items, or partial coverage fail-closed. |
| Prepared | Switch write mode, edit preset slot/name, cancel (`Escape` / Cancel), or expire | Immediately discard the owned `SavePlan` (`save.discard`) or refuse commit. Re-review before preparing again so consumed `review_ref` is never reused. |
| Prepared | Acknowledge title screen and confirm backup + exact preview | `SaveSession` submits `save.commit` once with the reviewed plan ID. Preset write writes `0x7D6AB068[i]` (`0x80D0`), locks referenced local records (`RECORD_LOCK_FLAG`), and folds one user checksum atomically. Direct equip writes `0x6B52DB66` (22 active slots), bidirectional `Held +0xE8/+0xEC` worn-slot words, `0xDE252889`/`0x74A03954` active melee clamp when needed, `0xBAD30588` unmastered Hell weapon skill bindings, and one user checksum atomically while leaving `0xAB0E9943`, `0xBBFB81A6`, `0x938A61DD[0..0xE8)`, `0xFE422A50`, `0xD73A7C7F`, `0x7D6AB068`, `0xFB0387E4`, and `0x7BF6F8B4` 0-byte diff. |
| Failed commit | Original failed `save.commit` job with the reviewed operation ID and `SAVE_PRE_INTENT_REFUSED` | Consume the plan and require a fresh inventory. Only an explicitly identified legacy worker can translate a known refusal message to this code. Transport failures, mismatched jobs, recovered failures and generic expiry on current workers retain the fence. |
| Done (Items) | Clean committed status and core outcome, backup ID, matching save ID and installed SHA-256 on refresh, no unresolved fence | Offers one-click `Refresh & continue` chaining (to Shrine preset or direct equip), re-running `save.loadout_index` + `save.loadout_detail(active)` + `save.loadout_review` on the retained in-memory JSON (no file re-picker). References that the write left over travel through `committing`, `uncertain`, `recovering` and `done` as `remaining` and are selected again in that review. Each write still needs its own preview, confirmation and backup. |
| Done (Preset / Equip) | Clean committed receipt with backup and matching refreshed installation | Preset write directs the player to apply the preset at a Shrine in game; direct equip directs the player to reload the save to confirm equipped gear and scrolls (Soul Cores untouched). `LoadoutPanel` automatically reloads `save.loadout_index`. |
| Uncertain | Recover through `save.operation` | Never replay `save.commit`. Executing and unknown outcomes remain fenced. A matching terminal receipt can settle without details, but missing installation proof or a warning disables chaining. Refresh before another review. |
| Any | Other event, expired review, or stale generation | Ignore stale responses, reject invalid transitions, or require a fresh read. |

## Bounds

| Field | Legal / safe modded | Storage ceiling | Authority and failure |
| --- | --- | --- | --- |
| Preset slot (Module A) | Save-only empty slot `1–20` in UI (`0–19` on wire), strictly all-zero `0x80D0` in `0x7D6AB068`; existing occupied presets never overwritten | 20 slots × `0x80D0` in `0x7D6AB068` | `nioh3_domain::loadout::PRESET_COUNT`, `loadout-extension.json`, `LOADOUT_REFERENCE`, `LOADOUT_PRESET_OCCUPIED`, `LOADOUT_PRESET_FULL` |
| Preset name (Module A) | `0–32` UTF-16 code units after trimming ASCII spaces; BMP non-control only (rejects NUL, C0/C1/control, bidi formatting, surrogate/non-BMP chars) | 33 `u16` (`66` B) at `0x2EF0..0x2F32` (NUL-terminated) | `nioh3_domain::loadout::PRESET_NAME_MAX_UTF16` (`32`), `encode_preset_name_utf16`, `loadout-model.ts` (`presetNameLimit = 32`), `LOADOUT_PRESET_NAME_INVALID` |
| Protection lock (Module A) | Mandatory `lock_referenced_items: true` (`RECORD_LOCK_FLAG` `0x0000_0004` at `+0x18`) on all distinct referenced Held/Storage/ScrollMain records | `u32` at record `+0x18` (other bits preserved) | `loadout-extension.json` (`const: true`), `nioh3-save`, `loadout-model.ts::presetPrepareParams` |
| Character profile (Module A) | Strictly synthesized from target save's own tags (level, attributes, skills, prestige, allocations, clan benefits, bindings, controls, shortcuts, guardians) | Target save `0x80D0` slot; zero foreign profile import | `crates/nioh3-save/src/loadout.rs`, `profile_source: "target_save"`, TLA+ `NoForeignProfileLeak` |
| Package | Closed v1, no modded override | 1 MiB, 30 local references | `loadout-package-v1.schema.json` and domain loadout `MAX_BYTES`, `LOADOUT_PACKAGE` |
| Item creation selection | One family of eligible rows | 1–16 distinct references | `save_app/loadout.rs`, `loadout-model.ts` (`selectionLimit = 16`), `LOADOUT_CAPACITY` or `LOADOUT_UNSUPPORTED` |
| Item fields | Worker replay and target audit only | No UI binary encoder | `LOADOUT_FIELD`, `LOADOUT_AMBIGUOUS`, `LOADOUT_MISSING_ITEMS`, `LOADOUT_COVERAGE_INCOMPLETE`, or `LOADOUT_STALE` |
| Direct Active Equip (Module B Scope 1) | Save-only active gear & scrolls (`22` Samurai/Ninja positions in `0x6B52DB66`); all items in `Held` (`0x938A61DD`) or `ScrollMain` (`0xD73A7C7F`); Soul Cores (`0xAB0E9943`) & Prepared Onmyo (`0xBBFB81A6`) untouched (`soul_cores_untouched: true`) | `0x6B52DB66` (22 dwords), `Held +0xE8/+0xEC`, `0xDE252889`/`0x74A03954`, `0xBAD30588` (unmastered Hell skills via `ord 351`/`ord 1329`), checksum | `loadout-extension.json`, `crates/nioh3-save/src/loadout.rs`, `LOADOUT_ITEM_IN_STORAGE`, `LOADOUT_EQUIP_INCOMPATIBLE`, `LOADOUT_COVERAGE_INCOMPLETE` |

## Evidence and exclusions

| Version and range | Evidence | Interpretation and unknowns |
| --- | --- | --- |
| PC 3.0.2.0 full preset (`0x7D6AB068`, `20 × 0x80D0`) vs small martial-arts preset (`0xFB0387E4`, `20 × 0x2FB8`) | `01-loadout-write-static-re-proof.md` (PC `3.0.2.0` static RE proof), `save_app::loadout::tests::loadout_golden_preset5_exact_32948_of_32976_parity`, [E4](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md) | `0x240B958` writes strictly `0x7D6AB068` and never touches `0xFB0387E4`. Offline golden synthesis matches `32,948 / 32,976` bytes against live `preset5-full-80D0.bin` (remaining `28` bytes fully accounted for: `16` uninitialized empty-slot stack pad bytes, `8` scroll Steam32 account-ID bytes, `4` live clan-benefit delta bytes). **In-game Shrine activation / live load acceptance of a synthesized preset remains pending.** |
| Public index, detail, review, item creation, Module A presets, Module B Scope 1 and Scope 2 direct equip | [Protocol model](../../spec/loadout/README.md) (two positive configurations and 42 named negative controls), `explicit-contracts-gate.test.ts`, `loadout.test.ts`, `invoke-with-diagnostics.test.ts` | Closed wire schema and metadata-only logging (`<= 190` UTF-8 bytes/line, zero `part=` chunks, zero `preset_name`/account/path leakage). Incomplete inventory (`Coverage::Partial`) cannot establish absence and blocks preset writes (`LOADOUT_COVERAGE_INCOMPLETE`). |
| Module B Scope 1 & Scope 2 (Direct Active Equip: 22-slot default, 30-slot opt-in) | `03-boundary-elimination-re-spec.md` §2.1–2.3, `01-soul-core-direct-equip-spec.md`, `nioh3-save` + `nioh3-protected` unit & real-save tests, `verify-loadout.mjs`, PC `3.1.1.0` `SAVEDATA02` live reload | Ships with 22-slot default (`soul_cores_untouched: true`) and explicit checkbox opt-in for 30-slot Soul Core + Prepared Onmyo sync (`soul_cores_untouched: false`, `0xAB0E9943` + `0xBBFB81A6` + `0xB4801375`). Storehouse items fail closed (`items_in_storage` / `LOADOUT_ITEM_IN_STORAGE`) and guide the player to Held or Shrine Preset. |

| Community scenario | Visible result | Verification |
| --- | --- | --- |
| No community PR | Edit and Add retain their entry points. The save review offers Add missing items, Write to empty Shrine preset (Module A) and Direct equip (Module B Scope 1) according to the advertised capabilities. Each path has its own confirmation. Item creation can lead to a fresh review for either follow-up. | `verify-loadout.mjs` exercises all three modes, blocked states, preview checks, cancellation, receipt recovery, chaining and live read-only behavior across `zh-CN`, `en-US` and `ja-JP`. The [v0.8.26 record](../product/releases/v0.8.26.md) describes the bounded swap and restore evidence. In-game activation of a synthesized Shrine preset remains pending. |

The [model source map](../../spec/loadout/README.md#actions) links `Read`,
`Review` and `Stage` to snapshot and review ownership. `Prepare`,
`PreparePreset` and `PrepareEquip` consume a fresh review. `RejectEquip`
spends the token without issuing a plan. `Discard` and `SwitchMode` clear
the owned plan. `Commit`, `FinishEquip`, `Recover` and `Refresh` model one
dispatch, the bounded transaction, observation and a new review cycle.
`ReviewConsumedOnce`, `NoDuplicateCommit` and `RecoveryBlocksWrite` cover
token reuse, replay and unresolved writes.

In Save mode, missing equipment and cores together, or scrolls separately,
can be created in a backed-up save. Module A can then write an empty Shrine
Battle Preparation slot and lock referenced local items in place, including
Storehouse items. Module B Scope 1 applies eligible Held equipment and
ScrollMain scrolls to the active positions in a separately confirmed edit.
It leaves Soul Cores and Prepared Onmyo outside the write set. Neither path
imports foreign progress or overwrites an occupied preset.

## Matching and diagnostics

### Recipient inventory and local conflicts

A scan reads all 2,500 Held, 400 ScrollMain and 4,000 Storehouse slots on the
supported layout. A valid scan can contain inconsistent *records*. Keep
the three operations independent.

| Observation | Add a missing recipe | Write a preset | Change active positions |
| --- | --- | --- | --- |
| Complete banks and consistent records | Check construction, space and allocator | Require unique references | Require unique references and valid active links |
| Unrelated repeated or sentinel serial | Same as complete. Allocate outside all occupied identities | Check the exact references across all banks | Check the exact references across all banks |
| Stale reverse link or invalid active metadata | Same as complete | Require unique references | Preserve the inconsistent active state |
| Unread Storehouse | Do not infer absence | Cannot prove unique ownership | Cannot prove unique ownership |

The local serial and index of an existing record never change during
supply. Existing pending scrolls are reserved and reported separately in
the item view. A source package's `partial_inventory` is historical
metadata. The recipient is scanned independently on every review.
One "select all" control covers every eligible reference and states how many
are manual builds and how many are illegal or modded. Manual builds start
unselected, so including them takes a click. A refresh carries that click over
only while the row keeps the same audit and legality.
Review, preparation, confirmation and backup still apply to each batch.

### Yin cores and sealed scrolls

A record that only Yin positions use is there for its talisman. When no exact
match is left, the review assigns an unused owned core whose Yin talisman is the
same and has at least as many active and inactive uses
(`VerifiedCoreTables::covers_yin`). The core must be purified and uniquely
identified. Prefer Held over Storehouse, then the highest `spell_rank`. A core
that another record matches or may match is never taken, and one core fills one
record. The row carries `talisman_core` and is not offered for creation. Yang
positions and one-item codes always ask for the exact item. An incomplete scan
assigns nothing.

A requested scroll that is owned but not revealed blocks a preset write
(`ineligible_items`). Direct equip keeps the worn scroll of that gear set, or its
empty slot, and applies the other positions. The page says so before the write
and tells the player to equip the new scroll in game after revealing it.

Portable equivalence requires both an exact recipe and the same supported PC 3.x
preset eligibility check (`preset_eligible`) across all roles. For equipment and
Soul Cores whose exported source carried dirty/corrupted table-derived internal
slot markers (`group`, `category`, or `role`, such as an unmarked Grace `role=0`,
stray `role=1`, or stale `group` from `ReplacedEffect`), `save.loadout_review`
preserves strict matching first and falls back only when no strict match exists:

- **Clean local match (`markers_repaired: true`)**: matches a local inventory
  item via `equivalent_build` (exact `kind`, `item_id`, header fields, 7-slot
  shape, and each slot's `effect_id`, `value`, `star`) **only** when the local
  item passes `record_markers_clean` (all occupied slots carry canonical
  table-derived `(group, category, role)` markers). Never matches another dirty
  local item.
- **Clean manual rebuild (`audit: "modded"`, `markers_repaired: true`)**: seeded
  native replay (`replayed`) still requires strict `equivalent`. Manual rebuild
  (`new_equipment_for` → `build_equipment_record`, which always writes canonical
  table-derived markers) admits a dirty-marker source when `equivalent_build`
  and `record_markers_clean` both hold, writing only clean markers to the target
  save so re-reviewing the same dirty package matches the newly created clean
  item and unlocks Module A Shrine preset write chaining.
- **Scrolls remain 100% strict**: `equivalent_build` is identical to exact
  `equivalent` for scrolls, `record_markers_clean` returns `false`, and modified
  scrolls continue failing closed with `scroll_modified_from_drop`.
- **UI disclosure**: any review row with `markers_repaired: true` displays a
  warning note (`var(--a-warn)`) telling the player that source markers were
  dirty and will either be rebuilt cleanly (`missing`) or were matched to a
  clean local item.

Equipment, Soul Cores, and scrolls exclude unpurified flag `0x400` at `+0x18`,
scrolls require `0x01000000` there, and Module A preset readiness additionally
enforces slot/style legality, Soul Core Magic attribute thresholds, Soul Core
identity distinctness, and Held bag headroom for distinct Storehouse withdrawals
(`storehouse_capacity`). Note one native Shrine preview quirk at exact capacity
(`occupied_held == 1999`, `max_free == 1`): during PC `3.0.2.0` `0x2402AE0` dry-run
(`r12b == 0`), a single Storehouse item shared across Samurai and Ninja styles is
counted twice (`2 > 1`) and raises the dry-run bag-full warning, whereas actual
apply (`r12b == 1`) withdraws the item once via `0x2405600` (so the second style
resolves it in `Held`) and succeeds. When no eligible equivalent remains, an inactive record
is unsupported (`ineligible`), and a consumed target is unsupported (`reserved`).
Neither authorizes replacement. In particular a fresh scroll in the canonical
`0x06800082` insertion state is present but ineligible; immediate re-import
leaves it unchanged and blocks preset write (`ineligible_items`) until revealed
in game. Direct equip keeps the worn scroll meanwhile. Never set a flag to force a match. Filter reserved targets before the
30-choice limit and revalidate choices on prepare.

A review with a narrower scope marks an otherwise constructible item in another
family as `other_family`. The page does not request one. Count each reference
once. Selected is the exact proposed subset, and unchanged
includes everything outside that subset. Manual construction always requires
explicit selection. Show requested effects and the construction status
before confirmation. Empty allocation pairs `(0,0)` never assign a value.

Both diagnostic layers (`broker.rs` and `invoke-with-diagnostics.ts`) select a
metadata-only path for all eight public loadout operations (including
`save.prepare_loadout_preset`, `save.prepare_loadout_equip`, and failed jobs) as
well as the desktop export channels (`review:export-loadout` and
`review:reveal-exported-loadout`). Only
the method/channel, elapsed time, byte length, bounded count or `saved`/
`revealed` flag, and a fixed failure code may enter logs (`<= 190` UTF-8
bytes/line, zero `part=` chunks, zero `preset_name`/account/path/package
leakage). Never format request or result objects for this path.

## Reproduction and limits

Run `node apps/workshop/verify-loadout.mjs --out-dir <evidence-directory>` with
the project build root on the delivery volume. The fixture supplies completed
public jobs, an ambiguous match, one selection written as a gear and a scroll batch,
a reused talisman core, a sealed scroll, Module A
Shrine preset write flows (ready, edit-invalidates-plan, prepared preview,
committed + dropdown refresh, item-to-preset chaining, and blocked states for
missing items / 20/20 full slots / invalid preset name), Module B Scope 1 direct
equip (including clears, preview mismatch and item-to-equip chaining), and
an unknown commit followed by a receipt lookup. It never reads player files. The matrix covers
`1280×720`, `1366×768`, and `1920×1080` with `80%`, `100%`, `125%`, and `150%`
text across three locales, plus compact `820×850` at `100%` and `150%`. Header
comparisons use the same shell's Edit view at each setting. Run
`verify-character-draft.mjs --out <directory>` for the original editing and
addition controls.

The save reference exposes a slot and the active snapshot supplies level.
There is no character name in these DTOs. Ambiguous matches carry opaque
references, so the picker numbers the equivalent candidates without showing
tokens or claiming extra distinguishing details. The 30 named Guardian Spirit
entries in `loadout-guardians.json` come from the three PC 3.0.2.0
`Catalog::loadout_names` projections (parameter table 574, excluding dummy
rows and ruby markup). Unknown names remain unavailable. The UI reports
the number of serialized clan benefit rows (`武家庇佑` / clan protection) and
never infers clan membership.
