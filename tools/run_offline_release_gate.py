"""Read-only Windows/NVIDIA release check. Use tools/run_python_tests.ps1."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import zipfile

import compare_pc3_bench as bench
import verify_release_artifacts as release
from verify_gpu_worker_e2e import Worker

ROOT = Path(__file__).resolve().parents[1]
WORKER = "worker/nioh3-search-worker.exe"


def execute(command, log):
    with log.open("xb") as stream:
        completed = subprocess.run(command, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, timeout=1800)
    if completed.returncode:
        raise RuntimeError(f"exit {completed.returncode}, see {log.name}")


def write_json(path, data):
    with path.open("x", encoding="utf-8") as stream:
        stream.write(json.dumps(data, allow_nan=False, indent=2) + "\n")


def checked_worker(assets, report):
    """Bind local runtime files and the staged worker to the verified ZIP."""
    bench.require(report["passed"] is True, "release verification failed")
    name = release.asset_names(report["version"])[3]
    body = (assets / name).read_bytes()
    bench.require(hashlib.sha256(body).hexdigest() == report["assets"][name]["sha256"],
                  "release ZIP changed after verification")
    with zipfile.ZipFile(io.BytesIO(body)) as archive:
        paths = set()
        for entry in json.loads(archive.read("build-manifest.json"))["files"]:
            path = entry["path"]
            if path.startswith(("worker/runtime/bin/", "worker/runtime/data/", "packages/contracts/")):
                local = path.removeprefix("worker/runtime/")
                bench.require(release.sha256_file(ROOT / local) == entry["sha256"],
                              f"runtime differs from release: {local}")
                paths.add(local)
        bench.require({"bin/nioh3_seed_accelerator.dll", "bin/nioh3_effect_preimage_accelerator.dll",
                       "packages/contracts/request.schema.json", "packages/contracts/response.schema.json"}
                      <= paths and any(p.startswith("data/") for p in paths), "incomplete runtime")
        return archive.read(WORKER), len(paths)


def check_route(log, backend):
    """The shipped worker records one closed telemetry line for this single job."""
    records = [line.split() for line in log.splitlines() if line.startswith("NIOH3_SEARCH_V1 ")]
    bench.require(len(records) == 1, f"{backend} expected one worker trace")
    row = records[0]
    bench.require(len(row) == 9 and row[1:3] == [backend, "fused"]
                  and all(v.isdecimal() for v in row[3:]) and int(row[3]) > 0 and int(row[4]) > 0,
                  f"{backend} missing fused GPU execution")
    return dict(backend=row[1], route=row[2], dispatches=int(row[3]), trials=int(row[4]))


def packaged_search(binary, args, suite):
    """Exercise the shipped worker's frame protocol separately from timed scans."""
    cases = {c["id"]: c for c in json.loads(suite)["cases"]}
    query = cases["dense"]["query"]
    reference = None
    traces = []
    for backend in ("cuda", "directcompute"):
        folder = args.output / f"worker-{backend}"
        folder.mkdir()
        worker = Worker(binary, 4318, folder, backend=backend, game_version=args.game_version,
                        fixture=os.environ["NIOH3_PC30001_EXECUTABLE"])
        try:
            context = worker.request("handshake", {})["context"]
            bench.require(context["game_file_version"] == args.game_version, "wrong worker game version")
            job = worker.request("search.start", dict(query=query, context_digest=context["context_digest"],
                                                       result_count=3, page_trials=65536, job_trials=65536,
                                                       allow_cpu_fallback=False, resume_token=None))
            snapshot = worker.wait(job)
            hits = [[c["candidate_id"], c["seed"]] for c in snapshot["candidates"]]
            bench.require(snapshot["state"] == "completed" and len(hits) == 3, "incomplete packaged search")
            bench.require(len({hit[0] for hit in hits}) == 3, "duplicate packaged candidates")
            current = dict(cursor=snapshot["cursor"], hits=hits, query_digest=snapshot["query_digest"],
                           context_digest=context["context_digest"])
            bench.require(reference is None or reference == current, "packaged search disagreement")
            reference = current
            worker.request("shutdown", {})
            bench.require(worker.process.wait(timeout=10) == 0, "worker shutdown failed")
        finally:
            worker.close()
        traces.append(check_route((folder / "worker.stderr.log").read_text(encoding="utf-8"), backend))
    return dict(result=reference, traces=traces)


