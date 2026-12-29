# Update ownership and recovery

## Player workflow

Settings → Check for updates remains available after game data fails to load.
Retry startup checks after restoring the required files. The stable release page
is also available from this panel. Checking alone cannot replace files.
A failed previous-update acknowledgement keeps the rollback data and blocks staging.

Switching channels discards the previous candidate. Select a channel, check, download,
then explicitly close and install the displayed version. Stable accepts stable
manifests. Beta accepts both eligible stable and beta releases. The source build
keeps installer actions unavailable. If a background operation prevents a clean
close during installation, Studio reopens with the verified package retained.
Wait for the operation to finish and confirm installation again. A previous
click cannot start another installation. Changing channels discards that package.

Ordinary startup follows the configured data folder. An explicitly supplied
profile isolates both settings and data. Helpers preserve that choice even if
the two profile paths happen to have the same spelling. The 0.8.28 helper
always passed an explicit profile. On the first restart by that older helper,
Studio warns if a configured data directory was bypassed. Exit and reopen
Studio the usual way before making changes if you depend on that directory.
When this happens at the normal profile path, a missing settings file may
fall back to the older local pointer. A malformed primary never falls back.
This check does not create or open the relocated directory for writing.
No root is merged or selected on the player's behalf.

## Implementation map

| Model action | Implementation | Required property |
|---|---|---|
| Acknowledge | State::acknowledge_startup and Updater::acknowledge | All required handshakes and previous receipt cleanup must succeed before a packaged host can stage. Concurrent readiness signals share one successful acknowledgement. |
| Check, Observe | StartupUpdateCheck.poll and Session::published | Discovery is independent of worker readiness. Status never selects a channel. |
| Offer, Download | discovery::discover, Session::dispatch and Updater::download | Signed eligible release, explicit download of the observed generation and version. |
| Select, LateReply, Complete | Session::advance, progress and settle | A new channel retires its predecessor. Only active generations publish outcomes. A user can leave a channel after an intervening automatic check, but cannot reuse consent from an earlier selection. |
| Reserve, CloseFailed | Session::dispatch, finish_close and release_install | Only the reviewed version enters Applying. Each reservation advances the generation. No changes of selection while reserved. A failed close returns to Ready and requires a new confirmation. Only an update may resume the window on timeout. |
| Launch | CloseRequested, Updater::launch, both apply scripts and state_roots::resolve | Only clean shutdown and a reverified stage may launch. Use the startup mode captured before relocation. |

## Discovery and failures

Discovery reads the release list, then only manifests whose tag is newer than the
running version, newest first. The unsigned tag only saves requests. The signed
manifest decides what can be offered. A lost answer is asked for once more. A
manifest that still cannot be read is skipped, and the check stops after three.
If nothing could be offered and a manifest was skipped, the check fails. It never
reports the running version as current. A manifest that was read but fails its
signature or names a foreign address refuses the whole check.

Each failure names its step and one listed code. The page explains the code in
`apps/workshop/update-messages.ts`. The `[update]` lines of the operation log
keep both, with the HTTP status or Windows error number when there is one.
`status=deferred` marks a skipped manifest.

## Verification

Run `tools/check_models.ps1 -Model UpdateOwnership`, including the eleven negative
overrides. The finite model covers a bounded history of generations. A different
version, channel, generation, manifest mismatch and unclean close are distinct
inputs. A failed attempt to replace a file is additionally exercised by
`apps/tauri/verify-onefile-rollback.mjs` and the portable helper integration test.
See the native tests in `apps/tauri/src-tauri/src/update/`, the root tests
in `state_roots.rs`, and `apps/desktop/tests/startup-update-check.test.ts`.

The portable helper test deliberately inherits the installed directory as
the process working directory. Before renaming that directory, the helper
moves both its PowerShell location and its Win32 working directory to the
update cache. It starts the verified executable directly with the original
profile intent. The test also exercises failed launch and exact rollback.

The model does not prove filesystem durability, external feed availability,
WebView startup or multiplayer behavior. Exercise those boundaries separately.
