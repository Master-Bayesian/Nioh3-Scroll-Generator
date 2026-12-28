"""Current-benefit rank, same-group overlap, and the positive-effect component."""

import json
import struct

from explore import texts
from groups import add, clear, dispatch, entries, group_rows, selected
from lab import RECORDS, Archive, check, p32, u16, u32, write
from machine import ACTOR, BANK, NODE, RANK, STACK, STATE, Lab, f, fl, q, same

STATUS = 0x31A00000
SENT = NODE
VT = NODE + 0x1F000
MEM = ACTOR + 0x2DC0
K = 0xF2CA


def ranks(vm, cn, en, clans_zh, clans_en):
    data = vm.ar[1365]
    check(u32(data, 4) == 51 and len(data) == 10727, "clan area")
    groups = group_rows(vm.ar)
    thresholds = struct.unpack("<10Q", vm.image.at(0x3F05020, 80))
    check(
        thresholds == (0, 1000, 3000, 6000, 10000, 15000, 21000, 30000, 42500, 60000),
        "rank breakpoints",
    )
    cases = sorted({max(0, x + d) for x in thresholds for d in (-1, 0, 1)} | {1000000})
    for value in cases:
        check(vm.run(0x24919D8, rcx=value) == sum(t <= value for t in thresholds) - 1, "rank")
    rows = []
    checked = 0
    seen = set()
    for i in range(1, 51):
        rec = data[8 + 152 * i : 8 + 152 * (i + 1)]
        cid = u32(rec, 4)
        check(cid and cid not in seen, "clan id")
        seen.add(cid)
        name_key = u32(rec, 12)
        name = clans_zh[name_key]
        en_name = clans_en[name_key]
        vm.put(RANK + 0x21380, p32(cid))
        for j in range(2):
            k, base, slope = struct.unpack_from("<Iif", rec, 0x30 + 12 * j)
            row = groups[k]
            label = u32(row, 44)
            series = []
            for current in [False, True]:
                vm.put(RANK + 0x21220, p32(cid if current else 0))
                values = []
                for level, points in enumerate(thresholds):
                    vm.put(RANK + 0x21390, q(points))
                    val = vm.run(0x2491D94, rcx=cid, rdx=j)
                    want = base + int(fl(min(7, level + int(current)) * slope))
                    check(val == want, (cid, name, j, points, val, want))
                    values.append(val)
                    checked += 1
                series.append(values)
            rows.append(
                [cid, en_name, name, j, hex(k), en.get(label), cn.get(label), base, slope, *series]
            )
    check(len(rows) == 100 and len(seen) == 50, "clan census")
    out = dict(
        columns=[
            "id",
            "clan",
            "clan_zh",
            "index",
            "group",
            "label",
            "label_zh",
            "base",
            "step",
            "not_current",
            "current",
        ],
        thresholds=thresholds,
        rank_boundary_samples=cases,
        raw_comparisons=checked,
        rows=rows,
    )
    write("clans.json", out)
    print(
        "clans",
        checked,
        len({r[4] for r in rows}),
        [r for r in rows if r[0] in (13, 45, 50) and not r[3]],
    )
    return rows


def status_setup(vm):
    pointer = json.loads((RECORDS / "pointer-check.json").read_bytes())
    base = int(pointer["pointer_base"], 0)
    table = 0x3DD2608
    dest = int.from_bytes(vm.image.at(table + 0x78, 8), "little") - base
    check(
        dest == 0x2312750
        and table == 0x22FD4DA + struct.unpack("<i", vm.image.at(0x22FD4D6, 4))[0],
        "constructor-to-vtable link",
    )
    check(vm.image.fn[dest] == 0x2312792, "classification extent")
    vm.resource(STATUS, 0x7A0, vm.ar[1275], 28, 20, 2, 1009)
    for addr in (dest, 0x356180, 0x3561D0):
        vm.allow(addr)
    vm.allow(0x356260, 0x35627F, "status slot")
    vm.put(VT + 0x78, q(dest))
    desc = {u16(row, 20): row for row in vm.ar.rows(1275, 28, 289)}
    check(len(desc) == 289, "one descriptor per key")
    for key in (0x312, 0x9F, 0x6F, 0x86, 0x2BF, 0x17D):
        addr = vm.run(0x356180, rcx=STATUS, rdx=key)
        check(vm.peek(addr, 28) == desc[key], "descriptor selection")
    return desc


