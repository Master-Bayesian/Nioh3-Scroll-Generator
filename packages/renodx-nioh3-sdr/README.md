# RenoDX native SDR for Nioh 3

Open the **Eye Comfort Mode** tab next to **Skill Capacity** in Nioh 3 Studio. Use the [official ReShade website](https://reshade.me) to obtain the Windows x64 ReShade build with full add-on support. Import its `ReShade64.dll` (or the installed ReShade `dxgi.dll`) and the optional RenoDX `.addon64` in Studio. The download form accepts this project's tagged RenoDX release asset URL and published SHA-256. Close the game for installation, update, and restoration. Turn off Windows HDR and the game's HDR for native SDR output.

Preset 1 uses the six SDR effect groups and NeuTwo. Each group can be switched independently. The tone-map selector changes the base used by scene LUT control. Off disables the groups and preserves slider values. Changes are stored in `renodx-nioh3-sdr-studio.json` next to the game executable. While the game is running, Studio also sends settings over a versioned local Windows mapping, and the add-on acknowledges settings after updating its next-frame snapshot. The add-on loads persisted settings at startup even with Studio closed. It validates the entire preset before applying it and retains Preset 1 if the file is invalid. Studio tracks the generation, PID, and creation time of the game process targeted by its latest publish. A failed publish leaves the update saved for startup and clears its expected acknowledgement. Polling reports success only when the current process acknowledges that generation or a later one.

Studio checks the Nioh 3 SDR package name and description in the PE data exports without loading the add-on. An unrecognized file at the add-on path requires explicit approval tied to its current SHA-256 before replacement. Studio backs up replaced and explicitly approved conflicting files to its application data directory under `visual-addon/backups/`. Restore and Uninstall checks current file hashes and stops if a managed file was changed outside Studio. ReShade's own INI and other settings remain user-managed.

## Reproducible standalone build

Use an x64 Windows host with the MSVC C++ workload, Windows SDK, and an explicitly selected managed Python interpreter. Check out the commit in `UPSTREAM.lock` in a clean RenoDX checkout and initialize its ReShade, gtl, frozen, json, minhook, Streamline, and Detours submodules, plus ReShade's nested `deps/imgui` submodule. Run the following from the project root with paths for your checkout, a fresh build directory, and your selected Python executable.

```powershell
packages/renodx-nioh3-sdr/scripts/build.ps1 -UpstreamRoot $RenoDxCheckout -BuildRoot $BuildDirectory -PythonExe $ManagedPython
```

The build stages source in the build directory, compiles five shader replacements, verifies their constant-buffer binding and the add-on exports, and writes the add-on and checksums under `artifact/`. The opt-in **RenoDX SDR add-on** workflow performs the same build. The add-on and ReShade are separate from the Studio executable.

Thanks to ReShade, Carlos Lopez and the RenoDX contributors, Lilium (EndlesslyFlowering), and RUAAVICTOR for the original native SDR contribution. See [third-party notices](THIRD_PARTY_NOTICES.md) for licenses and source provenance.
