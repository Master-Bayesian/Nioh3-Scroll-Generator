"""Bind each read-only REA export to the captured image. No pseudocode in output."""

import json
import os
from collections import Counter
from pathlib import Path

from lab import PINS, WORK, Image, check, digest, write

QUARANTINED = {
    0x71456C: 0x714568,
    0x70F6A0: 0x70E7F8,
    0x3EFBA0: 0x3EFB74,
    0x3F4560: 0x3F4554,
    0x6172CC: 0x6172AC,
    0x1E49784: 0x1E49780,
    0x81B5F4: 0x819908,
    0x4ED934: 0x4ED8B4,
    0x6B34C0: 0x6B336C,
    0x6FB71C: 0x6FB710,
    0x32FDB4: 0x32F458,
    0x33061A: 0x32F458,
    0x6FC554: 0x6FC484,
    0x1B3FB22: 0x1B3FB0A,
    0x1B3FB33: 0x1B3FB0A,
    0x4EEE09: 0x4EEAC8,
    0x109B777: 0x109B75C,
    0x1BDDA5A: 0x1BDD94E,
}


def spot(image, base):
    folder = base / "inspect-rea103"
    log = (folder / "RUN.log").read_text("utf-8-sig")
    check("REA_CLOSED" in log and '"isError":true' not in log, "code probes")
    results = []
    for a, target in (
        (0x938ED9, None),
        (0x938FFE, 0x230C4F8),
        (0x939012, 0x230C180),
        (0x9390D0, None),
        (0x939198, None),
    ):
        d = json.loads(json.loads((folder / (f"{a:x}.json")).read_bytes())["content"][0]["text"])
        row = d["normalized_result"]
        check(d["subject"]["digest"]["sha256"].lower() == PINS["3110"][1], "code pin")
        check(
            int(row["address"], 16) == image.base + a and row["status"] == "decoded",
            "instruction unavailable",
        )
        first = next(iter(image.dis(a, a + 16)))
        check(
            bytes(first.bytes) == bytes.fromhex(row["bytes"]) and image.fnat(a) == 0x9324CC,
            "original instruction",
        )
        if target:
            check(
                first.mnemonic == "call"
                and int(first.op_str, 16) == target
                and hex(image.base + target) in row["raw_disassembly"].lower(),
                "direct call",
            )
        else:
            check(
                first.mnemonic == "cmp"
                and "0x6e3" in first.op_str
                and "0x6e3" in row["raw_disassembly"].lower(),
                "flag test",
            )
        results.append(
            [
                hex(a),
                first.mnemonic,
                hex(target) if target else "effect bank +0x6e3",
                digest(bytes(first.bytes)),
            ]
        )
    return results


def scan(base, image):
    docs = []
    rejected = []
    seen = set()
    reasons = Counter()
    timed_out = []
    for folder in sorted(
        (p for p in base.glob("rea[0-9]*") if p.name[3:].isdigit()), key=lambda p: int(p.name[3:])
    ):
        index = int(folder.name[3:])
        log = (folder / "RUN.log").read_text("utf-8-sig")
        check("REA_CLOSED" in log and '"isError":true' not in log, folder.name)
        req = [
            json.loads(x) for x in (folder / "requests.jsonl").read_text("utf-8-sig").splitlines()
        ]
        check(
            [x.get("name") for x in req]
            == ["open_binary", "batch_decompile", "close_binary", None],
            "read-only requests",
        )
        expected = [int(x, 16) - image.base for x in req[1]["args"]["addresses"]]
        check(1 <= len(expected) <= 16, "batch limit")
        if not (folder / "BATCH-0.json").is_file():
            exceptions = {196: (16, 0x3DDA38), 289: (12, 0x7E66C0)}
            check(
                index in exceptions and "Request timed out" in log and "REA_FAILURE" in log,
                "unexpected missing batch",
            )
            size, entry = exceptions[index]
            check(len(expected) == size and entry in expected, "timeout coverage")
            timed_out.append(
                dict(
                    batch=index,
                    reason="SDK timeout, no batch response",
                    rvas=[hex(i) for i in expected],
                )
            )
            continue
        d = json.loads(json.loads((folder / "BATCH-0.json").read_bytes())["content"][0]["text"])
        check(d["subject"]["digest"]["sha256"].lower() == PINS["3110"][1], "subject")
        result = d["normalized_result"]["items"]
        check(
            set(expected) == {int(x["address"], 16) - image.base for x in result}
            and len(result) == len(expected),
            "seed return",
        )
        entries = []
        for row in result:
            a = int(row["address"], 16) - image.base
            if index == 102 and a == 0x9324CC:
                if row["status"] == "error":
                    check(
                        "Response buffer size exceeded" in json.dumps(row["error"]),
                        "unrecognized Ghidra failure",
                    )
                    rejected.append(
                        {"batch": index, "rva": hex(a), "reason": "decompiler response limit"}
                    )
                    continue
            check(row["status"] == "ok" and bool(row.get("pseudocode")), "empty or failed")
            start = image.fnat(a)
            if a == 0x6FA32F:
                check(
                    not start and image.at(a, 1) == b"\xcc" and image.fnat(a + 1) == a + 1,
                    "padding",
                )
                kind = "excluded_alignment"
            elif a in QUARANTINED:
                check(start == QUARANTINED[a], "unexpected interior boundary")
                kind = "excluded_interior"
            elif start and start != a:
                kind = "interior_block"
            elif start:
                kind = "runtime_entry"
            else:
                kind = "leaf_or_unlisted"
            reasons[kind] += 1
            seen.add(a)
            entries.append(
                [
                    hex(a),
                    kind,
                    hex(start or 0),
                    digest(image.at(a, 24)),
                    digest(row["pseudocode"].encode("utf-8")),
                ]
            )
        docs.append(dict(batch=index, entries=entries))
    sequence = sorted(x["batch"] for x in docs + timed_out)
    check(
        len(docs) >= 17 and sequence == list(range(1, len(sequence) + 1)),
        "incomplete REA batch sequence",
    )
    check(
        all(k in seen for k in (0x69A814, 0x230CDFC, 0x714568, 0x317030, 0x6FDB28)), "core coverage"
    )
    return dict(
        analysis_base=hex(image.base),
        image_sha256=PINS["3110"][1],
        provider="rea-agents 6.4.0 / Ghidra 12.1.4 / Java 21, explicit seeds, read only",
        scope="Each row is a returned reader request. Failed requests are in excluded_failures. A seed alone does not prove control flow, reachability or the meaning of an operand. Excluded entries are never interpretation evidence.",
        columns=[
            "rva",
            "unwind_relation",
            "enclosing_pdata_or_zero",
            "first24_sha256",
            "provider_pseudocode_sha256",
        ],
        excluded_batches=timed_out,
        batches=len(docs),
        requests=sum(reasons.values()) + len(rejected),
        returned=sum(reasons.values()),
        excluded_failures=rejected,
        code_probes=spot(image, base),
        distinct_rvas=len(seen),
        kinds=dict(reasons),
        excluded_replaced_by={
            hex(k): hex(v) for k, v in {**QUARANTINED, 0x6FA32F: 0x6FA330}.items()
        },
        runs=docs,
    )


if __name__ == "__main__":
    result = scan(Path(os.environ.get("DLC2_REA_ARCHIVE", WORK)), Image())
    write("rea-seeds.json", result)
    print(result["batches"], result["requests"], result["distinct_rvas"], result["kinds"])
    print(
        "interior",
        [(b["batch"], x[:3]) for b in result["runs"] for x in b["entries"] if "interior" in x[1]],
    )