def tree(vm, states):
    check(len(states) <= 128, "node budget")

    def node(i):
        return NODE + 0x100 + i * 0x40

    def branch(lo, hi, parent):
        if lo == hi:
            return SENT
        index = (lo + hi) // 2
        p = node(index)
        left = branch(lo, index, p)
        right = branch(index + 1, hi, p)
        obj = NODE + 0x4000 + index * 0x100
        tag, value = states[index]
        vm.put(p, q(left) + q(parent) + q(right) + q(0) + q(index) + q(obj))
        vm.put(obj, q(VT))
        vm.put(obj + 0x14, bytes([tag]))
        vm.put(obj + 0xA8, f(value))
        return p

    root = branch(0, len(states), SENT)
    vm.put(
        SENT,
        q(node(0) if states else SENT)
        + q(root)
        + q(node(len(states) - 1) if states else SENT)
        + b"\x00\x01",
    )
    vm.put(MEM + 0x368, q(SENT))


def expectation(count, grade):
    if grade < 0 or not count:
        return 0
    height = 0.2 * min(17, grade)
    if count == 1:
        return 2.2 + height
    if count <= 6:
        return 2.2 + count + height
    if count <= 10:
        return 8.2 + 1.5 * (count - 6) + height
    return 14.2 + min(4, count - 10) + height


def gain(vm, grade, count):
    vm.run(0x230D83C, rcx=count, rdx=grade)
    got = vm.xmm()
    want = expectation(count, grade)
    check(abs(got * 100 - want) < 0.00001, (count, grade, got, want))
    return got


def apply(vm, grade, states, base=1.0, element=1.0):
    tree(vm, states)
    vm.put(BANK + 0x2FC, p32(grade & 0xFFFFFFFF))
    count = vm.run(0x230CDFC, rcx=MEM, limit=80000)
    want_count = sum(bool(flag & 1) and value >= 1.0 for flag, value in states)
    check(count == want_count, (count, want_count))
    inc = gain(vm, grade, count) if grade >= 0 else 0
    vm.run(
        0x69FFE9,
        0x6A003A,
        rsi=STATE,
        r12=0,
        r15=ACTOR,
        xmm8=1.0,
        frame={0x70: f(1.0) + f(1.0)},
        limit=80000,
    )
    first = vm.fp(STACK + 0x70)
    same(first, fl(1 + inc), "positive accumulator")
    same(vm.fp(STACK + 0x74), 1.0, "negative accumulator")
    invoked = 0x230CDFC in vm.history
    looked = 0x230D83C in vm.history
    check(invoked == (grade >= 0) and looked == (grade >= 0 and count > 0), "positive guards")
    vm.run(
        0x6A0D17,
        0x6A0D54,
        xmm0=float(base),
        xmm1=1.0,
        xmm8=1.0,
        frame={0x70: f(first) + f(1.0), 0x38: f(element) + f(1.0)},
    )
    physical, elem = vm.fp(STACK + 0x30), vm.fp(STACK + 0x38)
    same(physical, fl(fl(base) + fl(first - 1)), "physical merge")
    same(elem, fl(fl(element) + fl(first - 1)), "elemental merge")
    return dict(
        counted=count,
        grade=grade,
        add_percent=round(100 * inc, 5),
        physical_before=base,
        physical_after=round(physical, 7),
        physical_relative_percent=round((physical / fl(base) - 1) * 100, 5),
        elemental_before=element,
        elemental_after=round(elem, 7),
        count_called=invoked,
        curve_called=looked,
    )


