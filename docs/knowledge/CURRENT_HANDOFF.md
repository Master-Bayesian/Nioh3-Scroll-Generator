# Current release checkpoint — 2026-12-25

[0.8.25](../product/releases/v0.8.25.md) is the published stable release, superseding [0.8.24](../product/releases/v0.8.24.md). Local release candidate [0.8.26 RC1](../product/releases/v0.8.26.md) is prepared on `codex/dlc2-pc30001` with One-Click Eye Comfort Mode (`FB-20261226-001`), decoupled Player Resources (`FB-20261225-001`), expanded PC `3.0.2.0`/`3.1.1.0` Title Progress live writes, save-mode Loadout direct equip (Module B Scope 1), and worker crash/diagnostic hardening (strictly local; not pushed, tagged, signed, or published).

## Published release evidence

- [GitHub Release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/v0.8.25) · [Outer single-file EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.25/Nioh3Studio-0.8.25-win-x64.exe) · [Stable update feed](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest/download/tauri-update.json)
- Published at `2026-12-25T12:52:32Z` with release ID `497322099`, `draft=false` and `prerelease=false`. The immutable tag `v0.8.25` and ZIP source both resolve to `6ee0ceef21ca7bfb821b09442c75dc2c5b700da6` with `dirty=false`.
- [Signed build 51786679390](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51786679390) succeeded on `main` (`37/38` steps succeeded, `1` unsigned-only retention step skipped, `extended_search=false`, including stock offline `verify-onefile-standalone.mjs`). The read-only plan passed `37/37` checks. Public verification passed `53/53` checks, including the production Ed25519 signature, ZIP CRC (`777` members, `776` declared), byte identity for all six downloads, and agreement between `releases/latest` and the stable feed for `v0.8.25`.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| `Nioh3Studio-0.8.25-win-x64.exe` | `16163964` | `7f9af624085ebd15e9fff07ef20cbcfbe1cad42d3b9afecccc3833dd7409fb1d` |
| `Nioh3Studio-0.8.25-win-x64.exe.sha256` | `98` | `acae676e93e94fd65b542d98b6715495b46d2732581c44130c876c8059894fe9` |
| `Nioh3Studio-0.8.25-win-x64.sha256` | `98` | `5a6fad45d19fc7cbe10a2e6daee574233b40233799d838b409b1cfa6bbdfb00c` |
| `Nioh3Studio-0.8.25-win-x64.zip` | `15518788` | `f9caa490d41f9d606a56dc8769ef0bf22019d77973c0cd1ee185e9774bb4c829` |
| `tauri-update.json` | `2609` | `1b7fcdd0f470b1cd4a2e9fde731af6f2b5e7275ceb2fd0c53e5c344d08653d9f` |
| `test-inventory.json` | `2938` | `278735a410417796069c9ff5ba6faf5274cd281ac2db84cc4f6331202e7a9f94` |

## Acceptance boundaries

`v0.8.25` at `6ee0ceef21ca7bfb821b09442c75dc2c5b700da6` integrates PR #78 (three-column Loadout workspace & native PC `3.1.1.0` Soul Core Onmyo mapping) and Issue #77 (Skill Capacity Helper Sudama Shop Era/Region annotations & `shop_key = 26154` game-bug warning) on top of the `v0.8.24` PC `3.1.1.0` baseline (`239cfbf515c1c83ffe9fd7d2e28fb2e90f4be334`), verified across unit, worker, Playwright, and packaged outer-EXE WebView2 gates with zero contract or schema drift.

- [Loadout & Shrine presets](../engineering/LOADOUT_AND_PRESETS.md): three-column Loadout workspace with native Soul Core Onmyo mapping (`84/84` verified against PC `3.1.1.0` archives), save-mode Shrine Battle Preparation preset writes into empty slots (`0x7D6AB068`, mandatory item locking, atomic backed-up transaction), Loadout clean rebuild with dirty-marker notice, and native Windows Save-As export with Explorer reveal are verified on PC `3.0.2.0`/`3.1.1.0` and real `0x0301_0001` saves; **direct equipped-gear overwrite remains deferred**.
- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md): live write verification was completed on PC `3.0.2.0` (`WriterCapability::OrdinaryAndExistingDefeat`), while on PC `3.1.1.0` all 477 titles read cleanly and the `selector=8915` hub scene remained fail-closed (`eligibility_unverified`); event rows, side-path keys, and zero-count/absent defeat rows remain fail-closed read-only.
- Glory online-sync persistence remains unverified (warning preserved); PC `2.0.2.0` live resources/prestige writes remain outside live acceptance.
- All 7 frozen anchors and the base raw schema SHA-256 (`e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7`) remain unchanged.
