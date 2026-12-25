# Current release checkpoint — 2026-12-25

[0.8.24](../product/releases/v0.8.24.md) is the published stable release, superseding [0.8.23](../product/releases/v0.8.23.md). Local release candidate [0.8.25 RC1](../product/releases/v0.8.25.md) is prepared on `codex/dlc2-pc30001` with the redesigned three-column Loadout workspace and native Soul Core Onmyo mapping (PR #78), Skill Capacity Helper Sudama Shop Era/Region annotations and `shop_key = 26154` game-bug warning (Issue #77), clearer three-locale executable hash mismatch guidance, and CI verification script classification (strictly local; not pushed, tagged, signed, or published).

## Published release evidence

- [GitHub Release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/v0.8.24) · [Outer single-file EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.24/Nioh3Studio-0.8.24-win-x64.exe) · [Stable update feed](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest/download/tauri-update.json)
- Published at `2026-12-25T11:43:47Z` with release ID `497266238`, `draft=false` and `prerelease=false`. The immutable tag `v0.8.24` and ZIP source both resolve to `239cfbf515c1c83ffe9fd7d2e28fb2e90f4be334` with `dirty=false`.
- [Signed build 51777809772](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51777809772) succeeded on `main` (`38/38` steps, `extended_search=false`, including stock offline `verify-onefile-standalone.mjs`). The read-only plan passed `37/37` checks. Public verification passed `53/53` checks, including the production Ed25519 signature, ZIP CRC (`777` members, `776` declared), byte identity for all six downloads, and agreement between `releases/latest` and the stable feed for `v0.8.24`.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| `Nioh3Studio-0.8.24-win-x64.exe` | `16150010` | `44dd58c31f21a161d30127683677f6beba3f2ab0dd9aab60c2c47cf5abe06387` |
| `Nioh3Studio-0.8.24-win-x64.exe.sha256` | `98` | `43e688cbc8e5c33d48eae3d08659e4a29ed473e46e602a1d2e55b87132d3944d` |
| `Nioh3Studio-0.8.24-win-x64.sha256` | `98` | `35c626d360d3f47e8a61b3b5bf9da27134bfa6a5f4629e96987e19907d4e8b53` |
| `Nioh3Studio-0.8.24-win-x64.zip` | `15504834` | `590aa677c0ab83da3ca2250cfb58b586c21a54aecd06ab4abb3799d2c066234d` |
| `tauri-update.json` | `2751` | `fac0c88968d65015b1242e84309ff5c34a4ff1b13c20645d91e31ae6e3f46a1f` |
| `test-inventory.json` | `2938` | `2b4205575f8ed1e2948b0f7e78a2baeb5763cb8f51e3f9dace1472dbd74d89f3` |

## Acceptance boundaries

Local RC1 at `239cfbf515c1c83ffe9fd7d2e28fb2e90f4be334` passed all source/Rust/Clippy/browser/quality/doc gates, serialized packaged acceptance (`verify-host-package`, `verify-worker-identity` `3/3`, `verify-onefile`, `standalone-live-host` `3/3` on live PC `3.1.1.0` with `0` game writes and cross-role `contextDigest=187a2eae20aa1f4cc561a3d1d2792db89ebadbb7a30e689da7da50ebc2a007bf`), and a 17-screenshot three-locale (`zh-CN`/`en-US`/`ja-JP`) outer-EXE live WebView2 walkthrough against PC `3.1.1.0` (`desktop.log`: `308` lines, `0` `part=` chunks, max line `1,005` B, `0` overflow, `0` console/page errors, `0` Steam save drift).

- [Loadout & Shrine presets](../engineering/LOADOUT_AND_PRESETS.md): save-mode Shrine Battle Preparation preset writes into empty slots (`0x7D6AB068`, mandatory item locking, atomic backed-up transaction), Loadout clean rebuild with dirty-marker notice, and native Windows Save-As export with Explorer reveal are verified on PC `3.0.2.0`/`3.1.1.0` and real `0x0301_0001` saves; **direct equipped-gear overwrite remains deferred**.
- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md): live write verification was completed on PC `3.0.2.0` (`WriterCapability::OrdinaryAndExistingDefeat`), while on PC `3.1.1.0` all 477 titles read cleanly and the `selector=8915` hub scene remained fail-closed (`eligibility_unverified`); event rows, side-path keys, and zero-count/absent defeat rows remain fail-closed read-only.
- **Next-release backlog:** PR #78 / Issue #77 are slated for `v0.8.25`.
- Glory online-sync persistence remains unverified (warning preserved); PC `2.0.2.0` live resources/prestige writes remain outside live acceptance.
- All 7 frozen anchors and the base raw schema SHA-256 (`e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7`) remain unchanged.
