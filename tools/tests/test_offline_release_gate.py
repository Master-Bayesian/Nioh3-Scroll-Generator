"""The package must be verified and match the runtime used for the benchmark."""
import hashlib
import json
from pathlib import Path
import zipfile

import pytest


@pytest.mark.parametrize("fault", ["none", "failed-report", "zip-changed", "runtime-changed", "missing-dll"])
def test_bind_packaged_worker_to_runtime(monkeypatch, tmp_path, fault):
    monkeypatch.syspath_prepend(str(Path(__file__).resolve().parents[1]))
    import run_offline_release_gate as gate

    monkeypatch.setattr(gate, "ROOT", tmp_path)
    version = "1.2.3"
    name = gate.release.asset_names(version)[3]
    source = tmp_path / name
    files = ["worker/runtime/data/table.bin", "packages/contracts/request.schema.json",
             "packages/contracts/response.schema.json", "worker/runtime/bin/nioh3_seed_accelerator.dll",
             "worker/runtime/bin/nioh3_effect_preimage_accelerator.dll"]
    if fault == "missing-dll":
        files.pop()
    with zipfile.ZipFile(source, "w") as archive:
        entries = []
        for path in files:
            local = tmp_path / path.removeprefix("worker/runtime/")
            local.parent.mkdir(exist_ok=True, parents=True)
            data = path.encode()
            local.write_bytes(data)
            archive.writestr(path, data)
            entries.append({"path": path, "sha256": hashlib.sha256(data).hexdigest()})
        archive.writestr("build-manifest.json", json.dumps({"files": entries}))
        archive.writestr(gate.WORKER, b"fixture only")
    report = {"passed": fault != "failed-report", "version": version,
              "assets": {name: {"sha256": gate.release.sha256_file(source)}}}
    if fault == "zip-changed":
        source.write_bytes(b"changed")
    if fault == "runtime-changed":
        (tmp_path / "data/table.bin").write_bytes(b"changed")
    if fault == "none":
        assert gate.checked_worker(tmp_path, report) == (b"fixture only", 5)
    else:
        with pytest.raises(ValueError):
            gate.checked_worker(tmp_path, report)


@pytest.mark.parametrize("record", [
    "", "cuda recovery 1 4096 2 5 1 7", "cpu fused 1 4096 2 5 1 7",
    "cuda fused 0 4096 2 5 1 7", "cuda fused 1 0 2 5 1 7", "cuda fused 1 4096 2 5 1",
])
def test_require_actual_gpu_trace(monkeypatch, record):
    monkeypatch.syspath_prepend(str(Path(__file__).resolve().parents[1]))
    import run_offline_release_gate as gate

    valid = "NIOH3_SEARCH_V1 cuda fused 1 4096 2 5 1 7\n"
    assert gate.check_route(valid, "cuda")["trials"] == 4096
    with pytest.raises(ValueError):
        gate.check_route("NIOH3_SEARCH_V1 " + record, "cuda")
    with pytest.raises(ValueError):
        gate.check_route(valid + valid, "cuda")
