# Ippon-Datara Studio

**English** | [Chinese](README.md)

> Find, add, edit, and protect Nioh 3 scrolls from one Windows desktop app.

[![Latest release](https://img.shields.io/github/v/release/Master-Bayesian/Nioh3-Scroll-Generator?display_name=tag&sort=semver)](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows%20x64-2563eb)
![Desktop](https://img.shields.io/badge/desktop-Tauri%202-24c8db)

Ippon-Datara Studio is a desktop toolkit for the PC version of Nioh 3. It helps
players search for game-legal scrolls, add selected results, edit scrolls they
already own, and recover from changes with verified automatic save backups.

The current edition uses **Tauri 2** and ships as one install-free EXE: download
it and double-click to run. The only shared system dependency is Microsoft Edge
WebView2 Runtime, normally already present on Windows.

[Download the latest release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest)
· [Read the current release notes](packaging/release-notes.md)

**Names in three languages:** the [glossary](docs/glossary/README.md) lists martial arts, items, yokai, effects and more in Chinese, English and Japanese.

## 0.8.39 highlights

[Release details](docs/product/releases/v0.8.39.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.39/Nioh3Studio-0.8.39-win-x64.exe)

- **Removing a scroll preview now shows the next one.** It used to jump back to the first card. When you remove several, the card you are viewing stays in front if you keep it.
- **Removed previews stay removed.** They used to come back while a search was still running.
- **Settings has an optional way to tip the authors.** Every feature stays free. Select “Don’t ask again” once and the tip line never comes back.

## 0.8.38 highlights

[Release details](docs/product/releases/v0.8.38.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.38/Nioh3Studio-0.8.38-win-x64.exe)

- **The equipment optimizer (Beta) is now in the top bar.** Select Equipment optimizer and choose a save. Pick a weapon and a move, and it finds the highest-damage build from the gear you own. It only advises and never edits your save. It needs game version 3.1.1.0.
- **Title progress no longer stays stuck on “Check previous change”.** If you kept fighting right after a change, Studio could mistake it for a mismatch and never unlock. If you are stuck now, update and select Check previous change once.
- **Clear steps when a result really cannot be confirmed.** Studio tells you to check the result in the game, quit it and load your save again.

## 0.8.37 highlights

[Release details](docs/product/releases/v0.8.37.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.37/Nioh3Studio-0.8.37-win-x64.exe)

- **The affix picker remembers your recent choices.** When you edit equipment or scrolls, or look for gear by affix, up to eight recent affixes come first. You can clear them at any time.
- **Acrobatics and Rising Frost Moon are off the skill book list.** Both are in the game data, but we found no source and no player who has them. If you have one, please tell us.
- **Clearer weight limits in the equipment optimizer.** They now name the agility grade. The old 30% and 70% figures were not accurate.

## 0.8.36 highlights

[Release details](docs/product/releases/v0.8.36.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.36/Nioh3Studio-0.8.36-win-x64.exe)

- **New: equipment optimizer (Beta).** Choose a weapon and a move. Studio finds the highest-damage build from the gear you own and lists what to change. It only advises and never edits your save. Open it from Loadouts under Equipment & Items. It needs game version 3.1.1.0.
- **Names for new gear.** Equipment and Soul Cores from the latest DLC now show their game names instead of "Unlisted item".

The optimizer is still being tested. Damage follows the game's formula and is meant for comparing builds. Moves that continue until Ki runs out are not supported yet.

## 0.8.35 highlights

[Release details](docs/product/releases/v0.8.35.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.35/Nioh3Studio-0.8.35-win-x64.exe)

- **Three more collections to check.** The Skill Capacity page now lists Crucible Wraiths, skill books and smithing texts you are missing, with the source where it is confirmed. It also points out books you hold but have not learned.
- **Forecast one exact effect.** In scroll and Soul Core forecasts, expand a name to ask for a single value range. Picking the name still accepts every effect with that name. Results show which one you get.
- **Clearer update failures.** An unreadable update file is retried or skipped. If an update fails, Studio says what to do and offers the manual download.

## 0.8.34 highlights

[Release details](docs/product/releases/v0.8.34.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.34/Nioh3Studio-0.8.34-win-x64.exe)

- **Import a build with one selection.** Missing gear, Soul Cores and scrolls share one list with a "select all" box. More than 16 items are written in batches, and the rest stay selected.
- **Yin slots use the cores you own.** If you have a core with the same talisman and at least as many uses, Studio uses the strongest one instead of adding a copy.
- **A sealed scroll no longer blocks your gear.** Direct equip keeps the scroll you wear now and changes everything else. Equip the new scroll in game after revealing it.
- **Layout.** Search conditions always use two columns, and the Amrita and gold fields line up with their buttons.

## 0.8.33 highlights

[Release details](docs/product/releases/v0.8.33.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.33/Nioh3Studio-0.8.33-win-x64.exe)

- **Live additions no longer lock up (#89).** On PC 3.1.1.0, equipment reached the game but Studio could not confirm it and blocked further additions. Successful additions now report normally, and checking a stuck record once after updating releases it. Records left by 0.7.x no longer send the check in circles.
- **Scroll search, redesigned.** Pick the playthrough, tier and rarity, then the effects, then review and add, from left to right. Every condition is in one search box and results turn like cards. Other pages share the new look.
- **Equipment categories.** The inventory, adding to a save and adding live share one list of categories with item counts.
- **One set of playthrough names.** Calamity scrolls are labelled as playthrough 4.
- **AMD graphics.** Fixed PC 2.x partial-effect searches that missed results and a background crash on exit.

## 0.8.32 highlights

[Release details](docs/product/releases/v0.8.32.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.32/Nioh3Studio-0.8.32-win-x64.exe)

- **Affix Forecast.** Plan scroll, equipment and Soul Core changes in one place. Preview a scroll after reveal while preserving the original item for insertion. A required Revision now appears on the proposed route.
- **Scroll search.** Supported PC 3.x searches can filter candidates earlier on the GPU. Speedups depend on the search and hardware.
- **Live features and drafts.** Check compatibility by feature, including clan and Glory on PC 3.1.1.0. Studio preserves the last write result after a failed refresh and warns before discarding edits.

## 0.8.31 highlights

[Release details](docs/product/releases/v0.8.31.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.31/Nioh3Studio-0.8.31-win-x64.exe)

- **Scroll forecasts.** Open Reroll & Revision prediction in Scroll Editor to preview five ordinary clears and extend to ten. Compare options, change a round or undo a decision. Extra attempts are simulated only on request. The save stays untouched.
- **Loadout import.** An unrelated duplicate no longer makes every missing item unavailable. Select a batch of up to 16 from one family. Refresh to supply the rest and see which scrolls still need a first clear.
- **New equipment.** On PC 3.1.1.0, Studio checks the NEW ITEMS marker on newly granted live equipment. Close Equipment and Inventory before adding and reopen Inventory afterwards.

## 0.8.30 highlights

[Release details](docs/product/releases/v0.8.30.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.30/Nioh3Studio-0.8.30-win-x64.exe)

- **Search by upgraded effects (#82).** On PC 3.1.1.0, choose Revision 2 and R4. In Grace, check **Show upgrade targets only** and select a target. Compare the six effects after Finishing Touches with first clear and Revision. Share the original green scroll before upgrading. The recipient's result may vary.
- **Scroll predictions.** First clear accounts for automatic star replacement. Older PC 3.x favorites refresh on open. Full IDs show the encoded Deep Shura depth.
- **Live equipment and startup.** A confirmed refusal before submission no longer blocks the next addition. Uncertain writes retain recovery protection. An explicit profile no longer depends on the default roaming folder.

## 0.8.29 highlights

[Release details](docs/product/releases/v0.8.29.md) · [Download the Windows EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.29/Nioh3Studio-0.8.29-win-x64.exe)

- **Custom scroll challenges (#81).** Pick enemies, arrange waves or roll a boss rush on PC 3.1.1.0. The default Standard mode and the owned scroll stay unchanged.
- **Shorter codes.** Share loadouts, single items or up to 100 equipment pieces. Paste older codes directly. Hold Shift while copying for 0.8.28, which supports up to 64 equipment pieces.
- **Edit and recovery protections.** Studio rechecks scroll selections, game sessions and Blood Jade targets, protects active equipment references and keeps backup history accessible. R4 upgrade filtering and co-op sharing guidance are available on PC 3.1.1.0.

## 0.8.28 highlights

Published as the [0.8.28 stable release](docs/product/releases/v0.8.28.md) ([direct EXE download](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.28/Nioh3Studio-0.8.28-win-x64.exe)). Adds Soul Core & Prepared Onmyo direct equip (Module B Scope 2), service-first loadout import with 4-state legality, framed offline share codes, Set/Grace bonus aggregation, One-Click Eye Comfort beginner UX with live DX12 sync acceptance, Title Progress absent enemy-defeat insertion support, and confirmed Glory save-bound persistence.

- **Soul Core & Prepared Onmyo direct equip (Loadout Module B Scope 2):** Keeps 22-slot gear/scroll equip (`equipment_and_scrolls`) as the default and adds an explicit opt-in checkbox for 30-slot equip (`equipment_scrolls_and_cores`) synchronizing equipped Soul Cores (`0xAB0E9943`), Prepared Onmyo (`0xBBFB81A6`), and Seen Items (`0xB4801375`) in one atomic backed-up transaction. Live-verified on PC `3.1.1.0` `SAVEDATA02` and confirmed in game before exact backup restore.
- **Service-first loadout import & 4-state legality:** Always imports binary-safe equipment, rerolled scrolls, and Soul Cores instead of silently refusing; honestly reports `verified_native`, `verified_rules`, `unknown_legality`, or `illegal_modded` with 18 closed reasons across `zh-CN` / `en-US` / `ja-JP`.
- **Framed offline share codes:** Adds full-loadout (`N3L1-START:...:N3L1-END`) and single-item (`N3I1-START:...:N3I1-END`) share codes with CRC32 checks, anti-truncation framing, chat extraction, single-item safety guards (never overwrites the other 29 slots), and a manual copy fallback when clipboard access is unavailable.
- **Set & Grace bonus aggregation fix:** Expands unlocked fixed-set, Grace, `+`, and cross-style bonus tiers using PC `3.1.1.0` `ord 273` (`67` sets, `36` Graces, `635` tiers, `407` items) and exact native `archive_17.bin` strings across all three locales (zero fallback leaks in `ja-JP`).
- **One-Click Eye Comfort beginner UX & live DX12 acceptance:** Writes `[OVERLAY] TutorialProgress=4` to a new `ReShade.ini` on clean first install so ReShade's tutorial banner stays dismissed (never overwrites an existing `ReShade.ini`), adds a plain-language 3-locale quick-start guide, and collapses the 21 advanced tuning sliders by default. Live-verified in a running PC `3.1.1.0` DX12 session (`Local\Nioh3StudioRenoDxSdrV1` acknowledged in `46 ms`, 5 RenoDX shaders registered, zero shader packs).
- **Title Progress absent enemy-defeat insertion & Glory sync clarification:** Adds `TitleCall::AbsentDefeat` (`absent.rs`, revision-3 receipt, 5th strict response arm, 3-locale UI, 144 Unicorn scenarios) for eligible absent defeat rows, and updates the 3-locale Glory note to reflect confirmed save-bound persistence (not rolled back by online sync).

Product commit `6279d24e` passed both full `Tests` (`51936053081`, `25/25` jobs, `124/124` reference tasks) and signed `release.yml` (`51935341160`, `37/38` steps), with `55/55` public download verification checks. Back up your save before editing. Supported PC builds are `3.0.2.0` and `3.1.1.0` (`2.0.2.0` legacy profile remains separate). Live absent-defeat insertion write (awaiting a mid-progress save with both allocated prestige category nodes and an unbeaten enemy) and PC `2.0.2.0` live resource/prestige writes remain outside live-game acceptance.

## 0.8.27 highlights

Published as the [0.8.27 stable release](docs/product/releases/v0.8.27.md) ([direct EXE download](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.27/Nioh3Studio-0.8.27-win-x64.exe)). Hardening release closing deep-audit findings across One-Click Eye Comfort Mode, Loadout direct equip, Player Resources, Title Progress, and host/worker diagnostics (building on [0.8.26](docs/product/releases/v0.8.26.md) and integrating PR #80 design preview, content-sized dropdowns, and compatibility-dialog copy alignment).

- **Eye Comfort Mode hardening:** ReShade `6.9.1`-faithful byte-level `ReShade.ini` parsing (`//`/`;`/`#` comments, bare keys, `,,` comma escapes, repeated lists, raw-byte `DisabledAddons` `@` matching so unrelated GBK entries never block), effective `[INSTALL] BasePath` and `RESHADE_BASE_PATH_OVERRIDE` resolution with root-identity binding, reachable unknown-flavor ReShade digest consent across quick/manual/DLL-only flows (DLL-only keeps RenoDX untouched without redundant consent), atomic Windows `ReplaceFileW` settings replacement with `.bak` preservation for malformed resets, `settings_reset_supported` gating when oversized files lack a recoverable revision, isolated `recovery_only` access when unrelated add-ons are locked, safe retired ownership after verified uninstall, CDATA-safe HDR checks, poll/write serialization, `VISUAL_DOWNLOAD_INVALID` error-phase separation, and clean `shutdown()`/`reopen()` handling.
- **Loadout direct equip & save transaction safety:** Windows `ReplaceFileW` displaced-bytes preservation (retains unexpected concurrent external generation C intact and fenced), safe exclusive `.scroll-generator.lock` (arms delete-on-close only after verifying an empty sentinel), opaque verified equip plan constructor, `SAVE_PRE_INTENT_REFUSED` on proven pre-publish first-temp failures, typed `OperationJobFailureError` fence release (raw prefix strings stay fenced), strict `SavePlan.kind` checks across every prepare method, truthful intended vs installed digest reporting, source digest hex casing normalization, and updated `Loadout.tla` (`PrepareEquip` + `33` negative controls).
- **Player Resources & Title Progress hardening:** Neutral uncertainty copy for partial/short/lost Glory writes across all three locales (no-write copy reserved for proven `rejected` or durable `not_applied` seals), persisted closed pre-dispatch refusal causes in `SEALS` across restart (`18` closed codes), bounded paginated compaction for `> 8,192` restored receipt histories, retryable failed recovery when a prior runtime owner is still finishing, recoverable nonce-valid pre-write `Stale`/`Blocked` stops across transient observation failures (genuine `Mixed` stays fenced), committed private `PAGE_READWRITE` checks on defeat counters, insertion/rehash claim structures, and existing unacquired `+0x14` claim flags, and consistent preview limits for 64-node depth / 8,192-guard budgets.
- **Host, worker & release-gate hardening:** Complete receipt business-ID and legacy `SavePlan.kind` binding, dedicated `SEARCH_INVALID_REQUEST` guidance, full 39-channel log alignment with typed boolean outcomes, saturated `ACTIVE_LIMIT=8` close restoring `Serving` without retiring healthy workers, updated privacy-safe Windows acceptance harnesses, restored closed diagnostic codes, and `verify_release_artifacts.py` negative controls.

Product commit `25dc0532` passed both full `Tests` (`51912314106`, `123/123` reference tasks) and signed `release.yml` (`51912312963`, `37/38` steps), with `55/55` public download verification checks. Local RC1/RC2 separately passed disposable-sandbox real-download Eye Comfort install/settings/uninstall verification, live PC `3.1.1.0` acceptance (Fragments round-trip, Title read/preview, `SAVEDATA02` swap commit with independent `8/8` Soul Core and untouched-slot readbacks and exact backup restore), and `3`-locale outer-EXE WebView2 visual walkthrough (`18/18` screenshots, zero SteamID leaks). In-game ReShade/RenoDX loading, Soul Core direct equip (Scope 2), absent defeat rows, Glory online-sync persistence, live PC `3.1.1.0` title mutation, and PC `2.0.2.0` live resource/prestige writes remain outside live-game acceptance.

## 0.8.26 highlights

Published as the [0.8.26 stable release](docs/product/releases/v0.8.26.md) ([direct EXE download](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.26/Nioh3Studio-0.8.26-win-x64.exe)). Adds One-Click Eye Comfort Mode (`FB-20261226-001`), decoupled Player Resources (`FB-20261225-001`), expanded PC `3.0.2.0`/`3.1.1.0` Title Progress live writes, save-mode Loadout direct equip (Module B Scope 1), and worker crash/stderr diagnostic hardening.

Historical note: before publication, v0.8.26 completed local unit checks (`313` passed / `2` skipped), live PC `3.1.1.0` acceptance (Fragments round-trip, Title read/preview, and `SAVEDATA02` two-position melee swap commit/restore), and `3`-locale outer-EXE WebView2 visual walkthrough (`15/15` screenshots). Signed build `51862332840` succeeded (`37/38` steps, `1` skipped), while the same-commit product `Tests` (`51862333986`) and documentation (`51864236970`) runs failed at the time (addressed in v0.8.27). Soul Core direct equip (Scope 2), absent defeat rows, Glory online-sync persistence, and PC `2.0.2.0` live resource/prestige writes remain outside live acceptance.

## 0.8.25 highlights

Integrates PR #78 and Issue #77 from community contributor `RUAAVICTOR` (`Saber_Li`): a redesigned three-column Loadout workspace with native Soul Core Onmyo mapping (84/84 verified against PC `3.1.1.0` archives, Yang 2 + Yin 6 talisman grid, style-switched equipment cards, attribute scratchpad, `-1 Set Bonus Requirements` calculation, and searchable pinned key-affix summary modal) while preserving empty-slot Shrine preset writes, native Save-As export with Explorer reveal, dirty-marker clean rebuilds, and full Chinese / English / Japanese localization; Skill Capacity Helper Sudama Shop Era/Region headers with a global `limit = 1` note, a clear game-bug badge and actionable-missing exclusion for the broken Hongo Yushima Ninja Note (`shop_key = 26154`, `mask = 0` in PC `3.0.2.0` / `3.1.1.0`, while preserving `claimed` status on legacy `2.0.0.2` saves), and PC 3.x gating for the 12 Shimabara DLC2 shops; plus clearer three-locale executable hash mismatch guidance and clean CI script classification.

## 0.8.24 highlights

Adds full Nioh 3 PC `3.1.1.0` (`Steam buildid 27649325`, save revision `0x0301_0001`) offline, save, GPU-accelerated scroll search, and live memory support—including Title Progress live editing on verified PC `3.1.1.0`—while keeping PC `3.0.2.0` compatibility. Also adds Shura Blood Jade `merchant_spent` tracking and authoritative available balance display across save and live modes; atomic backed-up save-mode writes into empty Shrine Battle Preparation preset slots (`0x7D6AB068`) with mandatory item locking; clean rebuild notices for dirty-marker loadout imports plus native Windows Save-As export with Explorer highlight; Soul Core reroll-counter (`+0x0C`) and star-renormalization fixes in Legal Edit and Crafting with clear zero-reroll 2-star audit reasons; and PC 3.x cross-role `context_digest` parity and exact version labels in executable hash mismatch diagnostics.

## 0.8.23 highlights

Addresses post-0.8.22 PC 3.0.2.0 feedback: settled live equipment addition locks clear automatically to unblock Loadout and Shura Blood Jade; live Universal Equipment Search uses a single unified top Refresh control; qualifying purified five-affix R5 Crucible weapons show as Natural with a compact list badge and full detail note; Silabar Ingot container failures fail closed without blocking Glory, Clans, or Soul Fragments; verified PC 3.0.2.0 enables bounded Title Progress live editing; and Loadout import review adds build-relevant equivalence, localized per-row exclusion reasons, Clan (`武家`) wording in Chinese, and cleaner Shrine preset shortcut labels.

## 0.8.22 highlights

Adds universal affix search under Add Equipment and corrects fresh scroll values on PC 3.0.2.0. Use the synchronized gain shortcut for Shura Blood Jade.

Under Equipment & Items, open Loadout to inspect Battle Preparation, export a setup or review an import. Prepare missing items one family at a time in a backed-up save. Direct equipping and preset changes remain unavailable. Title Progress stays read-only.

## 0.8.21 highlights

On verified PC 3.x installations, the scroll editor can show tied shortest reroll paths without changing the scroll. You can cancel the search. Reaching a search limit leaves other routes possible. PC 2 keeps single-step prediction.

Same-name effects show distinguishing details and ranges where available. Appearance lets you turn off the six default rarity colors and adjust text from 80% to 150% in 5% steps. Equipment editing distinguishes Blacksmith Graces from natural drops. You can review prestige changes beside read-only title progress. One-Click Loadout remains unavailable.

## What you can do

### Search for game-legal scrolls

Build a search around the result you want instead of scanning seed ranges by
hand. You can filter by:

- primary and secondary effects, including roll thresholds;
- Grace;
- enemies, legal enemy-group combinations, and the **Crucible Wraith** state
  for supported low-pool enemies;
- special rules, terrain, levels, and attempt settings;
- scroll type, playthrough, and rarity.

Search results are generated from the recovered game rules and replayed before
they are shown. You can preview a known scroll ID, compare results, save
favorites, collect candidates in the cart, and choose exactly which scrolls to
add.

### Add selected scrolls

Supported results can be added directly while you are in game or written to a
save at the title screen or with the game closed. The app verifies the
current game and save context, creates a backup, and records the operation before
it writes. Use the Backups page to restore a verified backup when you need to
return to an earlier save.

The release does **not** require Cheat Engine, Python, Node.js, or
Electron. Compatibility and safety checks remain inside the app; if the game or
save state is not supported, the operation stops instead of guessing.

### Edit scrolls you already own

The scroll editor discovers local saves and lets you review changes before
applying them. It can edit persistent basic fields and effect slots, update the
remaining attempt count, and delete selected scrolls.

Local effect editing is intentionally unrestricted. It does not automatically
make an arbitrary combination game-legal or suitable for sharing. Other players
regenerate effects from the scroll seed, so use the legal search and addition
workflow when you want a canonical result.

The temporary controls change enemies, special rules and the attempt limit
during play. Terrain stays locked to the original scene to avoid missing
enemies and shrines.

On PC 3.1.1.0, try [Custom challenge](docs/knowledge/versions/pc-v3.01.01/custom-encounters.md)
to mix up to five enemies in each of five waves, including repeated bosses and
enemies outside the scroll pool. Set reinforcement spacing, enable Wraith
status or try a temporary recommended level of 2350–3950. Some stats still use
the game's final table row. This is experimental. Try a single enemy offline
first. Apply before entering, then stop and leave the mission to restore normal
play.

### Back up and restore saves

Every supported write creates and verifies a backup first. The Backups page can
show backups for each account and save slot, open the relevant folders, restore
a selected backup, or move an app-owned backup to the Recycle Bin. Restoring a
backup checkpoints the current save again before replacement. Restoration
can run at the title screen or with the game closed, as can permanent scroll
edits and deletions.

Automatic backups are a safety layer, not a reason to skip your own long-term
save archive.

## Quick start

1. Download the file named like `Nioh3Studio-<version>-win-x64.exe` from the
   [latest release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest).
2. Keep the EXE wherever you prefer and double-click it. No installation or
   manual extraction is needed.
3. Open the same EXE whenever you want to use the app again.
4. Choose English, Simplified Chinese, or Japanese from the language control.
5. Follow the status message and in-app prompts before any game or save
   operation.

Requirements:

- Windows x64
- Microsoft Edge WebView2 Runtime
- A supported PC build of Nioh 3 for game-connected features (`3.1.1.0` live-verified for Eye Comfort DX12 `46 ms` sync, Soul Core Scope 2 direct equip, title write `id=18316`, Fragments round-trip, and Glory persistence; absent-defeat live write awaits a mid-progress save; `3.0.2.0` supported; `2.0.2.0` legacy profile remains separate)

The launcher prepares and verifies its runtime cache automatically. Old caches
have count and size limits; settings and save backups are kept separately.

### Upgrading from an older version

Download and run the install-free EXE to move from an older release. The app
checks for updates on every launch and asks before downloading a newer version;
you can also use **Settings → Check for updates**. The updater verifies its
signed payload and replaces that EXE. The previous version and download cache
are removed after the new version starts successfully.

## A simple workflow

1. **Search:** choose effects or mission conditions, run the search, and inspect
   complete previews.
2. **Collect:** favorite useful results or place them in the cart for comparison
   and batch selection.
3. **Add:** choose in-game addition or return to the title screen for save-file addition, then review
   the operation.
4. **Edit:** use Scroll editor for local changes to scrolls you already own.
5. **Recover:** use Backups if you need to inspect or restore an earlier save.

## Important boundaries

- Search and local generation do not by themselves prove that every scroll will
  propagate to a second account through normal online play.
- Local effect edits persist on your machine, but recipients regenerate effects
  from the canonical seed fields.
- Temporary mission-detail overrides are not stored as permanent scroll data.
- Game-connected features are version-gated. Do not bypass an unsupported-build
  warning.
- Let active search and save operations finish or cancel through the app before
  closing it.

## More workshop tools

Ippon-Datara Studio is intended to grow beyond the current scroll workflows.
Additional tools are in active development; the disabled **Coming soon** entry
is intentional. New tools will be documented here only after their
user flow and safety boundaries have been verified.

## License and attribution

The project is licensed under the [GNU General Public License v3.0](LICENSE)
(GPL-3.0-only): you may use, modify and redistribute it, and a modified
version you distribute must be released under the same license with its source.
Third-party software terms and attributions are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Help and diagnostics

For a problem report, open **Settings → Copy log** and include the copied details
with a clear description of what you were doing. Runtime logs are size-limited
and rotated automatically.

The earlier intermittent live-add and title-save reports could not be reliably
reproduced and are closed for this cycle. If either happens again, include the
affected save and a fresh log so the new incident can be investigated.

- [Open a GitHub issue](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues)
- QQ group: `1106302479`
- Authors: MasterBayesian and Saber_Li

Versioned reverse-engineering records live under
[docs/knowledge/versions](docs/knowledge/versions/pc-v2.00.02/README.md); shipped
behavior is listed in the [feature catalog](docs/product/FEATURES.md).
