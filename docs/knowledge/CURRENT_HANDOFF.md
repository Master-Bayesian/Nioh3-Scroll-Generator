# Current release checkpoint — 2026-12-24

[0.8.22](../product/releases/v0.8.22.md) is the published stable release, superseding [0.8.21](../product/releases/v0.8.21.md).

## Published release evidence

- [GitHub Release](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/tag/v0.8.22) · [Outer single-file EXE](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/v0.8.22/Nioh3Studio-0.8.22-win-x64.exe) · [Stable update feed](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/latest/download/tauri-update.json)
- Published at `2026-12-24T08:04:26Z` with release ID `495803374`, `draft=false` and `prerelease=false`. The immutable tag `v0.8.22` and ZIP source both resolve to `1459305bb8c2a654b464b1a99d7814e90e593924` with `dirty=false`.
- [Signed build 51540012986](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51540012986) succeeded on `main` with `extended_search=false`. The read-only plan passed 37/37 checks. Public verification passed 53/53 checks, including the production Ed25519 signature, ZIP CRC (776 members, 775 declared), byte identity for all six downloads and agreement between `releases/latest` and the stable feed for v0.8.22.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| `Nioh3Studio-0.8.22-win-x64.exe` | `16029967` | `40920f16ff7d19eada2e3354a5699918fe9f5e55e901ab6338de3465d78d4558` |
| `Nioh3Studio-0.8.22-win-x64.exe.sha256` | `98` | `27fba947d2989b85bfdfcf07ca27428f3ed711de1a2be1975f988093ca84ad1a` |
| `Nioh3Studio-0.8.22-win-x64.sha256` | `98` | `ed90d38fc5fdeff9aa07c60d2f4ac782cfe76b058216adf904f85e106d3f6dfc` |
| `Nioh3Studio-0.8.22-win-x64.zip` | `15384791` | `b775220b4f807cd7bbdf726bc158e26e450d52e0e1d37d2a1889e8c3810011bd` |
| `tauri-update.json` | `2076` | `08e724335e7a0c1bbbc6e14af11f72920261024495b4160f2d2a7076b1661fe4` |
| `test-inventory.json` | `2938` | `1c193036acd8d43ceff9815d1176b87870514935e8ae9f3aed257b72e58879e1` |

## Acceptance boundaries

Local RC2 at `5647c7dd` passed the matching PC 2 fixture (18/18) and a three-language outer EXE walkthrough (22 screenshots). The walkthrough covered loadout export and import review without committing changes. Only `packaging/release-notes.md` changed between RC2 and the signed build. Live gameplay, native writes and save persistence remain unverified for the published binary.

- [PC 3.0.2.0 captures E1–E4](versions/pc-v3.00.02/runtime-and-live-evidence.md) cover the Jade gain, Bug #5 scroll, two title counter paths and preset 6 across PID 13120 → 15144. The game updated both the played slot and system data.
- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md) has native research observations. Production `title_writer` returns `WriterCapability::Unavailable`. No release enablement follows from the captures.
- [Loadout](../engineering/LOADOUT_AND_PRESETS.md) adds a third local Equipment & Items section. Level and seven attributes, both styles and eight shared cores are visible. Live is read-only. Save creation uses a reviewed single family with backup and receipt recovery. Equipping, applying and writing presets remain deferred.

## Local RC1 — v0.8.23 (unpublished)

[0.8.22](../product/releases/v0.8.22.md) remains the published stable release. The local unsigned [0.8.23 RC1](../product/releases/v0.8.23.md) on `codex/dlc2-pc30001` packages Waves 1–3C (`FB-01` through `FB-07`, `FB-08` static RE kept fail-closed, and offline `title_writer` debug-session hardening).

- Production `title_writer` continues to return `WriterCapability::Unavailable`.
- All 7 frozen anchors and the base raw schema SHA-256 (`e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7`) remain unchanged; worker identities are pinned to `0.8.23`.
- No remote push, tag, signing, publication, or live-game write is authorized by this local RC1. Live gameplay attachment, native writes, save reload persistence, and any `FB-08` live capture remain open.
