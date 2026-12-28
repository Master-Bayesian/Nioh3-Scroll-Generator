"""Cross an action's real hit records with direct NG4 loadouts, two histories and timers."""

from itertools import product

from arts_state import LONG
from lab import check, u16, write
from machine import STATE, Lab, f, q
from polish import (
    FLASH,
    IAI,
    arm,
    begin,
    build_case,
    configure,
    step,
    tick,
)
from status_insert import tick as advance
from versatility import current


def play(vm, sequence, secret, passive, meter=100.0, tick_every=True):
    begin(vm, passive, secret, meter)
    events = []
    for j in sequence:
        if isinstance(j, int):
            j = (j, 0)
        a = step(vm, *j)
        if a["active"] and tick_every:
            a["clock"] = tick(vm, 1.0)
        if tick_every and a["packet"]["after"][0]:
            advance(vm, 1.0)
            a["at_next"] = current(vm)
        events.append(a)
    return events


def contacts(vm):
    from status_factory import permit

    for a in (
        0x92DA64,
        0x4B5320,
        0xC8D988,
        0xC8CD90,
        0x2287714,
        0xAAB7E8,
        0x1C56F5C,
        0x92E794,
        0x92E4C8,
        0x69A064,
        0x25E7AB8,
        0x25E7E90,
        0x25E79EC,
        0x92785C,
        0x18B704,
        0x121ABF0,
        0x167B50,
        0xA4D728,
        0xC93D50,
        0x185360,
        0x18B848,
        0x18B880,
        0x4E9BF8,
        0x262620,
        0x18B82C,
    ):
        permit(vm, a)
    from machine import NODE

    vm.put(NODE + 0xB000 + 0x1054, f(1.0))
    from packet_filters import TARGET
    from polish import POOL
    from resources import OPTION
    from status_factory import pointer

    check(pointer(vm, TARGET + 0x3C0) == 0, "recipient timed state")
    vm.run(0x6172AC, rcx=OPTION, rdx=0xE8D5)
    check(vm.xmm(0) == 10000.0, "recipient threshold")
    vm.put(TARGET + 0x3C0, q(POOL + 0x1E000))
    vm.put(POOL + 0x1E120, f(vm.xmm(0)))


def links(vm):
    from names import skills

    names = skills(vm.ar, vm.rules)
    pairs = []
    tests = 0
    for k, r in vm.rules.items():
        targets = [u16(r, off) for off in (0x70, 0x74, 0x78)]
        controls = {0, k, IAI, FLASH, 0x454C, 0x60C7, 0xFFFF, *targets}
        for b in sorted(controls):
            check(
                vm.run(0x3F3190, rcx=k, rdx=b) & 255 == int(k != 0 and b != 0 and b in targets),
                ("edge", k, b),
            )
            tests += 1
        for off, b in zip((0x70, 0x74, 0x78), targets):
            if k and b and r[0xB9] == 0 and b in vm.rules:
                pairs.append(
                    [
                        hex(k),
                        hex(b),
                        off,
                        names["zh"].get(k),
                        names["zh"].get(b),
                        names["en"].get(k),
                        names["en"].get(b),
                    ]
                )
    return dict(tests=tests, rows=pairs)


