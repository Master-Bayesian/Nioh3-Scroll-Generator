"""Test the effect of one level before and after a tie, including low-upgrade controls."""

from core_keys import assign
from lab import check, write
from machine import Lab
from shot_bridge import setup, trial

TESTS = (
    (3, 150, 0, 100, 5),
    (3, 150, 0, 140, 1),
    (4, 170, 9, 160, 10),
    (5, 190, 29, 180, 30),
    (5, 200, 29, 190, 30),
    (5, 190, 39, 180, 40),
    (5, 200, 99, 196, 100),
)


def main():
    from core_keys import WATER, query

    vm = Lab()
    setup(vm)
    rows = []
    for grade, la, pa, lb, pb in TESTS:
        a = (0xA688, la, grade, pa)
        b = (0x2E00, lb, grade, pb)
        c = (0x2E00, lb + 1, grade, pb)
        result = []
        for order in ([a], [b], [c], [a, b], [b, a], [a, c], [c, a]):
            assign(vm, [(i + 2, *e) for i, e in enumerate(order)])
            selected = query(vm, WATER)
            hit = trial(vm, 230, 16426, 16948, 225, 1952, 520, True)[-1]
            check(hit[3] == 2 and hit[0] == (2542 + selected[4]) // 2, "input to output")
            result.append([*selected[:2], selected[4], hit[0], hit[4][2]])
        xa, xb, xc, ab, ba, ac, ca = result
        if pa != 99:
            check(
                xa[1] == xb[1] == xc[1] - 1
                and ab == xa
                and ba == xb
                and ac[1:] == xc[1:]
                and ca == xc,
                "low upgrade order",
            )
            check(xb[-1] <= xc[-1] < xa[-1], "hit loss")
        else:
            check(
                xa[1] == xb[1] + 1 == xc[1]
                and ab == xa
                and ba[1:] == xa[1:]
                and ac == xa
                and ca == xc,
                "late upgrade",
            )
        rows.append([grade, la, pa, lb, pb, result])
    print([r[:5] + [[v[-1] for v in r[5]]] for r in rows], flush=True)
    write(
        "spell-swap.json",
        dict(
            scope="Rarity index and stage 4 supplied. All seven arrangements pass through the real spell script and builder with a controlled receiver. No acquisition claim.",
            order="A B B+1 AB BA AB+1 B+1A".split(),
            columns="rarity A_level A_upgrade B_level B_upgrade arrangements".split(),
            result="slot score component input hit".split(),
            rows=rows,
        ),
    )
    write("spell-swap-native.json", vm.receipt())


if __name__ == "__main__":
    main()
