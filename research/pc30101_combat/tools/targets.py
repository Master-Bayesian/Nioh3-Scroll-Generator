"""Validate actor descriptors against both packet branches and both indexed bank selectors."""

from collections import Counter, defaultdict
from math import radians

from explore import texts
from lab import Archive, check, p32, u32, write
from machine import ACTOR, BANK, MANAGER, PACKET, Lab, f, q
from motion_source import i16
from packet_filters import TARGET, configure, empty_queries, inside
from status_factory import permit

WIDTH = 0x39C
TABLE = 0x39800000


def rows(ar):
    b = ar[1155]
    n = u32(b, 4)
    end = 8 + n * WIDTH
    raw = [b[j : j + WIDTH] for j in range(8, end, WIDTH)]
    tail = b[end:]
    check(n == 1163 and tail == bytes.fromhex("1b5a00") * n, "descriptor trailer")
    check(all(u32(r) == j * 3 for j, r in enumerate(raw)), "trailer offset pattern")
    check(len({u32(r, 0x64) for r in raw}) == n, "prototype IDs")
    return raw


def bind(vm):
    configure(vm)
    empty_queries(vm)
    data = rows(vm.ar)
    for block in (0x21D3FC, 0x21D488, 0xE9D3BC):
        permit(vm, block)
    vm.allow(0x3C30A4, 0x3C30C0)
    for select in (0, 1):
        base = TABLE + select * 0x200000
        vm.resource(base, 0x38 + 8 * select, vm.ar[1155], WIDTH, 0x64, 4, 3079)
        vm.put(MANAGER + 0xBD2, bytes([select]))
        for j, r in enumerate(data):
            key = u32(r, 0x64)
            vm.put(TARGET, p32(key << 4))
            vm.run(0x3C30A4, 0x3C30C0, rsi=TARGET)
            ptr = base + 0x1008 + j * WIDTH
            check(
                vm.peek(TARGET + 0xE8, 8) == q(ptr) and vm.peek(ptr, WIDTH) == r,
                ("descriptor", select, j),
            )
        vm.put(TARGET, p32(0))
        vm.run(0x3C30A4, 0x3C30C0, rsi=TARGET)
        check(not vm.val(TARGET + 0xE8), "negative descriptor control")
    print("descriptor pointers", 2 * len(data), flush=True)
    return data


def main():
    from math import atan2, cos, sin

    from machine import STACK, fl

    vm = Lab()
    data = bind(vm)
    a = Archive(17)
    zh, en = (dict(texts(a[i])) for i in (441, 144))
    vm.put(MANAGER + 0xBD2, b"\0")
    vm.allow(0x189E70, 0x189E84)
    permit(vm, 0x2311274)
    permit(vm, 0x23111E0)
    vm.allow(0x6A2ADB, 0x6A2AE6)
    vm.allow(0x6A2D3B, 0x6A2D8F)
    vm.put(TARGET + 0x2D90, q(TARGET + 0x25A8))
    vm.put(BANK + 0xAFC, p32(8))
    cases = 0
    domain = Counter()
    out = []
    summary = Counter()
    angles = (-177, -120, -70, 0, 65, 110, 179)
    same_label = defaultdict(set)
    for j, r in enumerate(data):
        key = u32(r, 0x64)
        vm.put(TARGET, p32(key << 4))
        vm.run(0x3C30A4, 0x3C30C0, rsi=TARGET)
        title = u32(r, 0xA0)
        width, bias, x, y, z = (i16(r, o) for o in range(0x324, 0x32E, 2))
        deny = bool(u32(r, 0x68) & (1 << 25))
        name = zh.get(title)
        if name:
            same_label[name].add((width, bias, deny, x, y, z))
        summary["zh"] += bool(name)
        summary["en"] += bool(en.get(title))
        summary["blocked"] += deny
        summary["off_axis"] += bool(bias)
        summary["shifted"] += bool(x or y or z)
        domain[width, deny] += 1
        hits = []
        for angle in angles:
            ax, az = (fl(100 * func(radians(angle))) for func in (sin, cos))
            vm.put(ACTOR + 0x110, f(ax) + f(0) + f(az) + f(0))
            vm.run(0x9312A8, 0x9316B0, rcx=PACKET, stack=STACK - 8, stop_sp_delta=-0x88)
            expected = fl(atan2(fl(ax - x), fl(az - z)))
            check(
                abs(vm.xmm(6) - expected) < 1e-6, ("bearing", key, angle, x, z, expected, vm.xmm(6))
            )
            hit = vm.peek(PACKET + 0x282, 1)[0]
            check(
                hit == int(not deny and inside(expected, 0, width, bias, 0)),
                ("cone", key, angle, width, bias, deny, hit),
            )
            vm.run(0x6A2ADB, 0x6A2AE6, rsi=TARGET + 0x3A0)
            state = vm.reg_get("rsi")
            check(state == TARGET + 0x25A8, "receiving state")
            vm.run(
                0x6A2D3B,
                0x6A2D8F,
                rsi=state,
                r14=PACKET,
                xmm10=0.001,
                xmm8=1.0,
                frame={0x48: f(1) * 4},
            )
            check(
                vm.fp(STACK + 0x48) == vm.fp(STACK + 0x50) == 1 + 0.5 * hit, ("incoming", key, hit)
            )
            hits.append(hit)
            cases += 1
        out.append(
            [key, hex(title), name, en.get(title), u32(r, 0x80), width, bias, x, y, z, deny, hits]
        )
    summary["labels"] = len(same_label)
    summary["multi_geometry"] = sum(len(s) > 1 for s in same_label.values())
    print("vectors", cases, summary, domain, flush=True)
    write(
        "actor-geometry.json",
        dict(
            scope="Descriptor records, not a list of playable encounters. Both synthetic manager slots contain the same installed data. The 8th receiving grade is supplied by the fixture.",
            pointers=2 * len(data),
            misses=2,
            probes=cases,
            summary=summary,
            angles=angles,
            widths=[[w, bool(b), n] for (w, b), n in sorted(domain.items())],
            columns=[
                "prototype",
                "name_key",
                "zh",
                "en",
                "mode",
                "width",
                "bias",
                "x",
                "y",
                "z",
                "deny",
                "flag_by_angle",
            ],
            rows=out,
        ),
    )
    write("actor-geometry-native.json", vm.receipt())


if __name__ == "__main__":
    main()