def main():
    vm = Lab()
    configure(vm)
    arm(vm)
    contacts(vm)
    data = links(vm)
    print("edges", data["tests"], len(data["rows"]), flush=True)
    fresh = []
    rows = []
    paths = {}
    names = {
        "forward": (344, 473, 295),
        "reverse": (473, 344, 295),
        "negate": (295, 300, 295),
        "repeat": (295, 295, 356, 295),
        "flash": (295, 356, 295),
        "revisit": (295, 356, 295, 356, 295),
    }
    iai = [(i, j) for i in range(291, 298) for j in range(len(vm.sk[i][1]))]
    check(len(iai) == 7, "all Iai rows")
    total = 0
    for full, core, passive in product((True, False), (True, False), (True, False)):
        drop = (() if full else (7, 8)) + (() if core else (15,))
        b = build_case(vm, drop=drop, passive=passive)
        groups = {int(k, 16): v for k, v, _ in b[1]}
        check(
            (groups.get(0x62C5) == 200) == full and bool(b[2]) == passive and bool(b[3]) == core,
            ("profile", b),
        )
        check(vm.val(STATE + 0x1BC) == 614, "fifth input")
        for secret in (1, 0):
            frame = play(vm, LONG, secret, passive)
            total += len(frame)
            for n, a in enumerate(frame):
                p = a["packet"]
                weight = n + int(secret and n >= 2)
                expected = 0.3535 + min(weight * 0.1, 1.0 if secret else 0.5)
                prev = min(9, n) * int(passive)
                post = min(9, n + 1) * int(passive)
                check(
                    len(a["keys"]) == n
                    and sum(x[2] for x in a["keys"]) == weight
                    and a["active"]
                    and abs(p["art"] - expected) < 5e-7,
                    ("growth", n, a["keys"], expected, p["art"]),
                )
                check(
                    p["keys"] == [a["skill"], "0x0", a["skill"]] and p["kind"] == "0x1909",
                    ("packet tag", n, p["keys"]),
                )
                check(
                    p["before"][0] == prev and p["after"][0] == post and p["queried"] == bool(prev),
                    ("stacks", n, prev, post, p["queried"], p["after"]),
                )
                if n in (0, len(frame) - 1):
                    check(
                        p["input"] == 2705
                        and all(
                            abs(p["pools"][i] - (1.23 + 0.2 * int(full) + expected)) < 8e-7
                            for i in (2, 4)
                        ),
                        ("Iai", n, p),
                    )
            rows.append(
                dict(
                    markers=5 if full else 3,
                    core=core,
                    passive=passive,
                    secret=secret,
                    projection=vm.projection,
                    sequence=frame,
                )
            )
            if full and core and passive:
                for tag, seq in names.items():
                    events = play(vm, seq, secret, passive)
                    total += len(events)
                    paths.setdefault(tag, []).append(events)
                check([len(a["keys"]) for a in paths["forward"][-1]] == [0, 0, 1], "linked moves")
                check([len(a["keys"]) for a in paths["reverse"][-1]] == [0, 1, 2], "directionality")
                check(
                    [a["packet"]["after"][0] for a in paths["forward"][-1]] == [1, 2, 3],
                    "separate history",
                )
        if core and passive:
            for meter, j in product((0.0, 100.0), iai):
                begin(vm, passive, 1, meter)
                index, ref = j
                b = step(vm, index, ref, dispatch=False)
                total += 1
                check(b["active"] == (meter == 100 and b["hit"] in (167, 169, 171)), "activation")
                fresh.append(dict(markers=5 if full else 3, initial_meter=meter, **b))
            for meter in (0.0, 100.0):
                match = [
                    r
                    for r in fresh
                    if r["markers"] == (5 if full else 3) and r["initial_meter"] == meter
                ]
                print(
                    "fresh",
                    full,
                    meter,
                    [(x["hit"], x["packet"]["value"][2]) for x in match],
                    flush=True,
                )
        print(
            "sequence",
            full,
            core,
            passive,
            [x["sequence"][-1]["packet"]["value"][2] for x in rows[-2:]],
            flush=True,
        )
    depth = []
    for d in range(6):
        drop = tuple(range(4 + d, 9))
        b = build_case(vm, drop=drop)
        grants = {int(k, 16): v for k, v, _ in b[1]}
        check((grants.get(0x62C5) == 200) == (d >= 4), ("depth", d, grants))
        normal = play(vm, [295], 1, True, meter=0.0)[0]
        art = play(vm, [295], 1, True)[0]
        depth.append(dict(markers=d, groups=b[1], ordinary=normal["packet"], arts=art["packet"]))
        total += 2
    print(
        "depth",
        [(t["markers"], t["ordinary"]["value"][2], t["arts"]["value"][2]) for t in depth],
        flush=True,
    )
    write(
        "arts-contacts.json",
        dict(
            scope="Real current input records and controlled callback order. No target overlap test or guaranteed live route. One timer unit per event in history comparisons.",
            resource="0x600000184",
            order=LONG,
            followups=data,
            comparisons=rows,
            fresh=fresh,
            routes=paths,
            depth=depth,
            total=total,
        ),
    )
    print("Arts hits", total, flush=True)


if __name__ == "__main__":
    main()
