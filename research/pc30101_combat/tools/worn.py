"""Feed synthetic PC 3.01.01 records into both original equipment collection loops."""

import struct
from collections import Counter

from clans import gain
from groups import clear, dispatch, entries, model, selected
from lab import check, p32, u16, u32, write
from machine import ACTOR, BANK, SCRATCH, STATE, Lab
from resources import EFFECT
from sets import REDUCTION, K, entry, rewards, setup, slot, tables

RECORD = SCRATCH + 0x5000


def equip(vm):
    vm.resource(EFFECT, 0xC8, vm.ar[901], 216, 0, 2, 8191)
    for fn in (0x314898, 0x316D2C, 0x316E5C, 0x20016C, 0x201F2C, 0x203374):
        vm.allow(fn)
    vm.allow(0x203400, 0x20341F, "effect ID hash")
    vm.allow(0x7161B4, 0x7161D2, "per-piece level for rewards")
    effects = {}
    for i, b in enumerate(vm.ar.rows(901, 216, 3997)):
        k = u16(b)
        if k:
            ptr = vm.run(0x201F2C, rcx=EFFECT, rdx=k)
            check(ptr == EFFECT + 0x1008 + i * 216, ("effect resolver", i, k, hex(ptr)))
            effects[k] = u16(b, 2)
    return effects


def record(item, level, affixes, plus=False, zero=False, flags=0):
    buf = bytearray(0xE8)
    struct.pack_into("<H", buf, 0, item)
    struct.pack_into("<H", buf, 6, level)
    struct.pack_into("<I", buf, 24, flags | int(plus) << 19 | int(zero) << 21)
    for i in range(7):
        key, value = affixes[i] if i < len(affixes) else (0xFFFFFFFF, 0)
        struct.pack_into("<II", buf, 0x38 + 24 * i, key, value)
    return buf


def feed(vm, data, style=0, mask=0xFF, secondary=False):
    vm.put(RECORD, data)
    vm.run(0x316D2C if secondary else 0x316E5C, rcx=STATE, rdx=RECORD, r8=style, r9=mask)


def detail(vm, style=0, index=0):
    b = vm.peek(entry(style) + 0x44 * index, 0x44)

    def vec(a):
        return list(struct.unpack_from("<7H", b, a))

    return dict(
        side=u32(b),
        count=u16(b, 4),
        plus=u16(b, 6),
        reduction=u32(b, 8),
        style=u32(b, 12),
        levels=vec(16),
        averages=vec(30),
        items=vec(44),
        plus_marks=list(b[58:65]),
    )


def by_slot(vm, items, effects, sets, grp):
    counts = Counter()
    profiles = Counter()
    examples = []
    samp = {}
    for item, row in items.items():
        t = row[0x182]
        if item and t not in samp and t in (1, 2, 3, 4):
            samp[t] = item
        if u16(row, 0x154):
            profiles[t] += 1
    print("fixed", profiles, "samples", samp, flush=True)
    # Each typed alias is tested independently with the same synthetic raw value.
    for k, g in effects.items():
        row = grp.get(g)
        if not row or not g:
            counts["empty_group"] += 1
            continue
        side = u32(row, 8)
        if side:
            counts["side_aliases"] += 1
            continue
        for typ in (1, 3):
            item = samp[typ]
            data = record(item, 200, [(k, 200)])
            for secondary, mask in ((False, 1), (False, 0), (True, 0)):
                clear(vm)
                feed(vm, data, mask=mask, secondary=secondary)
                ok = (
                    g == REDUCTION
                    if secondary
                    else mask == 1 and g != (0x8459 if typ == 1 else 0xDA05)
                )
                expected = model(grp, [(g, 200)] if ok else [])
                check(
                    entries(vm) == expected and vm.val(slot(0) + 0x1154) == 0,
                    ("alias", typ, hex(k), hex(g), secondary, mask, entries(vm), expected),
                )
                counts["aliases_checked"] += 1
    for typ, item in samp.items():
        for i in range(7):
            for mask in (0, 1 << i, 127 ^ (1 << i), 255):
                clear(vm)
                data = record(item, 198, [(0xFFFFFFFF, 0)] * i + [(0x53D4, 1)])
                feed(vm, data, mask=mask)
                check(bool(entries(vm)) == bool(mask & (1 << i)), ("mask", typ, i, mask))
                counts["mask_edges"] += 1
    for k, s in sets.items():
        members = [a for a in s["pieces"] if a] or [samp[3]]
        for item in members:
            for secondary in (False, True):
                clear(vm)
                feed(vm, record(item, 450, [(k, 1)], True), style=1, mask=0, secondary=secondary)
                got = detail(vm, 1)
                expected_plus = int(s["kind"] == "set")
                check(
                    got["side"] == s["side"]
                    and got["count"] == 1
                    and got["plus"] == expected_plus
                    and got["averages"] == [200] * 7
                    and got["style"] == 1
                    and got["items"].count(item) == 1,
                    ("marker", hex(k), hex(item), got),
                )
                counts["markers_checked"] += 1
    for marker in (0x4CC3, 0xC43E):
        s = sets[marker]
        examples.append(
            dict(
                marker=hex(marker),
                name=s["zh"],
                members=[
                    [
                        i,
                        hex(k),
                        items[k][0x182],
                        hex(u32(items[k], 0x58)),
                        hex(u16(items[k], 0x154)),
                    ]
                    for i, k in enumerate(s["pieces"])
                    if k
                ],
            )
        )
    print("slot checks", counts, "Kuroda", examples, flush=True)
    return dict(counts=counts, fixed_items=profiles, benefit_sets=examples)


