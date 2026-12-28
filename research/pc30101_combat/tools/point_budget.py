"""Probe the progress selectors, reset bounds and separate four-axis account in original code."""

from itertools import product

from lab import check, p32, u32, write
from machine import ACTOR, HANDLE, MANAGER, NODE, PLAYER, SCRATCH, STACK, Lab, q
from status_factory import permit, pointer

MENU = ACTOR
PROFILE = NODE + 0x800
LIMIT = 9_999_999_999_999


def word_list(vm, ptr, n):
    return [vm.val(ptr + 4 * i) for i in range(n)]


def packed(values):
    return b"".join(p32(i) for i in values)


def bind(vm):
    vm.permitted = set()
    vm.constant(0x4EB9D50, q(NODE), "progression")
    vm.put(NODE + 8, q(PROFILE))
    vm.allow(0x118240C, 0x118244D, "paired stage limits")
    for addr in (0x1FD5958, 0x1FD853C, 0x1E59B4):
        permit(vm, addr)
    for a, b in (
        (0x23FE53C, 0x23FE5B4),
        (0x1FF9D46, 0x1FF9DCF),
        (0x1FF68EE, 0x1FF6923),
        (0x1FF6981, 0x1FF69A9),
        (0x1FF6B27, 0x1FF6B57),
        (0x1FF6BC0, 0x1FF6C22),
        (0x1FFA008, 0x1FFA0DA),
        (0x1FF9EC6, 0x1FF9F3A),
        (0x241446F, 0x241449E),
    ):
        vm.allow(a, b, "allocation arithmetic")
    vm.put(MANAGER + 0x98, q(SCRATCH))
    vm.put(SCRATCH, q(SCRATCH + 0x800))
    # Controlled costs test arithmetic in isolation. Index i costs i + 10.
    fee_table(vm, [i + 10 for i in range(751)])


def fee_table(vm, values):
    vm.put(SCRATCH + 0x800, p32(0) + p32(len(values)) + b"".join(q(k) for k in values))


def caps(stage):
    return (
        (250, 99)
        if stage <= 2
        else (450, 150)
        if stage == 3
        else (750, 200)
        if stage in (4, 5)
        else (250, 150)
    )


def probe_caps(vm):
    matrix = []
    for stage in range(256):
        level = vm.run(0x118240C, rcx=stage)
        attr = vm.run(0x1182430, rcx=stage)
        check((level, attr) == caps(stage), "progression cap")
        vm.put(PROFILE + 0x45, bytes([stage]))
        stored = []
        for size in (level - 1, level, level + 1):
            vm.run(0x241446F, 0x241449E, rcx=HANDLE, rdx=size, r8=1)
            val = vm.val(PLAYER + 0x6A60)
            check(val == min(level, size), "setter")
            stored.append(val)
        matrix.append([stage, level, attr, stored])
    check([u32(vm.image.at(0x3F05070 + 4 * i, 4)) for i in range(7)] == [5] * 7, "reset table")
    return matrix


def origin(vm, stage, level, attrs, floors):
    vm.put(MENU + 0x3E8, p32(level) + packed(attrs))
    vm.put(PLAYER + 0x6A60, p32(level))
    vm.put(PLAYER + 0x94, packed(attrs) + packed(floors))
    vm.put(PROFILE + 0x45, bytes([stage]))


def point(vm, idx):
    return [vm.val(MENU + 0x3E8), vm.val(MENU + 0x3EC + 4 * idx)]


def decrease(vm, idx, n, reset=True):
    level, a = point(vm, idx)
    if reset:
        vm.run(0x1FF68EE, 0x1FF691E, rax=idx, rbp=STACK + 0x80, rbx=MENU)
        floor = vm.reg_get("r15d")
        check(vm.reg_get("r13d") == a, "reset draft")
        vm.run(
            0x1FF6981,
            0x1FF69A9,
            r13=a,
            r14=n,
            r15=floor,
            rbp=STACK + 0x80,
            rbx=MENU,
            frame={0xA7: q(idx)},
        )
    else:
        vm.run(0x1FF6B27, 0x1FF6B54, rax=idx, rbx=MENU)
        floor = vm.reg_get("r14d")
        check(vm.reg_get("r15d") == a, "level draft")
        vm.run(0x1FF6BC0, 0x1FF6C22, r15=a, rdi=n, r14=floor, rbx=MENU, r13=idx)
    delta = min(n, a - floor)
    check(
        a >= floor and point(vm, idx) == [level - delta, a - delta],
        ("refund", floor, delta, a, level, idx),
    )
    return delta


def increase(vm, idx, n):
    lvl, a = point(vm, idx)
    original = vm.val(PLAYER + 0x6A60)
    vm.run(0x1FF9D46, 0x1FF9DA7, rbx=MENU, rax=idx, r12=0, r13=1, r14=n, r15=original)
    gain = vm.reg_get("edi")
    if gain:
        vm.run(0x1FF9DAF, 0x1FF9DCF, rbx=MENU, r10=lvl, rdi=gain, rsi=idx)
        check(point(vm, idx) == [lvl + gain, a + gain], "additive award")
    return gain


