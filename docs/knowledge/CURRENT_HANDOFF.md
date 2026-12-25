# Current release checkpoint — 2026-12-25

[0.8.23](../product/releases/v0.8.23.md) is the published stable release, superseding [0.8.22](../product/releases/v0.8.22.md). Local release candidate [0.8.24 RC1](../product/releases/v0.8.24.md) is prepared on `codex/dlc2-pc30001` with full PC `3.1.1.0` (`Steam buildid 27649325`, save `0x0301_0001`) support, Shura Blood Jade `merchant_spent` accounting, save-mode Shrine Battle Preparation preset writes, Loadout clean rebuild and native Save-As export, Soul Core two-star reroll-counter parity, and PC 3.x cross-role `context_digest` parity (strictly local; not pushed, tagged, signed, or published).

## Published release evidence

- [GitHub Release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/v0.8.23) · [Outer single-file EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.23/Nioh3Studio-0.8.23-win-x64.exe) · [Stable update feed](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest/download/tauri-update.json)
- Published at `2026-12-25T02:29:49Z` with release ID `496844964`, `draft=false` and `prerelease=false`. The immutable tag `v0.8.23` and ZIP source both resolve to `a4c3bb5f21ea6b74dc56cd0ffc9af7fe77f25b45` with `dirty=false`.
- [Signed build 51707146451](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51707146451) succeeded on `main` (`38/38` steps, `extended_search=false`, including stock offline `verify-onefile-standalone.mjs`). The read-only plan passed `37/37` checks. Public verification passed `53/53` checks, including the production Ed25519 signature, ZIP CRC (`776` members, `775` declared), byte identity for all six downloads, and agreement between `releases/latest` and the stable feed for `v0.8.23`.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| `Nioh3Studio-0.8.23-win-x64.exe` | `16060878` | `738a420076fad80803cc2a17b9a6d9c45b3a75140af6c5a4c36bed9e84a8de7f` |
| `Nioh3Studio-0.8.23-win-x64.exe.sha256` | `98` | `a21b04ab3234dd16c81f06ea19bb142de5cd432aeb43a10cb44fea0570eafd36` |
| `Nioh3Studio-0.8.23-win-x64.sha256` | `98` | `2b68f229edaf8aa1a926dd66c7ec43ce888578aaf144a8875c1f56e00974711d` |
| `Nioh3Studio-0.8.23-win-x64.zip` | `15415702` | `c3145a4bcf1487a909cb8a97694b627cf9c693f6f4d5528e0bd591cdb137d1f6` |
| `tauri-update.json` | `3535` | `ca03a4fb69c7ef82d492dc5df06d376d9fb0fb66a407bf07f32dc3b310fabacf` |
| `test-inventory.json` | `2938` | `972856ad8b59e3ff3e3ee8922440f7cb7403e0b1a6c606c92706d090031c4d29` |

## Acceptance boundaries

Local RC3 at `8545cd85` (only `packaging/release-notes.md` changed between RC3 and the signed commit `a4c3bb5f`) passed all source/Rust/Clippy/browser gates, serialized packaged acceptance, a 33-screenshot three-locale outer-EXE live WebView2 walkthrough (`desktop.log`: `0` `part=` chunks, max line `1,005` B), and the packaged worker live `title_progress_edit` smoke test (live `NtContinue` DR7 resurrection on `TID 19944:288` detected, cleared, and verified `DR7: 0/327`).

- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md) live editing is enabled strictly for verified PC `3.0.2.0` (`WriterCapability::OrdinaryAndExistingDefeat`); event rows, side-path keys, zero-count/absent defeat rows, and non-PC-`3.0.2.0` builds remain fail-closed read-only.
- [Loadout](../engineering/LOADOUT_AND_PRESETS.md) live inspection, 3-locale export/review, and Stage 2 save-creation (`37792`) reload persistence are verified on PC `3.0.2.0`; direct equip and Shrine preset writes remain deferred.
- `FB-08` two-star Soul Core reroll-0 remains fail-closed (`unverified`) pending live capture; Glory online-sync persistence remains unverified (warning preserved); PC `2.0.2.0` live resources/prestige writes remain outside live acceptance.
- All 7 frozen anchors and the base raw schema SHA-256 (`e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7`) remain unchanged.