def overlap(vm, clans):
    kuroda = next(row for row in clans if row[0] == 13 and row[3] == 0)
    check(kuroda[2] == "黑田" and kuroda[4] == hex(K) and kuroda[10][6] == 11, "Kuroda")
    contributions = []
    sides = {key: u32(b, 8) for key, b in group_rows(vm.ar).items() if u32(b, 8)}
    markers = {sides[u16(b, 2)]: u16(b) for b in vm.ar.rows(901) if u16(b, 2) in sides}
    for row in vm.ar.rows(273, 220, 106):
        for j in range(0x34, 220, 24):
            if u16(row, j + 8) == K:
                col, base, scale = struct.unpack_from("<III", row, j + 12)
                lv = vm.ar.rows(143, 10, 501)[200]
                value = base + u16(lv, 2 * col) * scale // 1000
                check(value == 10 and u32(row, j) == 5 and row[j + 4] == 0, "set sources")
                contributions.append((markers[u32(row, 4)], value))
    check(
        sorted(k for k, v in contributions) == [19651, 50238],
        ("two set marker effect IDs", contributions),
    )
    samples = []
    for adds in ([], [10], [10, 10], [2], [13]):
        clear(vm)
        selected(vm, [(K, kuroda[10][6]), (0, 0)])
        for v in adds:
            add(vm, K, v)
        expected = max([11] + adds) + len(adds)
        vm.put(BANK + 0x2FC, p32(0xFFFFFFFF))
        result = dispatch(vm)
        check(result == [("D", 0x2FC, 4, expected, 0x6FDFD9)], ("dispatch", result))
        state = entries(vm)
        samples.append(
            dict(
                additional_sources=adds,
                merged=state[0][1:],
                effective_grade=expected,
                pool_at_14=round(100 * gain(vm, expected, 14), 5),
            )
        )
    return dict(set_marker_effects_at_coordinate_200=contributions, collection=samples)


def main():
    vm = Lab()
    msg = Archive(17)
    c, e, cz, ce = [dict(texts(msg[i])) for i in (571, 70, 140, 543)]
    data = ranks(vm, c, e, cz, ce)
    desc = status_setup(vm)
    statuses = {
        hex(k): dict(flag_word=hex(u32(desc[k], 8)), bit3=bool(desc[k][8] & 8))
        for k in (0x312, 0x9F, 0x6F, 0x86, 0x2BF, 0x17D)
    }
    joined = overlap(vm, data)
    vectors = {}
    for label, states, grade in [
        ("empty", [], 11),
        ("no_group", [(1, 1.1)] * 6, -1),
        ("same_class", [(1, 1.1)] * 6, 11),
        ("one_not_active", [(1, 1.1)] * 5 + [(2, 1.1)], 11),
        ("one_below_one", [(1, 1.1)] * 5 + [(1, 0.95)], 11),
        ("one_equal_one", [(1, 1.1)] * 5 + [(1, 1.0)], 11),
        ("upper_knot", [(1, 1.1)] * 14, 11),
        ("beyond_knot", [(1, 1.1)] * 24, 11),
    ]:
        vectors[label] = apply(vm, grade, states, 1.6, 1.2)
    curves = []
    for grade in list(range(18)) + [18, 99]:
        vals = []
        for count in list(range(21)) + [32, 64, 127]:
            value = gain(vm, grade, count)
            vals.append(round(100 * value, 5))
        curves.append([grade, *vals])
    path_cases = 0
    for grade in (0, 4, 5, 10, 11, 12, 17, 18):
        for n in (0, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 32):
            apply(vm, grade, [(1, 1.2)] * n)
            path_cases += 1
    print(
        "positive",
        statuses,
        "sweep",
        path_cases,
        "examples",
        vectors["upper_knot"],
        "overlap",
        joined,
    )
    write(
        "positive-effects.json",
        dict(
            scope="A term inside the reached attack branch. Synthetic objects with actual classification, iterator, curve, and merge instructions. No claim of simultaneous availability.",
            count_rva="0x230cdfc",
            type0_classification="0x2312750",
            descriptors=statuses,
            group=hex(K),
            grade_field="D+0x2fc",
            curve_key="0xb554",
            curve_count_columns=[*range(21), 32, 64, 127],
            grade_then_percent=curves,
            term_sweeps=path_cases,
            contrast=vectors,
            overlap=joined,
        ),
    )
    write("clans-native.json", vm.receipt())


if __name__ == "__main__":
    main()
