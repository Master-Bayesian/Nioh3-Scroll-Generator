# Nioh 3 Studio v0.8.23

Download **Nioh3Studio-0.8.23-win-x64.exe**. Back up your save before editing.

- Settled live equipment additions automatically clear their pending lock and unblock Loadout and Shura Blood Jade navigation, while active or uncertain operations remain guarded.
- Live Universal Equipment Search under Add Equipment now refreshes both game and save sources from the unified top Refresh control without a duplicate reload button.
- Qualifying purified five-affix R5 Crucible weapons (including R4-only Graces preserved through defilement and purification) are recognized as Natural, showing a compact badge in the list and the full explanation in the detail pane.
- Player Editor isolates Silabar Ingot container read failures so Glory, Clans, and Soul Fragments stay editable while Silabar Ingot editing fails closed with a localized reason.
- Loadout import review evaluates build-relevant equivalence and displays localized per-row exclusion reasons instead of generic or raw failure codes.
- Loadout uses Clan (`武家`) wording in Chinese, and Shrine preset shortcuts display cleanly without per-slot unavailable noise when item counts are absent.
- Live Loadout reading on PC 3.0.2.0 no longer fails with `LOADOUT_UNSUPPORTED` when the packaged runtime worker starts without a preloaded scroll-generation context, and worker diagnostics record the real exit code if a worker terminates unexpectedly.
- Rarity 5 two-star Soul Cores with a zero reroll counter (such as Tatarimokke / `祟枭的魂核`) remain fail-closed as unverified pending a live PC 3.0.2.0 capture. Title Progress remains read-only while live writing awaits further safety evidence.

Offline checks, synthetic saves and simulated previews cannot establish live-game compatibility, native gameplay writes or save persistence. Use supported game versions and verify results in game.
