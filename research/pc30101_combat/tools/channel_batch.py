"""Compare simultaneous and staggered registration of the four primary states."""

from itertools import combinations

from channel_contact import TARGET, H, advance_target, fresh, lookup, strike
from confusion import TYPES, award, setup, state
from lab import check, write
from machine import fl, q, same


def run(vm, p, groups, i=2):
    key = fresh(vm, i=i, coating=None, profile=p)
    vm.put(H, q(TARGET))
    seq = []
    active = set()
    for group in groups:
        for k in group:
            award(vm, k)
            active.add(k)
        z = advance_target(vm, 0.0)
        raw = state(vm)
        n = raw[-1]
        check(n == len(active), "primary count")
        values = strike(vm, *lookup(vm, key))[4][:3]
        seq.append([list(group), raw, z[1], values])
        tier = max(1, n - 1)
        check(
            raw[0][-1][1:]
            == [1 if n > 1 else 0xFFFFFFFF, 100.0 if n > 1 else 0.0, 100.0, 0, 0, 0, tier],
            "tier lifecycle",
        )
        for channel in raw[0]:
            if channel[0] in active:
                check(channel[4:7] == [1, int(n > 1), 0], "consumed active channel")
        same(z[1][1], fl((0.0, 1.0, 1.4, 1.7, 1.7)[n]), "combined effect")
        advance_target(vm, 1.0)
    return seq


def main():
    vm, stage, p = setup()
    tests = [(combo,) for size in (2, 3, 4) for combo in combinations(TYPES, size)]
    tests += [((1,), (2, 22)), ((2, 22), (0, 1)), ((1,), (0, 2, 22)), ((2,), (1,), (0, 22))]
    rows = [(i, groups, run(vm, p, groups, i)) for i in (2, 3) for groups in tests]
    from scene_weapons import load_record

    controls = load_record("confusion")
    expected = {}
    for i, order, series in controls["rows"]:
        for n, x in enumerate(series):
            which = (i, tuple(sorted(order[: n + 1])))
            old = expected.setdefault(which, x[3:])
            check(old == x[3:], "prefix order")
    for i, groups, series in rows:
        active = set()
        for group, entry in zip(groups, series, strict=True):
            active.update(group)
            check(
                expected[i, tuple(sorted(active))] == entry[2:],
                "equivalent immediate factors and packet",
            )
    write(
        "channel-batch.json",
        dict(
            scope="Two builds. Same-call original registration versus sequential decisions with single-unit gaps. Compare immediate factors and following strike only.",
            columns="family groups series".split(),
            series="group state factors packet".split(),
            rows=rows,
        ),
    )
    write("channel-batch-native.json", vm.receipt())
    write("channel-batch-placement-native.json", stage.receipt())
    print("PASS", len(rows), len(expected))


if __name__ == "__main__":
    main()
