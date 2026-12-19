"""The one build/test root resolver for the migration gates and the test runner.

Two decisions live here and nowhere else, because a second copy of them is the
bug `tests/migration/test_cargo_target_defaults.py` refuses:

1. Where the project's build/test root is. An explicit `NIOH3_BUILD_ROOT`
   always wins. Otherwise a local Windows host with a D: drive builds on
   `D:/Nioh3_v080_deliverables` — the delivery volume the existing local gates
   already use — so neither the checkout volume nor the `C:` system temp takes
   the write. CI, non-Windows hosts and Windows hosts without a D: drive keep
   the platform temp directory they already build in. A local host never falls
   back to `C:` `%TEMP%` silently: an unusable D-backed root raises, so the
   operator picks the volume with `NIOH3_BUILD_ROOT`.
2. Where one gate's Cargo target is. `CARGO_TARGET_DIR` always wins, so an
   operator or CI can point every gate at a volume with room and share one
   cache; otherwise it is `<build root>/build-cache/<name>` on the D-backed
   root, or `<platform temp>/nioh3-<name>-target` in the portable fallback. A
   gate must never implicitly write a fresh target tree into the checkout,
   whose volume can be full (the disk-full failure this helper exists to
   prevent).

`tools/run_python_tests.ps1` mirrors decision 1 for `TEMP`/`TMP`.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import time
import warnings
from pathlib import Path


BUILD_ROOT_ENV = "NIOH3_BUILD_ROOT"
CARGO_TARGET_ENV = "CARGO_TARGET_DIR"
AUTO_PRUNE_ENV = "NIOH3_AUTO_PRUNE"
NO_AUTO_PRUNE_ENV = "NIOH3_NO_AUTO_PRUNE"
CI_ENV_VARS = ("CI", "GITHUB_ACTIONS")
AUTO_PRUNE_LOW_FREE_BYTES = 5 * 1024**3
AUTO_PRUNE_COOLDOWN_SECONDS = 15 * 60
AUTO_PRUNE_TIMEOUT_SECONDS = 60
PRUNE_SCRIPT_PATH = Path(__file__).resolve().parent.parent / "prune_build_cache.ps1"

# One root for Cargo targets and test temp on this host, not a second scheme.
LOCAL_BUILD_ROOT = Path("D:/Nioh3_v080_deliverables")
CARGO_CACHE_DIRNAME = "build-cache"
TEMP_DIRNAME = "tmp"
# The one Cargo target `tools/run_python_tests.ps1` shares across a pytest run.
PYTHON_TEST_CACHE_NAME = "python-tests"


def _platform_temp_root() -> Path:
    """The portable fallback root every other host already builds in."""

    return Path(tempfile.gettempdir())


def _host_is_local_windows(local_root: Path) -> bool:
    """True when this host must build on the local D: root, not the temp dir.

    CI runners keep their own temp directory even when the machine happens to
    have a D: drive, and a Windows host without that drive stays portable, so
    neither is broken by the local rule.
    """

    if os.name != "nt":
        return False
    if any(os.environ.get(name, "").strip() for name in CI_ENV_VARS):
        return False
    anchor = local_root.anchor
    return bool(anchor) and Path(anchor).exists()


def _resolve_root() -> tuple[Path, bool]:
    """The build/test root plus whether it is the host's dedicated root.

    A dedicated root owns `<root>/tmp` for test temp; the portable fallback *is*
    the platform temp directory, so nothing nests a redundant `tmp` under it.
    """

    configured = os.environ.get(BUILD_ROOT_ENV, "").strip()
    if configured:
        return Path(configured), True
    if _host_is_local_windows(LOCAL_BUILD_ROOT):
        return LOCAL_BUILD_ROOT, True
    return _platform_temp_root(), False


def _created_directory(path: Path) -> Path:
    try:
        path.mkdir(parents=True, exist_ok=True)
    except OSError as error:
        raise RuntimeError(
            f"Cannot create the project build directory {path}: {error}. "
            f"Point {BUILD_ROOT_ENV} (or {CARGO_TARGET_ENV}) at a writable directory; "
            "falling back to the C: system temp is what this root exists to prevent."
        ) from error
    return path


def build_root() -> Path:
    """The one build/test root for this host, created when it is missing."""

    root, _ = _resolve_root()
    return _created_directory(root)


def temp_root() -> Path:
    """The directory that holds this project's test temp, created if missing."""

    root, dedicated = _resolve_root()
    return _created_directory((root / TEMP_DIRNAME) if dedicated else root)


