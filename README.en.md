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

## 0.8.26 highlights

Published as the [0.8.26 stable release](docs/product/releases/v0.8.26.md) ([direct EXE download](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.26/Nioh3Studio-0.8.26-win-x64.exe)). Adds One-Click Eye Comfort Mode (`FB-20261226-001`: pinned standalone `renodx-1.3.0` and official ReShade `6.9.1` Full Add-on extracting only `ReShade64.dll` with **zero effect packs**, Windows Display HDR v2/v1 + `config.xml` `<HDR>` detection, conflict-only consent, standard-ReShade auto-backup upgrade, and a regex fix preserving manual Step 3 `renodx-nioh3-sdr.addon64` copy), decoupled Player Resources (`FB-20261225-001`: isolating Ingot, Fragments, Glory, and Clans reads/writes, fixing Rank `0` new-clan reads, bounding diagnostics under `300 B`, and verified live `fragments` round-trip on PC `3.1.1.0`), expanded PC `3.0.2.0`/`3.1.1.0` Title Progress live writes (non-zero `selector` including `8915`, zero-count existing defeat rows, and all `30` event rows; `8` Steam trophy side-path keys and absent defeat rows stay read-only), save-mode Loadout direct equip (Module B Scope 1 for `22` Samurai/Ninja gear & scroll slots with `no_changes` detection and verified live `SAVEDATA02` commit/restore; Soul Cores remain untouched), and worker crash/stderr diagnostic hardening.

Verified across unit, contract, Round-2 audit (`APPROVE`), live PC `3.1.1.0` acceptance, read-only Tier-2 probes, and `3`-locale outer-EXE WebView2 visual walkthrough (`15/15` screenshots). Soul Core direct equip (Scope 2), absent defeat rows, Glory online-sync persistence, and PC `2.0.2.0` live resource/prestige writes remain outside live acceptance.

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

Mission details such as enemies, terrain, special rules, and the attempt limit
are temporary runtime changes. The app labels them as temporary and provides a
clear stop/restore action.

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
- A supported PC build of Nioh 3 for game-connected features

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
