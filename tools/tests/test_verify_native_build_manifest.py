"""Verify the PC3 manifest detects missing inputs and modified source bytes."""

from __future__ import annotations

import hashlib
import importlib.util
from pathlib import Path
from types import SimpleNamespace

import pytest


_SPEC = importlib.util.spec_from_file_location(
    "verify_native_build_manifest",
    Path(__file__).resolve().parents[1] / "verify_native_build_manifest.py",
)
assert _SPEC and _SPEC.loader
_VERIFIER = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(_VERIFIER)


@pytest.mark.parametrize("suffix", ["", "_d3d11"])
def test_pc3_validates_every_declared_source(tmp_path, suffix):
    sources = _VERIFIER.CUDA_SOURCES if not suffix else (
        *_VERIFIER.DIRECTCOMPUTE_SOURCES, *_VERIFIER.PC3_SHARED_SOURCES
    )
    digests = {}
    for name in sources:
        file = tmp_path / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(name.encode("ascii"))
        digests[name] = hashlib.sha256(file.read_bytes()).hexdigest()

    identity = "\n".join(f"{name}:{digest}" for name, digest in digests.items())
    source_field = "pc3_sources" if suffix else "sources"
    manifest = {
        source_field: digests.copy(),
        "pc3_seed_search_abi": 3,
        "pc3_build_id": "sha256:" + hashlib.sha256(identity.encode("ascii")).hexdigest(),
    }

    def version():
        return 3

    library = SimpleNamespace(**{
        f"pc3_seed_search_{name}{suffix}": version
        for name in ("abi_version", "probe", "collect", "filter")
    })
    _VERIFIER.verify_pc3(tmp_path, manifest, source_field, sources, library, suffix)
    manifest[source_field].pop(sources[-1])
    with pytest.raises(RuntimeError, match="source hashes"):
        _VERIFIER.verify_pc3(tmp_path, manifest, source_field, sources, library, suffix)
    manifest[source_field] = digests
    (tmp_path / sources[-1]).write_bytes(b"changed device evaluator")
    with pytest.raises(RuntimeError, match="source hashes"):
        _VERIFIER.verify_pc3(tmp_path, manifest, source_field, sources, library, suffix)
