"""Verify skill price schedules and the existing-group balance test independently of learning eligibility."""

from collections import Counter

from lab import check, p32, u16, u32, write
from machine import HANDLE, Lab
from resources import extras
from snapshot_budget import place, read, setup
from status_factory import permit


def enable(vm):
    setup(vm)
    extras(vm)
    for k in (
        0x31B788,
        0x3F049C,
        0x3F045C,
        0x3F03B0,
        0x3F0318,
        0x3F02B8,
        0x3F035C,
        0xADDE4C,
        0x1B7AA56,
    ):
        permit(vm, k)
    for a, b in (
        (0x1AECC40, 0x1AECC60),
        (0x3185E8, 0x31861D),
        (0x318572, 0x318574),
        (0x1B5D06E, 0x1B5D078),
    ):
        vm.allow(a, b, "price and optional budget check")


def gate(vm, group, skill, old, new):
    return vm.run(0x3185E8, 0x318574, rbx=HANDLE, rbp=group, rsi=skill, r15=old, r14=new)


def main():
    vm = Lab()
    enable(vm)
    skills = {}
    for j, r in enumerate(vm.ar.rows(351, 196)):
        key = u16(r, 0x18)
        if not key:
            continue
        group = u32(r, 0x40)
        cap = u16(r, 0xA2)
        cost = [u32(r, 0x44 + 4 * i) for i in range(3)]
        check(key not in skills and vm.run(0x31B788, rcx=key) == group, "group binding")
        skills[key] = [j, group, cap, cost]
    print(
        len(skills),
        Counter(v[1] for v in skills.values()).most_common(14),
        Counter(v[2] for v in skills.values()).most_common(10),
        Counter(tuple(v[3]) for v in skills.values()).most_common(14),
        flush=True,
    )
    checks = 0
    for key, (j, group, cap, cost) in skills.items():

        def total(n):
            return sum(cost[: min(n, cap)])

        for first, last in ((0, 1), (1, 2), (2, 3), (3, 4), (0, 3), (2, 2), (3, 0)):
            got = vm.run(0x3F03B0, rcx=key, rdx=first, r8=last)
            check(
                got == ((total(last) - total(first)) & 0xFFFFFFFF),
                ("price", j, group, first, last, got, cost),
            )
            checks += 1
    histogram = Counter((group, cost[0]) for j, group, cap, cost in skills.values())
    check(len(skills) == 1190 and all(row[2] == 1 for row in skills.values()), "rule population")
    groups = {}
    for key, (j, group, cap, cost) in skills.items():
        if cap and group:
            groups.setdefault((group, cost[0]), key)
    bound = []
    for (group, price), key in sorted(groups.items()):
        c = skills[key][3][0]
        place(vm, 0, [p32(group) + p32(20 + c) + p32(20)])
        if not c:
            check(gate(vm, group, key, 0, 1) == 0 and gate(vm, group, key, 1, 0) == 0, "zero cost")
            continue
        values = []
        for fn, amount, expect in (
            (0x3F0318, -3, 0),
            (0x3F02B8, 99, 20 + c),
            (0x3F0318, 20, 20),
            (0x3F02B8, 1, 21),
            (0x3F02B8, -1, 20),
            (0x3F0318, 19, 19),
        ):
            vm.run(fn, rcx=group, rdx=amount & 0xFFFFFFFF)
            check(read(vm, 0, group) == [20 + c, expect], "spend")
            status = gate(vm, group, key, 0, 1)
            check(status == (0 if expect <= 20 else 2), ("gate", group, key, c, expect, status))
            check(gate(vm, group, key, 1, 0) == 0, "negative cost")
            values.append([expect, status])
        bound.append([group, hex(key), c, values])
    check(
        len(bound) == 6
        and checks == 8330
        and sum(v for (g, c), v in histogram.items() if c) == 632,
        "price coverage",
    )
    print("pass", checks, len(bound), bound[:1], flush=True)
    write(
        "skill-budget.json",
        dict(
            scope="One group lookup per keyed rule. Bounded price queries including over-cap controls. Optional existing-budget comparison only, after earlier eligibility checks.",
            prices=checks,
            counts=[[g, c, n] for (g, c), n in sorted(histogram.items())],
            columns="row group max_rank first_three_price_fields".split(),
            skills={hex(k): v for k, v in skills.items()},
            examples=bound,
        ),
    )
    write("skill-budget-native.json", vm.receipt())


if __name__ == "__main__":
    main()
