"""Distinguish the amounts in a hit packet from current and maximum resource changes."""

from itertools import product

from lab import check, p32, write
from machine import PACKET, Lab, f, fl, q
from placed_enemy import OPPONENT, A
from status_factory import permit, pointer
from vitals import bind

H = OPPONENT + 0x38
K = OPPONENT + 0x98
P = PACKET
C = A + 0x12000
V = A + 0x11900
OBJ = A + 0x15000


def setup(vm):
    bind(vm)
    for a in (
        0xA97698,
        0x6F9088,
        0x9324B4,
        0x699534,
        0x3F1F5C,
        0x18A254,
        0x18A34C,
        0x18A384,
        0xA68AD4,
        0xA68AEC,
        0x1748F0,
        0x3F29E8,
        0x6A50C,
        0x6172D4,
        0x25FBB4,
        0x32F444,
        0x32F458,
        0x2289B54,
        0x1B2B35C,
    ):
        permit(vm, a)
    vm.allow(0x1AFD058, 0x1AFD068, "minimum Ki reduction")
    vm.allow(0x934733, 0x9347D4, "hit packet current and maximum Ki")
    vm.put(P + 0x1C8, q(A))
    vm.put(OPPONENT, q(A))
    vm.put(K + 8, q(OPPONENT))
    vm.put(A + 0x3A0, q(OPPONENT))
    vm.put(V, q(A) + q(C))
    vm.put(C, q(OBJ))
    vm.put(C + 0xE0, q(A))
    vm.put(C + 0xE8, q(OBJ + 0x1000))
    vm.put(OBJ + 0x1020, q(OBJ + 0x1100))
    vm.put(OBJ + 0xC0, q(0x32F444))


def hp(vm, maximum, current, flat, factor, request, keep, spent):
    vm.put(H + 0x10, p32(spent))
    vm.put(H + 0x18, q(maximum) + q(current) + q(flat))
    vm.put(H + 0x38, f(factor))
    vm.put(H + 0x40, q(0))
    vm.run(0x6F9118, rcx=H)
    cap = vm.reg_get("rax")
    limit = (
        min(maximum, max(1, min(maximum - flat, int(fl(maximum * fl(factor)))))) if maximum else 0
    )
    check(cap == limit, ("HP cap", maximum, flat, factor, cap, limit))
    args = dict(rcx=H, rdx=request, r8=keep, r9=0)
    if spent or (current <= request and not (current > 0 and keep)):
        vm.run(0xA97698, **args)
        check(pointer(vm, H + 0x40) == (0 if spent else request), "rejected or zeroed")
    else:
        vm.run(0xA97698, 0x6F90C2, stop_sp_delta=-0xE8, **args)
    actual = pointer(vm, H + 0x20)
    state = vm.val(H + 0x10)
    expected = current if spent else min(cap, max(current - request, 1 if keep and current else 0))
    check(
        actual == expected and state == int(spent or actual == 0),
        ("HP spend", args, current, actual, expected, state),
    )
    return [maximum, current, flat, factor, request, keep, spent, cap, actual, state]


def ki(vm, cur, maximum, loss, old, debt, floor, mode=0):
    vm.put(K + 0x14, f(cur) + f(maximum))
    vm.put(K + 0x88, f(old) + f(floor))
    vm.put(A + 0x3B0, q(V if mode else 0))
    vm.put(C + 0xA8, q(1 << 41 if mode in (1, 4) else 0))
    vm.put(C + 0x1060, q(1 << 58 if mode in (2, 3) else 0))
    vm.put(C + 0x1014, f(1.0 if mode in (1, 2, 5) else 0.0))
    vm.run(0x934733, 0x9347D4, r13=P, r15=0, r12=1, xmm12=0.0, xmm13=float(loss), xmm9=float(debt))
    value = vm.fp(K + 0x14)
    accumulated = vm.fp(K + 0x88)
    before = max(0, maximum - old)
    ordinary = cur if mode in (1, 2) else min(before, max(-1000, fl(cur - loss)))
    new = old if debt <= 0 else max(floor, min(maximum, fl(old + debt)))
    available = max(0, maximum - new)
    after = min(available, ordinary) if debt > 0 else ordinary
    result = [cur, maximum, loss, old, debt, floor, mode, value, accumulated, available]
    check((value, accumulated) == (after, new), ("Ki debit", result, after, new))
    return result


def main():
    vm = Lab()
    setup(vm)
    health = [
        hp(vm, 1000, *x)
        for x in product(
            (0, 10, 900, 1000),
            (0, 100, 500),
            (1.0, 0.75, 0.0),
            (0, 1, 10, 50, 1500),
            (0, 1),
            (0, 1),
        )
    ]
    rows = [
        ki(vm, *x)
        for x in product(
            (0.0, 60.0, 100.0),
            (100.0,),
            (0.0, 10.0, 59.5, 80.0, 5000.0),
            (0.0, 15.0),
            (0.0, 10.0, 20.0, 70.0, 200.0),
            (0.0, 45.0),
            range(6),
        )
    ]
    print("health", len(health), "Ki", len(rows), flush=True)
    write(
        "resource-spend.json",
        dict(
            scope="HP caps and the state or current HP write before change notification. Current and maximum Ki through both native debits. No downed or recovery animation.",
            hp_columns="maximum current flat factor request keep spent cap stored dead".split(),
            hp=health,
            ki_columns="current maximum direct previous reduction minimum mode stored accumulated available".split(),
            ki=rows,
        ),
    )
    write("resource-spend-native.json", vm.receipt())


if __name__ == "__main__":
    main()
