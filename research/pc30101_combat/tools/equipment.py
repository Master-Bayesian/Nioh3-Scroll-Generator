"""Trace armor, two scroll banks, set activation and the conditional second weapon pass."""

import struct
from collections import Counter
from itertools import product

from groups import clear, entries, model
from guardians import bind as setup
from lab import check, i32, p32, u16, u32, write
from machine import ACTOR, STATE, STORE, Lab, f, fl, q
from panel import coordinate, fixture, requirements, scalar, source
from status_factory import permit
from weapon_pass import INVENTORY, RATIO, STATS, predict, vector

ARMOR = tuple(range(4, 13))
FOREIGN = (
    0xF79F,
    0x62CB,
    0x17B4,
    0xE16D,
    0x75B8,
    0xFDDA,
    0xB932,
    0x87E3,
    0x6AFB,
    0x7321,
    0x3B94,
    0x58FA,
    0x337B,
    0x5F71,
    0xBA9A,
    0x336F,
    0xB6E8,
    0xB2C9,
    0x8414,
)
PEACE = (0xA564, 0x1D85, 0x4937, 0xCEFC, 0xF0BF)


def bind(vm):
    setup(vm)
    for a in (
        0x316354,
        0x3169E8,
        0x315860,
        0x715B24,
        0x715BB4,
        0x71487C,
        0x71489C,
        0x71488C,
        0x7148E4,
        0xDD4120,
        0xDD41D0,
        0xDD4280,
        0xDD4330,
        0xA40FA0,
        0x1C4A026,
        0xE9C83C,
        0xE9C8E0,
        0x1DCEF44,
        0x1DCEF54,
        0x1DD1520,
        0x1DD1568,
        0xDD5720,
        0xDD57D0,
        0xDD5880,
        0xDD5930,
        0x315BF8,
        0x315F90,
        0xA57758,
    ):
        permit(vm, a)
    vm.allow(
        0x317614, 0x31769C, "weapon, armor, scroll, set, optional reassessment and passive prelude"
    )
    check(struct.unpack("<9I", vm.image.at(0x3C97E20, 36)) == ARMOR, "armor order")
    vm.scrolls = [k for k, r in vm.items.items() if k and r[0x182] == 18]
    vm.scroll_paths = {key: group for key, group in vm.effects.items() if group in FOREIGN}
    vm.grp = vm.groups
    print(
        "scrolls",
        len(vm.scrolls),
        [hex(k) for k in vm.scrolls[:5]],
        len(vm.scroll_paths),
        flush=True,
    )


def initialize(
    vm, items, style=0, stats=STATS, ratios=None, held=0, disable=0, secondary_points=None
):
    clear(vm)
    vm.put(ACTOR + 0x2C, p32(style))
    vm.put(INVENTORY, bytes(0x1EE8))
    vm.put(INVENTORY + 0x1EE0, p32(style))
    vm.put(INVENTORY + style * 0xF70 + 0xF68, bytes([held]))
    for (bank, idx), b in items.items():
        vm.put(INVENTORY + bank * 0xF70 + idx * 0xE8, b)
    vm.put(STORE + 0x14, vector(stats))
    vm.put(STORE + 0x34, vector(secondary_points or stats))
    vm.put(RATIO, b"".join(f(x) for x in (ratios or [1] * 17)))
    vm.put(STATE + 0x24, bytes(0x79C))
    vm.put(STATE + 0x7D0, bytes((disable, 0)))
    vm.put(STATE + 0x7D8, q(STORE))
    vm.put(STORE + 8, q(ACTOR))
    vm.put(STATE + 8, q(ACTOR))


def args(vm, n):
    return [vm.val(STATE + n + j * 4) for j in range(2)]


def status(vm):
    return [vm.val(STATE + off) for off in (0x1C8, 0x218, 0x7B8)] + [u16(vm.peek(STATE + 0x21C, 2))]


def run_armor(vm):
    vm.run(0x316354, rcx=STATE, rdx=INVENTORY, r8=RATIO, limit=340000)
    return status(vm)


