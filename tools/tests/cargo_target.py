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
import stat
import subprocess
import tempfile
import time
import uuid
import warnings
from pathlib import Path


BUILD_ROOT_ENV = "NIOH3_BUILD_ROOT"
CARGO_TARGET_ENV = "CARGO_TARGET_DIR"
AUTO_PRUNE_ENV = "NIOH3_AUTO_PRUNE"
NO_AUTO_PRUNE_ENV = "NIOH3_NO_AUTO_PRUNE"
CI_ENV_VARS = ("CI", "GITHUB_ACTIONS")
AUTO_PRUNE_CI_ENV_VARS = ("CI", "GITHUB_ACTIONS", "TF_BUILD", "BUILD_BUILDID")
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


def _is_reparse_point(path: Path) -> bool:
    """True if path is a symlink, junction, or reparse point (fails closed on stat errors)."""

    try:
        st = os.lstat(path)
    except FileNotFoundError:
        return False
    except OSError:
        return True
    if stat.S_ISLNK(st.st_mode):
        return True
    if os.name == "nt":
        file_attrs = getattr(st, "st_file_attributes", 0)
        if file_attrs & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x0400):
            return True
    return False


def _path_chain_has_reparse_point(path: Path) -> bool:
    """Verify every existing ancestor from drive/fs root down to path is not a reparse point."""

    curr = os.path.abspath(str(path))
    while True:
        if os.path.lexists(curr) and _is_reparse_point(Path(curr)):
            return True
        parent = os.path.dirname(curr)
        if not parent or parent == curr:
            return False
        curr = parent


def _is_regular_non_reparse_file(path: Path) -> bool:
    if not os.path.lexists(path):
        return False
    if _is_reparse_point(path):
        return False
    try:
        st = os.lstat(path)
    except OSError:
        return False
    return stat.S_ISREG(st.st_mode)


def _write_cooldown_atomically(tmp_dir: Path, cooldown_path: Path, timestamp: float) -> bool:
    """Replace cooldown stamp via a brand-new regular temp file (never truncates in place)."""

    if _path_chain_has_reparse_point(tmp_dir):
        warnings.warn(
            f"Auto-prune aborted: reparse point in temp directory chain {tmp_dir}",
            RuntimeWarning,
            stacklevel=2,
        )
        return False
    if os.path.lexists(cooldown_path) and not _is_regular_non_reparse_file(cooldown_path):
        warnings.warn(
            f"Auto-prune aborted: cooldown entry is not a regular file {cooldown_path}",
            RuntimeWarning,
            stacklevel=2,
        )
        return False

    temp_name = f".prune-cooldown.{os.getpid()}.{uuid.uuid4().hex}.tmp"
    temp_path = tmp_dir / temp_name
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    fd: int | None = None
    try:
        fd = os.open(str(temp_path), flags, 0o600)
        payload = f"{timestamp:.3f}\n".encode("utf-8")
        os.write(fd, payload)
        try:
            os.fsync(fd)
        except OSError:
            pass
        os.close(fd)
        fd = None

        if _path_chain_has_reparse_point(tmp_dir):
            warnings.warn(
                f"Auto-prune aborted: temp directory chain changed before cooldown replace {tmp_dir}",
                RuntimeWarning,
                stacklevel=2,
            )
            try:
                os.unlink(temp_path)
            except OSError:
                pass
            return False
        if os.path.lexists(cooldown_path) and not _is_regular_non_reparse_file(cooldown_path):
            warnings.warn(
                f"Auto-prune aborted: cooldown entry changed before replace {cooldown_path}",
                RuntimeWarning,
                stacklevel=2,
            )
            try:
                os.unlink(temp_path)
            except OSError:
                pass
            return False

        os.replace(str(temp_path), str(cooldown_path))
        return True
    except OSError as error:
        if fd is not None:
            try:
                os.close(fd)
            except OSError:
                pass
        try:
            if os.path.lexists(temp_path):
                os.unlink(temp_path)
        except OSError:
            pass
        warnings.warn(f"Auto-prune cooldown write failed: {error}", RuntimeWarning, stacklevel=2)
        return False


