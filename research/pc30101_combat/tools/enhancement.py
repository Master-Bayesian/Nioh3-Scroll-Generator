"""Differentiate held-family Attack and Defense from a flat Attack addition."""

from collections import Counter
from itertools import product

from contact_chain import OTHER, sample
from curves import interp
from equipment import INVENTORY, fixture, initialize
from groups import group_rows
from lab import check, u32, write
from machine import BANK, PACKET, STATE, Lab, f, fl, same
from player_packet import bind, make, prepare, release
from stat_builder import BASE
from status_factory import permit


def boost(vm, grade):
    return [fl(fl(0.01) * interp(vm.matrix[k], 0, grade)) for k in (0x1DF9, 0x874A)]


def classify(vm):
    groups = group_rows(vm.ar)
    need = {
        list(groups)[i]: u32(list(groups.values())[i], 0x20) for i in [*range(314, 328), 1116, 1117]
    }
    ids = {}
    for k in vm.by_item:
        row = vm.items[k]
        v = u32(row, 0x58)
        if row[0x182] == 1 and v in need.values():
            ids.setdefault(v, []).append(k)
    check(len(ids) == len(need) == 16, "unresolved family")
    anchors = {k: ids[value][0] for k, value in need.items()}
    columns = []
    for grade in range(15):
        first, second = boost(vm, grade)
        columns.append([grade, first, second])
    print("chart", columns, flush=True)
    checks = Counter()
    for i, (k, subject) in enumerate(anchors.items()):
        other = list(anchors.values())[(i + 1) % 16]
        for style, held in product((0, 1), repeat=2):
            initialize(
                vm,
                {(style, int(not held)): fixture(subject), (style, held): fixture(other)},
                style,
                BASE,
                held=held,
            )
            check(vm.run(0x301894, rcx=INVENTORY) == need[k], "held family")
            for key in anchors:
                for grade in range(15) if key == k else (6,):
                    vm.put(BANK + 0x118, f(0.02) + f(0.01))
                    vm.run(0x6FDB28, rcx=STATE, rdx=key, r8=grade)
                    want = boost(vm, grade) if key == k else (0, 0)
                    for j, x in enumerate((0.02, 0.01)):
                        same(
                            vm.fp(BANK + 0x118 + 4 * j),
                            fl(fl(x) + want[j]),
                            ("enhance", style, held, hex(key), hex(k), grade, j, want),
                        )
                    checks["match" if key == k else "mismatch"] += 1
    return (
        [[hex(k), hex(need[k]), hex(anchors[k]), len(ids[need[k]])] for k in anchors],
        columns,
        checks,
    )


def hits(vm):
    import unicorn as u

    def observe(uc, ip, size, ctx):
        vm.precontact = vm.xmm(10)

    vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=0x6A43D0, end=0x6A43D0)
    rows = []
    base = {}
    for style in (0, 1):
        prepare(vm, style=style)
        baseline = vm.peek(BANK + 0x118, 8)
        check(baseline == bytes(8), "nonzero base values")
        got = make(vm)
        for grade in (-1, 0, 3, 6, 9, 12, 14):
            vm.put(BANK + 0x118, baseline)
            if grade >= 0:
                vm.run(0x6FDB28, rcx=STATE, rdx=0x4674 if style else 0x5197, r8=grade)
            factors = boost(vm, grade) if grade >= 0 else [0, 0]
            check([vm.fp(BANK + 0x118 + 4 * j) for j in range(2)] == factors, "held example")
            for a, b, switch in product((0, 1), repeat=3):
                vm.precontact = None
                ret, out, _, _ = sample(
                    vm,
                    (PACKET + 0x288, bytes([b, a])),
                    (OTHER + 0x11C, f(factors[1] if switch else 0)),
                )
                check(ret == 2, "normal exit")
                check(vm.precontact > 1 and int(vm.precontact) == out[0], "truncation")
                if grade < 0 and not a and not b and not switch:
                    base[style] = vm.precontact
                projected = base[style] * (1 + factors[0] * a) * (1 - factors[1] * b * switch)
                check(
                    abs(projected - vm.precontact) < 0.0004,
                    ("product", style, grade, a, b, switch, projected, vm.precontact),
                )
                rows.append([style, grade, a, b, switch, got[2], *out[:4], vm.precontact])
        release(vm)
    print(
        "hits",
        len(rows),
        [r for r in rows if r[0] == 1 and r[1] in (-1, 6) and r[2] == 1 and r[3] == 1],
        flush=True,
    )
    return rows


def main():
    vm = Lab()
    bind(vm)
    for a in (0x230E004, 0x230DFD4):
        permit(vm, a)
    data, chart, count = classify(vm)
    matrix = hits(vm)
    write(
        "family-bonus.json",
        dict(
            scope="Nonzero prior-pool test across all 16 held categories. Two-side hit grid uses the computed defense cell as input to the target, no claim of a real matched target build.",
            keys=data,
            key_columns=["group", "category", "example", "item_count"],
            gates=count,
            chart=chart,
            hits=matrix,
            columns="style grade plus289 plus288 copy_to_target attack physical elemental total ki physical_before_truncation".split(),
        ),
    )
    write("family-bonus-native.json", vm.receipt())


if __name__ == "__main__":
    main()
