"""From base spirit and one-time floor award to a full seven-axis redistribution."""

from itertools import product

from lab import check, digest, p32, u32, write
from machine import HANDLE, PLAYER, SCRATCH, STACK, Lab, q
from motion_source import directory, name_reference
from point_budget import (
    LIMIT,
    MENU,
    bind,
    caps,
    decrease,
    increase,
    origin,
    purchase,
    word_list,
)
from status_factory import permit, pointer

SPIRITS = 0x36000000


def fees(vm):
    ref = name_reference()[0x345C]
    idx = directory(vm.ar).index(ref)
    b = vm.ar[idx]
    check(idx == 1048 and u32(b, 4) == 1001, "current fee schedule")
    size = u32(b, 4)
    check(len(b) == 8 + 8 * size and size > 750, "expense rows")
    values = [int.from_bytes(b[j : j + 8], "little") for j in range(8, len(b), 8)]
    vm.put(SCRATCH + 0x800, b)
    checks = []
    for i in range(751):
        vm.run(0x1E59B4, rcx=SCRATCH, rdx=i)
        check(values[i] == vm.reg_get("rax"), "expense agreement")
        if i in (0, 1, 2, 20, 100, 249, 250, 449, 450, 576, 639, 749, 750):
            checks.append([i, values[i], sum(values[1:i])])
    print("expenses", idx, size, checks, flush=True)
    return values, dict(resource=idx, count=size, sha256=digest(b), cases=checks)


def award(vm):
    rows = vm.ar[574]
    vm.resource(SPIRITS, 0x3F0, rows, 256, 0x24, 4, 149)
    for addr in (0x58511C, 0x585224, 0x5852B0, 0x23EB43C):
        permit(vm, addr)
    keys = [u32(rows, 8 + j * 256 + 36) for j in range(u32(rows, 4))]
    check(len(keys) == len(set(keys)) == 58 and 0 not in keys, "known cached spirits")
    out = []
    for j, k in enumerate(keys + [65535]):
        bits = u32(rows, 8 + j * 256 + 252) if j < len(keys) else 0
        target = [5] * 7
        if j < len(keys):
            target[3 if bits & 1 else 4] += 1
        vm.put(PLAYER + 0x94, p32(5) * 14)
        vm.put(PLAYER + 0xD4, p32(k) + p32(0))
        for _ in range(2):
            vm.run(0x23EB43C, rcx=HANDLE)
            actual = word_list(vm, PLAYER + 0xB0, 7)
            check(
                actual == target == word_list(vm, PLAYER + 0x94, 7) and vm.val(PLAYER + 0xD8) == 1,
                ("one-time award", k, bits, target, actual),
            )
        out.append([k, bits, actual])
    vm.put(PLAYER + 0xD4, p32(keys[0]))
    vm.run(0x23EB43C, rcx=HANDLE)
    check(
        word_list(vm, PLAYER + 0xB0, 7) == [5] * 7 and word_list(vm, PLAYER + 0x94, 7) == [5] * 7,
        "failed lookup consumed first award",
    )
    from stat_builder import BACKPACK, SHARED

    vm.buffer(SHARED, 0x1000)
    vm.buffer(BACKPACK, 0x240000)
    vm.put(SHARED, q(BACKPACK))
    vm.put(BACKPACK + 0x23B630, b"\xff" * 136)
    vm.constant(0x4EB9DB0, q(SHARED), "empty companion wardrobe")
    for addr in (0x3487A8, 0x1EBCE8):
        permit(vm, addr)
    check(vm.image.at(0x3C9A958, 8) == p32(0) + p32(1), "style iteration")
    candidates = []
    for first, second, prior in (
        (3, 465, 0),
        (465, 3, 0),
        (0, 465, 0),
        (3, 465, 465),
        (465, 3, 3),
        (0, 0, 0),
        (65535, 3, 0),
    ):
        vm.put(PLAYER + 0x94, p32(5) * 14)
        vm.put(PLAYER + 0x100, p32(first) + p32(second))
        vm.put(PLAYER + 0xD4, p32(prior) + p32(0))
        vm.run(0x23EB43C, rcx=HANDLE)
        cached = prior or first or second
        expected = next((a[2] for a in out if a[0] == cached), [5] * 7)
        check(
            vm.val(PLAYER + 0xD4) == cached
            and word_list(vm, PLAYER + 0xB0, 7) == word_list(vm, PLAYER + 0x94, 7) == expected,
            "first nonempty or stored",
        )
        vm.put(PLAYER + 0x100, p32(second) + p32(first))
        vm.run(0x23EB43C, rcx=HANDLE)
        check(
            word_list(vm, PLAYER + 0xB0, 7) == expected and vm.val(PLAYER + 0xD4) == cached,
            "no retroactive bonus",
        )
        candidates.append([first, second, prior, cached, expected])
    vm.candidates = candidates
    print("awards", len(out), out[:2], flush=True)
    return out