def _maybe_prune_build_root(root: Path) -> None:
    """Best-effort auto-prune of a dedicated build root under low space or opt-in.

    Never runs in CI, honors `NIOH3_NO_AUTO_PRUNE=1`, verifies the full ancestor
    chain contains no reparse points before touching bookkeeping files,
    coordinates across processes with a non-blocking lockfile + 15-minute
    atomic cooldown stamp under `<root>/tmp`, and only warns on failure (never
    falls back to `C:` `%TEMP%`).
    """

    if os.environ.get(NO_AUTO_PRUNE_ENV, "").strip() == "1":
        return
    if any(os.environ.get(name, "").strip() for name in AUTO_PRUNE_CI_ENV_VARS):
        return
    if not PRUNE_SCRIPT_PATH.is_file():
        return

    if _path_chain_has_reparse_point(root):
        warnings.warn(
            f"Auto-prune aborted: reparse point in build root path chain {root}",
            RuntimeWarning,
            stacklevel=2,
        )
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
    if _path_chain_has_reparse_point(tmp_dir):
        warnings.warn(
            f"Auto-prune aborted: reparse point in temp directory chain {tmp_dir}",
            RuntimeWarning,
            stacklevel=2,
        )
        return
    try:
        tmp_dir.mkdir(parents=True, exist_ok=True)
    except OSError:
        return
    if _path_chain_has_reparse_point(tmp_dir) or not tmp_dir.is_dir():
        warnings.warn(
            f"Auto-prune aborted: temp directory is invalid or redirected {tmp_dir}",
            RuntimeWarning,
            stacklevel=2,
        )
        return

    lock_path = tmp_dir / ".prune-lock"
    cooldown_path = tmp_dir / ".prune-cooldown"
    now = time.time()

    if os.path.lexists(lock_path) and not _is_regular_non_reparse_file(lock_path):
        warnings.warn(
            f"Auto-prune aborted: lock entry is not a regular file {lock_path}",
            RuntimeWarning,
            stacklevel=2,
        )
        return
    if os.path.lexists(cooldown_path) and not _is_regular_non_reparse_file(cooldown_path):
        warnings.warn(
            f"Auto-prune aborted: cooldown entry is not a regular file {cooldown_path}",
            RuntimeWarning,
            stacklevel=2,
        )
        return

    lock_flags = os.O_RDWR | os.O_CREAT | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
    try:
        lock_fd = os.open(str(lock_path), lock_flags, 0o600)
    except OSError:
        return

    try:
        lock_st = os.fstat(lock_fd)
        if not stat.S_ISREG(lock_st.st_mode):
            os.close(lock_fd)
            warnings.warn(
                f"Auto-prune aborted: opened lock handle is not a regular file {lock_path}",
                RuntimeWarning,
                stacklevel=2,
            )
            return
        lock_handle = os.fdopen(lock_fd, "r+b", buffering=0)
    except OSError:
        try:
            os.close(lock_fd)
        except OSError:
            pass
        return

    with lock_handle:
        if not _try_acquire_nonblocking_lock(lock_handle):
            return
        try:
            if _path_chain_has_reparse_point(tmp_dir):
                warnings.warn(
                    f"Auto-prune aborted: reparse point appeared in temp chain {tmp_dir}",
                    RuntimeWarning,
                    stacklevel=2,
                )
                return

            if os.path.lexists(cooldown_path):
                if not _is_regular_non_reparse_file(cooldown_path):
                    warnings.warn(
                        f"Auto-prune aborted: cooldown entry is not a regular file {cooldown_path}",
                        RuntimeWarning,
                        stacklevel=2,
                    )
                    return
                try:
                    last_run = float(cooldown_path.read_text(encoding="utf-8").strip())
                except (OSError, ValueError, UnicodeDecodeError):
                    warnings.warn(
                        f"Auto-prune found unreadable/non-numeric cooldown stamp: {cooldown_path}",
                        RuntimeWarning,
                        stacklevel=2,
                    )
                    return
                if (now - last_run) < AUTO_PRUNE_COOLDOWN_SECONDS:
                    return

            # Verify pwsh exists BEFORE writing cooldown stamp so missing executable does not suppress retries.
            pwsh = shutil.which("pwsh")
            if not pwsh:
                warnings.warn("Auto-prune skipped: pwsh not found on PATH.", RuntimeWarning, stacklevel=2)
                return

            if not _write_cooldown_atomically(tmp_dir, cooldown_path, now):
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
                encoding="utf-8",
                errors="replace",
            )
            if result.returncode != 0:
                warnings.warn(
                    f"Auto-prune exited with code {result.returncode}: {result.stderr.strip()}",
                    RuntimeWarning,
                    stacklevel=2,
                )
        except (OSError, subprocess.SubprocessError, UnicodeDecodeError) as error:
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
