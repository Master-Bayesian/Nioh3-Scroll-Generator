# Nexus Mods edition

Nexus Mods does not accept programs that update themselves or go online without a need that is crucial to the mod. This edition is built from the same source and version as the full one, without that code.

| | Full edition | Nexus Mods edition |
| --- | --- | --- |
| Updates | Checks and installs signed updates | None. New files are posted on the mod page |
| Anonymous statistics | On by default, can be turned off | Not compiled in |
| Web links, chat and tip lines | Shown | None |
| Eye Comfort mode | Downloads and installs its components | Left out |
| Package | One EXE | A folder in a ZIP |
| Saves, search, optimizer, live editing | Same | Same |

Both editions use the same data folder, so settings, favorites and backups carry over.

## How it is separated

- The host crate has an `online` feature, on by default. Without it, `update`, `telemetry`, `visual_addon`, `onefile` and the HTTP client are not compiled. Requests for them fail as unknown channels.
- `NIOH3_EDITION=nexus` makes `apps/tauri/build.mjs` replace the online panels with `apps/workshop/nexus-stubs.tsx` and refuse a bundle that still contains one of their addresses. `tools/package_tauri.py` repeats the check on the program files.
- WebView2 starts with background networking off and with name lookups blocked.
- CI lints the offline host and builds the offline interface on every full run.

## Build and check

```powershell
./tools/build_tauri.ps1 -Python <python.exe> -Output <new folder> -Edition nexus
node apps/tauri/verify-nexus-edition.mjs --package <folder> --out <evidence folder>
```

The check opens the packaged program, looks for online controls, sends the online requests directly to the host, and watches the connections of every process it starts. Run it on the full edition with `--expect-online` to confirm that the watcher can see a connection.
