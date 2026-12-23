# Current release checkpoint — 2026-12-23

[0.8.21](../product/releases/v0.8.21.md) is the published stable release (`release_id: 494240800`, `published_at: 2026-12-23T08:23:44Z`, `releases/latest` verified), superseding [stable 0.8.20](../product/releases/v0.8.20.md). The immutable tag `v0.8.21` points to `c31b13d13c36c971cf28b548343ce2616634d021`.

## Verification and release evidence

- Signed build workflow run: https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/51282873604 (`extended_search=false`, bounded `release` profile, `conclusion: success`).
- Publication helper verification: read-only plan passed `37 / 37` checks; post-publish public re-download verification passed `53 / 53` checks (production Ed25519 signature valid, `channel=stable`, `774` ZIP members / `773` declared, `dirty=false`, `6 / 6` assets byte-identical).
- Local RC1 evidence on `0e1f2c2a` passed cold startup (773 manifest members), strict WebView2 (`92 / 92`, 22 views, zero console errors) and the three-resolution walkthrough (`72 / 72`, 56 screenshots); `23caa6e9` and `c31b13d1` modified only `apps/tauri/verify-add-layout.mjs` and `packaging/release-notes.md`.
- PC 3.0.2.0 planner evidence covers offline transitions and scripted browser jobs plus packaged `save.scroll_completion_plan`. PC 2 retains single-step prediction. Native PC 3 scroll generation remains disabled and PC 3.0.1.0 live writes remain unaccepted.

## Next target (`v0.8.22` live PC `3.0.2.0` captures)

- **Title Progress writes:** capture threshold crossing, `owner +0x5E90` acquired sync, fame/prestige non-duplication, defeat map and cold reload persistence.
- **One-Click Loadout (`PRD v1.1`):** capture Shrine Battle Preparation preset read/write paths, eight base stats, active Guardian Spirit, two Soul Core slots, Scroll slots, Samurai/Ninja isolation and the PRD cross-client field map.
