# Current release checkpoint — 2026-12-24

[0.8.21](../product/releases/v0.8.21.md) is the published stable release (`release_id: 494240800`, `published_at: 2026-12-23T08:23:44Z`, `releases/latest` verified), superseding [stable 0.8.20](../product/releases/v0.8.20.md). The immutable tag `v0.8.21` points to `c31b13d13c36c971cf28b548343ce2616634d021`.

## Verification and release evidence

- Signed build workflow run: https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51282873604 (`extended_search=false`, bounded `release` profile, `conclusion: success`).
- Publication helper verification: read-only plan passed `37 / 37` checks; post-publish public re-download verification passed `53 / 53` checks (production Ed25519 signature valid, `channel=stable`, `774` ZIP members / `773` declared, `dirty=false`, `6 / 6` assets byte-identical).
- Local RC1 evidence on `0e1f2c2a` passed cold startup (773 manifest members), strict WebView2 (`92 / 92`, 22 views, zero console errors) and the three-resolution walkthrough (`72 / 72`, 56 screenshots); `23caa6e9` and `c31b13d1` modified only `apps/tauri/verify-add-layout.mjs` and `packaging/release-notes.md`.
- PC 3.0.2.0 planner evidence covers offline transitions and scripted browser jobs plus packaged `save.scroll_completion_plan`. PC 2 retains single-step prediction. Native PC 3 scroll generation remains disabled and PC 3.0.1.0 live writes remain unaccepted.

## [0.8.22 local RC1](../product/releases/v0.8.22.md) (unpublished)

Wave A3 approved the pre-bump source at `a16973af`. The candidate includes universal affix search, queued equipment reads, bounded diagnostics, fresh scroll and inherited value corrections, Grace guidance and synchronized Jade gain guidance. Keep signed CI and public download verification separate from local acceptance.

- [PC 3.0.2.0 captures E1–E4](versions/pc-v3.00.02/runtime-and-live-evidence.md) cover the Jade gain, Bug #5 scroll, two title counter paths and preset 6 across PID 13120 → 15144. The game updated both the played slot and system data.
- [Title Progress](../engineering/TITLE_PROGRESS_EDIT.md) has native research observations. The production writer remains unavailable. No release enablement follows from the captures.
- [Loadouts](../engineering/LOADOUT_AND_PRESETS.md) adds a third local Equipment & Items section. Level and seven attributes, both styles and eight shared cores are visible. Live is read-only. Save creation uses a reviewed single family with backup and receipt recovery. Equipping, applying and writing presets remain deferred.
- Scripted browser and model evidence covers source behavior only. Native WebView2, a matching outer package and in-game acceptance of the integrated workflows remain open.
