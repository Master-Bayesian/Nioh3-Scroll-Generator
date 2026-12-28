"""Cross direct NG4 roll witnesses with native requirement tests and replay payloads."""

import struct
from itertools import product

from coexistence import ATAGO, assemble, build_items, projection
from lab import RECORDS, WORK, check, digest, u16, u32, write
from machine import Lab
from panel import gate, passes, stage
from passive_skills import configure
from stat_builder import BASE
from versatility import KEYS, after, packet_event, prime

ORDER = (0, 1, 13, 4, 5, 6, 7, 8, 9, 10, 15)
PROFILES = (("eccentric", None), ("atago", ATAGO))


def identify(items):
    for pos, slot in enumerate(ORDER):
        b = items[0, slot]
        struct.pack_into("<I", b, 28, 0x5810 + pos)
        struct.pack_into("<Q", b, 40, 0x9830000 + pos)
    return b"".join(items[0, k] for k in ORDER)


def main():
    vm = Lab()
    configure(vm)
    stage(vm, 4)
    out = []
    for name, armor in PROFILES:
        data = projection(vm, armor, "equipment", direct=True)
        items = assemble(data)
        details = []
        for slot in ORDER:
            piece, seed, lines = data[slot]
            b = items[0, slot]
            k = u16(b)
            check(
                k == int(piece["item"], 16)
                and len(lines) <= 7
                and len(b) == 232
                and u16(b, 6) == 200,
                "payload",
            )
            check((u32(b, 32) if slot == 15 else u16(b, 34)) == seed, "stored seed")
            if slot != 15:
                source = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
                check(bytes(b) == source[:232], "materialized prefix")
            check(
                bool(u32(b, 24) & 0x1000000) == (slot == 15) and not u32(b, 24) & 0x400,
                "eligibility flags",
            )
            req = gate(vm, b) if 4 <= slot <= 10 else None
            if req is not None:
                check(passes(vm, b, BASE), ("requirement in build", slot, req))
            details.append(
                dict(
                    slot=slot,
                    seed=seed,
                    item=piece["item"],
                    zh=piece["zh"],
                    en=piece["en"],
                    source_hash=digest(bytes(b)),
                    category=piece["slot"],
                    school=piece["school"],
                    flags=hex(u32(b, 24)),
                    requirements=req,
                    effects=[[hex(a), n] for a, n in lines],
                )
            )
        minimum = [
            max(r["requirements"][i] for r in details if r["requirements"]) for i in range(7)
        ]
        checks = 0
        for i, need in enumerate(minimum):
            for d in (0, -1) if need else (0,):
                test = minimum.copy()
                test[i] += d
                results = [passes(vm, items[0, s], test) for s in range(4, 11)]
                check(all(results) == (d == 0), ("joint bound", name, minimum, i, d, results))
                checks += len(results)
        probe = identify(items)
        path = WORK / ("eleven-" + name + ".bin")
        path.write_bytes(probe)
        print("prepared", name, minimum, checks, digest(probe), flush=True)
        trials = []
        for held, mode in product(
            (1, 0),
            (
                "full",
                "without_scroll_marker",
                "unrevealed",
                "without_reduction",
                "without_armor_marker",
                "without_plus",
                "equipment_mask_on",
            ),
        ):
            if armor and mode == "without_plus":
                continue
            cfg = dict(
                drop={"without_scroll_marker": 15, "without_armor_marker": 8}.get(mode),
                reduced=mode != "without_reduction",
                plus=8 if mode == "without_plus" else None,
                revealed=mode != "unrevealed",
            )
            items = assemble(data, **cfg)
            if mode == "equipment_mask_on":
                for s in ORDER[:-1]:
                    for i in range(7):
                        items[0, s][0x42 + 24 * i] |= 0x20
            buf = identify(items)
            if mode == "full":
                check(buf == probe, "same payload at build and eligibility")
            b = build_items(vm, items, held, True if armor else None)
            granted = int(
                armor is not None
                or mode not in ("without_plus", "without_reduction", "without_armor_marker")
            )
            boost = int(mode not in ("without_scroll_marker", "without_reduction"))
            check(
                b[2] == granted and abs(b[3] - 0.2 * boost) < 1e-6, ("simultaneous", name, mode, b)
            )
            prime(vm, rebuilt=True)
            base = after(vm)
            totals = [base[5]]
            for i, key in enumerate(KEYS, 1):
                _, n, m, rows = packet_event(vm, key, key, dispatch=bool(granted))
                check(n == i * granted and not m and len(rows) == granted, ("event", i, mode))
                r = after(vm)
                check(r[:2] == base[:2], "same mixed contact")
                totals.append(r[5])
            trials.append(
                dict(
                    held=held,
                    mode=mode,
                    payload=digest(buf),
                    input=base[0],
                    grant=granted,
                    core=boost,
                    main=b[0][0],
                    groups=b[1],
                    mixed=totals,
                )
            )
            print("wear", name, held, mode, base[0], totals[0], totals[1], totals[-1], flush=True)
        out.append(
            dict(
                name=name,
                minimum=minimum,
                component_tests=checks,
                payload=digest(probe),
                slots=details,
                trials=trials,
            )
        )
    write(
        "wear.json",
        dict(
            source=digest((RECORDS / "generation-candidates.json").read_bytes()),
            profiles=out,
            payload_order=ORDER,
            recipient=BASE,
            scope="Synthetic current-version records, combat-relevant fields, controlled full stats. The reveal flag and identity are supplied for positive cases. No inventory, reward source or actual gameplay chain.",
        ),
    )


if __name__ == "__main__":
    main()
