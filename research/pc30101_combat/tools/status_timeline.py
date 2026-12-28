"""Status renewal and suppression against ordered owners and the downstream outgoing pools."""

from collections import Counter
from itertools import product

from clans import gain
from lab import check, p32, u32, write
from machine import ACTOR, BANK, PACKET, STACK, STATE, Lab, f, fl, same
from status_atlas import count
from status_domain import MEM
from status_factory import permit
from status_insert import insert, reset, tick
from status_pairs import OWNER, send, spec
from status_race import POS, apply, prepare
from status_source import apply_source, sources


def bind(vm):
    sources(vm)
    permit(vm, 0xA17248)
    for a, b in ((0x69FF6E, 0x6A003A), (0x69D05F, 0x69D0C3), (0x6A1819, 0x6A1865)):
        vm.allow(a, b)
    vm.put(ACTOR + 0x2E5C, f(1))


def materialize(vm, entry, physical=1.0, elemental=1.0, gate=True, skip=False):
    """Each slice names the realistic stack offset. Skipped contributions are neutral."""
    vm.put(PACKET + 0x289, bytes([gate]))
    vm.put(BANK + 0x2FC, p32(entry & 0xFFFFFFFF))
    one = f(1.0) + f(1.0)
    fp = STACK + 0x100
    vm.run(
        0x69CBD8,
        0x69CC4F,
        rbp=fp,
        rsi=ACTOR,
        r14=PACKET,
        rbx=0,
        r15=int(skip),
        xmm8=1.0,
        frame={0xC0: one, 0xD0: one},
    )
    groups = vm.peek(fp - 0x40, 32)
    first = vm.fp(fp - 0x40)
    lower = vm.fp(fp - 0x3C)
    same(first, max(1.0, vm.fp(MEM + 0x80)) if not skip else 1.0, "outgoing positive")
    same(lower, min(1.0, vm.fp(MEM + 0x80)) if not skip else 1.0, "outgoing reduction")
    check(groups[:8] == groups[16:24], "same status input")
    vm.run(
        0x69D05F,
        0x69D0C3,
        rbp=fp,
        rdi=ACTOR,
        xmm9=1.0,
        xmm10=1.0,
        xmm12=1.0,
        xmm13=1.0,
        frame={0xC0: groups, 0x100: one, 0x228: one},
    )
    earlier = vm.fp(fp - 0x24)
    same(earlier, vm.fp(STACK + 0x60), "status fold")
    same(earlier, fl(first * lower), "status product")
    vm.run(
        0x69FF6E,
        0x6A003A if gate else 0x6A0D54,
        rsi=STATE,
        r14=PACKET,
        r12=0,
        r15=ACTOR,
        xmm8=1.0,
        xmm15=0.0,
        frame={0x70: one},
        limit=95000,
    )
    bonus = vm.fp(STACK + 0x70)
    called = 0x230CDFC in vm.history
    looked = 0x230D83C in vm.history
    n = count(vm)
    check(called == (entry >= 0 and gate) and looked == (called and n > 0), "positive gate")
    wanted = gain(vm, entry, n) if looked else 0
    same(bonus, fl(1 + wanted), "Kuroda")
    vm.run(
        0x6A0D17,
        0x6A0D54,
        xmm0=float(physical),
        xmm1=1.0,
        xmm8=1.0,
        frame={0x70: f(bonus) + f(1.0), 0x38: f(elemental) + f(1.0)},
    )
    merged = vm.peek(STACK + 0x30, 16)
    vm.run(
        0x6A1819,
        0x6A1865,
        rbp=fp,
        frame={0x30: merged, 0x60: f(earlier), 0xDC: f(earlier), 0x80: one},
    )
    result = [vm.xmm(10), vm.xmm(13)]
    for x, b in zip(result, (physical, elemental)):
        same(x, fl(earlier * fl(fl(b) + fl(bonus - 1))), "two separated pools")
    return dict(
        count=n,
        grade=entry,
        packet_289=gate,
        earlier=earlier,
        clan_points=round(100 * wanted, 5),
        prior_equipment=[physical, elemental],
        physical=result[0],
        elemental=result[1],
    )


def at(vm, sources):
    reset(vm)
    for k in sources:
        send(vm, spec(k, vm.sources[k]))
    return tick(vm, 0.0)


def lifecycle(vm):
    steps = []
    for first, second in ((0x6F, 0x30), (0x30, 0x6F)):
        start = at(vm, [first, second])
        hist = [start]
        for dt in [599, 1, 0, 599, 1, 0]:
            hist.append(tick(vm, dt))
        for s, n, applied in zip(
            hist, (2, 2, 2, 1, 1, 1, 0), (1.15, 1.15, 1.15, 1.1, 1.1, 1.1, 1.0)
        ):
            check(s["count"] == n, ("expiry", n, s))
            same(s["coefficient"], fl(applied), "fallback")
        steps.append(dict(input_keys=list(map(hex, (first, second))), steps=hist))
    start = at(vm, [0x6F])
    tick(vm, 100)
    send(vm, spec(0x31, vm.sources[0x31]))
    shorter = tick(vm, 0)
    s = shorter["entries"]
    check(len(s) == 1 and s[0]["source"] == "0x31" and s[0]["time"] == 300, "renew to shorter")
    at(vm, [0x6F, 0x30])
    tick(vm, 300.0)
    p = vm.run(0x230D6C4, rcx=MEM, rdx=0x6F)
    check(vm.fp(p + 0x20) == 900 and vm.peek(p + 0x15, 1)[0] & 8, "suppressed reference")
    refresh = []
    for source, delta, remaining, max_time in (
        (0x31, 500, 900, 1200),
        (0x6F, 50, 950, 1200),
        (0x6F, 301, 1251, 1251),
        (0x6F, -2000, 0, 1251),
        (0x6F, 9000, 0, 1251),
    ):
        vm.run(0x2324344, rcx=ACTOR, rdx=source, xmm2=float(delta))
        same(vm.fp(p + 0x20), remaining, "extension")
        same(vm.fp(p + 0x24), max_time, "extension maximum")
        refresh.append([hex(source), delta, remaining, max_time])
    check(tick(vm, 0.0)["count"] == 1, "already expired")
    return dict(
        dt=[0, 599, 1, 0, 599, 1, 0], expiry=steps, renew_shorter=shorter, source_extension=refresh
    )


