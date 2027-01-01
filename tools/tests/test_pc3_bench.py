"""Offline fault controls for the Rust benchmark report contract."""
import copy
import hashlib
import importlib.util
import json
import struct
import sys
from pathlib import Path

import pytest

path = Path(__file__).resolve().parents[1] / "compare_pc3_bench.py"
spec = importlib.util.spec_from_file_location("compare_pc3_bench", path)
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)


def identity(pairs, stop=110):
    payload = b"".join(struct.pack("<QI", *pair) for pair in pairs)
    return dict(hit_ids=pairs, hits=len(pairs), next_cursor=stop,
                sorted_hit_sha256=hashlib.sha256(payload).hexdigest())


@pytest.fixture
def evidence():
    case = dict(id="A", start=10, stop=110, query={"level": 200}, reference_seed=42)
    suite = json.dumps(dict(schema="nioh3-pc3-fused-bench-suite/v1", cases=[case])).encode()
    cpu = dict(schema="nioh3-pc3-fused-bench-run/v1", backend="cpu",
               fixture_sha256="a"*64, archive_sha256="b"*64,
               suite_sha256=hashlib.sha256(suite).hexdigest(),
               cases=[dict(id="A", start=10, stop=110, identity=identity([[11, 42], [110, 0]]),
                           cold={"elapsed_ms": 900}, warm=[{"elapsed_ms": x} for x in (4, 1, 2)])])
    gpu = copy.deepcopy(cpu)
    gpu["backend"] = "cuda"
    return suite, cpu, gpu


@pytest.mark.parametrize("empty", [True, False])
def test_cli_reports_fixed_work(tmp_path, monkeypatch, evidence, empty):
    suite, cpu, gpu = evidence
    if empty:
        for report in (cpu, gpu):
            report["cases"][0]["identity"] = identity([])
    paths = [tmp_path / name for name in ("suite", "cpu", "gpu", "out")]
    for p, data in zip(paths, [suite, json.dumps(cpu).encode(), json.dumps(gpu).encode()]):
        p.write_bytes(data)
    monkeypatch.setattr(sys, "argv", [str(path), *map(str, paths[:3]), "--output", str(paths[3])])
    bench.main()
    row = json.loads(paths[3].read_bytes())["backends"]["cuda"][0]
    assert (row["trials"], row["median_ms"], row["trials_per_second"]) == (100, 2, 50000)
    assert row["hit_ids"] == cpu["cases"][0]["identity"]["hit_ids"]
    with pytest.raises(SystemExit):
        bench.main()  # Never overwrite retained evidence.


@pytest.mark.parametrize("fault", [
    "fixture_sha256", "archive_sha256", "suite_sha256", "missing", "duplicate",
    "backend", "cursor", "digest", "hit", "interval", "duplicate-trial", "nan", "count",
])
def test_reject_incomparable_reports(evidence, fault):
    suite, cpu, gpu = evidence
    case = gpu["cases"][0]
    if fault.endswith("_sha256"):
        gpu[fault] = "0"*64
    elif fault == "missing":
        gpu["cases"].clear()
    elif fault == "duplicate":
        gpu["cases"].append(case)
    elif fault == "backend":
        gpu["backend"] = "cpu"
    elif fault == "cursor":
        case["identity"]["next_cursor"] -= 1
    elif fault == "digest":
        case["identity"]["sorted_hit_sha256"] = "0"*64
    elif fault == "hit":
        case["identity"] = identity([[11, 43], [110, 0]])
    elif fault == "interval":
        case["start"] += 1
    elif fault == "duplicate-trial":
        case["identity"] = identity([[11, 42], [11, 42]])
    elif fault == "nan":
        case["warm"][0]["elapsed_ms"] = float("nan")
    elif fault == "count":
        case["warm"].pop()
    with pytest.raises(ValueError):
        bench.compare(suite, [cpu, gpu])


@pytest.fixture
def release(evidence):
    _, cpu, _ = evidence
    specs = []
    cpu["cases"] = []
    for name in bench.FULL_CASES:
        specs.append(dict(id=name, start=10, stop=16394, query={"level": 200},
                          reference_seed=42, reference_trial=11))
        pairs = [] if name == "C" else [[11, 42]]
        if name == "dense":
            pairs.append([12, 43])
        sample = dict(elapsed_ms=2, native_calls=0)
        cpu["cases"].append(dict(id=name, start=10, stop=16394, identity=identity(pairs, 16394),
                                 cold=sample, warm=[sample.copy() for _ in range(7)]))
    suite = json.dumps(dict(schema="nioh3-pc3-fused-bench-suite/v1", cases=specs)).encode()
    cpu["suite_sha256"] = hashlib.sha256(suite).hexdigest()
    runs = [cpu]
    for backend in ("cuda", "directcompute"):
        gpu = copy.deepcopy(cpu)
        gpu["backend"] = backend
        for case in gpu["cases"]:
            for sample in [case["cold"], *case["warm"]]:
                sample["native_calls"] = 1
        runs.append(gpu)
    return suite, runs, cpu["suite_sha256"]


def test_full_release_profile(release):
    summary = bench.compare(*release)
    assert len(summary["backends"]["cuda"]) == 9
    assert summary["backends"]["directcompute"][2]["hit_ids"] == []


@pytest.mark.parametrize("fault,reason", [
    ("hash", "digest"), ("missing-api", "requires CPU"), ("fallback", "dispatch"),
    ("shared-miss", "reference hit"), ("false-positive", "no-hit"), ("sparse", "dense hits"),
    ("short", "seven warm"), ("bool-count", "incomplete scan"), ("float-cursor", "incomplete scan"),
])
def test_release_rejects_insufficient_evidence(release, fault, reason):
    suite, runs, expected = release
    if fault == "hash":
        expected = "f" * 64
    elif fault == "missing-api":
        runs.pop()
    elif fault == "fallback":
        runs[1]["cases"][0]["warm"][2]["native_calls"] = 0
    elif fault == "bool-count":
        runs[0]["cases"][0]["identity"]["hits"] = True
    elif fault == "float-cursor":
        runs[0]["cases"][0]["identity"]["next_cursor"] = 16394.0
    else:
        for run in runs:
            if fault == "short":
                run["cases"][0]["warm"].pop()
            elif fault == "shared-miss":
                run["cases"][0]["identity"] = identity([], 16394)
            elif fault == "false-positive":
                run["cases"][2]["identity"] = identity([[12, 43]], 16394)
            elif fault == "sparse":
                run["cases"][-1]["identity"] = identity([[11, 42]], 16394)
    with pytest.raises(ValueError, match=reason):
        bench.compare(suite, runs, expected)
