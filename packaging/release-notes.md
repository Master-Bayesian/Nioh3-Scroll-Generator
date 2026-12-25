# Nioh 3 Studio v0.8.23

Download **Nioh3Studio-0.8.23-win-x64.exe**. Back up your save before editing.

- Settled live equipment additions automatically clear their pending lock and unblock Loadout and Shura Blood Jade navigation, while active or uncertain operations remain guarded.
- Live adding an ordinary rarity 5 melee weapon on PC 3.0.2.0 with Enhanced Martial Art left on default now pins the previewed Enhanced Martial Art into the reviewed plan so insertion delivers the previewed skill via post-insert CAS instead of failing pre-insert verification when the game rerolls it.
- Live Universal Equipment Search under Add Equipment now refreshes both game and save sources from the unified top Refresh control without a duplicate reload button.
- Qualifying purified five-affix R5 Crucible weapons (including R4-only Graces preserved through defilement and purification) are recognized as Natural, showing a compact badge in the list and the full explanation in the detail pane.
- Player Editor isolates Silabar Ingot container read failures so Glory, Clans, and Soul Fragments stay editable while Silabar Ingot editing fails closed with a localized reason.
- Title Progress live editing is now enabled strictly for verified PC 3.0.2.0 (ordinary and existing-defeat rows, backed by `NtContinue` DR7 resurrection prevention and live Shrine-save/reload verification), while event rows, side-path keys, zero-count defeat rows, and other game versions remain fail-closed read-only.
- Loadout import review evaluates build-relevant equivalence and displays localized per-row exclusion reasons instead of generic or raw failure codes.
- Loadout uses Clan (`武家`) wording in Chinese, and Shrine preset shortcuts display cleanly without per-slot unavailable noise when item counts are absent.
- Live Loadout reading on PC 3.0.2.0 no longer fails with `LOADOUT_UNSUPPORTED` when the packaged runtime worker starts without a preloaded scroll-generation context, and worker diagnostics record the real exit code if a worker terminates unexpectedly.
- Routine Player Editor snapshot reads (`title_progress_snapshot`, `prestige_snapshot`, `player_resources`, `shura_jade_snapshot`) now emit bounded single-line diagnostic summaries on both host and client, keeping `desktop.log` strictly within line-length bounds with zero chunk splits.
- Rarity 5 two-star Soul Cores with a zero reroll counter (such as Tatarimokke / `祟枭的魂核`) remain fail-closed as unverified pending a live PC 3.0.2.0 capture.

Controlled PC 3.0.2.0 live write and reload tests, the packaged outer-EXE live WebView2 walkthrough (33 screenshots across zh-CN/en-US/ja-JP with H1 privacy hygiene, zero overflow, zero console/page errors, and zero save drift), and the packaged worker live Title Progress smoke test (`DR7: 0/N`) cover the verified paths recorded in `docs/product/releases/v0.8.23.md`; `FB-08` two-star Soul Core reroll-0 (fail-closed `unverified`), Glory online-sync persistence (warning preserved), direct equip/preset writes (deferred), and PC 2.0.2.0 live resource/prestige writes remain outside live acceptance, and remote CI signing and public publication await explicit owner authorization. Back up your save, use supported game versions, and verify results in game.
