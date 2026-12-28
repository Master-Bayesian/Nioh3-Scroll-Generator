"""Validate item accumulation and tier eligibility using the PC 3.01.01 implementation."""

import json
import struct
from collections import Counter, defaultdict

from groups import (
    SLOT,
    STEP,
    add,
    clear,
    entries,
    group_rows,
    model,
)
from lab import WC, check, p32, u16, u32, write
from machine import ACTOR, SCRATCH, STATE, Lab
from resources import BONUS, extras, set_inputs

REDUCTION = 0x38BA
K = 0xF2CA


def setup(vm):
    extras(vm)
    set_inputs(vm)
    vm.allow(0x1B5CF32)
    vm.allow(0xC41860, 0xC4199D, "narrow overlapping-copy branches")
    # The carrier has no jump-table section here. Route the 3 small copy sizes to
    # their original load-before-store cases, with the dispatch constants declared.
    for n, routine in ((4, 0xC4197A), (8, 0xC4196D), (12, 0xC41943)):
        vm.constant(0x545F050 + 4 * n, p32(routine), f"modeled {n}-byte overlap branch")
    for n in (4, 8, 12, 16, 20, 24):
        fixture = bytes(range(n + 8))
        vm.put(SCRATCH, fixture)
        vm.run(0xC41860, rcx=SCRATCH + 4, rdx=SCRATCH, r8=n)
        check(
            vm.peek(SCRATCH, n + 8) == fixture[:4] + fixture[:n] + fixture[n + 4 :], ("overlap", n)
        )


def tables(vm):
    grp = group_rows(vm.ar)
    sides = {k: u32(b, 8) for k, b in grp.items() if u32(b, 8)}
    markers = defaultdict(list)
    for b in vm.ar.rows(901, 216):
        if u16(b, 2) in sides:
            markers[sides[u16(b, 2)]].append((u16(b), u16(b, 2)))
    workshop = json.loads((WC / "apps/workshop/set-bonuses.json").read_bytes())
    levels = [struct.unpack_from("<5H", r) for r in vm.ar.rows(143, 10, 501)]
    check([list(x) for x in levels] == workshop["level_table"], "level coefficients changed")
    out = {}
    by_row = vm.ar.rows(273, 220, 106)
    for n, r in enumerate(by_row):
        side = u32(r, 4)
        if u32(r, 12) != 1:
            print("excluded descriptor", n, hex(side), u32(r, 12))
            continue
        actual = vm.run(0x314E0C, rcx=BONUS + 0x1A0000, rdx=side)
        check(n == actual, ("set table", n, hex(side), actual))
        check(len(markers[side]) == 1, ("set marker", n, hex(side), markers[side]))
        marker, marker_group = markers[side][0]
        ref = workshop["sets"][str(marker)]
        pieces = [u16(r, 24 + 4 * i) for i in range(7)]
        check(
            bool(u32(r, 16)) == (ref["kind"] == "set")
            and u32(r, 16) == len([k for k in pieces if k]),
            ("members", n, pieces, u32(r, 16), ref["kind"]),
        )
        tiers = []
        for j, off in enumerate(range(52, 220, 24)):
            if not u16(r, off + 8):
                continue
            minimum, flags, key, col, base, slope = struct.unpack_from("<IIIIii", r, off)
            check(flags in (0, 1, 2, 3) and key in grp and 0 <= col <= 4, ("tier", n, j))
            tier = dict(
                pieces=minimum,
                plus_only=bool(flags & 1),
                cross_style=bool(flags & 2),
                reward_group_id=key,
                level_column=col,
                base_value=base,
                scale_per_1000=slope,
            )
            tiers.append((j, tier))
        check(
            ref["tiers"] == [t for j, t in tiers],
            ("tier mismatch", n, hex(marker), tiers, ref["tiers"]),
        )
        out[marker] = dict(
            index=n,
            side=side,
            marker_group=marker_group,
            en=ref["en-US"],
            zh=ref["zh-CN"],
            pieces=pieces,
            kind=ref["kind"],
            tiers=tiers,
        )
    check(len(out) == len(workshop["sets"]) == 103, ("active sets", len(out)))
    return out, levels, grp


def coord(levels, n):
    chars = sorted((x for x in levels if x), reverse=True)
    m = max(1, min(n, len(chars)))
    return sum(chars[:m]) // m if chars else 0


