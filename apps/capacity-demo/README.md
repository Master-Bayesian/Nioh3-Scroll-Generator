# Nioh 3 Skill Capacity Checker (Standalone Demo)

Standalone local web demo for inspecting **Common / Samurai / Ninja** skill capacity progress across NG1–NG4 (`2.0.0.2` / `3.0.2.0`), visualizing missing collectibles on native era maps with region slicing, and live-marking missing locations onto the in-game map (`3.0.2.0`).

## Features

- **Cross-version read-only save analysis (`decoder.py`)**:
  - Dynamically locates top-level `RNNUSR` TLV blocks (`0x6EEA1A44` capacity, `0xE255E585` unsettled note remainder `{}/4`, `0x1A7130B5` NG1–NG4 map pickups, `0x5E2C51C8` NG1–NG4 mission first-clear rewards, `0x42FF28A9` 42-region exploration rewards, `0xFAC3C42A` Sudama shop exchanges, `0xE5C70128` custom map markers).
- **Player-facing 3-module Workshop-styled UI (`index.html`)**:
  - **Map Check** (merged with region exploration rewards): 5 native era maps (Sengoku, Heian, Bakumatsu, Keian/Edo, Shimabara/DLC2), region dropdown slicing, double-click point zoom, and one-click live in-game marker injection.
  - **Mission First-Clear**: 37 capacity-granting missions grouped by era + 3 Shimabara elite/boss first-kill scrolls, filterable by era and playthrough (NG1–NG4).
  - **Sudama Exchange**: Grouped by playthrough (NG1–NG4) with auto-show when fully collected.
- **Live `3.0.2.0` map marker bridge (`live_bridge.py`)**:
  - Fail-closed version check (`3.0.2.0`), doubly-linked marker list closure check, proximity deduplication, and 12-byte readback verification.
- **Single-target native grant precheck (`verify_native_grant_single.py`)**:
  - Read-only `--dry-run` precheck by default for validating `3.0.2.0` native `BuildItem` / `AddItem` / `OrMaskA` / `DrainPickupQueue` fingerprints and target baseline before authorized live testing.

## Quick Start

1. Build the local read-only decryptor binary (`apps/capacity-demo/bin/save_decrypt.exe`) from `bin/save_decrypt.rs` against `crates/nioh3-save`, or ensure `bin/save_decrypt.exe` is present.
2. Start the local server:

```powershell
python apps/capacity-demo/server.py --port 8766
```

3. Open `http://127.0.0.1:8766/` in your browser.