def refund_grid(vm):
    out = []
    for stage, idx, floor, n in product((0, 3, 4, 5), range(7), (5, 6, 8), (1, 10, 100)):
        limit, cap = caps(stage)
        for free in (0, 1, 5):
            dst = (idx + 1) % 7
            initial = [10] * 7
            initial[idx] = 18
            initial[dst] = cap - free
            mins = [5] * 7
            mins[idx] = floor
            level = sum(initial) - sum(mins) + 1
            check(level <= limit, "bound")
            origin(vm, stage, level, initial, mins)
            sub = decrease(vm, idx, n)
            added = increase(vm, dst, n)
            check(sub == min(n, 18 - floor) and added == min(sub, free), "floor and cap")
            left = increase(vm, idx, 100)
            check(left == sub - added and not increase(vm, idx, 1), "original level")
            now = word_list(vm, MENU + 0x3EC, 7)
            check(
                sum(now) == sum(initial) and vm.val(MENU + 0x3E8) == level, "allocation invariant"
            )
            out.append([stage, idx, floor, n, free, sub, added, left])
    examples = []
    for floor in (5, 6, 7):
        origin(vm, 4, 35, [7, 10, 10, 10, 10, 10, 10], [floor] + [5] * 6)
        examples.append([floor, decrease(vm, 0, 10), point(vm, 0)])
    check(examples == [[5, 2, [33, 5]], [6, 1, [34, 6]], [7, 0, [35, 7]]], "actor specific floor")
    return out, examples


def purchase(vm, idx, n, available, used):
    vm.put(PLAYER + 0x10, q(available))
    vm.put(MENU + 0x430, q(used))
    vm.run(0x1FFA008, 0x1FFA0AE, rbx=MENU, rax=idx, rdi=n, r12=0)
    gain = vm.reg_get("r11d")
    if gain:
        vm.run(
            0x1FFA0BA,
            0x1FFA0DA,
            rbx=MENU,
            r15=idx,
            rsi=vm.reg_get("rsi"),
            r8=vm.reg_get("r8d"),
            r11=gain,
        )
    return gain, pointer(vm, MENU + 0x430)


def buy_grid(vm):
    out = []
    for stage, idx, below, free, margin in product(
        (2, 3, 4), range(7), (0, 1, 10), (0, 1, 10), (-1, 0, 1)
    ):
        limit, cap = caps(stage)
        level = limit - below
        attrs = [10] * 7
        attrs[idx] = cap - free
        origin(vm, stage, level, attrs, [5] * 7)
        price = level + 10
        count, cost = purchase(vm, idx, 10, 500 + price + margin, 500)
        check(
            count == int(below > 0 and free > 0 and margin >= 0) and cost == 500 + price * count,
            "affordability",
        )
        check(point(vm, idx) == [level + count, attrs[idx] + count], "add draft")
        delta = decrease(vm, idx, 100, False)
        check(
            count == delta
            and pointer(vm, MENU + 0x430) == 500
            and point(vm, idx) == [level, attrs[idx]],
            "undo limit",
        )
        out.append([stage, idx, below, free, margin, count])
    for margin in (-1, 0, 1):
        origin(vm, 4, 673, [129] * 7, [6] * 7)
        count, cost = purchase(vm, 3, 10, LIMIT + 1000, LIMIT - 683 + margin)
        check(count == int(margin <= 0), "spend ceiling")
    return out


def extra(vm):
    data = []
    for total, n in product((0, 1, 999, 1000, 1999, 2000, 2999, 3000, 3999, 4000), (0, 1, 10, 100)):
        vm.put(PLAYER + 0x5E90, p32(total))
        vm.run(0x23FE53C, rcx=HANDLE, rdx=n)
        cost = vm.reg_get("rax")
        check(
            cost
            == sum(3_000_000_000 * (1 + i // 1000) for i in range(total, min(4000, total + n))),
            "extra expense",
        )
        data.append([total, n, cost])
    shares = []
    vm.put(MENU + 0x454, p32(0))
    for idx, a, left, n in product(
        range(4), (0, 899, 900, 950, 999), (1, 9, 11, 100), (1, 10, 100)
    ):
        now = [101, 112, 123, 134]
        now[idx] = a
        vm.put(PLAYER + 0x5E90, p32(sum(now) + left))
        vm.put(MENU + 0x40C, packed(now))
        vm.run(0x1FF9EC6, 0x1FF9F3A, rbx=MENU, r15=idx, rdi=n, r12=0)
        gain = min(left, 1000 - a, n)
        now[idx] += gain
        check(
            word_list(vm, MENU + 0x40C, 4) == now and vm.run(0x1FD853C, rcx=MENU) == left - gain,
            "separate allocation",
        )
        shares.append([idx, a, left, n, gain])
    return data, shares


def main():
    vm = Lab()
    bind(vm)
    matrix = probe_caps(vm)
    print("caps", matrix[:7], flush=True)
    refunds, examples = refund_grid(vm)
    print("refund", len(refunds), examples, flush=True)
    purchases = buy_grid(vm)
    print("buy", len(purchases), flush=True)
    prices, shares = extra(vm)
    print("extra", len(prices), len(shares), flush=True)
    write(
        "point-budget.json",
        dict(
            scope="Synthetic progression bytes and draft states. Menu arithmetic after command choice. Controlled level expense table (level plus ten). Real separate four-axis prices. No UI, save, progression mapping or live acceptance.",
            caps=matrix,
            refund_columns="progress index floor step space refunded transferred restored".split(),
            refunds=refunds,
            examples=examples,
            buy_columns="progress index levels_left space funds_margin amount_bought".split(),
            purchases=purchases,
            extra_prices=prices,
            extra_columns="index initial available step transferred".split(),
            extra=shares,
        ),
    )
    write("point-budget-native.json", vm.receipt())


if __name__ == "__main__":
    main()