def identities(vm):
    checks = Counter()
    for key, tag, tag2, cmp1, cmp2, x, y in product(
        (POS, 0x17D), (-1, 8), (-1, 8, 9), (0.0, 0.25), (0.0, 0.25), (0.0, 0.5), (0.0, 0.5)
    ):
        reset(vm)
        a = prepare(vm, POS, 0.10, cmp1, source=0x6F, tag=tag, extra=x)
        b = prepare(vm, key, 0.15, cmp2, source=0x30, tag=tag2, extra=y)
        choose_a = abs(fl(fl(1 + (cmp1 or 0.1)) - 1))
        choose_b = abs(fl(fl(1 + (cmp2 or 0.15)) - 1))
        replace = key == POS and (tag == tag2 if tag >= 0 else (choose_a == choose_b and x == y))
        insert(vm, a)
        items = insert(vm, b)
        check((len(items) == 1) == replace, "override identity")
        state = tick(vm, 0.0)
        check(state["count"] == len(items), "count after arbitration")
        best = (
            fl(fl(1.1) * fl(1.15))
            if key != POS
            else fl(1.15 if replace or choose_b > choose_a else 1.1)
        )
        same(state["coefficient"], best, "comparison and applied values")
        checks["cases"] += 1
        checks["replaced"] += replace
    examples = []
    for av, bv, ac, bc, extra in (
        (0.10, 0.15, 0.0, 0.0, 0.0),
        (0.10, 0.15, 0.2, 0.0, 0.0),
        (0.10, 0.15, 0.2, 0.2, 0.0),
        (0.10, 0.15, 0.2, 0.2, 0.5),
    ):
        reset(vm)
        insert(vm, prepare(vm, POS, av, ac, source=0x6F))
        insert(vm, prepare(vm, POS, bv, bc, source=0x30, extra=extra))
        examples.append(
            dict(values=[av, bv], comparisons=[ac, bc], second_28=extra, update=tick(vm, 0.0))
        )
    return dict(counts=dict(checks), examples=examples)


def populations(vm):
    items = [
        0x31,
        0x30,
        0x39,
        0x2DF,
        0xFF,
        0x6A,
        0x3DB,
        0x11F,
        0x336,
        0x334,
        0x1C8,
        0xB6,
        0x27D,
        0x134,
    ]
    outputs = []
    for n in (0, 1, 2, 5, 6, 10, 13, 14):
        row = at(vm, items[:n])
        check(
            row["count"] == n and sum(x["suppressed"] for x in row["entries"]) == max(0, n - 1),
            "suppression",
        )
        cases = [
            materialize(vm, grade, prior, 1.2, gate, skip)
            for grade, prior, gate, skip in product(
                (-1, 10, 11, 12), (1.0, 1.6), (False, True), (False, True)
            )
        ]
        outputs.append(dict(n=n, objects=row, cases=cases))
    at(vm, [0x6F, 0x30])
    send(vm, spec(0x31, vm.sources[0x31]))
    seq = tick(vm, 0.0)
    check(
        seq["count"] == 2 and [x["source"] for x in seq["entries"]] == ["0x30", "0x31"],
        "ordered refresh",
    )
    conditional = []
    for val in (-0.25, -0.10, 0.0, 0.10, 0.50):
        o = prepare(vm, POS, val)
        case = apply(vm, [o])
        pair = materialize(vm, 11)
        conditional.append(dict(amount=val, update=case, pair=pair))
    return dict(
        artificial_catalog_order=list(map(hex, items)), pools=outputs, renewal=seq, sign=conditional
    )


def owner_effect(vm):
    out = []
    for source in (0x3C1, 0x155, 0x98, 0x2EC):
        row = vm.sources[source]
        for power in (0.0, 1.0, 2.5, 10.0):
            reset(vm)
            vm.put(OWNER + 0x2A4, f(power))
            key, p = apply_source(vm, source)[0]
            ref = fl(u32(row, 0) * fl(0.001))
            delta = fl(fl(fl(u32(row, 4) * fl(0.01)) * fl(0.01)) * fl(fl(power) * 100))
            same(vm.fp(p + 0xAC), fl(1 + ref), "comparator")
            factor = fl(1 + (1 if key == POS else -1) * fl(ref + delta))
            same(vm.fp(p + 0xA8), factor, "adjusted application")
            out.append([hex(source), power, factor, vm.fp(p + 0xAC)])
    vm.put(OWNER + 0x2A4, f(0))
    return out


def main():
    vm = Lab()
    bind(vm)
    lifecycle_data = lifecycle(vm)
    print("lifecycle ok", flush=True)
    ids = identities(vm)
    print(ids["counts"], flush=True)
    cases = populations(vm)
    print("populations", len(cases["pools"]), flush=True)
    mode = owner_effect(vm)
    print("mode", len(mode), flush=True)
    write(
        "status-history.json",
        dict(lifecycle=lifecycle_data, identity=ids, populations=cases, mode2_owner=mode),
    )
    write("status-history-native.json", vm.receipt())


if __name__ == "__main__":
    main()
