from __future__ import annotations

import json
import os
import shutil
import stat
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
WRAPPER_SCRIPT = REPO_ROOT / "tools" / "run_python_tests.ps1"
LIVE_TMP_ROOT = Path(r"D:\Nioh3_v080_deliverables\tmp")

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cargo_target  # noqa: E402


def _is_reparse_point(path: Path) -> bool:
    try:
        st = os.lstat(path)
    except FileNotFoundError:
        return False
    if stat.S_ISLNK(st.st_mode):
        return True
    if os.name == "nt":
        attrs = getattr(st, "st_file_attributes", 0)
        return bool(attrs & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x0400))
    return False


def _safe_cleanup(path: Path) -> None:
    """Remove a directory tree without following NTFS junctions or symlinks."""

    if not os.path.lexists(path):
        return
    if _is_reparse_point(path):
        try:
            os.rmdir(path)
        except OSError:
            os.unlink(path)
        return
    if path.is_file():
        path.unlink(missing_ok=True)
        return
    for root_str, dirnames, filenames in os.walk(path, topdown=False, followlinks=False):
        root_dir = Path(root_str)
        for fname in filenames:
            fpath = root_dir / fname
            try:
                os.chmod(fpath, 0o666)
            except OSError:
                pass
            try:
                os.unlink(fpath)
            except OSError:
                pass
        for dname in dirnames:
            dpath = root_dir / dname
            try:
                os.rmdir(dpath)
            except OSError:
                pass
    try:
        os.rmdir(path)
    except OSError:
        pass


@pytest.fixture
def prune_sandbox() -> Path:
    base_parent = LIVE_TMP_ROOT if LIVE_TMP_ROOT.is_dir() else Path(tempfile.gettempdir())
    sandbox = Path(tempfile.mkdtemp(prefix="prune-test-", dir=base_parent))
    try:
        yield sandbox
    finally:
        _safe_cleanup(sandbox)


def _write_sized(path: Path, size_bytes: int, *, age_hours: float) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"x" * size_bytes)
    ts = time.time() - age_hours * 3600.0
    os.utime(path, (ts, ts))
    return path


def _set_dir_age(path: Path, *, age_hours: float) -> None:
    ts = time.time() - age_hours * 3600.0
    os.utime(path, (ts, ts))


def _require_junction(link_path: Path, target_path: Path) -> Path:
    """Create a real NTFS junction (or symlink on POSIX) and assert reparse attribute."""

    link_path.parent.mkdir(parents=True, exist_ok=True)
    target_path.mkdir(parents=True, exist_ok=True)
    if os.name == "nt":
        proc = subprocess.run(
            ["cmd", "/c", "mklink", "/J", str(link_path), str(target_path)],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            pytest.fail(f"Failed to create NTFS junction {link_path} -> {target_path}: {proc.stderr} {proc.stdout}")
        assert _is_reparse_point(link_path), f"Created path is not a reparse point: {link_path}"
        return link_path
    try:
        link_path.symlink_to(target_path, target_is_directory=True)
    except OSError as error:
        pytest.skip(f"Symlink creation unsupported on this OS: {error}")
    assert _is_reparse_point(link_path)
    return link_path


def _run_pruner_raw(build_root: Path, *extra_args: str) -> subprocess.CompletedProcess[str]:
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
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)


def _run_pruner(build_root: Path, *extra_args: str) -> dict:
    proc = _run_pruner_raw(build_root, *extra_args)
    assert proc.returncode == 0, f"stderr={proc.stderr}\nstdout={proc.stdout}"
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

    # Real NTFS junction pointing outside BuildRoot (must NEVER be followed or deleted; sibling local.bin IS cleaned)
    junction_parent = root / "tmp" / "nioh3-runtime-live-junction"
    junction_parent.mkdir(parents=True, exist_ok=True)
    _write_sized(junction_parent / "local.bin", 1024, age_hours=72)
    _require_junction(junction_parent / "escape", outside)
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

    # Stage 3: strict disposable isolated targets
    iso_old = root / "build-cache" / "tauri-target" / "protected-pc30001-12345-1"
    _write_sized(iso_old / "dummy.bin", 8192, age_hours=72)
    _set_dir_age(iso_old, age_hours=72)
    iso_disp = root / "build-cache" / "foo-target-disposable-1"
    _write_sized(iso_disp / "dummy.bin", 4096, age_hours=72)
    _set_dir_age(iso_disp, age_hours=72)
    iso_fresh = root / "build-cache" / "tauri-target" / "protected-pc30001-99999-1"
    _write_sized(iso_fresh / "dummy.bin", 4096, age_hours=1)
    _set_dir_age(iso_fresh, age_hours=1)

    # Ambiguous target name without marker MUST stay
    iso_ambig = root / "build-cache" / "foo-target-bar"
    _write_sized(iso_ambig / "dummy.bin", 4096, age_hours=72)
    _set_dir_age(iso_ambig, age_hours=72)

    # Primary python-tests target must stay
    _write_sized(root / "build-cache" / "python-tests" / ".rustc_info.json", 512, age_hours=240)

    # Stage 4: incremental sessions
    inc_root = root / "build-cache" / "tauri-target" / "debug" / "incremental"
    inc_stale = inc_root / "crate_a-stale"
    _write_sized(inc_stale / "s-1" / "query.bin", 8192, age_hours=240)
    _set_dir_age(inc_stale / "s-1", age_hours=240)
    _set_dir_age(inc_stale, age_hours=240)
    inc_fresh = inc_root / "crate_a-fresh"
    _write_sized(inc_fresh / "s-1" / "query.bin", 4096, age_hours=1)
    _set_dir_age(inc_fresh / "s-1", age_hours=1)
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


def test_whatif_deletes_nothing(prune_sandbox: Path) -> None:
    root, outside_secret = _build_synthetic_root(prune_sandbox)
    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-WhatIf")

    assert summary["whatIf"] is True
    assert summary["reclaimedBytes"] > 0
    assert (root / "tmp" / "nioh3-runtime-live-old" / "blob.bin").exists()
    assert (root / "tmp" / "nioh3-runtime-live-junction" / "local.bin").exists()
    assert (root / "tools" / "tla" / ("check-" + "a" * 32) / "state.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "protected-pc30001-12345-1" / "dummy.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "debug" / "deps" / "libalpha-0000000000000001.rlib").exists()
    assert outside_secret.exists()


