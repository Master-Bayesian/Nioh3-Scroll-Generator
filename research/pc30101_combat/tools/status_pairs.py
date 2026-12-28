"""Attribution checks for 65 installed attack and mitigation sources, including every ordered pair."""

import sys
from collections import Counter
from itertools import product

from lab import check, u16, u32, write
from machine import (
    NODE,
    Lab,
    fl,
    same,
)
from progress_bonus import choose
from status_insert import reset, tick
from status_race import POS
from status_source import apply_source, sources

DEF = 0x2D6
PROGRESS = {0x27D: (0xD60F, 60), 0x31C: (0x8606, 54)}
OWNER = NODE + 0x1E000


def scaled_amount(b, scaled, at):
    a = fl(u32(b, at))
    return fl(fl(a * fl(u32(b, at + 8))) / 100) if scaled else a


def spec(k, b, scaled=0):
    target = u16(b, 42)
    amount = fl(scaled_amount(b, scaled, 0) * fl(0.001))
    if k in PROGRESS:
        amount = fl(PROGRESS[k][1] * fl(0.001))
    value = fl(1 + amount) if target == POS else fl(1 - amount)
    cmp = fl(1 + amount)
    return dict(
        k=k,
        target=target,
        applied=value,
        reference=cmp,
        score=abs(fl((cmp if cmp != 1 else value) - 1)),
        duration=scaled_amount(b, scaled, 12),
    )


def send(vm, s, scaled=0):
    k = s["k"]
    if k in PROGRESS:
        choose(vm, PROGRESS[k][0], 800, 8000)
    rows = apply_source(vm, k, scaled)
    check(rows[-1][0] >= s["target"], "ordered insertion")
    p = [p for target, p in rows if target == s["target"]][-1]
    same(vm.fp(p + 0xA8), s["applied"], f"actual {k:x}/{scaled}")
    same(vm.fp(p + 0xAC), s["reference"], f"reference {k:x}/{scaled}")
    same(vm.fp(p + 0x20), s["duration"], f"duration {k:x}/{scaled}")
    check(
        vm.fp(p + 0x28) == 0
        and u16(vm.peek(p + 0xA0, 2)) == 0xFFFF
        and u16(vm.peek(p + 0x74, 2)) == k,
        ("incoming identity", hex(k)),
    )
    return rows


def compare(vm, items, out):
    alive = [s for s in items if s["duration"] > 0]
    best = {}
    for s in alive:
        t = s["target"]
        if t not in best or s["score"] > best[t]["score"]:
            best[t] = s
    same(out["coefficient"], best.get(POS, {"applied": 1})["applied"], "attack")
    for v in out["received"]:
        same(v, best.get(DEF, {"applied": 1})["applied"], "mitigation")
    check(out["count"] == len(alive) == len(out["entries"]), ("eligible", items, out))
    for s, o in zip(alive, out["entries"]):
        check(
            o
            == dict(
                key=hex(s["target"]),
                value=s["applied"],
                source=hex(s["k"]),
                suppressed=best[s["target"]] is not s,
                time=s["duration"],
            ),
            ("state", s, o),
        )
    return [best.get(t, {}).get("k") for t in (POS, DEF)]


def run(full):
    vm = Lab()
    sources(vm)
    data = {k: b for k, b in vm.sources.items() if u16(b, 42) in (POS, DEF)}
    check(len(data) == 65, "target domain")
    cases = []
    stats = Counter()
    for k, b in data.items():
        for scaled in (0, 1):
            s = spec(k, b, scaled)
            reset(vm)
            send(vm, s, scaled)
            out = tick(vm, 0.0)
            compare(vm, [s], out)
            cases.append(
                [
                    hex(k),
                    hex(s["target"]),
                    scaled,
                    u32(b),
                    u32(b, 12),
                    u32(b, 24),
                    s["applied"],
                    s["reference"],
                    s["duration"],
                    out["count"],
                ]
            )
            stats["single"] += 1
            stats["pruned_at_first_update"] += not out["entries"]
    print(stats, flush=True)
    pool = (
        list(data)
        if full
        else [0x30, 0x31, 0x360, 0x35D, 0x27D, 0x31C, 0x57, 0x98, 0x1BF, 0x17C, 0x134]
    )
    result = []
    for a, b in product(pool, repeat=2):
        reset(vm)
        first, second = [spec(i, data[i]) for i in (a, b)]
        send(vm, first)
        rows = send(vm, second)
        dead = first["target"] == second["target"] and first["score"] == second["score"]
        seq = sorted([second] if dead else [first, second], key=lambda s: s["target"])
        check(
            [s["k"] for s in seq] == [u16(vm.peek(p + 0x74, 2)) for _, p in rows],
            ("replacement", a, b, seq, rows),
        )
        out = tick(vm, 0.0)
        leaders = compare(vm, seq, out)
        result.append(
            [hex(a), hex(b), len(rows), out["count"], *[hex(k) if k else None for k in leaders]]
        )
        kind = "cross" if first["target"] != second["target"] else hex(first["target"])
        stats[kind + "_pairs"] += 1
        stats[kind + "_replaced"] += dead
        stats[kind + "_both_counted"] += out["count"] == 2
        stats[kind + "_one_counted"] += out["count"] == 1
        stats[kind + "_zero_counted"] += out["count"] == 0
        if len(result) % 1000 == 0:
            print("verified", len(result), flush=True)
    print(stats, flush=True)
    if full:
        check(len(result) == 4225 and stats["single"] == 130, "ordered coverage")
        write(
            "status-pairs.json",
            dict(
                scope="PC 3.01.01. Single rows in both source modes. Ordered pairs in unscaled mode with zero owner contribution and maximum progression rows. Entry through insertion before notification, then full owner update at zero delta.",
                counts=dict(stats),
                columns=dict(
                    singles=[
                        "source",
                        "status",
                        "scaled",
                        "base",
                        "duration_input",
                        "mode",
                        "actual",
                        "comparison",
                        "time",
                        "counted",
                    ],
                    pairs=[
                        "first",
                        "second",
                        "before_update",
                        "after_update_positive_count",
                        "outgoing_winner",
                        "incoming_winner",
                    ],
                ),
                singles=cases,
                pairs=result,
            ),
        )
        receipt = vm.receipt()
        receipt["released"] = dict(Counter(hex(v) for v in vm.retired.values()))
        write("status-pairs-native.json", receipt)


if __name__ == "__main__":
    run("full" in sys.argv[1:])