def _try_acquire_nonblocking_lock(lock_file) -> bool:
    try:
        if os.name == "nt":
            import msvcrt

            lock_file.seek(0)
            msvcrt.locking(lock_file.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl

            fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except OSError:
        return False


def _release_lock(lock_file) -> None:
    try:
        if os.name == "nt":
            import msvcrt

            lock_file.seek(0)
            msvcrt.locking(lock_file.fileno(), msvcrt.LK_UNLCK, 1)
        else:
            import fcntl

            fcntl.flock(lock_file.fileno(), fcntl.LOCK_UN)
    except OSError:
        pass


def _maybe_prune_build_root(root: Path) -> None:
    """Best-effort auto-prune of a dedicated build root under low space or opt-in.

    Never runs in CI, honors `NIOH3_NO_AUTO_PRUNE=1`, coordinates across
    processes with a non-blocking lockfile + 15-minute cooldown stamp under
    `<root>/tmp`, and only warns on failure (never falls back to `C:` `%TEMP%`).
    """

    if os.environ.get(NO_AUTO_PRUNE_ENV, "").strip() == "1":
        return
    if any(os.environ.get(name, "").strip() for name in CI_ENV_VARS):
        return
    if not PRUNE_SCRIPT_PATH.is_file():
        return

    explicit = os.environ.get(AUTO_PRUNE_ENV, "").strip() == "1"
    if not explicit:
        try:
            free_bytes = shutil.disk_usage(root).free
        except OSError:
            return
        if free_bytes >= AUTO_PRUNE_LOW_FREE_BYTES:
            return

    tmp_dir = root / TEMP_DIRNAME
    try:
        tmp_dir.mkdir(parents=True, exist_ok=True)
    except OSError:
        return

    lock_path = tmp_dir / ".prune-lock"
    cooldown_path = tmp_dir / ".prune-cooldown"
    now = time.time()

    try:
        lock_handle = lock_path.open("a+b")
    except OSError:
        return

    with lock_handle:
        if not _try_acquire_nonblocking_lock(lock_handle):
            return
        try:
            if cooldown_path.is_file():
                try:
                    last_run = float(cooldown_path.read_text(encoding="utf-8").strip())
                except (OSError, ValueError):
                    last_run = 0.0
                if (now - last_run) < AUTO_PRUNE_COOLDOWN_SECONDS:
                    return
            try:
                cooldown_path.write_text(f"{now:.3f}\n", encoding="utf-8")
            except OSError as error:
                warnings.warn(f"Auto-prune cooldown write failed: {error}", RuntimeWarning, stacklevel=2)
                return

            pwsh = shutil.which("pwsh")
            if not pwsh:
                warnings.warn("Auto-prune skipped: pwsh not found on PATH.", RuntimeWarning, stacklevel=2)
                return

            result = subprocess.run(
                [
                    pwsh,
                    "-NoProfile",
                    "-File",
                    str(PRUNE_SCRIPT_PATH),
                    "-BuildRoot",
                    str(root),
                    "-MinFreeGiB",
                    "5",
                    "-MaxCacheGiB",
                    "12",
                    "-Quiet",
                ],
                check=False,
                timeout=AUTO_PRUNE_TIMEOUT_SECONDS,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
            )
            if result.returncode != 0:
                warnings.warn(
                    f"Auto-prune exited with code {result.returncode}: {result.stderr.strip()}",
                    RuntimeWarning,
                    stacklevel=2,
                )
        except (OSError, subprocess.SubprocessError) as error:
            warnings.warn(f"Auto-prune failed: {error}", RuntimeWarning, stacklevel=2)
        finally:
            _release_lock(lock_handle)


def cargo_target_dir(name: str = "migration") -> Path:
    """The cargo target directory one gate must build into, created if missing."""

    configured = os.environ.get(CARGO_TARGET_ENV, "").strip()
    if configured:
        return _created_directory(Path(configured))
    root, dedicated = _resolve_root()
    if dedicated:
        _created_directory(root)
        _maybe_prune_build_root(root)
        return _created_directory(root / CARGO_CACHE_DIRNAME / name)
    return _created_directory(root / f"nioh3-{name}-target")


def resolved_cargo_target_dir(name: str = "migration") -> str:
    """The cargo target directory one gate must build into."""

    return str(cargo_target_dir(name))


_BUILT: dict[tuple[str, str, str, str], Path] = {}


def built_cargo_binary(manifest: Path, target: str, *, example: str | None = None, binary: str | None = None) -> Path:
    """Build one debug example or binary once per test process and return its path.

    Calling the built executable directly avoids a `cargo run` freshness check
    on every call, which dominated the transaction parity runtime.
    """

    import subprocess

    key = (str(manifest), target, example or "", binary or "")
    if key not in _BUILT:
        command = ["cargo", "build", "--offline", "--quiet", "--manifest-path", str(manifest)]
        command += ["--example", example] if example else (["--bin", binary] if binary else [])
        subprocess.run(command, check=True, env={**os.environ, "CARGO_TARGET_DIR": target})
        name = example or binary or manifest.parent.name
        suffix = ".exe" if os.name == "nt" else ""
        _BUILT[key] = Path(target) / "debug" / ("examples" if example else "") / (name + suffix)
    return _BUILT[key]
