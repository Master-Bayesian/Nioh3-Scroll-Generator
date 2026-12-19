from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import warnings
from pathlib import Path
from unittest import mock

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
PRUNE_SCRIPT = REPO_ROOT / "tools" / "prune_build_cache.ps1"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cargo_target  # noqa: E402


def _write_sized(path: Path, size_bytes: int, *, age_hours: float) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"x" * size_bytes)
    ts = time.time() - age_hours * 3600.0
    os.utime(path, (ts, ts))
    return path


def _set_dir_age(path: Path, *, age_hours: float) -> None:
    ts = time.time() - age_hours * 3600.0
    os.utime(path, (ts, ts))


def _make_junction(link_path: Path, target_path: Path) -> bool:
    if os.name == "nt":
        proc = subprocess.run(
            ["cmd", "/c", "mklink", "/J", str(link_path), str(target_path)],
            capture_output=True,
            text=True,
            check=False,
        )
        return proc.returncode == 0
    try:
        link_path.symlink_to(target_path, target_is_directory=True)
        return True
    except OSError:
        return False


def _run_pruner(build_root: Path, *extra_args: str) -> dict:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")
    cmd = [
        pwsh,
        "-NoProfile",
        "-File",
        str(PRUNE_SCRIPT),
        "-BuildRoot",
        str(build_root),
        "-Json",
        *extra_args,
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    assert proc.returncode == 0, f"stderr={proc.stderr}\nstdout={proc.stdout}"
    # Filter any PowerShell WhatIf lines before parsing JSON.
    text = proc.stdout.strip()
    idx = text.find("{")
    assert idx >= 0, f"No JSON found in stdout:\n{text}\nstderr:\n{proc.stderr}"
    return json.loads(text[idx:])


def _build_synthetic_root(base: Path) -> tuple[Path, Path]:
    root = base / "synthetic-build-root"
    outside = base / "outside-target"
    outside_secret = _write_sized(outside / "secret.txt", 4096, age_hours=72)
    assert outside_secret.exists()

    # Protected deliverables (must NEVER be touched)
    _write_sized(root / "deliverables" / "v0819-release-publish" / "manifest.json", 4096, age_hours=240)
    _set_dir_age(root / "deliverables" / "v0819-release-publish", age_hours=240)
    _set_dir_age(root / "deliverables", age_hours=240)

    # Protected tmp dirs
    _write_sized(root / "tmp" / "pc3-gpu-cuda-opt" / "cuda-opt-final.patch", 2048, age_hours=240)
    _set_dir_age(root / "tmp" / "pc3-gpu-cuda-opt", age_hours=240)

    _write_sized(root / "tmp" / "nioh3-runtime-live-with-patch" / "fix.patch", 2048, age_hours=240)
    _set_dir_age(root / "tmp" / "nioh3-runtime-live-with-patch", age_hours=240)

    _write_sized(root / "tmp" / "nioh3-runtime-live-with-receipt" / "RUN_RECEIPT.json", 2048, age_hours=240)
    _set_dir_age(root / "tmp" / "nioh3-runtime-live-with-receipt", age_hours=240)

    # Recent (<24h) leaked-prefix dir & active probe
    _write_sized(root / "tmp" / "nioh3-runtime-live-fresh" / "data.bin", 2048, age_hours=1)
    _set_dir_age(root / "tmp" / "nioh3-runtime-live-fresh", age_hours=1)
    _write_sized(root / "tmp" / "v0820-probe" / "probe.bin", 2048, age_hours=0.2)
    _set_dir_age(root / "tmp" / "v0820-probe", age_hours=0.2)

    # Old leaked temp dirs (MUST be reclaimed in Stage 1)
    for name in ("nioh3-runtime-live-old", "dlc2-ui-20261216", "pc3-packaged-replay-old"):
        d = root / "tmp" / name
        _write_sized(d / "blob.bin", 8192, age_hours=72)
        _set_dir_age(d, age_hours=72)

    rust_temp_old = root / "build-cache" / "rust-temp" / "nioh3-dispatch-old"
    _write_sized(rust_temp_old / "blob.bin", 4096, age_hours=72)
    _set_dir_age(rust_temp_old, age_hours=72)

    # Junction / symlink pointing outside BuildRoot (must NEVER be followed)
    junction_parent = root / "tmp" / "nioh3-runtime-live-junction"
    junction_parent.mkdir(parents=True, exist_ok=True)
    _write_sized(junction_parent / "local.bin", 1024, age_hours=72)
    _make_junction(junction_parent / "escape", outside)
    _set_dir_age(junction_parent, age_hours=72)

    # Stage 2: TLA check dirs + protected JAR
    _write_sized(root / "tools" / "tla" / "tla2tools.jar", 4096, age_hours=240)
    tla_old = root / "tools" / "tla" / ("check-" + "a" * 32)
    _write_sized(tla_old / "state.bin", 8192, age_hours=72)
    _set_dir_age(tla_old, age_hours=72)
    tla_fresh = root / "tools" / "tla" / ("check-" + "b" * 32)
    _write_sized(tla_fresh / "state.bin", 4096, age_hours=1)
    _set_dir_age(tla_fresh, age_hours=1)
    tla_badname = root / "tools" / "tla" / "check-nothex"
    _write_sized(tla_badname / "state.bin", 4096, age_hours=72)
    _set_dir_age(tla_badname, age_hours=72)

    # Stage 3: disposable isolated targets
    iso_old = root / "build-cache" / "tauri-target" / "protected-pc30001-12345"
    _write_sized(iso_old / "dummy.bin", 8192, age_hours=72)
    _set_dir_age(iso_old, age_hours=72)
    iso_mid = root / "build-cache" / "foo-target-bar"
    _write_sized(iso_mid / "dummy.bin", 4096, age_hours=72)
    _set_dir_age(iso_mid, age_hours=72)
    iso_fresh = root / "build-cache" / "tauri-target" / "protected-pc30001-fresh"
    _write_sized(iso_fresh / "dummy.bin", 4096, age_hours=1)
    _set_dir_age(iso_fresh, age_hours=1)

    # Primary python-tests target must stay
    _write_sized(root / "build-cache" / "python-tests" / ".rustc_info.json", 512, age_hours=240)

    # Stage 4: incremental sessions
    inc_root = root / "build-cache" / "tauri-target" / "debug" / "incremental"
    inc_stale = inc_root / "crate_a-stale"
    _write_sized(inc_stale / "s-1" / "query.bin", 8192, age_hours=240)
    _set_dir_age(inc_stale, age_hours=240)
    inc_fresh = inc_root / "crate_a-fresh"
    _write_sized(inc_fresh / "s-1" / "query.bin", 4096, age_hours=1)
    _set_dir_age(inc_fresh, age_hours=1)

    # Stage 5: deps superseded hashes + sidecars + release exe
    debug_deps = root / "build-cache" / "tauri-target" / "debug" / "deps"
    _write_sized(debug_deps / "libalpha-0000000000000001.rlib", 16384, age_hours=96)
    _write_sized(debug_deps / "libalpha-0000000000000001.d", 512, age_hours=96)
    _write_sized(debug_deps / "libalpha-0000000000000002.rlib", 16384, age_hours=36)
    _write_sized(debug_deps / "libalpha-0000000000000002.d", 512, age_hours=36)
    _write_sized(debug_deps / "libbeta-1111111111111111.rlib", 8192, age_hours=96)

    rel_deps = root / "build-cache" / "tauri-target" / "release" / "deps"
    _write_sized(rel_deps / "libgamma-aaaaaaaaaaaaaaaa.rlib", 8192, age_hours=96)
    _write_sized(rel_deps / "libgamma-aaaaaaaaaaaaaaaa.lib", 512, age_hours=96)
    _write_sized(rel_deps / "libgamma-bbbbbbbbbbbbbbbb.rlib", 8192, age_hours=12)
    _write_sized(rel_deps / "libgamma-bbbbbbbbbbbbbbbb.lib", 512, age_hours=12)
    _write_sized(rel_deps / "libgamma-cccccccccccccccc.rlib", 8192, age_hours=2)

    # Protected release exe
    _write_sized(root / "build-cache" / "tauri-target" / "release" / "nioh3-protected-worker.exe", 4096, age_hours=240)

    return root, outside_secret


def test_whatif_deletes_nothing(tmp_path: Path) -> None:
    root, outside_secret = _build_synthetic_root(tmp_path)
    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-WhatIf")

    assert summary["whatIf"] is True
    assert summary["reclaimedBytes"] > 0
    # Nothing deleted in WhatIf mode
    assert (root / "tmp" / "nioh3-runtime-live-old" / "blob.bin").exists()
    assert (root / "tools" / "tla" / ("check-" + "a" * 32) / "state.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "protected-pc30001-12345" / "dummy.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "debug" / "deps" / "libalpha-0000000000000001.rlib").exists()
    assert outside_secret.exists()


def test_reclaims_expected_and_protects_invariants(tmp_path: Path) -> None:
    root, outside_secret = _build_synthetic_root(tmp_path)
    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")

    assert summary["reclaimedBytes"] > 0

    # Protected paths MUST survive intact
    assert (root / "deliverables" / "v0819-release-publish" / "manifest.json").exists()
    assert (root / "tmp" / "pc3-gpu-cuda-opt" / "cuda-opt-final.patch").exists()
    assert (root / "tmp" / "nioh3-runtime-live-with-patch" / "fix.patch").exists()
    assert (root / "tmp" / "nioh3-runtime-live-with-receipt" / "RUN_RECEIPT.json").exists()
    assert (root / "tmp" / "nioh3-runtime-live-fresh" / "data.bin").exists()
    assert (root / "tmp" / "v0820-probe" / "probe.bin").exists()
    assert outside_secret.exists()
    assert (root / "tools" / "tla" / "tla2tools.jar").exists()
    assert (root / "tools" / "tla" / ("check-" + "b" * 32) / "state.bin").exists()
    assert (root / "tools" / "tla" / "check-nothex" / "state.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "protected-pc30001-fresh" / "dummy.bin").exists()
    assert (root / "build-cache" / "python-tests" / ".rustc_info.json").exists()
    assert (root / "build-cache" / "tauri-target" / "debug" / "incremental" / "crate_a-fresh" / "s-1" / "query.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "release" / "nioh3-protected-worker.exe").exists()

    # Reclaimed Stage 1 items
    assert not (root / "tmp" / "nioh3-runtime-live-old").exists()
    assert not (root / "tmp" / "dlc2-ui-20261216").exists()
    assert not (root / "tmp" / "pc3-packaged-replay-old").exists()
    assert not (root / "build-cache" / "rust-temp" / "nioh3-dispatch-old").exists()

    # Reclaimed Stage 2 items
    assert not (root / "tools" / "tla" / ("check-" + "a" * 32)).exists()

    # Reclaimed Stage 3 items
    assert not (root / "build-cache" / "tauri-target" / "protected-pc30001-12345").exists()
    assert not (root / "build-cache" / "foo-target-bar").exists()

    # Reclaimed Stage 4 items
    assert not (root / "build-cache" / "tauri-target" / "debug" / "incremental" / "crate_a-stale").exists()

    # Reclaimed Stage 5 superseded hashes while keeping newest + <24h copies
    debug_deps = root / "build-cache" / "tauri-target" / "debug" / "deps"
    assert not (debug_deps / "libalpha-0000000000000001.rlib").exists()
    assert not (debug_deps / "libalpha-0000000000000001.d").exists()
    assert (debug_deps / "libalpha-0000000000000002.rlib").exists()
    assert (debug_deps / "libalpha-0000000000000002.d").exists()
    assert (debug_deps / "libbeta-1111111111111111.rlib").exists()

    rel_deps = root / "build-cache" / "tauri-target" / "release" / "deps"
    assert not (rel_deps / "libgamma-aaaaaaaaaaaaaaaa.rlib").exists()
    assert not (rel_deps / "libgamma-aaaaaaaaaaaaaaaa.lib").exists()
    assert (rel_deps / "libgamma-bbbbbbbbbbbbbbbb.rlib").exists()
    assert (rel_deps / "libgamma-bbbbbbbbbbbbbbbb.lib").exists()
    assert (rel_deps / "libgamma-cccccccccccccccc.rlib").exists()


def test_stops_early_when_within_budget(tmp_path: Path) -> None:
    root, _ = _build_synthetic_root(tmp_path)
    summary = _run_pruner(root, "-MaxCacheGiB", "100", "-MinFreeGiB", "0")

    assert summary["reclaimedBytes"] == 0
    assert all(stage["skippedBecauseWithinBudget"] for stage in summary["stages"])
    assert (root / "tmp" / "nioh3-runtime-live-old" / "blob.bin").exists()
    assert (root / "tools" / "tla" / ("check-" + "a" * 32) / "state.bin").exists()


def test_cargo_target_maybe_prune_guards(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    root = tmp_path / "build-root"
    root.mkdir()
    monkeypatch.delenv("CI", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE", raising=False)

    # Skips in CI
    monkeypatch.setenv("CI", "1")
    monkeypatch.setenv("NIOH3_AUTO_PRUNE", "1")
    with mock.patch("cargo_target.subprocess.run") as run_mock:
        cargo_target._maybe_prune_build_root(root)
        run_mock.assert_not_called()

    # Skips when NIOH3_NO_AUTO_PRUNE=1
    monkeypatch.delenv("CI")
    monkeypatch.setenv("NIOH3_NO_AUTO_PRUNE", "1")
    with mock.patch("cargo_target.subprocess.run") as run_mock:
        cargo_target._maybe_prune_build_root(root)
        run_mock.assert_not_called()

    # Runs once on opt-in, then respects 15-minute cooldown
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE")
    fake_result = subprocess.CompletedProcess(args=[], returncode=0, stdout="", stderr="")
    with (
        mock.patch("cargo_target.shutil.which", return_value="pwsh"),
        mock.patch("cargo_target.subprocess.run", return_value=fake_result) as run_mock,
    ):
        cargo_target._maybe_prune_build_root(root)
        assert run_mock.call_count == 1
        assert (root / "tmp" / ".prune-cooldown").is_file()
        cargo_target._maybe_prune_build_root(root)
        assert run_mock.call_count == 1

    # Missing pwsh warns only, never raises
    (root / "tmp" / ".prune-cooldown").unlink()
    with (
        mock.patch("cargo_target.shutil.which", return_value=None),
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root)
        assert any("pwsh not found" in str(w.message) for w in caught)
