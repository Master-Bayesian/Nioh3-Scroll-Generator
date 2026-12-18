# Nioh 3 Studio 0.8.19

This Windows stable release consolidates PC 3.00.01 (`3.0.1.0`) and PC 3.00.02 (`3.0.2.0`) support, replaces the `0.8.18-beta.x` line directly so beta testers upgrade cleanly to stable, and preserves the existing PC 2.02 path for matching game files. Update inside Studio or run `Nioh3Studio-0.8.19-win-x64.exe` with Microsoft Edge WebView2 installed.

## Highlights

- **PC 3.00.01 and 3.00.02 compatibility:** Reads verified local game tables for both builds (`1,533 / 1,534` mapped `archive_03` tables are SHA-256 identical between `3.0.1.0` and `3.0.2.0`). Controlled live writes and fresh-PID cold-reload checks are accepted for PC `3.0.2.0` (including the `+0x100` held consumable carry-cap guard, locked equipment edits, `equipment_add` preview `worn` fix, and `--game-file-version 3.0.2.0` save-role selector). PC `3.0.1.0` retains its live-write warning.
- **PC3 ABI v3 GPU search (DirectCompute-first Auto):** Fused PC3 ABI v3 search runs across DirectCompute and CUDA, with `Auto` now preferring DirectCompute first while keeping explicit CUDA and DirectCompute overrides available.
- **NG4/NG5 scroll and star-effect filters:** Distinguishes NG4 Standard Battle Scroll and NG5 Calamity Scroll (Normal Shura through floor 20, Deep Shura from floor 21), adds an optional finalized-preview filter for at least one starred ordinary effect, marks starred slots on cards (including slot 7), and preserves the filter across search continuation.
- **Enhanced Martial Arts (`record +0x12`):** Supports the `353` legal Enhanced Martial Arts skills across 16 melee families on PC 3.x Ethereal (rarity 5+) non-Hell weapons, including loadout codes and favorites. Hints reflect verified `fn_068476C` channels: physical and elemental HP damage `+50%` (independent multiplier, unaffected by familiarity), Ki damage `+20%` (including Yokai max Ki reduction, no HP bonus), and `+0%` extra bonus when overridden by Hell Martial Art rules.
- **Updater, telemetry, and startup notice:** Fixes `beta -> stable` update eligibility so `0.8.18-beta.x` installations upgrade cleanly to `0.8.19` stable. Adds opt-out anonymous daily usage statistics in Settings (at most one heartbeat per UTC day and app version, sending only a SHA-256 hash of a random per-install UUID, app version, channel, UI locale, and sanitized game version — no raw ID, IP, Steam ID, username, machine name, or save data). Keeps the early-stable startup notice enabled for `0.8.19` with backup and feedback links.

## Important notes and limits

1. **Keep independent backups:** Back up your full save folder separately before editing saves or using live features.
2. **PC `3.0.1.0` live writes remain unaccepted:** Controlled live-write acceptance covers PC `3.0.2.0` only; exact executable SHA-256 verification and runtime safety checks remain enforced.
3. **Native scroll generation remains disabled on PC 3.x:** `product_enablement_allowed` remains `false` in the PC 3.x research profiles. Terrain override gameplay hits were not separately triggered during acceptance (armed and stopped cleanly only).
4. **Updater and legacy saves:** Re-signing supports recognized PC 2.x and PC 3.x layouts; ordinary field edits on legacy saves require saving once in game. The PC 2.02 path remains available for matching game files.