def verify_fixed(vm, sets, table, grp):
    totals = Counter()
    for marker, s in sets.items():
        if s["kind"] != "set":
            continue
        pairs = [(i, k) for i, k in enumerate(s["pieces"]) if k]
        for order in (pairs, pairs[::-1]):
            for with_plus in (False, True):
                clear(vm)
                levels = []
                for j, (i, key) in enumerate(order):
                    level = [130, 205, 127, 148, 164, 183, 177][j]
                    levels.append(min(200, level))
                    feed(vm, record(key, level, [(marker, 0)], with_plus))
                    got = detail(vm)
                    seq = sorted(levels, reverse=True)
                    av = [sum(seq[:n]) // min(n, len(seq)) for n in range(1, 8)]
                    check(
                        got["count"] == len(seq)
                        and got["plus"] == len(seq) * int(with_plus)
                        and got["averages"] == av
                        and got["items"][i] == key
                        and got["levels"][i] == min(200, level),
                        ("fixed piece", hex(marker), i, got, av),
                    )
                    totals["piece_prefixes"] += 1
                vm.put(ACTOR + 0x2C, p32(0))
                vm.run(0x317D08, rcx=STATE)
                rec = rewards(s, levels, len(levels) * int(with_plus), False, table)
                check(
                    entries(vm) == model(grp, rec), ("fixed reward", hex(marker), entries(vm), rec)
                )
                totals["fixed_chains"] += 1
    print("fixed set chains", totals, flush=True)
    return totals


def duplicates(vm, sets, items):
    s = sets[0x4CC3]
    key = next(k for k in s["pieces"] if k)
    results = []
    for seq in (
        [(120, 0), (119, 1)],
        [(120, 0), (120, 1)],
        [(120, 0), (121, 1)],
        [(120, 1), (121, 0)],
        [(121, 1), (123, 1)],
    ):
        clear(vm)
        for lvl, plus in seq:
            feed(vm, record(key, lvl, [(0x4CC3, 0)], plus))
        r = detail(vm)
        expected = bool(seq[0][1] or (seq[1][1] and seq[1][0] > seq[0][0]))
        check(
            r["count"] == 1
            and r["plus"] == expected
            and max(r["levels"]) == max(a for a, b in seq),
            ("duplicate", r),
        )
        results.append([seq, r["plus"], max(r["levels"])])
    grace = next(k for k, s in sets.items() if s["kind"] == "grace")
    trace = []
    for eighth in (10, 199, 220):
        clear(vm)
        for lvl in [133, 155, 197, 158, 163, 171, 172, eighth]:
            feed(vm, record(key, lvl, [(grace, 0)], True))
        result = detail(vm)
        expected = sorted([155, 197, 158, 163, 171, 172, min(200, eighth)], reverse=True)
        check(
            result["count"] == 7 and not result["plus"] and result["levels"] == expected,
            ("grace overflow", result),
        )
        trace.append([eighth, result["levels"]])
    clear(vm)
    for k in [0x4CC3, 0xC43E]:
        m = next(t for t in sets[k]["pieces"] if t)
        other = 0xC43E if k == 0x4CC3 else 0x4CC3
        feed(vm, record(m, 165, [(k, 0), (other, 0)]), style=1, mask=0)
        check(detail(vm, 1, 0 if k == 0x4CC3 else 1)["side"] == sets[k]["side"], "marker order")
    check(vm.val(slot(1) + 0x1154) == 2, "first marker only")
    for j in (0, 1):
        check(detail(vm, 1, j)["count"] == 1, "two valid markers fixture")
    clear(vm)
    feed(vm, record(key, 280, [(0x4CC3, 0)], True, True))
    zero = detail(vm)
    check(zero["count"] == 1 and zero["averages"] == [0] * 7, ("zero level", zero))
    for n in (1, 199, 200, 201, 255, 300, 400, 500, 65535):
        for off in (False, True):
            vm.put(RECORD, record(key, n, [], False, off))
            check(
                vm.run(0x7161B4, rcx=RECORD) == (0 if off else min(200, n)), ("level input", n, off)
            )
    return dict(fixed=results, grace=hex(grace), eighth=trace, zero_scaling=zero)


def traces(vm, sets, table, grp, items):
    cases = []
    amulets = {0x800: 0x4987, 0x1000: 0xA05E}
    check(
        all(
            items[k][0x182] == 3
            and u32(items[k], 0x60) == 0x2D32
            and u32(items[k], 0xB0) & 0x1800 == style
            for style, k in amulets.items()
        ),
        "matching accessory fixture",
    )
    for marker in (0x4CC3, 0xC43E):
        s = sets[marker]
        members = [k for k in s["pieces"] if k]
        ring = amulets[u32(items[members[0]], 0xB0) & 0x1800]
        for levels in (
            [200] * 5,
            [300] * 5,
            [100, 160, 175, 188, 199],
            [150] * 4,
            [200] * 4,
            [200] * 3,
        ):
            for reduction in (False, True):
                clear(vm)
                vm.put(ACTOR + 0x2C, p32(0))
                vm.put(STATE + 0x7D0, bytes(2))
                selected(vm, [(K, 11), (0, 0)])
                vm.put(BANK, bytes(0x4000))
                vm.put(BANK + 0x2FC, p32(0xFFFFFFFF))
                for k, lv in zip(members, levels):
                    feed(vm, record(k, lv, [(marker, 0)]))
                if reduction:
                    feed(vm, record(ring, 1, [(0x53D4, 1)]))
                vm.run(0x317D08, rcx=STATE)
                info = detail(vm)
                rec = rewards(s, [min(x, 200) for x in levels], 0, reduction, table)
                exp = model(grp, [(K, 11)] + ([(REDUCTION, 1)] if reduction else []) + rec)
                check(entries(vm) == exp, ("set trace", marker, levels, entries(vm), exp))
                dispatch(vm)
                grade = vm.val(BANK + 0x2FC)
                check(
                    grade == (11 + int(len(levels) + reduction >= 5)),
                    ("set grade", marker, grade, info),
                )
                cases.append(
                    [
                        hex(marker),
                        levels,
                        reduction,
                        info["averages"],
                        [v for k, v in rec if k == K],
                        grade,
                        round(gain(vm, grade, 14) * 100, 4),
                    ]
                )
    return cases


def declared(vm, items, sets, effects, grp):
    out = []
    declared_rows = Counter()
    slots = Counter()
    for k, b in items.items():
        alias = u16(b, 0x154)
        if not alias:
            continue
        group = effects[alias]
        side = u32(grp[group], 8)
        clear(vm)
        feed(vm, record(k, 185, [(alias, 1)], True))
        data = detail(vm)
        matched = alias in sets and k in sets[alias]["pieces"]
        if matched:
            check(data["count"] == 1 and data["plus"] == 1, ("declared", k, alias, data))
        if not matched:
            out.append(
                [
                    hex(k),
                    hex(alias),
                    hex(group),
                    hex(side),
                    data["count"],
                    data["plus"],
                    vm.val(slot(0) + 0x1154),
                ]
            )
        cat = (
            "accessory"
            if b[0x182] == 3 and u32(b, 0x60) == 0x2D32
            else {3: "armor", 1: "melee", 2: "ranged"}[b[0x182]]
        )
        declared_rows[cat] += 1
        if matched:
            slots[cat] += 1
    check(
        sum(declared_rows.values()) == 415 and sum(slots.values()) == 407 and len(out) == 8,
        "membership",
    )
    print("metadata", declared_rows, slots, out, flush=True)
    return dict(declared=declared_rows, members=slots, exceptions=out)


def main():
    vm = Lab()
    setup(vm)
    effects = equip(vm)
    items = {u16(r, 0x152): r for r in vm.ar.rows(282, 416)}
    sets, table, grp = tables(vm)
    print("inputs", len(effects), len(items), flush=True)
    result = by_slot(vm, items, effects, sets, grp)
    result["declared"] = declared(vm, items, sets, effects, grp)
    result["fixed_chains"] = verify_fixed(vm, sets, table, grp)
    result["duplicates"] = duplicates(vm, sets, items)
    result["clan_set"] = traces(vm, sets, table, grp, items)
    print("clan", result["clan_set"][:2], result["duplicates"], flush=True)
    result["scope"] = (
        "Synthetic item records at original collection entry. No save, item generation, equip validation, legal coexistence or in-game measurement."
    )
    result["clan_set_columns"] = [
        "marker",
        "levels",
        "reduction",
        "averages",
        "group_contribution",
        "effective_grade",
        "percent_at_14",
    ]
    write("worn.json", result)
    write("worn-native.json", vm.receipt())


if __name__ == "__main__":
    main()
