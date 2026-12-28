"""Seven progression groups, region-dependent step limits, and the group-value reader."""

import json
from itertools import accumulate

from explore import texts
from lab import RECORDS, Archive, check, p32, u16, u32, write
from machine import PLAYER, Lab, q
from status_factory import permit

BONUSES = 0x39000000
REGIONS = 0x39200000
CONTROL = 0x39400000
BINS = CONTROL + 0x3000
SENT = CONTROL + 0x3100
VAL = CONTROL + 0x3200
MAP = PLAYER + 0x5DA0


def bind(vm):
    if not hasattr(vm, "permitted"):
        vm.permitted = set()
    vm.gifts = {u16(r, 12): r for r in vm.ar.rows(70, 112, 7)}
    vm.zones = vm.ar.rows(1088, 48, 9)
    check(
        len(vm.gifts) == 7 and len({u32(x, 8) for x in vm.gifts.values()}) == 7, "progression rows"
    )
    check(
        [u32(x, 4) for x in vm.zones] == list(range(0, 9000, 1000))
        and [x[44] for x in vm.zones] == list(range(1, 10)),
        "region identities",
    )
    vm.resource(BONUSES, 0x7C0, vm.ar[70], 112, 8, 4, 29)
    vm.resource(REGIONS, 0x428, vm.ar[1088], 48, 44, 1, 31)
    vm.buffer(CONTROL, 0x5000)
    vm.constant(0x4EB9D50, q(CONTROL), "synthetic progression tracks")
    vm.put(CONTROL, b"\1")
    vm.put(CONTROL + 8, q(CONTROL + 0x1000))
    vm.put(MAP + 8, q(SENT))
    vm.put(MAP + 0x18, q(BINS))
    vm.put(MAP + 0x30, q(0))
    vm.put(BINS, q(VAL) * 2)
    vm.put(VAL, q(SENT) * 2)
    for x in (
        0x3F1378,
        0x1B7AB8A,
        0x1E4962C,
        0x1E49924,
        0x24017C8,
        0x1C87768,
        0xA2C290,
        0xA2C394,
        0x1E49650,
        0x1E4986C,
        0x1E499E0,
        0x1DCBF78,
        0x1DD0D24,
        0x1E3403C,
        0xAD7304,
        0xAD7370,
        0x2048A8,
        0x2043B8,
        0x262B30,
        0x3B1454,
        0xDD8CB0,
    ):
        permit(vm, x)
    for a, b in ((0x1DCFAC8, 0x1DCFB3C), (0xA79384, 0xA793D0), (0x1C51426, 0x1C51462)):
        vm.allow(a, b)
    for i, b in enumerate(vm.gifts.values()):
        k = u32(b, 8)
        p = vm.run(0x1E4986C, rcx=BONUSES, rdx=k)
        check(vm.peek(p, 112) == b, "progress table key")
        for j in range(10):
            check(vm.run(0x1E49924, rcx=k, rdx=j) == u32(b, 32 + j * 8), "progress tier")
            check(vm.run(0x1DCFAC8, rcx=p, rdx=j) == u32(b, 36 + j * 8), "progress cost")
    choose(vm, 0xD60F, 0, 0)


def choose(vm, group, stock, progress, lane=0, difficulty=1):
    b = vm.gifts[group]
    vm.put(VAL + 0x10, p32(u32(b, 8)) + p32(0) + p32(stock))
    vm.put(CONTROL, bytes([difficulty]))
    for j in range(3):
        vm.put(CONTROL + 0x1204 + difficulty * 4 + 32 * j, p32(progress if j == lane else 0))


def main():
    vm = Lab()
    bind(vm)
    groups = {int(x[0], 16): x for x in json.loads((RECORDS / "groups.json").read_bytes())["rows"]}
    langs = Archive(17)
    zh, en = (dict(texts(langs[i])) for i in (866, 882))
    ui = []
    for a, key, label, translation in (
        (0x21A1CD2, 0x3EC2B72, "木灵功德", "Kodama Merit"),
        (0x21A1F15, 0x3E0AD5B, "强化所需的木灵功德", "Kodama Merit required to enhance"),
    ):
        check(
            vm.image.at(a, 4) == p32(key) and (zh[key], en[key]) == (label, translation),
            "merit label",
        )
        ui.append(dict(operand=hex(a), text_key=hex(key), zh=label, en=translation))
    for a, callee in ((0x21A1EA6, 0x1E4986C), (0x21A1EBD, 0x1E4962C), (0x21A1EE7, 0x1E49924)):
        check(
            vm.image.at(a, 5) == b"\xe8" + p32((callee - a - 5) & 0xFFFFFFFF), "merit screen call"
        )
    zones = []
    for r in vm.zones:
        title = u32(r, 40)
        zones.append(
            dict(region=r[44], name=zh[title], en=en[title], boundary=u32(r, 4), cap=u32(r, 28))
        )
    cases = 0
    for progress in sorted(
        {max(0, k + d) for k in range(0, 9000, 1000) for d in (-1, 0, 1)} | {9999}
    ):
        index = min(8, progress // 1000)
        for lane in range(3):
            for stage in range(1, 6):
                choose(vm, 0xD60F, 0, progress, lane, stage)
                actual = vm.run(0x1E3403C) & 255
                cap = vm.run(0x1DD0D24)
                check(
                    (actual, cap) == (index + 1, zones[index]["cap"]),
                    ("progression", progress, lane, stage, actual, cap),
                )
                cases += 1
    rows = []
    probes = 0
    for group, b in vm.gifts.items():
        k = u32(b, 8)
        values = [u32(b, 32 + i * 8) for i in range(10)]
        costs = [u32(b, 36 + i * 8) for i in range(10)]
        totals = list(accumulate(costs))
        check(totals[0] == 0 and totals == sorted(set(totals)), "increasing costs")
        row = groups[group]
        rows.append(
            dict(
                key=hex(k),
                group=hex(group),
                zh=row[2],
                en=row[1],
                costs=costs,
                cumulative=totals,
                values=values,
            )
        )
        for zone in zones:
            cap = zone["cap"]
            for n in sorted({max(0, t + d) for t in totals for d in (-1, 0, 1)} | {65535}):
                choose(vm, group, n, zone["boundary"])
                level = max(i for i in range(cap + 1) if totals[i] <= n)
                check(vm.run(0x24017C8, rcx=0x22100000, rdx=k) == n, ("input", hex(k), n))
                check(vm.run(0x1E4962C, rcx=k) == level, ("step", hex(k), n, cap, level))
                check(
                    vm.run(0x3F1378, rcx=group) == values[level], ("value", hex(k), n, cap, level)
                )
                probes += 1
        print(hex(group), hex(k), row[2], totals, values)
    print(cases, probes, [z["cap"] for z in zones])
    write(
        "progress-bonuses.json",
        dict(ui=ui, tracks=cases, value_checks=probes, regions=zones, groups=rows),
    )
    write("progress-native.json", vm.receipt())


if __name__ == "__main__":
    main()
