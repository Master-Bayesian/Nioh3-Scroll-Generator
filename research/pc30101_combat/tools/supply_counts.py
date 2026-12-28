"""Replay the current held, prepared and held-equipment quantity lookup on synthetic tables."""

from itertools import permutations, product

from lab import check, p16, p32, write
from machine import Lab, q
from status_factory import permit

HANDLE = 0x4C800000
STOCK = HANDLE + 0x1000
KINDS = {
    "held": (0x927D8, 1500, 232),
    "prepared": (0x1E0AD0, 200, 232),
    "held_equipment": (0x10, 2500, 240),
}
ITEM = 0x10DE


def enable(vm):
    vm.permitted = set()
    for x in (0x7165F0, 0x1BE6E02, 0x2630C8, 0x3029AC):
        permit(vm, x)
    vm.allow(0x7166B4, 0x7166DF, "private stack quantity selector")
    vm.buffer(HANDLE, 0x200000)
    vm.put(HANDLE, q(STOCK))
    for base, n, stride in KINDS.values():
        vm.put(STOCK + base + n * stride, q(n))


def address(k, i):
    base, n, step = KINDS[k]
    check(0 <= i < n, "physical index")
    return STOCK + base + i * step


def store(vm, k, i, item, count, flags):
    a = address(k, i)
    vm.put(a, p16(item) + bytes(2) + p32(count) + bytes(16) + p32(flags))


def number(vm, k):
    return vm.run(0x7165F0, rcx=HANDLE, rdx=k, limit=88000) & 0xFFFFFFFF


def main():
    vm = Lab()
    enable(vm)
    rows = []
    for k in KINDS:
        for i, flags, n in product(
            (0, KINDS[k][1] - 1),
            (0, 0x80, 0x200000, 0x800000, 0xA00000, 0x800080, 0x200080),
            (0, 1, 42, 65535, 65541, 0xFFFFFFFF),
        ):
            store(vm, k, i, ITEM, n, flags)
            want = 1 if flags & 0x800000 else n if flags & 0x200000 else n & 65535
            result = number(vm, ITEM)
            check(result == want, (k, i, flags, n, result, want))
            rows.append([k, i, hex(flags), n, result, result & 65535])
            store(vm, k, i, 0, 0, 0)
    order = []
    for controls in product((None, 0, 6), repeat=3):
        for j, k in enumerate(KINDS):
            n = controls[j]
            store(vm, k, 1, 0 if n is None else ITEM, 0 if n is None else n + j * int(bool(n)), 0)
        win = next((v + j * int(bool(v)) for j, v in enumerate(controls) if v is not None), 0)
        got = number(vm, ITEM)
        check(got == win, ("priority", controls, got, win))
        order.append(
            [[None if v is None else v + j * int(bool(v)) for j, v in enumerate(controls)], got]
        )
    check(number(vm, 0xC389) == 0, "absent")
    for k in KINDS:
        store(vm, k, 1, 0, 0, 0)
    ties = []
    for k in KINDS:
        for a, b in permutations((0, 3, 7), 2):
            store(vm, k, 3, ITEM, a, 0)
            store(vm, k, 4, ITEM, b, 0)
            check(number(vm, ITEM) == a, "first repeated ID")
            ties.append([k, a, b, a])
            store(vm, k, 3, 0, 0, 0)
            store(vm, k, 4, 0, 0, 0)
    check(len(rows) == 252 and len(order) == 27 and len(ties) == 18, "coverage")
    write(
        "supply-counts.json",
        dict(
            scope="Original 7165F0 lookup. Synthetic nonzero item keys and fully allocated containers only. Last column is a projection of low bits, not the shortcut serializer. No storage, casting or consumption claim.",
            kind_layout=KINDS,
            columns="table index flags input quantity low_word".split(),
            rows=rows,
            priority=order,
            ties=ties,
        ),
    )
    write("supply-counts-native.json", vm.receipt())
    print("PASS", len(rows), len(order), len(ties))


if __name__ == "__main__":
    main()
