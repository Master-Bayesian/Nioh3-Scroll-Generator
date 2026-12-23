# Current release checkpoint — 2026-12-23

[0.8.21](../product/releases/v0.8.21.md) is a local, unpublished candidate based on [stable 0.8.20](../product/releases/v0.8.20.md). No release tag, signed package or update feed was created for this candidate.

## Review and verification

- Round 2 left one range display issue at `cab8cbad`. Commit `e0ecd2d6` caps the calculation before the R5 bonus and preserves the raw header. Installed PC 3 variants and a synthetic curve cover both over-cap cases.
- Recheck the exact clean commit with `tools/preflight_tauri_release.py --require-clean --expected-sha <HEAD>` through the project runner. Keep the installed catalog and Skill Capacity browser fixture enabled for the desktop suite.
- PC 3.0.2.0 planner evidence covers offline transitions and scripted browser jobs. PC 2 retains single-step prediction. Native PC 3 scroll generation remains disabled and PC 3.0.1.0 live writes remain unaccepted.
- Signed build, packaged WebView2 review, live gameplay and reload acceptance remain open. Title writes and One-Click Loadout are deferred to 0.8.22 pending the controlled captures listed in the release record.
