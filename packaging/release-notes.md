# Nioh 3 Studio 0.8.16

Download Nioh3Studio-0.8.16-win-x64.exe and run it directly, or update from the app. Microsoft Edge WebView2 remains a Windows prerequisite.

- Fixed false "Unverified" verdicts on favorited equipment: record flag `0x0002_0000` is now recognized as the in-game favourite mark rather than an alternate drop route, and authored reward / blacksmith / Stone of Penance rules now preserve hard invariants.
- Fixed equipment effect value calculation to match PC v2.02 `0x5518A8` and `0x551B40`: added full 5-column level curves and weapon/armor familiarity scaling in both legality auditing and the editor's legal value ranges.
- Restored full 7-affix (ordinary, skill, and grace) seed search for all 52 skill-restricted accessories (including Yasakani Magatama) using each save's admitted skill pool (`admitted_skills`), with automatic fallback when a save lacks skill state.
- Restored the Legal (`合法` / `合法修改`) and Modded (`魔改`) editing modes in Character Editor: Legal mode filters candidates and enforces natural rules with familiarity-aware ranges while preserving metadata-only updates on natural items; Modded mode keeps full unrestricted editing and explicit slot preservation for manual additions.

The primary target remains PC v2.02 (2.0.2.0); the supported game versions and platform are unchanged. Return to the title screen before editing a save file, then load it in game. Keep an independent full-account backup.
