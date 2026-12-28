"""Carry four item identifiers across the source insertion, active status and projectile fields."""

from familiar_status import ITEMS, LINK, SHOTS, T, setup
from lab import check, p16, p32, u16, write
from machine import ACTOR, STACK, STATE, Lab, q
from status_domain import MEM
from status_factory import permit, pointer
from status_insert import reset
from status_source import walk

ITEM = 0x42509000


def begin(vm):
    setup(vm)
    for fn in (0xA80E84, 0x228997C, 0x3C6900, 0x1B3F956):
        permit(vm, fn)
    vm.spells = vm.ar.rows(282, 416)
    vm.put(LINK + 8, q(0))


def cast(vm, idx, copy=True):
    vm.put(ACTOR + 0x3B0, q(0))
    reset(vm)
    vm.put(MEM + 8, p32(0x1E))
    item = vm.spells[idx]
    source = u16(item, 0x17E)
    key = u16(item, 0x152)
    vm.put(ITEM, item)
    check(item[0x182] == 7, "talisman")
    vm.run(
        0xA80FA4,
        0x2523BB,
        stack=STACK,
        rbp=STACK + 0x69,
        rsi=ITEM,
        rdi=ACTOR,
        r12=7 if copy else 8,
        r13=0,
        r15=key,
        stop_sp_delta=-0x1C0,
        limit=165000,
    )
    want = key if copy else 0
    check(
        vm.peek(STACK + 0x70, 40)
        == b"\x01\x01" + bytes(6) + q(15) + bytes(20) + p16(want) + p16(65535),
        "context",
    )
    [(kind, obj)] = walk(vm)
    check(kind == 0x369 and pointer(vm, obj) == T, "status object")
    check(vm.val(obj + 0x110) == {1920: 0, 1984: 1, 1985: 2, 1986: 22}[idx], "element selector")
    check(u16(vm.peek(obj + 24, 2)) == want and u16(vm.peek(obj + 0x74, 2)) == source, "identity")
    vm.put(ACTOR + 0x3B0, q(LINK))
    vm.put(SHOTS, bytes(0x900))
    vm.put(SHOTS + 0x5A8, p32(0xFFFFFFFF))
    vm.run(0x3C6C05, 0x3C6C30, rdi=SHOTS, rbx=0x3F800000)
    check(vm.val(SHOTS + 0x5A8) == 0, "initial key pair")
    vm.run(0x231621F, 0x2316253, rsi=obj, r14=SHOTS)
    check(vm.val(SHOTS + 0x5A8) == want, "link")
    chosen = vm.run(0x228997C, rcx=SHOTS)
    vm.put(SHOTS + 0x5AA, p16(0x3FEA))
    alt = vm.run(0x228997C, rcx=SHOTS)
    check(chosen == want and alt == (want or 0x3FEA), "precedence")
    return [
        idx,
        hex(key),
        copy,
        hex(source),
        vm.val(obj + 0x110),
        vm.fp(obj + 0x20),
        hex(chosen),
        hex(alt),
    ]


def main():
    vm = Lab()
    begin(vm)
    rows = [cast(vm, i, g) for c, i, s, e, p in ITEMS for g in (True, False)]
    from itertools import product

    from lab import f32
    from machine import BANK, f, fl, same

    timers = []
    check(all(v[5] == 1800 for v in rows), "neutral")
    vm.put(ACTOR + 0xAB94, p32(0))
    vm.put(STATE + 0x1C4, p32(558))
    slopes = vm.ar.rows(90, 44)
    profiles = [
        (0.0, 0.0, 0.0, 0.0, 0),
        (0.125, 0.0, 0.0, 0.0, 0),
        (0.20, 0.05, 0.25, 0.04, 0),
        (0.0, 0.0, -0.2, -0.2, 0),
        (0.0, 0.0, 0.0, 0.0, 1),
    ]
    for (_, i, s, _, p), x, m, (a, b, c, d, gate) in product(
        ITEMS, (0.85, 1.0, 1.25), (0.0, 0.75, 1.0), profiles
    ):
        vm.put(STATE + 0x1AC, f(x))
        vm.put(MEM + 0x1C, f(m))
        for pos, value in ((0x744, a), (0x7C0, b), (0xB00, c), (0x474, d)):
            vm.put(BANK + pos, f(value))
        vm.put(BANK + 0x8EE, bytes([gate]))
        base = fl(1800 + fl(fl(fl(fl(fl(x) * 100) - 100) * f32(slopes[s], 36)) * m))
        rate = fl(fl(1 + fl(a)) - fl(b))
        if gate:
            rate = fl(rate + fl(558 * fl(0.01)))
        rate = fl(fl(rate + max(0, fl(c))) + max(0, fl(d)))
        out = cast(vm, i)[5]
        same(out, fl(base * rate), ("life", x, m, a, b, c, d, gate, base, rate, out))
        timers.append([i, x, m, a, b, c, d, gate, base, rate, out])
    print("timers", len(timers), timers[40], flush=True)
    write(
        "familiar-cast.json",
        dict(
            timer_columns="item stat_1ac owner_1c bank_744 bank_7c0 bank_b00 bank_474 bank_8ee base rate result".split(),
            timers=timers,
            scope="Item source branch and post-allocation link with absent controller. The wrong category comparator and secondary key are deliberate controls.",
            columns="item key category_matches source selector duration resolved with_fallback".split(),
            rows=rows,
        ),
    )
    write("familiar-cast-native.json", vm.receipt())


if __name__ == "__main__":
    main()
