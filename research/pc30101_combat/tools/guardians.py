"""Spirit ability collection, level growth and main-only flat contributions."""

import struct
from collections import Counter
from itertools import product

from explore import texts
from groups import add, clear, entries, model
from lab import Archive, check, p16, p32, u16, u32, write
from machine import ACTOR, MANAGER, STACK, STATE, STORE, TLS, Lab, fl, q
from status_factory import permit
from weapon_pass import bind as configure

SPIRIT = 0x36000000
RATES = 0x36200000
START = 0x3143EC
STOP = 0x3145EE
DUAL = 0x8508


def bind(vm):
    configure(vm)
    for a in (
        0x3143EC,
        0xC3F920,
        0x9C4B84,
        0x58511C,
        0x585224,
        0x5852B0,
        0x3146C0,
        0x3147F8,
        0x313850,
        0xA7CB58,
        0x6FD848,
    ):
        permit(vm, a)
    vm.put(TLS + 0x10, q(STACK - 0xE000))
    raw = vm.ar[574]
    n = u32(raw, 4)
    vm.guard = {u32(raw, 8 + j * 256 + 36): raw[8 + j * 256 : 8 + (j + 1) * 256] for j in range(n)}
    print("guard", len(vm.guard), [hex(x) for x in vm.guard][:12], flush=True)
    vm.resource(SPIRIT, 0x3F0, raw, 256, 0x24, 4, 149)
    vm.guard_ptr = {}
    for j, (k, b) in enumerate(vm.guard.items()):
        if k == 0:
            continue
        got = vm.run(0x58511C, rcx=SPIRIT, rdx=k)
        check(
            got == SPIRIT + 0x1008 + 256 * j and vm.peek(got, 256) == b,
            ("spirit join", j, k, hex(got)),
        )
        vm.guard_ptr[k] = got
    vm.guard_lv = vm.ar.rows(987, 64, 101)
    vm.buffer(RATES, 0x20000)
    vm.put(RATES, q(RATES + 0x1000))
    vm.put(RATES + 0x1000, vm.ar[987])
    vm.put(MANAGER + 0x408, q(RATES))


def line(b, i):
    return [
        u16(b, 0x6C + i * 12),
        u32(b, 0x70 + i * 12),
        u32(b, 0x74 + i * 12),
        u16(b, 0xC4 + i * 4),
        u16(b, 0xC6 + i * 4),
    ]


def amount(start, slope, coef):
    return start + int(fl(fl(slope * coef) * fl(0.001)))


def predict(vm, k, lv):
    b = vm.guard[k]
    r = vm.guard_lv[lv] if lv < len(vm.guard_lv) else bytes(64)
    out = [amount(u32(b, a), u32(b, a + 4), u16(r, c)) for a, c in ((0x5C, 0x16), (0x64, 0x18))]
    for j in range(6):
        key, start, slope, column, need = line(b, j)
        rate = u16(r, 0x2A + 2 * column) if column < 6 else int(lv < len(vm.guard_lv))
        out.append(amount(start, slope, rate))
    return out


def scan(vm):
    msgs = Archive(17)
    zh, en = [dict(texts(msgs[i])) for i in (441, 144)]
    out = []
    stats = Counter()
    for k, b in vm.guard.items():
        if k not in vm.guard_ptr:
            continue
        ptr = vm.guard_ptr[k]
        t = u32(b, 0x2C)
        lines = [line(b, i) for i in range(6)]
        checks = []
        for lv in range(102):
            values = [vm.run(a, rcx=ptr, rdx=lv) for a in (0xA7CB58, 0x6FD848)]
            values.extend(vm.run(0x313850, rcx=ptr, rdx=i, r8=lv) for i in range(6))
            check(
                predict(vm, k, lv) == values,
                ("spirit growth", hex(k), lv, predict(vm, k, lv), values),
            )
            if lv in (0, 1, 10, 25, 50, 75, 100, 101):
                checks.append([lv, *values])
            stats["growth_values"] += 8
        for i, (_, _, _, _, need) in enumerate(lines):
            for x in sorted(set([0, max(0, need - 1), need, need + 1, 65535])):
                got = vm.run(0x3147F8, rcx=x, rdx=ptr, r8=i) & 255
                check(got == (x >= need), ("gate", k, x, need, got))
                stats["gates"] += 1
        out.append(
            dict(
                id=k,
                zh=zh.get(t, ""),
                en=en.get(t, ""),
                label=hex(t),
                base=[u32(b, j) for j in (0x5C, 0x60, 0x64, 0x68)],
                lines=lines,
                values=checks,
            )
        )
    print(
        "spirits", len(out), [r["zh"] for r in out if r["id"] in (1, 2, 3, 4, 5)], stats, flush=True
    )
    return out, stats