def run_scroll(vm):
    vm.run(0xA40FA0, rcx=STATE, rdx=INVENTORY, limit=340000)
    return [args(vm, 0x24), vm.val(STATE + 0x1C8)]


def together(vm, mode=1):
    vm.run(
        0x317614,
        0x31769C,
        r15=STATE,
        rbx=mode,
        rbp=INVENTORY + 0x50,
        frame={0x60: vm.peek(RATIO, 68)},
        limit=820000,
    )
    return [status(vm), [args(vm, 0x24 + 64 * i) for i in range(6)]]


STATS_OUT = (0x77C, 0x780, 0x784, 0x788, 0x78C, 0x790, 0x4DC, 0x4FC, 0x51C, 0x53C, 0x55C, 0x57C)
INPUTS = (0x13A, 0x13C, 0x140, 0x13E, 0x142, 0x144, 0x146, 0x148, 0x14C, 0x14A, 0x14E, 0x150)


def per_piece(vm, b, stats, ratio):
    _, base, r = source(vm, b)
    gate = ratio >= 1.0 and all(x >= t for x, t in zip(stats, requirements(vm, b)))
    v = scalar(vm, b, affix=gate)[0]
    plus = min(u16(b, 10), vm.ceiling)
    w = u32(base, 0x98) + (
        u16(vm.rates[plus], 0x6A) * b[0x31:0x33].count(2) // 2 if b[0x30] >= 3 else 0
    )
    aux = [v, u32(base, 0xFC), w, u16(r, 0x138)]
    x, y = coordinate(vm, b)
    for j, off in enumerate(INPUTS):
        value = u16(r, off)
        if u32(r, 0x60) == 0x2D32:
            col = 0x2C if j < 6 else 0x30
            rate = u16(vm.rates[min(x, 210)], col) + u16(
                vm.rates[min(y, vm.ceiling + vm.plus_offset)], col + 2
            )
            value = int(fl(value * fl(rate * fl(0.001))))
        aux.append(value if value < 32768 else value - 65536)
    return aux


def armor_check(vm, arr, style, stats, ratios=None):
    initialize(vm, arr, style, stats, ratios)
    observed = run_armor(vm) + [vm.fp(STATE + x) for x in STATS_OUT]
    splits = [vm.val(STATE + 0x1F4 + i * 4) for i in range(9)]
    pairs = [
        per_piece(vm, arr[style, i], stats, ratios[i] if ratios else 1)
        if (style, i) in arr
        else [0] * 16
        for i in ARMOR
    ]
    summed = list(map(sum, zip(*pairs)))
    check(
        summed == observed and [p[0] for p in pairs] == splits,
        (
            "armor",
            [(i, hex(u16(r))) for i, r in arr.items()],
            observed,
            summed,
            splits,
            [p[0] for p in pairs],
        ),
    )
    return observed


def armor_trials(vm):
    out = []
    keys = sorted(k for k in vm.by_item if vm.items[k][0x182] == 3)
    for n, j in enumerate(range(0, len(keys), 9)):
        style = n % 2
        arr = {(style, 4 + i): fixture(k) for i, k in enumerate(keys[j : j + 9])}
        out.append([style, [hex(u16(b)) for b in arr.values()], armor_check(vm, arr, style, STATS)])
    mixed = []
    for rarity, upgrade, left, right, stats, ratio in product(
        (2, 3, 5), (0, 30), range(3), range(3), ([1] * 7, [200] * 7), (0.75, 1.0)
    ):
        pieces = PEACE + (0x2B98, 0x7B72)
        arr = {}
        for i, k in enumerate(pieces):
            b = fixture(k, rarity=rarity, plus=upgrade, lines=[(0x40D3, 19)])
            b[0x31:0x33] = bytes((left, right))
            arr[0, 4 + i] = b
        row = armor_check(vm, arr, 0, stats, [ratio] * 17)
        mixed.append([rarity, upgrade, left, right, stats[0], ratio, row])
    return [out, mixed]