def reset(vm, values, level):
    vm.run(0x1FB61F6, 0x1FB6285, rcx=MENU, rbp=STACK + 0x100)
    check(
        vm.val(MENU + 0x140) == 8
        and vm.val(MENU + 0x3E8) == 1
        and vm.val(PLAYER + 0x6A60) == level,
        "reset level",
    )
    base = word_list(vm, PLAYER + 0xB0, 7)
    check(word_list(vm, MENU + 0x3EC, 7) == base, "floor vector")
    refund = 0
    for j in range(1, level):
        if refund + values[j] > LIMIT:
            break
        refund += values[j]
    check(
        pointer(vm, MENU + 0x438) == refund and pointer(vm, MENU + 0x430) == 0,
        ("reset refund", level, refund, pointer(vm, MENU + 0x438)),
    )
    return base, refund


def redistribute(vm, values, progress, level, goal, floor, reverse=False):
    limit, cap = caps(progress)
    check(
        level <= limit
        and len(goal) == len(floor) == 7
        and all(lo <= hi <= cap for lo, hi in zip(floor, goal)),
        "attribute domain",
    )
    check(sum(goal) == sum(floor) + level - 1, "conserved budget")
    origin(vm, progress, level, goal, floor)
    got, refund = reset(vm, values, level)
    check(got == floor, "floor")
    for idx in reversed(range(7)) if reverse else range(7):
        n = goal[idx] - floor[idx]
        while n:
            step = 100 if n >= 100 else 10 if n >= 10 else 1
            check(increase(vm, idx, step) == step, ("full requested step", n, idx))
            n -= step
    check(
        word_list(vm, MENU + 0x3EC, 7) == list(goal) and vm.val(MENU + 0x3E8) == level,
        "reconstitution",
    )
    check(not increase(vm, 0, 1) and pointer(vm, MENU + 0x438) == 0, "no further points")
    return refund


def main():
    from stock import ATTRS

    vm = Lab()
    bind(vm)
    vm.allow(0x1FB61F6, 0x1FB6285, "reset from tracked starting attributes")
    values, report = fees(vm)
    awards = award(vm)
    out = []
    for floor, stage in product(([5, 5, 5, 6, 5, 5, 5], [5, 5, 5, 5, 6, 5, 5]), (2, 3, 4, 5)):
        limit, cap = caps(stage)
        for level in (1, limit - 1, limit):
            points = level - 1
            goal = []
            for i, x in enumerate(floor):
                n = min(points, cap - x)
                goal.append(x + n)
                points -= n
            check(not points, "capacity")
            refunds = [
                redistribute(vm, values, stage, level, goal, floor, rev) for rev in (False, True)
            ]
            check(refunds[0] == refunds[1], "order")
            out.append([stage, level, floor, goal, refunds[0]])
    for goal in ATTRS:
        floor = [5, 5, 5, 6, 5, 5, 5]
        level = sum(goal) - sum(floor) + 1
        refund = redistribute(vm, values, 4, level, goal, floor)
        check(level == 577, "prior projection level")
        out.append([4, level, floor, goal, refund])
    actual = []
    for stage in (2, 3, 4, 5):
        limit, cap = caps(stage)
        for level in (1, 50, limit - 1, limit):
            for n in (1, 10, 100):
                for left in (-1, 0, 1):
                    stats = [10] * 7
                    origin(vm, stage, level, stats, [5] * 7)
                    money = max(0, values[level] + left)
                    count, cost = purchase(vm, 1, n, money, 0)
                    want = int(level < limit and left >= 0)
                    check(
                        count == want and cost == values[level] * want,
                        ("cost gate", stage, level, n, left, count, cost),
                    )
                    check(
                        decrease(vm, 1, 100, False) == want and pointer(vm, MENU + 0x430) == 0,
                        "return charge",
                    )
                    actual.append([stage, level, n, left, count, cost])
    print(len(out), out[-1], len(actual), flush=True)
    write(
        "reset-points.json",
        dict(
            scope="Current expense schedule and tracked base attributes. Spirit award tests cached and fresh IDs with both one-time states. Reset starts at level one and is followed by the redistribution arithmetic. No claim of unlocking progress, available spirits or confirmation.",
            fees=report,
            award_columns="cached type_bits floor".split(),
            award=awards,
            selection=vm.candidates,
            respec_columns="stage level floor goal start_refund".split(),
            respec=out,
            purchase_columns="stage level step cash_margin amount fee".split(),
            purchases=actual,
        ),
    )
    write("reset-points-native.json", vm.receipt())


if __name__ == "__main__":
    main()