def run_pair(vm, spec, main, threshold, style=0, stop_bonuses=False, stop_flat=False, raw=None):
    vm.put(ACTOR + 0x2C, p32(style))
    vm.put(STATE + 0x7D0, bytes([stop_bonuses, 0]))
    vm.put(STORE + 0x58, b"".join(struct.pack("<IHH", k, lv, 0) for k, lv in spec))
    vm.put(STORE + 0x70, bytes([main, stop_flat]) + p16(threshold))
    attack = [(81 + 3 * i, 63 + 7 * i) for i in range(6)]
    defense = 501
    for i, pair in enumerate(attack):
        vm.put(STATE + 0x24 + i * 64, struct.pack("<II", *pair))
    vm.put(STATE + 0x1C8, p32(defense))
    vm.put(STACK - 0x5000, b"\xa5" * 0x4000)
    vm.run(START, STOP, stack=STACK - 8, stop_sp_delta=-0x3B28, rcx=STATE, limit=300000)
    check(vm.peek(STACK - 0x5000, 128) == b"\xa5" * 128, "guardian frame")
    k, lv = spec[main]
    a, d = (0, 0) if stop_flat or k not in vm.guard_ptr else predict(vm, k, lv)[:2]
    observed = [struct.unpack("<II", vm.peek(STATE + 0x24 + i * 64, 8)) for i in range(6)]
    check(
        all((x + a, y + a) == obs for (x, y), obs in zip(attack, observed))
        and vm.val(STATE + 0x1C8) == defense + d,
        ("flat", spec, main, observed, defense, a, d),
    )
    src = raw[:] if raw else []
    for n, (k, lv) in enumerate(spec):
        if stop_bonuses or k == 1 or k not in vm.guard_ptr:
            continue
        values = predict(vm, k, lv)
        for j, value in enumerate(values[2:]):
            g, _, _, _, required = line(vm.guard[k], j)
            if not g or threshold < required:
                continue
            if n != main and not any(
                key == DUAL and total + dup >= 0 for key, total, dup in model(vm.grp, src)
            ):
                continue
            src.append((g, value))
    got = entries(vm, style)
    expected = model(vm.grp, src)
    check(got == expected, ("abilities", style, spec, main, threshold, expected, got))
    return [a, d, got]


def all_slots(vm):
    checks = []
    for k in vm.guard_ptr:
        others = [(k, 50), (3 if k != 3 else 45, 25)]
        for main, style, dual in product((0, 1), (0, 1), (False, True)):
            for threshold in (0, 14, 15, 16, 100):
                clear(vm)
                src = []
                if dual:
                    add(vm, DUAL, 0, style)
                    src.append((DUAL, 0))
                a, d, groups = run_pair(vm, others, main, threshold, style, raw=src)
                check(not entries(vm, style ^ 1), "guardian style")
                checks.append([k, main, style, int(dual), threshold, a, d, len(groups)])
    return checks