def scroll_value(vm, b):
    r = vm.items[u16(b)]
    x, y = coordinate(vm, b[:20] + bytes(4) + b[24:])

    def growth(off):
        return u16(vm.rates[min(x, 210)], off) + u16(
            vm.rates[min(y, vm.ceiling + vm.plus_offset)], off + 2
        )

    a = max(1, i32(r, 0x10) + growth(0x3E) * max(0, i32(r, 0xD4)) // 1000)
    d = max(1, i32(r, 0x50) + growth(0x42) * u32(r, 0xF8) // 1000)
    return a & 0xFFFF, d


def scroll_trials(vm):
    out = []
    for k in vm.scrolls:
        for level, plus, rarity, flags, fam in product(
            (1, 100, 180, 200, 255), (0, 30, 130), (0, 4, 5), (0, 0x40000, 0x200000), (0, 999999)
        ):
            b = fixture(k, level, rarity, plus, fam=fam, flags=flags)
            initialize(vm, {(0, 15): b})
            a, d = scroll_value(vm, b)
            got = run_scroll(vm)
            check(
                got == [[a, a], d] and all(args(vm, 0x24 + i * 64) == [a, a] for i in range(6)),
                ("scroll base", hex(k), level, plus, rarity, flags, fam, a, d, got),
            )
            out.append([hex(k), level, plus, rarity, flags, fam, a, d])
    return out


def other_scroll(vm):
    check(set(vm.scroll_paths.values()).issubset(FOREIGN), "known paths")
    active = 0xF9DD
    other = 0xD280
    rows = []
    chosen = {}
    for alias, group in vm.effects.items():
        b = fixture(0xE604, 180, 4, 0, lines=[(alias, 17)])
        initialize(vm, {(1, 15): b})
        flat = run_scroll(vm)
        got = entries(vm)
        expected = model(vm.groups, [(group, 17)] if group in FOREIGN else [])
        check(
            got == expected and flat == [[0, 0], 0],
            ("other scroll", hex(alias), hex(group), got, expected),
        )
        if got:
            chosen[hex(alias)] = hex(group)
    for alias, style, line, enable, disable in product(
        (*vm.scroll_paths, other), (0, 1), range(7), (0, 127), (0, 1)
    ):
        lines = [(0xFFFFFFFF, 0)] * 7
        lines[line] = (alias, 19)
        b = fixture(0xE604, 180, 4, 0, lines=lines, mask=enable)
        a = fixture(0xE604, 180, 4, 0, lines=[(active, 11)])
        initialize(vm, {(style, 15): a, (style ^ 1, 15): b}, style, disable=disable)
        flat = run_scroll(vm)
        initial = [] if disable else [(vm.effects[active], 11)]
        if alias in vm.scroll_paths:
            initial.append((vm.effects[alias], 19))
        got = entries(vm, style)
        check(
            got == model(vm.grp, initial) and not entries(vm, style ^ 1) and flat == [[82, 82], 45],
            ("scroll line", hex(alias), style, line, enable, disable, got, initial),
        )
        rows.append([hex(alias), style, line, enable, disable, got])
    return dict(
        aliases_tested=len(vm.effects),
        accepted=chosen,
        groups=sorted(set(chosen.values())),
        lines=len(rows),
        controls=[r for r in rows if r[0] in ("0xd280", "0xf9dd") and r[1:4] == [1, 6, 0]],
    )


def full_matrix(vm):
    from sets import rewards, tables

    sets, table, grp = tables(vm)
    stats = [100, 25, 50, 200, 130, 25, 82]
    # Requirements use +14. Scaling uses the second copy at +34.
    rows = []
    for style, bank, count, reduced, plus, scroll, filled, held in product(
        (0, 1),
        (0, 1),
        (3, 4, 5),
        (False, True),
        (False, True),
        (False, True),
        (False, True),
        (0, 1),
    ):
        arr = {(0, 0): fixture(0x9F24), (1, 0): fixture(0x39D9)}
        if filled:
            for idx, key in ((1, 0xF49C), (2, 0xF68C), (3, 0x54EF), (13, 0x32A1)):
                arr[style, idx] = fixture(key)
        for j, k in enumerate(PEACE[:count]):
            b = fixture(k, flags=(1 << 19) if plus else 0, lines=[(0x725A, 0)])
            check(all(a >= r for a, r in zip(stats, requirements(vm, b))), ("peace gate", hex(k)))
            arr[bank, 4 + j] = b
        if reduced:
            arr[bank, 9] = fixture(0x2B98, lines=[(0x9A06, 1)])
        if scroll:
            arr[style, 15] = fixture(0xE604, 180, 4, 0, lines=[(0xF9DD, 11)])
        initialize(vm, arr, style, stats, held=held)
        levels = [200] * count
        earned = rewards(sets[0x725A], levels, plus * count, reduced, table, style != bank)
        rerun = style != bank and style == 1 and count + reduced >= 5
        out, observed = together(vm)
        n = vm.history.count(0x314F80)
        check(
            n == 1 + rerun and vm.peek(STATE + 0x7D1, 1) == b"\0",
            ("loop count", style, bank, count, reduced, n, entries(vm, style), entries(vm, bank)),
        )
        expected = []
        for j, slot in enumerate((0, 1, 2, 3, 13, 16)):
            b = arr.get((style, slot))
            if b:
                rec = predict(vm, b, stats, forced=0x2A if slot == 0 and rerun else None)
                base = rec[-2:]
            else:
                base = [0, 0] if slot == 13 else [25, 25]
            keep = scroll and (not rerun or (slot == 13 and b is None))
            expected.append([x + 82 * keep for x in base])
        check(
            expected == observed,
            (
                "overwrite",
                style,
                bank,
                count,
                reduced,
                plus,
                scroll,
                filled,
                held,
                expected,
                observed,
            ),
        )
        expected_groups = (
            ([(0x38BA, 1)] if reduced and style == bank else [])
            + ([(0xE16D, 11)] if scroll else [])
            + earned
        )
        check(
            entries(vm, style) == model(grp, expected_groups),
            ("set groups", entries(vm, style), expected_groups),
        )
        rows.append(
            [
                style,
                bank,
                count,
                reduced,
                plus,
                scroll,
                filled,
                held,
                n,
                out,
                observed,
                entries(vm, style),
            ]
        )
    for off, on in zip(rows, rows[4:]):
        if off[5]:
            continue
        check(
            on[5]
            and off[:5] == on[:5]
            and on[6:9] == off[6:9]
            and on[9] == [off[9][0] + 45, *off[9][1:]],
            "defense +45",
        )
    return rows


def main():
    vm = Lab()
    bind(vm)
    matrix = full_matrix(vm)
    print("matrix", len(matrix), Counter(r[8] for r in matrix), flush=True)
    cross = other_scroll(vm)
    print(
        "whitelist",
        cross["aliases_tested"],
        len(cross["accepted"]),
        len(cross["groups"]),
        cross["lines"],
        flush=True,
    )
    data = scroll_trials(vm)
    print("scroll", len(data), [x for x in data if x[1:6] == [180, 0, 4, 0, 0]], flush=True)
    a, b = armor_trials(vm)
    print("armor", len(a), len(b), flush=True)
    write(
        "equipment.json",
        dict(
            scope="Assembly from the first 315f90 call at 317614 up to 31769c exclusive. Synthetic item records. No claim of live activation, subsequent clamping or inventory legality.",
            armor_catalog=a,
            armor_mixed=b,
            armor_prefix="rank plus left right all_attributes ratio".split(),
            armor_vector=["defense", "aux_218", "weight", "aux_21c"] + [hex(v) for v in STATS_OUT],
            scroll_columns="key level plus rank flags familiarity attack defense".split(),
            scrolls=data,
            whitelist=list(map(hex, FOREIGN)),
            foreign=cross,
            pass_columns="active set_bank pieces reduction plus scroll filled held passes totals six_pairs groups".split(),
            passes=matrix,
            repeat_calls=sum(r[8] == 2 for r in matrix),
        ),
    )
    write("equipment-native.json", vm.receipt())


if __name__ == "__main__":
    main()
