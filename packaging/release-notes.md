# Nioh 3 Studio v0.8.25

Download **Nioh3Studio-0.8.25-win-x64.exe**. Back up your save before editing.

Special thanks to community contributor **RUAAVICTOR** (`Saber_Li`) for PR #78 and Issue #77.

- **Redesigned three-column Loadout workspace & native Soul Core Onmyo mapping (PR #78):** Rebuilds the Loadout view with a three-column layout, native Soul Core Onmyo talisman mapping (84/84 verified against PC `3.1.1.0` archives, Yang 2 + Yin 6 talisman grid), style-switched equipment cards, an attribute scratchpad, `-1 Set Bonus Requirements` calculation, and a searchable pinned key-affix summary modal—while preserving empty-slot Shrine Battle Preparation preset writes, native Windows Save-As export with one-click Explorer reveal, dirty-marker clean rebuilds, and full Chinese / English / Japanese localization.
- **Skill Capacity Helper Sudama Shop regional annotations & `shop_key = 26154` bug warning (Issue #77):** Edo and Shimabara (DLC2) regional Sudama merchants now display their Era and Region headers with a global `limit = 1` note. The broken Hongo Yushima Ninja Note (`shop_key = 26154`, `mask = 0` in PC `3.0.2.0` / `3.1.1.0`) displays a clear game-bug badge and is excluded from actionable missing counts (while preserving `claimed` status on legacy `2.0.0.2` saves), and the 12 Shimabara DLC2 shops are properly gated to PC 3.x saves.
- **Clearer executable hash mismatch guidance & CI hygiene:** Executable hash mismatch diagnostics now provide clearer guidance across Chinese, English, and Japanese (prompting players to update Nioh 3 Studio or verify game files in Steam), alongside clean CI verification script classification.

Local PC `3.1.1.0` offline, save-read, and packaged outer-EXE WebView2 acceptance cover the verified paths recorded in `docs/product/releases/v0.8.25.md`. Direct equipped-gear overwrite remains deferred, Glory online-sync persistence remains unverified, and PC `2.0.2.0` live resource/prestige writes remain outside live acceptance. Back up your save, use supported game versions, and verify results in game.
