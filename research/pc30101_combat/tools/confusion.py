"""Trace primary-channel activation, confusion creation and its subsequent extensions."""

from itertools import permutations

from ailment_records import TYPES
from channel_contact import (
    INDEX,
    H,
    advance_target,
    describe,
    fresh,
    init,
    lookup,
    register,
    strike,
)
from lab import check, write
from machine import fl, same
from received import extract
from training_targets import create


def setup():
    vm = register(init())
    from status_factory import mirror, permit

    vm.extra_services = (0x5075240C, 0xDE290BBA, 0xBE78FB86, 0xE2E7EC7A, 0x267E9132)
    for k in (
        0x1C51F62,
        0x1CB7750,
        0x230B754,
        0x2307ABC,
        0x24F498,
        0x22FDA38,
        0x255384,
        0x2422014,
        0x2421F9C,
        0x2287BBC,
        0x617264,
    ):
        permit(vm, k)
    for table in (0x3C32380, 0x3BFBA58, 0x3C33158, 0x3DD10C8, 0x3DD13F8):
        for off in (
            0,
            0x10,
            0x18,
            0x20,
            0x28,
            0x30,
            0x38,
            0x40,
            0x48,
            0x50,
            0x78,
            0xC8,
            0xE0,
            0xE8,
            0xF0,
            0xF8,
            0x108,
        ):
            mirror(vm, table, off)
    stage = create()
    return vm, stage, extract(stage, (741, 4), 565)


def state(vm):
    rows = []
    for k in (*TYPES, 3, 4, 9):
        a = vm.entries[k]
        rows.append(
            [k, vm.val(a), vm.fp(a + 12), vm.fp(a + 16), *vm.peek(a + 0x5C, 3), vm.val(a + 0x60)]
        )
    return [rows, describe(vm, 9)[-1], vm.run(0x1CB70F8, rcx=INDEX)]


def award(vm, selector, amount=100.0):
    r = vm.entries[selector]
    vm.run(0xA581D0, rcx=r, xmm1=float(amount))
    return vm.run(0x189304, rcx=r) & 255


def play(vm, p, types, i=2):
    key = fresh(vm, i=i, coating=None, profile=p)
    from channel_contact import TARGET
    from machine import q

    vm.put(H, q(TARGET))
    rows = []
    for k in types:
        ok = award(vm, k)
        first = advance_target(vm, 0.0)
        snap = state(vm)
        value = strike(vm, *lookup(vm, key))[4][:3]
        eligible = len(set(types[: len(rows) + 1]).intersection(TYPES))
        check(snap[-1] == eligible, ("eligible", types, k, snap[-1]))
        keys = [z[0] for z in snap[1]]
        level = max(0, eligible - 1)
        check(snap[0][-1][1] == (1 if level else 0xFFFFFFFF), "confusion mode")
        check(not level or (None, "0x2e9", "0x1d8", "0x15")[level] in keys, ("stage", keys, types))
        boost = fl(1.4 if level == 1 else 1.7 if level >= 2 else 1.0)
        same(first[1][1], boost, "other channel")
        same(first[1][0], fl(boost * (fl(1.2) if "0x22f" in keys else 1.0)), "physical")
        rows.append([k, ok, snap, first[1], value])
        advance_target(vm, 1.0)
    return rows


def main():
    vm, stage, p = setup()
    print("data", vm.data_options, flush=True)
    rows = []
    for i in (2, 3):
        for order in permutations(TYPES):
            rows.append([i, order, play(vm, p, order, i)])
    print("orders", len(rows), flush=True)
    negatives = []
    for order in ((1, 1), (1, 3), (1, 4), (3, 4), (3, 0), (2, 3, 2), (3, 22, 4)):
        print("negative", order, flush=True)
        negatives.append([order, play(vm, p, order)])
    write(
        "confusion.json",
        dict(
            scope="Ordinary placement 741/4. Direct 100-unit probes at the original deposit function. One-unit gaps and a separate contact without further settlement.",
            columns="type request state factors result".split(),
            state="records tree count".split(),
            channels="type state remaining threshold eligible used recent tier".split(),
            rows=rows,
            controls=negatives,
        ),
    )
    write("confusion-native.json", vm.receipt())
    write("confusion-placement-native.json", stage.receipt())
    print("PASS", len(rows), len(negatives))


if __name__ == "__main__":
    main()