def flags(vm):
    checks = []
    for main, style, dual, off, masked, gate in product(
        (0, 1),
        (0, 1),
        ("absent", "active", "foreign", "positive"),
        (False, True),
        (False, True),
        (14, 15, 16, 21, 22, 24, 25),
    ):
        clear(vm)
        src = []
        if dual != "absent":
            value = 1 if dual == "positive" else 0
            add(vm, DUAL, value, style ^ int(dual == "foreign"))
            if dual != "foreign":
                src.append((DUAL, value))
        a, d, groups = run_pair(vm, [(3, 50), (45, 25)], main, gate, style, off, masked, src)
        checks.append([main, style, dual, off, masked, gate, a, d, groups])
    return checks


def set_cases(vm, sets, table):
    from sets import REDUCTION, rewards
    from worn import detail, feed, record

    marker = 0x725A
    s = sets[marker]
    check(s["side"] == 0xCD36, "peace side")
    results = []
    vm.put(STATE + 0x7D0, b"\0\0")
    for style, foreign, plus, count, reduce, main, gate in product(
        (0, 1),
        (False, True),
        (False, True),
        (3, 4, 5),
        (0, 1),
        (0, 1),
        (14, 15, 16, 21, 22, 24, 25),
    ):
        clear(vm)
        src = style ^ foreign
        vm.put(ACTOR + 0x2C, p32(style))
        vm.put(STATE + 0x7D0, b"\0\0")
        for key in s["pieces"][:count]:
            feed(vm, record(key, 200, [(marker, 0)], plus=plus), src)
        piece = detail(vm, src)
        check(piece["count"] == count and piece["plus"] == count * plus, "piece count")
        if reduce:
            add(vm, REDUCTION, 0, src)
        vm.run(0x317D08, rcx=STATE)
        bonuses = rewards(s, [200] * count, count * plus, reduce, table, foreign)
        raw = ([(REDUCTION, 0)] if reduce and not foreign else []) + bonuses
        check(
            entries(vm, style) == model(vm.grp, raw), ("peace", style, src, entries(vm, style), raw)
        )
        signal = vm.peek(STATE + 0x7D1, 1)[0]
        check(signal == int(foreign and count + reduce >= 5 and style == 1), "second weapon signal")
        check((DUAL in dict(bonuses)) == (not foreign and count + reduce >= 5), "dual by style")
        a, d, groups = run_pair(vm, [(3, 50), (45, 25)], main, gate, style, raw=raw)
        results.append([style, src, plus, count, reduce, main, gate, bonuses, signal, a, d, groups])
    return results


def main():
    from sets import tables

    vm = Lab()
    bind(vm)
    sets, table, vm.grp = tables(vm)
    out, stats = scan(vm)
    clear(vm)
    lion = run_pair(vm, [(3, 50), (1, 1)], 0, 16)
    check(
        lion[:2] == [67, 72] and lion[-1][-2:] == [(0xAC34, 131, 0), (0x70DB, 248, 0)],
        "lion anchor",
    )
    print("lion", lion, "pair", [x["zh"] for x in out if x["id"] == 45], flush=True)
    cases = flags(vm)
    print("flags", len(cases), flush=True)
    peace = set_cases(vm, sets, table)
    print("peace", len(peace), flush=True)
    matrix = all_slots(vm)
    print("matrix", len(matrix), flush=True)
    write(
        "guardians.json",
        dict(
            scope="All 58 parameter records including placeholders. Level domain from table shape. Direct growth helpers and original 3143ec entry through 3145ee exclusive. Group lists before dispatch. Omits subsequent STAT+1b0 construction.",
            checks=stats,
            rows=out,
            line_format="group base slope column requirement".split(),
            sample_format="level attack defense line1 line2 line3 line4 line5 line6".split(),
            lion=lion,
            roster=[[3, 50], [45, 25]],
            flag_columns="main style key suppress_groups suppress_flat threshold attack defense groups".split(),
            flags=cases,
            set_columns="style origin plus pieces reduction main threshold set_groups second_weapon_signal attack defense groups".split(),
            set_cases=peace,
            matrix_columns="id main style dual threshold attack defense group_count".split(),
            matrix=matrix,
            calls=vm.totals[hex(START)],
        ),
    )
    write("guardians-native.json", vm.receipt())


if __name__ == "__main__":
    main()
