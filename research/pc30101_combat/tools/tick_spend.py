"""Trace requests from the periodic callback code to the HP write with synthetic actors."""

import json
from itertools import product

import unicorn as u
from lab import RECORDS, check, p32, write
from machine import BANK, STACK, STATE, Lab, f, fl, q
from periodic import MEM, META, TICKS, S, setup
from placed_enemy import CASES, OPPONENT, SESSION, A, prepare
from resource_spend import C, H, V
from status_factory import mirror, permit, pointer
from vitals import limits


def chain(vm):
    setup(vm)
    for a in (
        0x2287BBC,
        0x699744,
        0xB0A1B4,
        0x6FB6B4,
        0x637C4,
        0x699BD0,
        0x698DBC,
        0x698CCC,
        0x1A2234,
        0x18868C,
        0x5391EC,
        0x2001C4,
    ):
        permit(vm, a)
    vm.relocations = {}
    rows = json.loads((RECORDS / "tick-sources.json").read_bytes())["values"]
    vm.armed = {row[0]: row for row in rows}
    for t in TICKS:
        row = vm.armed[t[0]]
        check(row[3:6] == [8193, 900.0, 900.0] and row[-2:] == [0.0, 1.0], "source replay")
        check(mirror(vm, int(row[1], 16), 0xE8) == t[4], "virtual target")
    vm.constant(0x4EADBC8, q(0), "no secondary owner")
    vm.put(SESSION + 0x2690, p32(1))
    vm.put(SESSION + 0x26BF, b"\0")
    vm.put(A + 0xAB94, p32(0xFFFFFFFF))
    vm.put(OPPONENT + 0x2DC0, q(A))
    vm.put(STATE + 0x7C0, q(BANK))
    vm.put(H + 0x38, f(1.0))
    vm.events = []

    def observe(uc, address, size, data):
        vm.events.append([hex(address), vm.reg_get("edx"), vm.reg_get("r8d"), vm.reg_get("r9d")])

    for addr in (0x2287BBC, 0xB0A1B4, 0xA97698, 0x6F90BE):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=addr, end=addr)


def set_site(vm, loc, g):
    vm.put(A + 0x3B0, q(0))
    vm.put(A + 0xB0, q(0))
    prepare(vm, loc, grade=g)
    cap = limits(vm)[0]
    vm.put(STATE + 0x7C0, q(BANK))
    vm.put(A + 0x3B0, q(V))
    vm.put(A + 0xB0, q(META))
    return cap


def spend(vm, t, hp, current, extra, bit, blocked, from_group=False):
    row = vm.armed[t[0]]
    vm.put(S, q(int(row[1], 16)))
    vm.put(S + 0x14, p32(row[3] | 2))
    vm.put(S + 0x20, f(row[4]) + f(row[5]))
    vm.put(S + 0x38, f(row[6]) + f(row[7]))
    vm.put(S + 0xA4, f(row[8]) + f(row[9]))
    vm.put(H + 0x10, p32(0))
    vm.put(H + 0x18, q(hp) + q(current) + q(0))
    vm.put(H + 0x40, q(0))
    if not from_group:
        vm.put(BANK + 0x348, bytes([int(extra)]))
    vm.put(OPPONENT + 0x2DC8, q(bit << 53))
    vm.put(C + 0x1060, q(blocked << 54))
    vm.events.clear()
    name, _, key, target, proc, _, size = t[:7]
    stop_on_store = current == hp or extra or bit or blocked
    end, offset = (0x6F90C2, 0x290) if stop_on_store else (0xB0A453, 0x1A0)
    if blocked:
        end, offset = 0x2287CA1, 0x60
    vm.run(
        0x355B70,
        end,
        rcx=S,
        rdx=MEM,
        xmm2=row[6],
        r9=0,
        stack=STACK - 8,
        stop_sp_delta=-(0x70 + size + offset),
    )
    check(proc in vm.history and vm.fp(S + 0x38) == row[7], "scheduled virtual")
    events = vm.events
    result = pointer(vm, H + 0x20)
    state = vm.val(H + 0x10)
    dispatch = events[0][1]
    debit = events[1][1]
    check(events[0][0] == "0x2287bbc" and events[1][0] == "0xb0a1b4", "ordered calls")
    check(events[1][2:] == ([2, 5] if name == "Poison" else [1, 4]), ("kind", events))
    charged = 0 if blocked else min(current - 1, dispatch) if extra else dispatch
    final = max(int(bool(bit)), current - charged)
    check(
        debit == charged and result == final and state == int(final == 0),
        ("debit", t, current, extra, bit, blocked, events, result, state),
    )
    if debit:
        check(
            events[2][0] == "0xa97698" and events[2][1] == debit and events[2][2] & 255 == bit,
            "HP request",
        )
    check(len(events) == (2 if not debit else 4 if result else 3), "endpoint")
    return [name, current, extra, bit, blocked, dispatch, debit, result, state, hex(end)]