def amount(t, lv, table):
    scale = table[min(lv, 500)][t["level_column"]] * t["scale_per_1000"]
    return t["base_value"] + (abs(scale) // 1000) * (-1 if scale < 0 else 1)


def table_values(vm, sets, table):
    counted = Counter()
    examples = []
    for marker, s in sets.items():
        for idx, t in s["tiers"]:
            a = BONUS + 0x1008 + 220 * s["index"] + 52 + 24 * idx
            counted["tiers"] += 1
            counted["cross_style"] += int(t["cross_style"])
            counted["plus_only"] += int(t["plus_only"])
            for level in (
                0,
                1,
                49,
                50,
                99,
                100,
                149,
                150,
                199,
                200,
                201,
                299,
                300,
                399,
                400,
                499,
                500,
                501,
                65535,
            ):
                x = vm.run(0xA1EFA8, rcx=a, rdx=level)
                check(
                    x == amount(t, level, table),
                    ("amount", marker, idx, level, x, amount(t, level, table)),
                )
                counted["tier_level_checks"] += 1
            if t["cross_style"] or t["reward_group_id"] == K:
                examples.append(
                    [
                        hex(marker),
                        s["zh"],
                        idx,
                        hex(t["reward_group_id"]),
                        t["pieces"],
                        [amount(t, n, table) for n in (1, 150, 200, 300, 500)],
                    ]
                )
    return counted, examples


def slot(style):
    return SLOT + style * STEP


def entry(style):
    return slot(style) + 0xC04


def staged(vm, s, style, levels, plus):
    vm.put(slot(style) + 0x1154, p32(1))
    vm.put(entry(style), struct.pack("<IHHII", s["side"], len(levels), plus, 0, style))
    vm.put(entry(style) + 0x1E, struct.pack("<7H", *(coord(levels, i) for i in range(1, 8))))


def rewards(s, levels, plus, reduced, table, foreign=False):
    pairs = []
    if len(levels) + int(reduced) <= 1:
        return pairs
    for index, t in s["tiers"]:
        if foreign and not t["cross_style"]:
            continue
        n = t["pieces"] - int(reduced)
        if n > (plus if t["plus_only"] else len(levels)):
            continue
        pairs.append((t["reward_group_id"], amount(t, coord(levels, n), table)))
    return pairs


def scenario(vm, s, table, grp, levels, plus, reduction, active, foreign=False, disabled=False):
    clear(vm)
    src = active ^ int(foreign)
    vm.put(ACTOR + 0x2C, p32(active))
    vm.put(STATE + 0x7D0, bytes((int(disabled), 0)))
    staged(vm, s, src, levels, plus)
    initial = []
    for raw in reduction:
        add(vm, REDUCTION, raw, src)
        initial.append((REDUCTION, raw))
    vm.run(0x317D08, rcx=STATE)
    reduced = bool(reduction) and not disabled
    check(vm.val(entry(src) + 8) == int(reduced), "reduction count")
    rec = [] if disabled else rewards(s, levels, plus, reduced, table, foreign)
    for j in (0, 1):
        before = initial if src == j else []
        expected = model(grp, before + (rec if active == j else []))
        got = entries(vm, j)
        check(
            expected == got,
            ("reward", s["zh"], levels, plus, reduction, active, src, j, expected, got),
        )
    signal = foreign and any(k == (0xD7BF if active == 0 else 0xCB4B) for k, v in rec)
    check(
        vm.peek(STATE + 0x7D1, 1) == bytes([int(signal)]), ("signal", s["zh"], foreign, active, rec)
    )
    return rec


def scenarios(vm, sets, table, grp):
    count = Counter()
    for k, s in sets.items():
        for n in range(8):
            levels = [254, 165, 221, 152, 120, 213, 188][:n]
            for plus in sorted({0, n, max(n - 1, 0)}) if s["kind"] == "set" else [0]:
                for reduction in ([], [1]):
                    scenario(vm, s, table, grp, levels, plus, reduction, n % 2)
                    count["local_scenarios"] += 1
        for active in (0, 1):
            for reduction in ([], [1]):
                for n in (1, 4, 6, 7):
                    levels = [200] * n
                    if scenario(vm, s, table, grp, levels, n, reduction, active, foreign=True):
                        count["foreign_producing"] += 1
                    count["foreign_scenarios"] += 1
        for reduction in ([0], [1, 1], [9, 2]):
            scenario(vm, s, table, grp, [200] * 4, 4, reduction, 0)
            count["reduction_edges"] += 1
        scenario(vm, s, table, grp, [200] * 7, 7, [1], 0, disabled=True)
        count["disabled"] += 1
    vm.put(STATE + 0x7D0, bytes(2))
    return count


def main():
    vm = Lab()
    setup(vm)
    sets, table, grp = tables(vm)
    counts, examples = table_values(vm, sets, table)
    print("tier counts", counts, examples, flush=True)
    counts.update(scenarios(vm, sets, table, grp))
    print("scenarios", counts, flush=True)
    write(
        "sets.json",
        dict(counts=counts, boundaries=examples, sets={hex(k): s for k, s in sets.items()}),
    )
    write("sets-native.json", vm.receipt())


if __name__ == "__main__":
    main()