def run(args, result):
    out = args.output
    suite = args.suite.read_bytes()
    bench.require(hashlib.sha256(suite).hexdigest() == args.suite_sha256, "wrong frozen suite")
    fixture = os.environ.get("NIOH3_PC30001_EXECUTABLE")
    bench.require(fixture and Path(fixture).is_absolute() and Path(fixture).is_file(), "missing offline fixture")
    target = Path(os.environ["CARGO_TARGET_DIR"]).resolve()
    git = ["git", "-C", str(ROOT)]
    result["source"] = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip()
    instrumentation = "crates/nioh3-worker/src/pc30001/search/bench.rs"
    inputs = ["crates", "data", "bin", "packages/contracts", "package.json", ":!" + instrumentation]
    changed = subprocess.check_output([*git, "diff", "--name-only", args.candidate, "--", *inputs])
    extra = subprocess.check_output([*git, "ls-files", "--others", "--exclude-standard", "--", *inputs])
    bench.require(not changed and not extra, "candidate inputs differ from checkout")
    result["instrumentation_sha256"] = release.sha256_file(ROOT / instrumentation)
    version = json.loads((ROOT / "package.json").read_bytes())["version"]
    (out / "suite.json").write_bytes(suite)
    execute([sys.executable, "tools/verify_release_artifacts.py", "--directory", args.assets,
             "--version", version, "--expected-sha", args.candidate, "--expected-run-id", args.run_id,
             "--acceptance-evidence", args.evidence, "--report", out / "release.json"], out / "release.log")
    report = json.loads((out / "release.json").read_bytes())
    worker, count = checked_worker(args.assets, report)
    execute([sys.executable, "tools/verify_native_build_manifest.py"], out / "native-build.json")
    result.update(runtime_files=count, worker_sha256=hashlib.sha256(worker).hexdigest())
    with tempfile.TemporaryDirectory() as stage:
        binary = Path(stage) / Path(WORKER).name
        binary.write_bytes(worker)
        selector = Path(stage) / "selector"
        execute([sys.executable, "tools/verify_selector_wraith_worker_e2e.py", "--worker", binary,
                 "--output", selector], out / "selector.log")
        receipt = json.loads((selector / "report.json").read_bytes())
        write_json(out / "selector.json", receipt)
        bench.require(receipt["pass"] is True and receipt["worker_sha256"] == result["worker_sha256"],
                      "packaged search worker mismatch")
        result["packaged_search"] = packaged_search(binary, args, suite)
    execute(["cargo", "build", "--locked", "--offline", "--release", "--manifest-path",
             "crates/nioh3-worker/Cargo.toml", "--example", "pc3_fused_bench"], out / "build.log")
    exe = target / "release/examples/pc3_fused_bench.exe"
    result.update(bench_sha256=release.sha256_file(exe), process_wall_ms={})
    runs = []
    for backend in ("cpu", "cuda", "directcompute"):
        path = out / f"{backend}.json"
        start = time.perf_counter()
        execute([exe, "--suite", out / "suite.json", "--backend", backend, "--warm-runs", "7",
                 "--output", path], out / f"{backend}.log")
        result["process_wall_ms"][backend] = (time.perf_counter() - start) * 1000
        runs.append(json.loads(path.read_bytes()))
    comparison = bench.compare(suite, runs, args.suite_sha256)
    write_json(out / "comparison.json", comparison)
    result.update(passed=True, cases=len(comparison["backends"]["cpu"]),
                  fixture_sha256=comparison["fixture_sha256"], archive_sha256=comparison["archive_sha256"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("assets", "evidence", "suite", "output"):
        parser.add_argument("--" + name, type=lambda value: Path(value).resolve(), required=True)
    for name in ("candidate", "run-id", "suite-sha256", "game-version"):
        parser.add_argument("--" + name, required=True)
    args = parser.parse_args()
    if any(args.output.is_relative_to(p) for p in (ROOT, args.assets, args.evidence)):
        parser.error("output must be outside the checkout and release inputs")
    if len(args.candidate) != 40 or any(c not in "0123456789abcdef" for c in args.candidate):
        parser.error("expected full lowercase candidate commit")
    if not args.game_version.startswith("3."):
        parser.error("expected the exact PC 3.x file version")
    args.output.mkdir(parents=True, exist_ok=False)
    result = dict(schema="nioh3-offline-gate/v1", passed=False, candidate=args.candidate,
                  run_id=args.run_id, suite_sha256=args.suite_sha256, game_version=args.game_version)
    try:
        run(args, result)
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, EOFError,
            subprocess.SubprocessError, zipfile.BadZipFile) as error:
        result["error"] = str(error)
        raise SystemExit(f"Offline gate failed: {error}") from error
    finally:
        write_json(args.output / "gate.json", result)
    print(json.dumps(result))


if __name__ == "__main__":
    main()
