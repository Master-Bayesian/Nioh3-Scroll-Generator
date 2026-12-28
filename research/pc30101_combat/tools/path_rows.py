"""Compare two scroll lines on each direct and resolved global row with original provenance flags."""

import sys
from collections import Counter

from attack_packet import lock_pairs
from full_rows import rows
from lab import RECORDS, check, digest, write
from motion_index import compact
from paths import (
    Lab,
    assemble,
    emit,
    make,
    release,
    sample,
    setup,
)
from responses import load


def compare(full):
    vm = Lab()
    setup(vm)
    prior = load("packet-rows")
    meta = load("packet-catalog")
    check(
        digest((RECORDS / "packet-rows.json").read_bytes()) == meta["detail"]["sha256"], "row spine"
    )
    cases = {}
    for i, (tag, r) in enumerate(rows()):
        kind, resource, ix, action, pos, hit = tag
        if kind == "previous":
            continue
        if not full and not (
            action in (25050, 17168, 25296, 17299, 17007, 17170, 17169, 17171) or i % 211 == 0
        ):
            continue
        check(prior[i][:6] == list(tag) and prior[i][10] == digest(r)[:16], ("identity", i))
        cases[i] = r
    result = {}
    stats = {}
    for path in (0, 3, 4):
        assembled = assemble(vm, path)
        release(vm)
        checks = Counter()
        for idx, r in cases.items():
            nominal = prior[idx]
            alt = nominal[13]
            a = make(vm, r)
            flags, changed = emit(vm)
            check(
                flags == [0, 1 - alt, 1, alt]
                and set(changed) == ({"0x288", "0x296"} if alt else set()),
                ("profile", idx, flags),
            )
            ret, hit, initial, _ = sample(vm)
            release(vm)
            ph, el, total, ki = hit[:4]
            check(total == ph + el and ret in (0, 2), ("exit", ret, idx))
            key = "replacement" if alt else "standard"
            values = [a[2], ph, el, ki, ret]
            if not path:
                result[idx] = [idx, *values]
            else:
                control = result[idx][1:6]
                check(a[2] == control[0], ("unexpected weapon change", idx))
                checks[key + "_hp"] += int(total != sum(control[1:3]))
                checks[key + "_ki"] += int(ki != control[3])
                checks[key + "_exit"] += int(ret != control[4])
                if (path == 3 and not alt) or (path == 4 and alt):
                    check(
                        values == control,
                        ("nonmatching route", path, idx, nominal[:7], values, control),
                    )
                result[idx].extend(values)
            checks[key] += 1
        stats[str(path)] = checks
        print("path", path, assembled[2], checks, flush=True)
    samples = [
        [*prior[i][:7], r]
        for i, r in result.items()
        if (
            (prior[i][1] == "common.7" and prior[i][3] in (17168, 17299, 17007))
            or (prior[i][1] == "0x6000000fd" and prior[i][3] == 25050)
        )
        and prior[i][4] in (0, 7, 8, 9)
    ]
    print(
        "examples",
        [(r[3], r[4], [sum(r[-1][x : x + 2]) for x in (2, 7, 12)]) for r in samples],
        flush=True,
    )
    if full:
        check(len(result) == 13382 and stats["0"]["replacement"] == 238, "coverage")
        detail = compact("path-comparison-rows", list(result.values()))
        write(
            "path-comparison.json",
            dict(
                scope="Three active D523 scroll builds with one controlled line at index one or none on the same target with current direct-owner classification, all direct and resolved global records. No timing assumption.",
                detail=detail,
                combos=[0, 3, 4],
                input_order="index then [input physical elemental ki return] for no line, Beast and Ruthless",
                controls=stats,
                packet_index_sha256=meta["detail"]["sha256"],
                samples=samples,
                contacts=len(result) * 3,
                locks=lock_pairs(vm, (len(result) + 1) * 3),
            ),
        )
        write("path-comparison-native.json", vm.receipt())


if __name__ == "__main__":
    compare("full" in sys.argv)
