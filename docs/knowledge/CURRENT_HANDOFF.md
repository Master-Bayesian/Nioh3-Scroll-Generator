# Current release checkpoint — 2026-12-25

[0.8.26](../product/releases/v0.8.26.md) is the published stable release, superseding [0.8.25](../product/releases/v0.8.25.md).

## Published release evidence

- [GitHub Release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/v0.8.26) · [Outer single-file EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.26/Nioh3Studio-0.8.26-win-x64.exe) · [Stable update feed](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest/download/tauri-update.json)
- Published at `2026-12-25T23:27:01Z` with release ID `497826777`, `draft=false` and `prerelease=false`. The immutable tag `v0.8.26` and ZIP source both resolve to `9369f6c2f9fa11e6b5cc0f84673800e63170f5f1` with `dirty=false`.
- [Signed build 51862332840](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51862332840) succeeded on `main` (`37/38` steps succeeded, `1` unsigned-only retention step skipped, `extended_search=false`, including stock offline `verify-onefile-standalone.mjs`). The read-only plan passed `37/37` checks. Public verification passed `53/53` checks, including the production Ed25519 signature, ZIP CRC, byte identity for all six downloads, and agreement between `releases/latest` and the stable feed for `v0.8.26`.
- [Product Tests 51862333986](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51862333986) on `9369f6c2` failed at `23:21:09 UTC` before publication. The full profile assigned 123 tasks. **30 passed, 8 failed and 85 had no attempt recorded.** The [aggregate](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51862333986/job/160343453940) reported `CI_PREREQUISITE_FAILED` for formal models. [Documentation Tests 51864236970](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51864236970) also failed at `23:36:45 UTC`. Both results are from attempt 1 on 2026-12-25. Signing and public asset verification ran independently.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| `Nioh3Studio-0.8.26-win-x64.exe` | `16267189` | `2cd0d9056be26dc931490052203470501c5b56b2c06820333922aedaf8ab68f3` |
| `Nioh3Studio-0.8.26-win-x64.exe.sha256` | `98` | `a42856dfed8c3ccf26cc80c432ec34bbb9952d874e1dec81add10b81da594d48` |
| `Nioh3Studio-0.8.26-win-x64.sha256` | `98` | `f9a16d43655e7c3d01c4ba020797627a3785935047b09291290ddd5e88fbbe1d` |
| `Nioh3Studio-0.8.26-win-x64.zip` | `15622013` | `98e68ec183c543602598b98627e326a34e4df48fa39d611eddcaf87d34d24900` |
| `tauri-update.json` | `3360` | `d760751ceab9f311f279fa27eaf297d55cf1b2f139038e519927f74709163553` |
| `test-inventory.json` | `2938` | `bc1a736fb1d293c26ec434f2ca515359fe50b6b30e8f6172427c5a251ccc1f2a` |

## Acceptance boundaries

`v0.8.26` at `9369f6c2f9fa11e6b5cc0f84673800e63170f5f1` delivers One-Click Eye Comfort Mode (`FB-20261226-001`, pinned standalone `renodx-1.3.0` + ReShade `6.9.1` Full Add-on extracting only `ReShade64.dll` with zero effect packs), decoupled `runtime.player_resources` (`FB-20261225-001`), expanded PC `3.0.2.0`/`3.1.1.0` Title Progress unlocks, save-mode Loadout direct equip (Module B Scope 1 across the `22` Samurai/Ninja gear & scroll slots), and worker crash/stderr diagnostic hardening—with bounded evidence from the local RC2 unit suite (`313 passed / 0 failed / 2 skipped`), Round-2 deep audit (`APPROVE` through `ce03ba95`), live PC `3.1.1.0` acceptance (`run-v0826-live-accept.mjs`), read-only Tier-2 probes (`run-v0826-tier2-probes.mjs`), and RC2 outer-EXE `3`-locale WebView2 visual inspection (`15/15` screenshots, `overflow=0`, `player_resources_max_bytes=274`).

- [Loadout & Shrine presets](../engineering/LOADOUT_AND_PRESETS.md): save-mode Shrine preset writes (`0x7D6AB068`) and direct active equip across the `22` Samurai/Ninja gear & scroll slots (`0x6B52DB66` + `Held +0xE8/+0xEC` + `0xBAD30588`) are verified on real PC `3.1.1.0` / `0x0301_0001` saves (zero drift after backup restore). The preparation preview reported `active_melee_clamped=true` and `soul_cores_untouched=true`. Treat `selected_melee_count` and `soul_cores_preserved` as preparation assertions only. Neither is a separate field in the recorded preview. Post-commit checks confirmed the two changed Samurai positions (`modified_codes_match=true`) and readable character and inventory data. They did not independently read back the melee selector, Soul Core records or Prepared Onmyo bytes. **Soul Core & Prepared Onmyo direct equip (Module B Scope 2) remains deferred**; Probe B verified `0xAB0E9943`, `0xBBFB81A6`, `0x7BF6F8B4`, and a disposable `probe-soul-core.bin` round-trip (`0x4c556b23`, `applied_to_slot=false`).
- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md): PC `3.1.1.0` `SAVEDATA02` read/preview verified `477` titles and `11` editable (`8` `kind_0`, `3` `kind_2` nonzero, `no_false_eligibility_unverified=true`). Steam trophy side-path keys and absent defeat rows remain fail-closed read-only (Probe A found `0` absent defeat rows on endgame `SAVEDATA02`; an early/fresh save is needed before testing absent-defeat writes).
- Glory online-sync persistence remains unverified (warning preserved); PC `2.0.2.0` live resources/prestige writes remain outside live acceptance.
- All 7 frozen anchors and the base raw schema SHA-256 (`e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7`) remain unchanged.
