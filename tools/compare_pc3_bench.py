"""Validate fixed-work PC3 backend evidence before reporting throughput."""
import argparse
import hashlib
import json
import math
import re
import statistics
import struct
from pathlib import Path


FULL_CASES = ("A", "B", "C", "rev1-A", "rev1-B", "mask2-A", "mask2-B", "R4", "dense")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def elapsed(sample):
    ms = sample["elapsed_ms"]
    require(type(ms) in (int, float) and math.isfinite(ms) and ms > 0, "bad elapsed_ms")
    return ms


def validate_hits(identity, start, stop):
    pairs = identity["hit_ids"]
    require(isinstance(pairs, list) and type(identity["hits"]) is int
            and identity["hits"] == len(pairs) and type(identity["next_cursor"]) is int
            and identity["next_cursor"] == stop, "incomplete scan")
    digest = hashlib.sha256()
    previous = start
    for trial, seed in pairs:
        require(type(trial) is int and previous < trial <= stop
                and type(seed) is int and 0 <= seed < 2**32, "invalid trial or seed")
        digest.update(struct.pack("<QI", trial, seed))
        previous = trial
    require(digest.hexdigest() == identity["sorted_hit_sha256"], "hit digest mismatch")
    return pairs


def check_release_case(spec, case, backend, hits):
    """Reject shared CPU/GPU mistakes that would pass pairwise comparisons."""
    label = f"{backend} {spec['id']}"
    require(spec["stop"] - spec["start"] == 16_384, f"{label} changed workload")
    require(len(case["warm"]) == 7, f"{label} expected seven warm scans")
    for sample in [case["cold"], *case["warm"]]:
        calls = sample["native_calls"]
        require(type(calls) is int and (calls == 0 if backend == "cpu" else calls > 0),
                f"{label} unexpected native dispatch count")
    witness = [spec["reference_trial"], spec["reference_seed"]]
    if spec["id"] == "C":
        require(not hits, f"{label} expected a no-hit interval")
    else:
        require(witness in hits, f"{label} missing reference hit")
    if spec["id"] == "dense":
        require(len(hits) > 1, f"{label} missing dense hits")


def compare(suite_bytes, runs, release_suite_sha256=None):
    suite = json.loads(suite_bytes)
    require(suite["schema"] == "nioh3-pc3-fused-bench-suite/v1", "bad suite")
    frozen = suite["cases"]
    ids = [c["id"] for c in frozen]
    require(ids and len(ids) == len(set(ids)), "empty or duplicate suite")
    require(len(runs) >= 2 and runs[0]["backend"] == "cpu", "CPU reference and GPU required")
    anchor = runs[0]
    suite_hash = hashlib.sha256(suite_bytes).hexdigest()
    if release_suite_sha256 is not None:
        require(suite_hash == release_suite_sha256, "unexpected frozen suite digest")
        require(tuple(ids) == FULL_CASES, "incomplete release suite")
        require([r["backend"] for r in runs] == ["cpu", "cuda", "directcompute"],
                "release requires CPU, CUDA and DirectCompute in order")
    summary = {"schema": "nioh3-pc3-comparison/v1", "suite_sha256": suite_hash, "backends": {}}
    for key in ("fixture_sha256", "archive_sha256"):
        require(re.fullmatch("[a-f0-9]{64}", anchor[key]), "invalid " + key)
        summary[key] = anchor[key]
    require(anchor["cases"], "missing CPU cases")
    repetitions = len(anchor["cases"][0]["warm"])
    require(repetitions >= 3, "need at least three warm repetitions")
    for run in runs:
        backend = run["backend"]
        require(backend in {"cpu", "cuda", "directcompute", "legacy-cuda", "legacy-directcompute"}
                and backend not in summary["backends"], "unknown or duplicate backend")
        require(run["schema"] == "nioh3-pc3-fused-bench-run/v1", "bad run")
        for key in ("suite_sha256", "fixture_sha256", "archive_sha256"):
            require(run[key] == summary[key], "changed " + key)
        require([c["id"] for c in run["cases"]] == ids, "case inventory differs")
        rows = []
        for spec, ref, case in zip(frozen, anchor["cases"], run["cases"]):
            start, stop = spec["start"], spec["stop"]
            require(type(start) is int and type(stop) is int and 0 <= start < stop < 2**64
                    and type(case["start"]) is int and type(case["stop"]) is int
                    and (start, stop) == (case["start"], case["stop"]), "changed interval")
            hits = validate_hits(case["identity"], start, stop)
            require(hits == ref["identity"]["hit_ids"], f"{backend} {spec['id']} hit disagreement")
            if release_suite_sha256 is not None:
                check_release_case(spec, case, backend, hits)
            warm = [elapsed(s) for s in case["warm"]]
            require(len(warm) == repetitions, "unequal sample count")
            median = statistics.median(warm)
            rows.append(dict(id=spec["id"], query=spec["query"], reference_seed=spec["reference_seed"],
                             start=start, stop=stop, trials=stop-start, hit_ids=hits,
                             cold_ms=elapsed(case["cold"]), warm_ms=warm, median_ms=median,
                             trials_per_second=(stop-start)*1000/median))
        summary["backends"][backend] = rows
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", type=Path)
    parser.add_argument("runs", nargs="+", type=Path, help="CPU first, then GPU reports")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--release-suite-sha256", help="Enforce the pinned three-backend release profile")
    args = parser.parse_args()
    try:
        result = compare(args.suite.read_bytes(), [json.loads(p.read_bytes()) for p in args.runs],
                         args.release_suite_sha256)
        body = json.dumps(result, allow_nan=False)
        with args.output.open("x", encoding="utf-8") as stream:
            stream.write(body + "\n")
    except (OSError, ValueError, KeyError, TypeError, IndexError, OverflowError) as exc:
        parser.error(str(exc))
    print("Verified", ", ".join(result["backends"]), "against", result["suite_sha256"])


if __name__ == "__main__":
    main()
