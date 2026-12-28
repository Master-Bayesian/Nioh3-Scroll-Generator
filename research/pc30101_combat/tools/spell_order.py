"""Find tied slots and reversed spell power under explicit level windows. Synthetic points."""

from collections import defaultdict

from core_keys import WATER, assign, query
from lab import check, u16, write
from machine import Lab
from spell_packet import attack_row, bind, strike

A, B = 0xA688, 0x2E00


def components(vm):
    # Recheck both additive axes with the actual ranking and item readers.
    x = []
    for lv in range(1, 201):
        assign(vm, [(2, A, lv, 5, 0)])
        row = query(vm, WATER)
        x.append(row[4])
        check(row[2] == lv + 9, "level")
    y = []
    for n in range(101):
        assign(vm, [(2, B, 200, 5, n)])
        row = query(vm, WATER)
        y.append(row[4] - x[-1])
        check(row[3] == n, "upgrade")
    check(x == [u16(r, 70) + u16(vm.rates[0], 72) for r in vm.rates[10:210]], "level component")
    check(y == [u16(r, 72) - u16(vm.rates[0], 72) for r in vm.rates[:101]], "plus component")
    return x, y


def grid(x, y, lo, hi, start, end):
    groups = defaultdict(list)
    for level in range(lo, hi + 1):
        for plus in range(start, end + 1):
            score = level + 9 + 10 * min(99, plus) + 3 * max(plus - 99, 0)
            groups[score].append([x[level - 1] + y[plus], level, plus, score])
    ties = []
    lost = []
    best = None
    for score, lines in sorted(groups.items()):
        low, high = min(lines), max(lines)
        if high[0] > low[0]:
            ties.append([high[0] - low[0], low, high])
        if best and best[0] > low[0]:
            lost.append([best[0] - low[0], low, best])
        if not best or best < high:
            best = high
    return dict(
        window=[lo, hi, start, end],
        pairs=sum(map(len, groups.values())),
        scores=len(groups),
        ties=len(ties),
        inversions=len(lost),
        largest_tie=max(ties, default=None),
        largest_inversion=max(lost, default=None),
    )


def probe(vm, case):
    if not case:
        return None
    gap, lower, higher = case
    a = (A, lower[1], 5, lower[2])
    b = (B, higher[1], 5, higher[2])
    hits = []
    for order in ([a], [b], [a, b], [b, a]):
        slots = [(j + 2, *p) for j, p in enumerate(order)]
        assign(vm, slots)
        out = strike(vm, 225, 1952, attack_row(vm, 520))
        hits.append([*out["selected"][:2], out["selected"][4], out["raw"], out["hit"][2]])
    check(
        hits[0][2] == lower[0] and hits[1][2] == higher[0] and higher[0] - lower[0] == gap,
        "independent items",
    )
    check(
        hits[2] == hits[0]
        and (hits[3] == hits[1] if lower[3] == higher[3] else hits[3][1:] == hits[0][1:]),
        "swap outcome",
    )
    return hits


def main():
    vm = Lab()
    bind(vm)
    x, y = components(vm)
    rows = []
    for dims in (
        (1, 200, 0, 100),
        (150, 200, 0, 30),
        (180, 200, 0, 30),
        (190, 200, 0, 30),
        (180, 200, 25, 30),
        (180, 200, 90, 100),
        (190, 200, 90, 100),
        (197, 200, 99, 100),
        (200, 200, 0, 100),
    ):
        item = grid(x, y, *dims)
        for key in ("largest_tie", "largest_inversion"):
            item[key + "_contacts"] = probe(vm, item[key])
        rows.append(item)
    print([(r["window"], r["largest_tie"], r["largest_inversion"]) for r in rows], flush=True)
    write(
        "spell-order.json",
        dict(
            scope="One diagnostic rarity, R5. Stage input 4, no bit 21, fixed hand and receiver. Row windows are mathematical restrictions only. Ties count distinct scores with a spread. Inversions count distinct scores with at least one loss to a strictly lower score.",
            level_base=x,
            plus_increment=y,
            window_labels="level_min level_max plus_min plus_max".split(),
            pair_fields="gap lower_power higher_power".split(),
            item_fields="component level plus score".split(),
            order="first_only second_only first_then_second second_then_first".split(),
            columns="winning_slot score component raw hit".split(),
            windows=rows,
        ),
    )
    write("spell-order-native.json", vm.receipt())


if __name__ == "__main__":
    main()