def groups(vm, cap):
    out = []
    for common, poison, fire, tenacity in product((0, 200), (0, 250), (0, 250), (0, 1)):
        vm.put(BANK + 0x348, b"\0")
        vm.put(BANK + 0x2A0, bytes(8))
        vm.put(BANK + 0x2C8, bytes(4))
        for k, value in ((0x1362, tenacity), (0xE166, poison), (0x2EAD, fire), (0x3832, common)):
            if value:
                vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=value, limit=4096)
        values = [vm.fp(BANK + i) for i in (0x2C8, 0x2A0, 0x2A4)]
        check(
            vm.peek(BANK + 0x348, 1) == bytes([tenacity])
            and values == [fl(fl(0.001) * n) for n in (common, poison, fire)],
            ("bank contributions", values),
        )
        for t, base, specific in zip(TICKS, (273, 585, 1171), (values[2], values[1], 0.0)):
            row = spend(vm, t, cap, 10, tenacity, 0, 0, True)
            expected = min(999, int(fl(base * fl(fl(1.0 - specific) * fl(1.0 - values[0])))))
            check(row[5] == expected, ("group reduction", row, expected))
            out.append([common, poison, fire, tenacity, *row])
    return out


def main():
    vm = Lab()
    chain(vm)
    dispatch = json.loads((RECORDS / "periodic.json").read_bytes())
    out = []
    for loc, grade in product(CASES, [None, *range(10)]):
        cap = set_site(vm, loc, grade)
        controls = next(x for x in dispatch["values"] if tuple(x[:2]) == loc and x[4] == grade)
        check(cap == controls[5], "matched HP")
        for index, t in enumerate(TICKS):
            r = spend(vm, t, cap, cap, 0, 0, 0)
            check(r[5] == controls[-1][index][2] and cap - r[7] == r[5], "independent dispatch")
            out.append([*loc, grade, *r])
    cap = set_site(vm, (820, 16), 5)
    trials = [
        spend(vm, t, cap, cur, e, k, b)
        for t, cur, e, k, b in product(TICKS, [cap, 10], [0, 1], [0, 1], [0, 1])
    ]
    applied = groups(vm, cap)
    print("replays", len(out), len(trials), len(applied), applied[-3:], flush=True)
    write(
        "tick-spend.json",
        dict(
            scope="One elapsed interval from an already activated status. Source table, amount and interval come from the separate application replay. No animation, activation effects, change notification or death handling.",
            limits={
                "0x6f90c2": "after new current HP write",
                "0xb0a453": "returned terminal debit",
                "0x2287ca1": "zero request returned",
            },
            prefix="ordinal row stone".split(),
            columns="name current trim protect blocked dispatched debited result state stop".split(),
            rows=out,
            boundary_site=[820, 16, 5],
            controls=trials,
            group_prefix="0x3832 0xe166 0x2ead 0x1362".split(),
            group_trials=applied,
        ),
    )
    write("tick-spend-native.json", vm.receipt())


if __name__ == "__main__":
    main()