def test_reclaims_expected_and_protects_invariants_and_real_junction(prune_sandbox: Path) -> None:
    root, outside_secret = _build_synthetic_root(prune_sandbox)
    junction_dir = root / "tmp" / "nioh3-runtime-live-junction"
    assert _is_reparse_point(junction_dir / "escape")

    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary["reclaimedBytes"] > 0

    # Protected paths MUST survive intact
    assert (root / "deliverables" / "v0819-release-publish" / "manifest.json").exists()
    assert (root / "tmp" / "pc3-gpu-cuda-opt" / "cuda-opt-final.patch").exists()
    assert (root / "tmp" / "nioh3-runtime-live-with-patch" / "fix.patch").exists()
    assert (root / "tmp" / "nioh3-runtime-live-with-receipt" / "RUN_RECEIPT.json").exists()
    assert (root / "tmp" / "nioh3-runtime-live-fresh" / "data.bin").exists()
    assert (root / "tmp" / "v0820-probe" / "probe.bin").exists()
    assert (root / "tools" / "tla" / "tla2tools.jar").exists()
    assert (root / "tools" / "tla" / ("check-" + "b" * 32) / "state.bin").exists()
    assert (root / "tools" / "tla" / "check-nothex" / "state.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "protected-pc30001-99999-1" / "dummy.bin").exists()
    assert (root / "build-cache" / "foo-target-bar" / "dummy.bin").exists()
    assert (root / "build-cache" / "python-tests" / ".rustc_info.json").exists()
    assert (root / "build-cache" / "tauri-target" / "debug" / "incremental" / "crate_a-fresh" / "s-1" / "query.bin").exists()
    assert (root / "build-cache" / "tauri-target" / "release" / "nioh3-protected-worker.exe").exists()

    # Finding 7: real junction target survives AND non-linked sibling is cleaned
    assert outside_secret.exists()
    assert _is_reparse_point(junction_dir / "escape")
    assert not (junction_dir / "local.bin").exists()

    # Reclaimed Stage 1 items
    assert not (root / "tmp" / "nioh3-runtime-live-old").exists()
    assert not (root / "tmp" / "dlc2-ui-20261216").exists()
    assert not (root / "tmp" / "pc3-packaged-replay-old").exists()
    assert not (root / "build-cache" / "rust-temp" / "nioh3-dispatch-old").exists()

    # Reclaimed Stage 2 items
    assert not (root / "tools" / "tla" / ("check-" + "a" * 32)).exists()

    # Reclaimed Stage 3 items
    assert not (root / "build-cache" / "tauri-target" / "protected-pc30001-12345-1").exists()
    assert not (root / "build-cache" / "foo-target-disposable-1").exists()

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


def test_stops_early_when_within_budget(prune_sandbox: Path) -> None:
    root, _ = _build_synthetic_root(prune_sandbox)
    summary = _run_pruner(root, "-MaxCacheGiB", "100", "-MinFreeGiB", "0")

    assert summary["reclaimedBytes"] == 0
    assert all(stage["skippedBecauseWithinBudget"] for stage in summary["stages"])
    assert (root / "tmp" / "nioh3-runtime-live-old" / "blob.bin").exists()
    assert (root / "tools" / "tla" / ("check-" + "a" * 32) / "state.bin").exists()


def test_finding1_fail_closed_protection_across_stages_and_aggressive(prune_sandbox: Path) -> None:
    root = prune_sandbox / "root-f1"

    # Stage 2 TLC: old top dir, fresh descendant
    tla_fresh_child = root / "tools" / "tla" / ("check-" + "c" * 32)
    _write_sized(tla_fresh_child / "sub" / "fresh.bin", 2048, age_hours=0.5)
    _set_dir_age(tla_fresh_child / "sub", age_hours=240)
    _set_dir_age(tla_fresh_child, age_hours=240)

    # Stage 3 disposable targets with old top-dir mtimes but protected/recent descendants
    bc = root / "build-cache"
    t_exe = bc / "protected-pc30001-10001-1"
    _write_sized(t_exe / "release" / "worker.exe", 4096, age_hours=240)
    _write_sized(t_exe / "other.bin", 4096, age_hours=240)
    _set_dir_age(t_exe / "release", age_hours=240)
    _set_dir_age(t_exe, age_hours=240)

    t_patch = bc / "protected-pc30001-10002-1"
    _write_sized(t_patch / "nested" / "fix.patch", 1024, age_hours=240)
    _write_sized(t_patch / "other.bin", 4096, age_hours=240)
    _set_dir_age(t_patch / "nested", age_hours=240)
    _set_dir_age(t_patch, age_hours=240)

    t_receipt = bc / "protected-pc30001-10003-1"
    _write_sized(t_receipt / "nested" / "RUN_RECEIPT.json", 1024, age_hours=240)
    _write_sized(t_receipt / "other.bin", 4096, age_hours=240)
    _set_dir_age(t_receipt / "nested", age_hours=240)
    _set_dir_age(t_receipt, age_hours=240)

    t_recent = bc / "protected-pc30001-10004-1"
    _write_sized(t_recent / "nested" / "fresh.bin", 1024, age_hours=0.5)
    _write_sized(t_recent / "other.bin", 4096, age_hours=240)
    _set_dir_age(t_recent / "nested", age_hours=240)
    _set_dir_age(t_recent, age_hours=240)

    # Ambiguous name without marker stays; explicit marker cleans
    t_ambig = bc / "foo-target-bar"
    _write_sized(t_ambig / "old.bin", 4096, age_hours=240)
    _set_dir_age(t_ambig, age_hours=240)

    t_marked = bc / "custom-target-owner"
    _write_sized(t_marked / ".nioh3-disposable-target", 16, age_hours=240)
    _write_sized(t_marked / "old.bin", 4096, age_hours=240)
    _set_dir_age(t_marked, age_hours=240)

    # Stage 4 incremental with old top-dir mtime + fresh child
    primary = bc / "tauri-target"
    inc_child_fresh = primary / "debug" / "incremental" / "inc-old-top"
    _write_sized(inc_child_fresh / "s-1" / "fresh.bin", 2048, age_hours=0.5)
    _set_dir_age(inc_child_fresh / "s-1", age_hours=240)
    _set_dir_age(inc_child_fresh, age_hours=240)

    # Stage 6 -Aggressive: debug\ contains a nested patch file -> MUST NOT delete debug\
    _write_sized(primary / "debug" / "notes" / "keep.patch", 512, age_hours=240)
    _set_dir_age(primary / "debug" / "notes", age_hours=240)
    _set_dir_age(primary / "debug", age_hours=240)

    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-Aggressive")
    assert summary["protectedCount"] > 0

    assert (tla_fresh_child / "sub" / "fresh.bin").exists()
    assert (t_exe / "release" / "worker.exe").exists()
    assert (t_exe / "other.bin").exists()
    assert (t_patch / "nested" / "fix.patch").exists()
    assert (t_patch / "other.bin").exists()
    assert (t_receipt / "nested" / "RUN_RECEIPT.json").exists()
    assert (t_receipt / "other.bin").exists()
    assert (t_recent / "nested" / "fresh.bin").exists()
    assert (t_recent / "other.bin").exists()
    assert (t_ambig / "old.bin").exists()
    assert not t_marked.exists()
    assert (inc_child_fresh / "s-1" / "fresh.bin").exists()
    assert (primary / "debug" / "notes" / "keep.patch").exists()


def test_finding2_python_hook_refuses_redirected_tmp_and_cooldown(
    prune_sandbox: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv("CI", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    monkeypatch.delenv("TF_BUILD", raising=False)
    monkeypatch.delenv("BUILD_BUILDID", raising=False)
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE", raising=False)
    monkeypatch.setenv("NIOH3_AUTO_PRUNE", "1")

    outside = prune_sandbox / "outside-f2"
    external_secret = _write_sized(outside / "important.txt", 128, age_hours=72)
    original_bytes = external_secret.read_bytes()

    # Case A: root/tmp is a real NTFS junction pointing outside
    root_a = prune_sandbox / "root-f2a"
    root_a.mkdir()
    _require_junction(root_a / "tmp", outside)
    with (
        mock.patch("cargo_target.subprocess.run") as run_mock,
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root_a)
        run_mock.assert_not_called()
        assert any("reparse point" in str(w.message).lower() for w in caught)
    assert not (outside / ".prune-lock").exists()
    assert not (outside / ".prune-cooldown").exists()
    assert external_secret.read_bytes() == original_bytes

    # Case B: root/tmp/.prune-cooldown is a real NTFS junction pointing outside
    root_b = prune_sandbox / "root-f2b"
    (root_b / "tmp").mkdir(parents=True)
    _require_junction(root_b / "tmp" / ".prune-cooldown", outside)
    with (
        mock.patch("cargo_target.subprocess.run") as run_mock,
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root_b)
        run_mock.assert_not_called()
        assert any("cooldown" in str(w.message).lower() for w in caught)
    assert external_secret.read_bytes() == original_bytes

    # Case C: non-numeric regular cooldown file is not silently overwritten
    root_c = prune_sandbox / "root-f2c"
    (root_c / "tmp").mkdir(parents=True)
    nonnum = root_c / "tmp" / ".prune-cooldown"
    nonnum.write_text("NOT_A_TIMESTAMP\n", encoding="utf-8")
    with (
        mock.patch("cargo_target.shutil.which", return_value="pwsh"),
        mock.patch("cargo_target.subprocess.run") as run_mock,
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root_c)
        run_mock.assert_not_called()
        assert any("non-numeric" in str(w.message).lower() for w in caught)
    assert nonnum.read_text(encoding="utf-8") == "NOT_A_TIMESTAMP\n"


def test_finding2_pruner_skips_tools_junction_during_size_accounting(prune_sandbox: Path) -> None:
    root = prune_sandbox / "root-f2-tools"
    root.mkdir()
    outside_tools = prune_sandbox / "outside-tools"
    big_tla = outside_tools / "tla" / ("check-" + "d" * 32)
    _write_sized(big_tla / "huge.bin", 2 * 1024 * 1024, age_hours=72)
    _set_dir_age(big_tla, age_hours=72)
    _require_junction(root / "tools", outside_tools)

    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary["beforeCacheGiB"] == 0.0
    assert (big_tla / "huge.bin").exists()


def test_finding3_cargo_lock_contention_skips_target_safely(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    root = prune_sandbox / "root-f3"
    target = root / "build-cache" / "tauri-target"
    lock_file = target / ".cargo-lock"
    lock_file.parent.mkdir(parents=True, exist_ok=True)
    lock_file.write_bytes(b"")

    stale_inc = target / "debug" / "incremental" / "crate_locked-1"
    _write_sized(stale_inc / "s-1" / "q.bin", 4096, age_hours=240)
    _set_dir_age(stale_inc / "s-1", age_hours=240)
    _set_dir_age(stale_inc, age_hours=240)

    debug_deps = target / "debug" / "deps"
    _write_sized(debug_deps / "liblock-0000000000000001.rlib", 4096, age_hours=240)
    _write_sized(debug_deps / "liblock-0000000000000002.rlib", 4096, age_hours=48)

    ready_file = prune_sandbox / "lock-ready.flag"
    release_file = prune_sandbox / "lock-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{lock_file}', "
        "[System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None); "
        "try { "
        f"[System.IO.File]::WriteAllText('{ready_file}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release_file}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file.exists(), f"Lock holder failed to start: {holder.poll()}"

        summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-Aggressive")
        assert summary["skippedCount"] > 0
        assert (stale_inc / "s-1" / "q.bin").exists()
        assert (debug_deps / "liblock-0000000000000001.rlib").exists()
        assert (debug_deps / "liblock-0000000000000002.rlib").exists()
    finally:
        release_file.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)

    # After lock release, pruner reclaims the unlocked stale items cleanly.
    summary_after = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary_after["reclaimedBytes"] > 0
    assert not stale_inc.exists()
    assert not (debug_deps / "liblock-0000000000000001.rlib").exists()
    assert (debug_deps / "liblock-0000000000000002.rlib").exists()


def _make_wrapper_copy(sandbox: Path, name: str, fake_pruner_body: str, *, timeout_seconds: int = 60) -> tuple[Path, Path]:
    tools_dir = sandbox / name / "tools"
    tools_dir.mkdir(parents=True, exist_ok=True)
    wrapper_copy = tools_dir / "run_python_tests.ps1"
    text = WRAPPER_SCRIPT.read_text(encoding="utf-8")
    if timeout_seconds != 60:
        assert "$autoPruneTimeoutSeconds = 60" in text
        text = text.replace("$autoPruneTimeoutSeconds = 60", f"$autoPruneTimeoutSeconds = {timeout_seconds}", 1)
    wrapper_copy.write_text(text, encoding="utf-8", newline="\r\n")
    fake_pruner = tools_dir / "prune_build_cache.ps1"
    fake_pruner.write_text(fake_pruner_body, encoding="utf-8")
    return wrapper_copy, fake_pruner


def test_finding4_wrapper_ci_shared_cooldown_lock_nonzero_and_timeout(
    prune_sandbox: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    base_env = {
        k: v
        for k, v in os.environ.items()
        if k not in ("CI", "GITHUB_ACTIONS", "TF_BUILD", "BUILD_BUILDID", "NIOH3_NO_AUTO_PRUNE", "NIOH3_AUTO_PRUNE")
    }

    # 4a: CI=true / TF_BUILD / BUILD_BUILDID with explicit NIOH3_BUILD_ROOT skips auto-prune
    for ci_key in ("CI", "TF_BUILD", "BUILD_BUILDID"):
        root = prune_sandbox / f"root-f4-ci-{ci_key}"
        root.mkdir()
        marker = root / "ran.flag"
        wrapper, _ = _make_wrapper_copy(
            prune_sandbox,
            f"wrap-ci-{ci_key}",
            f"param([string]$BuildRoot,[double]$MinFreeGiB,[double]$MaxCacheGiB,[switch]$Quiet); Set-Content -LiteralPath '{marker}' -Value 'ran'",
        )
        env = {**base_env, "NIOH3_BUILD_ROOT": str(root), ci_key: "true"}
        proc = subprocess.run(
            [pwsh, "-NoProfile", "-File", str(wrapper), "-MinimumFreeGiB", "999999"],
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
        assert not marker.exists(), f"{ci_key} failed to suppress auto-prune"
        assert "NIOH3_BUILD_VOLUME_LOW_SPACE" in (proc.stdout + proc.stderr)

    # 4b: Shared cooldown between run_python_tests.ps1 and cargo_target.py
    root_cd = prune_sandbox / "root-f4-cd"
    root_cd.mkdir()
    marker_cd = root_cd / "ran.flag"
    wrapper_cd, _ = _make_wrapper_copy(
        prune_sandbox,
        "wrap-cd",
        f"param([string]$BuildRoot,[double]$MinFreeGiB,[double]$MaxCacheGiB,[switch]$Quiet); Add-Content -LiteralPath '{marker_cd}' -Value 'ran'",
    )
    env_cd = {**base_env, "NIOH3_BUILD_ROOT": str(root_cd)}
    proc_cd = subprocess.run(
        [pwsh, "-NoProfile", "-File", str(wrapper_cd), "-MinimumFreeGiB", "999999"],
        env=env_cd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    assert marker_cd.exists()
    assert (root_cd / "tmp" / ".prune-cooldown").is_file()
    assert "NIOH3_BUILD_VOLUME_LOW_SPACE" in (proc_cd.stdout + proc_cd.stderr)

    # Python hook sees the wrapper's cooldown and does NOT run a second time
    monkeypatch.delenv("CI", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    monkeypatch.delenv("TF_BUILD", raising=False)
    monkeypatch.delenv("BUILD_BUILDID", raising=False)
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE", raising=False)
    monkeypatch.setenv("NIOH3_AUTO_PRUNE", "1")
    with mock.patch("cargo_target.subprocess.run") as run_mock:
        cargo_target._maybe_prune_build_root(root_cd)
        run_mock.assert_not_called()

    # 4c: Shared cross-process lock: Python holds .prune-lock -> wrapper skips
    root_lk = prune_sandbox / "root-f4-lock"
    (root_lk / "tmp").mkdir(parents=True)
    marker_lk = root_lk / "ran.flag"
    wrapper_lk, _ = _make_wrapper_copy(
        prune_sandbox,
        "wrap-lk",
        f"param([string]$BuildRoot,[double]$MinFreeGiB,[double]$MaxCacheGiB,[switch]$Quiet); Set-Content -LiteralPath '{marker_lk}' -Value 'ran'",
    )
    lock_path = root_lk / "tmp" / ".prune-lock"
    with lock_path.open("a+b") as lock_handle:
        assert cargo_target._try_acquire_nonblocking_lock(lock_handle)
        try:
            proc_lk = subprocess.run(
                [pwsh, "-NoProfile", "-File", str(wrapper_lk), "-MinimumFreeGiB", "999999"],
                env={**base_env, "NIOH3_BUILD_ROOT": str(root_lk)},
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                check=False,
            )
        finally:
            cargo_target._release_lock(lock_handle)
    assert not marker_lk.exists()
    assert "NIOH3_BUILD_VOLUME_LOW_SPACE" in (proc_lk.stdout + proc_lk.stderr)

    # 4d: Non-zero exit emits warning and proceeds to capacity check
    root_nz = prune_sandbox / "root-f4-nonzero"
    root_nz.mkdir()
    wrapper_nz, _ = _make_wrapper_copy(
        prune_sandbox,
        "wrap-nz",
        "param([string]$BuildRoot,[double]$MinFreeGiB,[double]$MaxCacheGiB,[switch]$Quiet); [Console]::Error.WriteLine('fake-boom'); exit 42",
    )
    proc_nz = subprocess.run(
        [pwsh, "-NoProfile", "-File", str(wrapper_nz), "-MinimumFreeGiB", "999999"],
        env={**base_env, "NIOH3_BUILD_ROOT": str(root_nz)},
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    combined_nz = proc_nz.stdout + proc_nz.stderr
    assert "exited with code 42" in combined_nz
    assert "fake-boom" in combined_nz
    assert "NIOH3_BUILD_VOLUME_LOW_SPACE" in combined_nz

    # 4e: Timeout terminates child, emits warning, and proceeds to capacity check
    root_to = prune_sandbox / "root-f4-timeout"
    root_to.mkdir()
    wrapper_to, _ = _make_wrapper_copy(
        prune_sandbox,
        "wrap-to",
        "param([string]$BuildRoot,[double]$MinFreeGiB,[double]$MaxCacheGiB,[switch]$Quiet); Start-Sleep -Seconds 30",
        timeout_seconds=2,
    )
    proc_to = subprocess.run(
        [pwsh, "-NoProfile", "-File", str(wrapper_to), "-MinimumFreeGiB", "999999"],
        env={**base_env, "NIOH3_BUILD_ROOT": str(root_to)},
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    combined_to = proc_to.stdout + proc_to.stderr
    assert "timed out" in combined_to.lower()
    assert "NIOH3_BUILD_VOLUME_LOW_SPACE" in combined_to


def test_finding5_atomic_deps_hash_sets_and_stage6_unhashed_markers(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    root = prune_sandbox / "root-f5"
    target = root / "build-cache" / "tauri-target"
    debug_deps = target / "debug" / "deps"

    # Set A (hash 0001): .rlib is older (100h), .rmeta is newer (48h), .d is older (100h) -> max mtime = 48h
    # Set B (hash 0002): .rlib (72h), .rmeta (72h), .d (72h) -> max mtime = 72h
    # Stage 5 MUST keep ALL of 0001 together and evict ALL of 0002 together (never split A.rlib + B.rmeta!)
    _write_sized(debug_deps / "libpair-0000000000000001.rlib", 8192, age_hours=100)
    _write_sized(debug_deps / "libpair-0000000000000001.rmeta", 4096, age_hours=48)
    _write_sized(debug_deps / "libpair-0000000000000001.d", 512, age_hours=100)
    _write_sized(debug_deps / "libpair-0000000000000002.rlib", 8192, age_hours=72)
    _write_sized(debug_deps / "libpair-0000000000000002.rmeta", 4096, age_hours=72)
    _write_sized(debug_deps / "libpair-0000000000000002.d", 512, age_hours=72)

    # Set with locked primary MUST preserve matching .d sidecar
    locked_primary = debug_deps / "libheld-aaaaaaaaaaaaaaaa.rlib"
    _write_sized(locked_primary, 8192, age_hours=240)
    _write_sized(debug_deps / "libheld-aaaaaaaaaaaaaaaa.d", 512, age_hours=240)
    _write_sized(debug_deps / "libheld-bbbbbbbbbbbbbbbb.rlib", 8192, age_hours=48)

    # Stage 6 debug\deps\: unhashed files and Cargo markers MUST survive while stale hash-suffixed set is evicted
    _write_sized(debug_deps / "cargo-marker.stamp", 128, age_hours=300)
    _write_sized(debug_deps / "unhashed.exe", 4096, age_hours=300)
    _write_sized(debug_deps / "libstale-1234567890abcdef.rlib", 4096, age_hours=300)
    _write_sized(debug_deps / "libstale-1234567890abcdef.d", 512, age_hours=300)

    ready_file = prune_sandbox / "f5-ready.flag"
    release_file = prune_sandbox / "f5-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{locked_primary}', "
        "[System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None); "
        "try { "
        f"[System.IO.File]::WriteAllText('{ready_file}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release_file}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file.exists()

        _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-MaxAgeDays", "7")
    finally:
        release_file.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)

    # Atomic hash-set preservation
    assert (debug_deps / "libpair-0000000000000001.rlib").exists()
    assert (debug_deps / "libpair-0000000000000001.rmeta").exists()
    assert (debug_deps / "libpair-0000000000000001.d").exists()
    assert not (debug_deps / "libpair-0000000000000002.rlib").exists()
    assert not (debug_deps / "libpair-0000000000000002.rmeta").exists()
    assert not (debug_deps / "libpair-0000000000000002.d").exists()

    # Locked primary preserves sidecar
    assert locked_primary.exists()
    assert (debug_deps / "libheld-aaaaaaaaaaaaaaaa.d").exists()
    assert (debug_deps / "libheld-bbbbbbbbbbbbbbbb.rlib").exists()

    # Stage 6 evicts old hash-suffixed set, preserves unhashed markers
    assert not (debug_deps / "libstale-1234567890abcdef.rlib").exists()
    assert not (debug_deps / "libstale-1234567890abcdef.d").exists()
    assert (debug_deps / "cargo-marker.stamp").exists()
    assert (debug_deps / "unhashed.exe").exists()


def test_finding6_pruner_refuses_buildroot_under_junction(prune_sandbox: Path) -> None:
    real_parent = prune_sandbox / "real-parent"
    subroot = real_parent / "subroot"
    victim = _write_sized(subroot / "tmp" / "nioh3-runtime-live-old" / "blob.bin", 4096, age_hours=72)
    _set_dir_age(subroot / "tmp" / "nioh3-runtime-live-old", age_hours=72)

    junction_parent = prune_sandbox / "junction-parent"
    _require_junction(junction_parent, real_parent)
    redirected_root = junction_parent / "subroot"

    proc = _run_pruner_raw(redirected_root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert proc.returncode != 0
    assert "reparse point" in (proc.stdout + proc.stderr).lower()
    assert victim.exists()


def test_cargo_target_maybe_prune_guards(prune_sandbox: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    root = prune_sandbox / "build-root"
    root.mkdir()
    monkeypatch.delenv("CI", raising=False)
    monkeypatch.delenv("GITHUB_ACTIONS", raising=False)
    monkeypatch.delenv("TF_BUILD", raising=False)
    monkeypatch.delenv("BUILD_BUILDID", raising=False)
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE", raising=False)

    # Skips in CI
    for var in ("CI", "GITHUB_ACTIONS", "TF_BUILD", "BUILD_BUILDID"):
        monkeypatch.setenv(var, "1")
        monkeypatch.setenv("NIOH3_AUTO_PRUNE", "1")
        with mock.patch("cargo_target.subprocess.run") as run_mock:
            cargo_target._maybe_prune_build_root(root)
            run_mock.assert_not_called()
        monkeypatch.delenv(var)

    # Skips when NIOH3_NO_AUTO_PRUNE=1
    monkeypatch.setenv("NIOH3_NO_AUTO_PRUNE", "1")
    with mock.patch("cargo_target.subprocess.run") as run_mock:
        cargo_target._maybe_prune_build_root(root)
        run_mock.assert_not_called()

    # Missing pwsh warns only AND does NOT write cooldown stamp
    monkeypatch.delenv("NIOH3_NO_AUTO_PRUNE")
    with (
        mock.patch("cargo_target.shutil.which", return_value=None),
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root)
        assert any("pwsh not found" in str(w.message) for w in caught)
    assert not (root / "tmp" / ".prune-cooldown").exists()

    # Runs once on opt-in, writes cooldown atomically, then respects 15-minute cooldown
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

    # UnicodeDecodeError is caught and warned cleanly
    (root / "tmp" / ".prune-cooldown").unlink()
    with (
        mock.patch("cargo_target.shutil.which", return_value="pwsh"),
        mock.patch(
            "cargo_target.subprocess.run",
            side_effect=UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid start byte"),
        ),
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        cargo_target._maybe_prune_build_root(root)
        assert any("Auto-prune failed" in str(w.message) for w in caught)


def test_round2_finding1_positive_ownership_and_generated_examples(prune_sandbox: Path) -> None:
    root = prune_sandbox / "root-r2-f1"
    bc = root / "build-cache"

    # Unowned build-cache/archive/debug MUST NOT be touched even in -Aggressive mode.
    archive_notes = _write_sized(bc / "archive" / "debug" / "examples" / "notes.txt", 2048, age_hours=300)
    archive_exe = _write_sized(bc / "archive" / "debug" / "examples" / "old.exe", 4096, age_hours=300)
    archive_inc = _write_sized(bc / "archive" / "debug" / "incremental" / "old-1" / "s-1" / "q.bin", 4096, age_hours=300)
    _set_dir_age(bc / "archive" / "debug" / "incremental" / "old-1" / "s-1", age_hours=300)
    _set_dir_age(bc / "archive" / "debug" / "incremental" / "old-1", age_hours=300)
    _set_dir_age(bc / "archive" / "debug", age_hours=300)
    _set_dir_age(bc / "archive", age_hours=300)

    # Fake CACHEDIR.TAG without Cargo header MUST NOT grant ownership.
    fake_tag_dir = bc / "fake-tag-dir"
    _write_sized(fake_tag_dir / "CACHEDIR.TAG", 32, age_hours=300)
    fake_tag_notes = _write_sized(fake_tag_dir / "debug" / "examples" / "notes.txt", 1024, age_hours=300)
    fake_tag_exe = _write_sized(fake_tag_dir / "debug" / "examples" / "tool.exe", 1024, age_hours=300)
    _set_dir_age(fake_tag_dir / "debug", age_hours=300)

    # Real Cargo CACHEDIR.TAG grants ownership (so stale generated example exe is evicted, notes.txt stays).
    owned_tag_dir = bc / "custom-cargo-cache"
    tag_file = owned_tag_dir / "CACHEDIR.TAG"
    tag_file.parent.mkdir(parents=True, exist_ok=True)
    tag_file.write_text(
        "Signature: 8a477f597d28d172789f06886806bc55\n"
        "# This file is a cache directory tag created by cargo.\n",
        encoding="utf-8",
    )
    owned_notes = _write_sized(owned_tag_dir / "debug" / "examples" / "notes.txt", 1024, age_hours=300)
    owned_exe = _write_sized(owned_tag_dir / "debug" / "examples" / "demo.exe", 4096, age_hours=300)
    _set_dir_age(owned_tag_dir / "debug" / "examples", age_hours=300)

    # Owned tauri-target/debug/examples/: non-build notes.txt stays, generated artifacts evicted.
    examples_dir = bc / "tauri-target" / "debug" / "examples"
    tauri_notes = _write_sized(examples_dir / "notes.txt", 2048, age_hours=300)
    generated = [
        _write_sized(examples_dir / f"demo.{ext}", 1024, age_hours=300)
        for ext in ("exe", "pdb", "d", "exp", "lib", "ilk")
    ]
    _set_dir_age(examples_dir, age_hours=300)

    # Keep -Aggressive safe on tauri-target/debug by placing a recent file outside examples/.
    _write_sized(bc / "tauri-target" / "debug" / "keep-recent.txt", 64, age_hours=1)

    _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-MaxAgeDays", "7", "-Aggressive")

    assert archive_notes.exists()
    assert archive_exe.exists()
    assert archive_inc.exists()
    assert fake_tag_notes.exists()
    assert fake_tag_exe.exists()

    assert owned_notes.exists()
    assert not owned_exe.exists()

    assert tauri_notes.exists()
    for art in generated:
        assert not art.exists(), f"Expected generated example artifact to be evicted: {art}"


def test_round2_finding3_profile_locks_created_and_contention_skips(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    root = prune_sandbox / "root-r2-f3"
    target = root / "build-cache" / "tauri-target"
    debug_deps = target / "debug" / "deps"
    stale_inc = target / "debug" / "incremental" / "stale-1"
    _write_sized(stale_inc / "s-1" / "q.bin", 4096, age_hours=240)
    _set_dir_age(stale_inc / "s-1", age_hours=240)
    _set_dir_age(stale_inc, age_hours=240)
    _write_sized(debug_deps / "libprof-0000000000000001.rlib", 4096, age_hours=240)
    _write_sized(debug_deps / "libprof-0000000000000002.rlib", 4096, age_hours=48)
    triple_debug = target / "x86_64-pc-windows-msvc" / "debug"
    triple_debug.mkdir(parents=True, exist_ok=True)

    # First run with NO pre-existing lock files: creates root, debug, and triple debug .cargo-lock files.
    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary["reclaimedBytes"] > 0
    assert (target / ".cargo-lock").is_file()
    assert (target / "debug" / ".cargo-lock").is_file()
    assert (triple_debug / ".cargo-lock").is_file()
    assert not stale_inc.exists()

    # Recreate stale incremental session and hold Cargo-compatible byte-range lock on debug\.cargo-lock.
    _write_sized(stale_inc / "s-1" / "q.bin", 4096, age_hours=240)
    _set_dir_age(stale_inc / "s-1", age_hours=240)
    _set_dir_age(stale_inc, age_hours=240)
    profile_lock = target / "debug" / ".cargo-lock"

    ready_file = prune_sandbox / "r2-f3-ready.flag"
    release_file = prune_sandbox / "r2-f3-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{profile_lock}', "
        "[System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::ReadWrite); "
        "$fs.Lock(0, [int64]::MaxValue); "
        "try { "
        f"[System.IO.File]::WriteAllText('{ready_file}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release_file}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { try { $fs.Unlock(0, [int64]::MaxValue) } catch {}; $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file.exists(), f"Profile lock holder failed: {holder.poll()}"

        summary_locked = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
        assert summary_locked["skippedCount"] > 0
        assert (stale_inc / "s-1" / "q.bin").exists()
    finally:
        release_file.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)

    # Same contention check on target-triple debug\.cargo-lock.
    triple_lock = triple_debug / ".cargo-lock"
    ready_file2 = prune_sandbox / "r2-f3-ready2.flag"
    release_file2 = prune_sandbox / "r2-f3-release2.flag"
    holder_script2 = holder_script.replace(str(profile_lock), str(triple_lock)).replace(
        str(ready_file), str(ready_file2)
    ).replace(str(release_file), str(release_file2))
    holder2 = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script2], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file2.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file2.exists(), f"Triple lock holder failed: {holder2.poll()}"

        summary_triple = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
        assert summary_triple["skippedCount"] > 0
        assert (stale_inc / "s-1" / "q.bin").exists()
    finally:
        release_file2.write_text("go", encoding="utf-8")
        holder2.wait(timeout=10)


def test_round2_finding5_locked_rlib_preserves_writable_rmeta_and_metadata_does_not_evict_rlib(
    prune_sandbox: Path,
) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    root = prune_sandbox / "root-r2-f5"
    debug_deps = root / "build-cache" / "tauri-target" / "debug" / "deps"

    # Case A: Locked .rlib alongside writable .rmeta and .d in the SAME hash-set -> ZERO files deleted!
    locked_rlib = debug_deps / "libsplit-1111111111111111.rlib"
    writable_rmeta = debug_deps / "libsplit-1111111111111111.rmeta"
    writable_d = debug_deps / "libsplit-1111111111111111.d"
    _write_sized(locked_rlib, 8192, age_hours=96)
    _write_sized(writable_rmeta, 4096, age_hours=96)
    _write_sized(writable_d, 512, age_hours=96)
    _write_sized(debug_deps / "libsplit-2222222222222222.rlib", 8192, age_hours=36)
    _write_sized(debug_deps / "libsplit-2222222222222222.rmeta", 4096, age_hours=36)

    # Case B: Newer metadata-only {.rmeta} set MUST NOT evict older full {.rlib, .rmeta} set.
    full_rlib = debug_deps / "libmeta-aaaaaaaaaaaaaaaa.rlib"
    full_rmeta = debug_deps / "libmeta-aaaaaaaaaaaaaaaa.rmeta"
    full_d = debug_deps / "libmeta-aaaaaaaaaaaaaaaa.d"
    meta_only_rmeta = debug_deps / "libmeta-bbbbbbbbbbbbbbbb.rmeta"
    _write_sized(full_rlib, 8192, age_hours=96)
    _write_sized(full_rmeta, 4096, age_hours=96)
    _write_sized(full_d, 512, age_hours=96)
    _write_sized(meta_only_rmeta, 4096, age_hours=36)

    # Case C: Newer full {.rlib, .rmeta} set MUST evict older {.rlib, .rmeta} set.
    old_full_rlib = debug_deps / "libfull-0000000000000001.rlib"
    old_full_rmeta = debug_deps / "libfull-0000000000000001.rmeta"
    new_full_rlib = debug_deps / "libfull-0000000000000002.rlib"
    new_full_rmeta = debug_deps / "libfull-0000000000000002.rmeta"
    _write_sized(old_full_rlib, 8192, age_hours=96)
    _write_sized(old_full_rmeta, 4096, age_hours=96)
    _write_sized(new_full_rlib, 8192, age_hours=36)
    _write_sized(new_full_rmeta, 4096, age_hours=36)

    ready_file = prune_sandbox / "r2-f5-ready.flag"
    release_file = prune_sandbox / "r2-f5-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{locked_rlib}', "
        "[System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None); "
        "try { "
        f"[System.IO.File]::WriteAllText('{ready_file}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release_file}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file.exists()

        _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999", "-MaxAgeDays", "7")
    finally:
        release_file.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)

    # Case A: ZERO files in libsplit-1111111111111111 deleted.
    assert locked_rlib.exists()
    assert writable_rmeta.exists()
    assert writable_d.exists()

    # Case B: Metadata-only bbbb does NOT evict full aaaa.
    assert full_rlib.exists()
    assert full_rmeta.exists()
    assert full_d.exists()
    assert meta_only_rmeta.exists()

    # Case C: Newer full set evicts older full set.
    assert not old_full_rlib.exists()
    assert not old_full_rmeta.exists()
    assert new_full_rlib.exists()
    assert new_full_rmeta.exists()


def test_round3_stage3_self_teardown_removes_entire_disposable_target(prune_sandbox: Path) -> None:
    root = prune_sandbox / "root-r3-teardown"
    target = root / "build-cache" / "tauri-target" / "protected-pc30001-4242-1"

    _write_sized(target / "debug" / "deps" / "foo.rlib", 4096, age_hours=72)
    _write_sized(target / ".nioh3-disposable-target", 16, age_hours=72)
    _write_sized(target / "debug" / ".cargo-lock", 0, age_hours=72)
    _set_dir_age(target / "debug" / "deps", age_hours=72)
    _set_dir_age(target / "debug", age_hours=72)
    _set_dir_age(target, age_hours=72)

    summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary["rollbackFailed"] is False
    assert summary["reclaimedBytes"] >= 4096 + 16
    assert not target.exists(), f"Expected disposable target directory to be completely removed: {target}"


def test_round3_finding3_custom_profile_lock_and_uncovered_refusal(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    root = prune_sandbox / "root-r3-custom-profile"
    target = root / "build-cache" / "tauri-target" / "protected-pc30001-1-1"
    ci_lock = target / "ci" / ".cargo-lock"
    ci_rlib = target / "ci" / "deps" / "foo.rlib"
    triple_ci_lock = target / "x86_64-pc-windows-msvc" / "ci" / ".cargo-lock"
    triple_ci_rlib = target / "x86_64-pc-windows-msvc" / "ci" / "deps" / "bar.rlib"

    _write_sized(ci_lock, 0, age_hours=72)
    _write_sized(ci_rlib, 4096, age_hours=72)
    _write_sized(triple_ci_lock, 0, age_hours=72)
    _write_sized(triple_ci_rlib, 2048, age_hours=72)
    _write_sized(target / "debug" / "deps" / "sibling.rlib", 1024, age_hours=72)
    _set_dir_age(target / "ci" / "deps", age_hours=72)
    _set_dir_age(target / "ci", age_hours=72)
    _set_dir_age(target / "x86_64-pc-windows-msvc" / "ci" / "deps", age_hours=72)
    _set_dir_age(target / "x86_64-pc-windows-msvc" / "ci", age_hours=72)
    _set_dir_age(target / "x86_64-pc-windows-msvc", age_hours=72)
    _set_dir_age(target / "debug" / "deps", age_hours=72)
    _set_dir_age(target / "debug", age_hours=72)
    _set_dir_age(target, age_hours=72)

    # (a) When ci/.cargo-lock is held by another process, Stage 3 skips the entire target.
    ready_file = prune_sandbox / "r3-ci-ready.flag"
    release_file = prune_sandbox / "r3-ci-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{ci_lock}', "
        "[System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::ReadWrite); "
        "$fs.Lock(0, [int64]::MaxValue); "
        "try { "
        f"[System.IO.File]::WriteAllText('{ready_file}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release_file}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { try { $fs.Unlock(0, [int64]::MaxValue) } catch {}; $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        deadline = time.time() + 10
        while not ready_file.exists() and time.time() < deadline:
            time.sleep(0.05)
        assert ready_file.exists(), f"Custom profile lock holder failed: {holder.poll()}"

        summary_locked = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
        assert summary_locked["skippedCount"] > 0
        assert summary_locked["rollbackFailed"] is False
        assert ci_rlib.exists()
        assert triple_ci_rlib.exists()
        assert (target / "debug" / "deps" / "sibling.rlib").exists()
    finally:
        release_file.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)

    # Verify defense-in-depth on a separate target: Remove-DirectorySafely refuses an uncovered
    # custom profile dir when CoveredProfileDirs does not contain it, preserving both its payload
    # and the target skeleton.
    target_uncov = root / "build-cache" / "tauri-target" / "protected-pc30001-1-2"
    uncov_ci_rlib = _write_sized(target_uncov / "ci" / "deps" / "foo.rlib", 4096, age_hours=72)
    _write_sized(target_uncov / "ci" / ".cargo-lock", 0, age_hours=72)
    _write_sized(target_uncov / "x86_64-pc-windows-msvc" / "ci" / ".cargo-lock", 0, age_hours=72)
    nested_ci = target_uncov / "x86_64-pc-windows-msvc" / "ci"
    nested_payload = _write_sized(nested_ci / "deps" / "bar.rlib", 2048, age_hours=72)
    sibling_payload = _write_sized(nested_ci / "sibling.rlib", 1024, age_hours=72)
    _write_sized(target_uncov / "debug" / "deps" / "sibling.rlib", 1024, age_hours=72)
    ps_uncovered = f"""
$ErrorActionPreference = 'Stop'
$tokens = $null; $errs = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile('{PRUNE_SCRIPT}', [ref]$tokens, [ref]$errs)
if ($errs.Count -gt 0) {{ throw ($errs | Out-String) }}
$isWindowsHost = ($IsWindows -or $env:OS -eq 'Windows_NT')
$pathComparison = [System.StringComparison]::OrdinalIgnoreCase
$pathComparer = [System.StringComparer]::OrdinalIgnoreCase
$script:SkippedCount = 0
$script:ProtectedCount = 0
$script:RollbackFailed = $false
$script:RollbackErrors = [System.Collections.Generic.List[object]]::new()
$WhatIfPreference = $false
$cargoProfileMarkerSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
foreach ($m in @('.cargo-lock', '.cargo-build-lock', 'deps', 'incremental', 'build')) {{ $null = $cargoProfileMarkerSet.Add($m) }}
foreach ($ifNode in $ast.FindAll({{ param($n) $n -is [System.Management.Automation.Language.IfStatementAst] -and $n.Extent.Text.Contains('Add-Type -Language CSharp') }}, $false)) {{
    Invoke-Expression $ifNode.Extent.Text
    break
}}
foreach ($fn in $ast.FindAll({{ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }}, $false)) {{
    Invoke-Expression $fn.Extent.Text
}}
$covered = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
$null = $covered.Add('{target_uncov / "debug"}')
$null = $covered.Add('{nested_ci.parent}')
$preserve = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
$deferred = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
$null = $deferred.Add('{target_uncov}')
[bool]$allRemoved = $false
& {{
    [CmdletBinding(SupportsShouldProcess = $true)]
    param()
    $null = Remove-DirectorySafely -DirPath '{target_uncov}' -AllowedSubroot '{target_uncov.parent}' -ActionLabel 'test' -RootFull '{root}' -PreservePaths $preserve -DeferredPinnedDirs $deferred -CoveredProfileDirs $covered -AllRemoved ([ref]$allRemoved)
}}
@{{
    allRemoved = $allRemoved
    skippedCount = $script:SkippedCount
    ciExists = (Test-Path -LiteralPath '{uncov_ci_rlib}')
    targetExists = (Test-Path -LiteralPath '{target_uncov}')
}} | ConvertTo-Json -Compress
"""
    uncov_proc = subprocess.run([pwsh, "-NoProfile", "-Command", ps_uncovered], capture_output=True, text=True, check=False)
    assert uncov_proc.returncode == 0, f"stderr={uncov_proc.stderr}\nstdout={uncov_proc.stdout}"
    uncov_data = json.loads(uncov_proc.stdout.strip().splitlines()[-1])
    assert uncov_data["allRemoved"] is False
    assert uncov_data["skippedCount"] >= 2
    assert uncov_data["ciExists"] is True
    assert uncov_data["targetExists"] is True
    assert nested_payload.read_bytes() == b"x" * 2048
    assert sibling_payload.read_bytes() == b"x" * 1024

    # Re-age target_uncov to keep it out of (b)'s assertion (or remove it after verification).
    _safe_cleanup(target_uncov)

    # (b) When idle, ci/.cargo-lock and triple ci/.cargo-lock are locked and the whole disposable target is removed.
    summary_idle = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
    assert summary_idle["rollbackFailed"] is False
    assert summary_idle["reclaimedBytes"] >= 4096 + 2048 + 1024
    assert not target.exists(), f"Expected disposable target with custom ci profile to be completely removed: {target}"


@pytest.mark.parametrize(
    ("deps_has_lock", "ci_relative", "lock_name"),
    [
        (True, Path("ci"), ".cargo-lock"),
        (False, Path("ci"), ".cargo-lock"),
        (False, Path("extra") / "nested" / "ci", ".cargo-build-lock"),
    ],
    ids=["deps-profile", "ordinary-deps", "deep-build-lock"],
)
def test_round4_nested_lock_contention_preserves_entire_target(
    prune_sandbox: Path, deps_has_lock: bool, ci_relative: Path, lock_name: str
) -> None:
    pwsh = shutil.which("pwsh")
    assert pwsh is not None
    root = prune_sandbox / "root-r4-ambiguous-profile"
    target = root / "build-cache" / "tauri-target" / "protected-pc30001-1-1"
    triple = target / "x86_64-pc-windows-msvc"
    deps = triple / "deps"
    ci = triple / ci_relative
    ci_lock = _write_sized(ci / lock_name, 0, age_hours=72)
    if deps_has_lock:
        _write_sized(deps / ".cargo-lock", 0, age_hours=72)

    deps_payload = deps / "deps" / "foo.rlib" if deps_has_lock else deps / "payload.rlib"
    payloads = [
        _write_sized(deps_payload, 4096, age_hours=72),
        _write_sized(ci / "deps" / "bar.rlib", 2048, age_hours=72),
        _write_sized(ci / "sibling.rlib", 1024, age_hours=72),
    ]
    for directory, _, _ in os.walk(target, topdown=False):
        _set_dir_age(Path(directory), age_hours=72)

    def snapshot() -> dict[Path, int]:
        return {
            path.relative_to(target): path.stat().st_mtime_ns
            for path in [target, *target.rglob("*")]
        }

    before = snapshot()
    ready = prune_sandbox / "r4-ci-ready.flag"
    release = prune_sandbox / "r4-ci-release.flag"
    holder_script = (
        f"$fs = [System.IO.File]::Open('{ci_lock}', "
        "[System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::ReadWrite); "
        "try { $fs.Lock(0, [int64]::MaxValue); "
        f"[System.IO.File]::WriteAllText('{ready}', 'ready'); "
        f"while (-not (Test-Path -LiteralPath '{release}')) {{ Start-Sleep -Milliseconds 50 }} "
        "} finally { $fs.Dispose() }"
    )
    holder = subprocess.Popen([pwsh, "-NoProfile", "-Command", holder_script])
    try:
        deadline = time.monotonic() + 10
        while not ready.exists() and holder.poll() is None and time.monotonic() < deadline:
            time.sleep(0.05)
        assert ready.exists(), f"Nested Cargo lock holder failed: {holder.poll()}"

        summary = _run_pruner(root, "-MaxCacheGiB", "0", "-MinFreeGiB", "999999")
        stage3 = next(stage for stage in summary["stages"] if stage["stage"] == "stage3_isolated_targets")
        assert stage3["skippedBecauseWithinBudget"] is False
        assert stage3["reclaimedBytes"] == 0
        assert summary["skippedCount"] > 0
        assert snapshot() == before
        assert [path.read_bytes() for path in payloads] == [b"x" * size for size in (4096, 2048, 1024)]
    finally:
        release.write_text("go", encoding="utf-8")
        holder.wait(timeout=10)


def test_round3_finding5_rollback_failure_surfaces_errors_and_retains_state(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    ps_script = f"""
$ErrorActionPreference = 'Stop'
$tokens = $null; $errs = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile('{PRUNE_SCRIPT}', [ref]$tokens, [ref]$errs)
if ($errs.Count -gt 0) {{ throw ($errs | Out-String) }}
$isWindowsHost = $true
$pathComparison = [System.StringComparison]::OrdinalIgnoreCase
$pathComparer = [System.StringComparer]::OrdinalIgnoreCase
$script:SkippedCount = 0
$script:ProtectedCount = 0
$script:RollbackFailed = $false
$script:RollbackErrors = [System.Collections.Generic.List[object]]::new()
foreach ($fn in $ast.FindAll({{ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }}, $false)) {{
    Invoke-Expression $fn.Extent.Text
}}

# 1. Mock OpenDeleteFileResult handles: h1 marks ok, h2 fails mark (win32=5), h1 undo fails (win32=32).
$h1 = [pscustomobject]@{{
    CanonicalPath = 'D:\\fake\\liba-1111111111111111.rlib'
    Size = [int64]4096
    DeleteMarked = $false
    HasRollbackFailure = $false
    RollbackErrors = @()
}}
$h1 | Add-Member -MemberType ScriptMethod -Name TryMarkForDelete -Value {{
    param([ref]$win32Error)
    $this.DeleteMarked = $true
    $win32Error.Value = 0
    return $true
}}
$h1 | Add-Member -MemberType ScriptMethod -Name TryCancelDelete -Value {{
    # Simulate failed SetFileInformationByHandle(DeleteFile=false): DeleteMarked MUST remain true!
    return [pscustomobject]@{{
        Succeeded = $false
        DeleteStillMarked = $true
        ReadOnlyStillCleared = $false
        Errors = @(
            [pscustomobject]@{{
                Path = $this.CanonicalPath
                Operation = 'ClearDeleteDisposition'
                Succeeded = $false
                Win32Error = 32
                Message = 'Sharing violation during undo'
            }}
        )
    }}
}}

$h2 = [pscustomobject]@{{
    CanonicalPath = 'D:\\fake\\liba-1111111111111111.rmeta'
    Size = [int64]2048
    DeleteMarked = $false
    HasRollbackFailure = $false
    RollbackErrors = @()
}}
$h2 | Add-Member -MemberType ScriptMethod -Name TryMarkForDelete -Value {{
    param([ref]$win32Error)
    $win32Error.Value = 5
    return $false
}}
$h2 | Add-Member -MemberType ScriptMethod -Name TryCancelDelete -Value {{
    throw 'h2 was never marked'
}}

$markRes = Invoke-AtomicHandleMark -Handles @($h1, $h2)
if ($markRes.RollbackFailed) {{
    Add-RollbackErrors -Errors $markRes.Errors -Context 'test-deps'
}}

# 2. Mock LockedFileHandle objects: l1 marks delete-on-close, l2 fails mark (win32=5), l1 undo fails (win32=5).
$l1 = [pscustomobject]@{{
    FilePath = 'D:\\fake\\target\\.cargo-lock'
    DeleteOnCloseMarked = $false
}}
$l1 | Add-Member -MemberType ScriptMethod -Name TrySetDeleteOnClose -Value {{
    param([bool]$deleteFile, [ref]$win32Error)
    if ($deleteFile) {{
        $this.DeleteOnCloseMarked = $true
        $win32Error.Value = 0
        return $true
    }}
    # Undo fails: do NOT clear DeleteOnCloseMarked
    $win32Error.Value = 5
    return $false
}}

$l2 = [pscustomobject]@{{
    FilePath = 'D:\\fake\\target\\ci\\.cargo-lock'
    DeleteOnCloseMarked = $false
}}
$l2 | Add-Member -MemberType ScriptMethod -Name TrySetDeleteOnClose -Value {{
    param([bool]$deleteFile, [ref]$win32Error)
    $win32Error.Value = 5
    return $false
}}

$lockCtx = [pscustomobject]@{{ Handles = @($l1, $l2) }}
$lockRes = Set-CargoLockDeleteOnClose -LockContext $lockCtx

# 3. Verify C# source defines structured UndoResult & DeleteDirResult.RollbackFailed (not void TryCancelDelete).
$scriptText = [System.IO.File]::ReadAllText('{PRUNE_SCRIPT}')

@{{
    markSucceeded = [bool]$markRes.Succeeded
    markRollbackFailed = [bool]$markRes.RollbackFailed
    h1DeleteMarkedStillTrue = [bool]$h1.DeleteMarked
    markErrorCount = $markRes.Errors.Count
    markErrorCodes = @($markRes.Errors | ForEach-Object {{ $_.win32Error }})
    scriptRollbackFailed = [bool]$script:RollbackFailed
    scriptRollbackErrorCount = $script:RollbackErrors.Count
    lockSucceeded = [bool]$lockRes.Succeeded
    lockRollbackFailed = [bool]$lockRes.RollbackFailed
    l1MarkedStillTrue = [bool]$l1.DeleteOnCloseMarked
    lockErrorCodes = @($lockRes.Errors | ForEach-Object {{ $_.win32Error }})
    hasUndoResultReturn = $scriptText.Contains('public UndoResult TryCancelDelete()')
    hasDirRollbackField = $scriptText.Contains('public bool RollbackFailed')
}} | ConvertTo-Json -Compress
"""
    proc = subprocess.run([pwsh, "-NoProfile", "-Command", ps_script], capture_output=True, text=True, check=False)
    assert proc.returncode == 0, f"stderr={proc.stderr}\nstdout={proc.stdout}"
    data = json.loads(proc.stdout.strip().splitlines()[-1])

    assert data["markSucceeded"] is False
    assert data["markRollbackFailed"] is True
    assert data["h1DeleteMarkedStillTrue"] is True
    assert data["markErrorCount"] == 2
    assert 5 in data["markErrorCodes"]
    assert 32 in data["markErrorCodes"]
    assert data["scriptRollbackFailed"] is True
    assert data["scriptRollbackErrorCount"] == 2

    assert data["lockSucceeded"] is False
    assert data["lockRollbackFailed"] is True
    assert data["l1MarkedStillTrue"] is True
    assert data["lockErrorCodes"] == [5, 5]

    assert data["hasUndoResultReturn"] is True
    assert data["hasDirRollbackField"] is True


def test_wrapper_leaves_cargo_target_creation_to_cargo(prune_sandbox: Path) -> None:
    pwsh = shutil.which("pwsh")
    if not pwsh:
        pytest.skip("pwsh not available")

    def resolve_environment(target: Path) -> None:
        env = {**os.environ, "NIOH3_BUILD_ROOT": str(target.parents[1]), "CARGO_TARGET_DIR": str(target)}
        proc = subprocess.run(
            [pwsh, "-NoProfile", "-File", str(WRAPPER_SCRIPT), "-PrintEnvironment"],
            env=env, capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
        )
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert f"NIOH3_ENV CARGO_TARGET={target}" in proc.stdout

    fresh = prune_sandbox / "root-fresh-target" / "build-cache" / "probe"
    resolve_environment(fresh)
    assert fresh.parent.is_dir()
    assert not fresh.exists(), "an untagged directory cannot be cleaned by cargo"

    existing = prune_sandbox / "root-own-target" / "build-cache" / "probe"
    existing.mkdir(parents=True)
    (existing / "keep.txt").write_text("mine", encoding="utf-8")
    resolve_environment(existing)
    assert [entry.name for entry in existing.iterdir()] == ["keep.txt"]
