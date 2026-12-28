"""Compare the current peer slot to missing, mismatched and cleared actor associations."""

from combat_stacks import (
    ACTOR,
    LINK,
    TARGET,
    configure,
    contact,
    init,
    lookup,
    owner,
    strike,
)
from lab import check, p32, write
from machine import PACKET, q
from status_factory import permit, pointer

PEER = LINK + 0x1000


def install(vm):
    from coating import allow

    allow(vm)
    vm.allow(0x1C5B212, 0x1C5B226, "conditional coating limit")
    for k in (0xACBD9C, 0xACBDB8, 0x1C5B226, 0x230CEC8, 0x1DCF01C, 0x1DCF048, 0x1DD1640):
        permit(vm, k)
    vm.constant(0x48F3888, q(0), "ordinary peer targeting")
    for k in (
        0x227FBC8,
        0x6E1018,
        0x6E1034,
        0x6E1064,
        0x109E990,
        0x1A1624,
        0x1A2010,
        0x6E131C,
        0x6E1340,
        0x1A2080,
        0x262620,
        0x262B1C,
    ):
        permit(vm, k)
    return vm


def setup_peer(vm, key=0):
    vm.put(PEER + 8, q(LINK + 0x9000))
    vm.put(LINK + 0x9008, q(LINK + 0x9800))
    vm.put(LINK + 0x9800, q(TARGET))
    vm.put(PEER + 0x2D0, p32(key))
    vm.put(PEER + 0x3A5, b"\1")
    check(vm.run(0x262620, rcx=LINK + 0x9000, rdx=1) == TARGET, "controller root")
    check(vm.run(0x1A1624, rcx=PEER) == ACTOR, "selected object")


def toggle(vm, enabled):
    vm.run(0x227FBC8, rcx=pointer(vm, TARGET + 0x3B0), rdx=int(enabled))
    check(
        0x6E1064 in vm.history and vm.run(0x9812A8, rcx=PEER, rdx=ACTOR) & 255 == enabled,
        "slot write",
    )


def alternative(vm):
    # A distinct actor record in the target's second slot.
    other = LINK + 0xA000
    token = 0x100000060
    vm.put(other, q(token) + bytes(16) + p32(8))
    vm.put(other + 0xAB94, p32(1))
    x = ((token & 0xFFFFFFF0) << 12 | token >> 32) & 0xFFFFFFFF
    seq = x * 9 & 0xFFFFFFFF
    bucket = ((seq ^ (seq >> 11)) + (x >> 16)) & 15
    head = LINK + 0x3000 + 16 * bucket
    vm.put(other + 0xE0, vm.peek(head, 8))
    vm.put(head, q(other + 0xE0))
    vm.put(PEER + 0x80, q(token) + p32(8))
    check(vm.run(0x211100, rcx=PEER, rdx=other) == 1, "other actor lookup")
    vm.run(0x109E990, rcx=PEER, rdx=1, r8=1)
    check(vm.run(0x9812A8, rcx=PEER, rdx=other) & 255, "other association")


def snapshot(vm, key):
    saved = []

    def capture(vm, res):
        saved.extend([vm.peek(PACKET + i, 1)[0] for i in (0x282, 0x285, 0x28E, 0x288)])
        saved.append(0x20E748 in vm.history)
        saved.append(vm.fp(PACKET + 0x258))

    out = strike(vm, *lookup(vm, key), settle=capture)
    return [saved, out[4], out[5]]


def main():
    from itertools import product
    from math import pi

    from coating_contact import imbue
    from machine import f

    vm = install(configure(init()))
    rows = []
    for water, rear, mode in product(
        (0, 1),
        (0, 1),
        ("empty", "mark", "cleared", "unlinked", "stale", "other", "both", "reset", "absent"),
    ):
        key = owner(vm, 0, peer=False)[-1]
        setup_peer(vm)
        if mode in ("mark", "both", "cleared", "stale", "reset"):
            toggle(vm, True)
        if mode in ("other", "both", "reset"):
            alternative(vm)
        if mode == "cleared":
            toggle(vm, False)
        if mode == "reset":
            vm.run(0x6E1034, rcx=PEER)
        if mode == "unlinked":
            vm.put(PEER + 0x28, q(15))
        if mode == "stale":
            vm.put(PEER + 0x30, p32(vm.val(PEER + 0x30) + 1))
        if mode == "absent":
            vm.put(pointer(vm, TARGET + 0x3B0) + 0x50, q(0))
        vm.put(TARGET + 0xB4C4, f(rear * pi))
        if water:
            imbue(vm, 1, 1.0)
        flags, amount, raw = snapshot(vm, key)
        result = contact(vm, key)
        side = mode not in ("mark", "both", "other", "absent")
        own = mode in ("mark", "both")
        check(flags[:5] == [rear, int(side), 0, 1, mode != "absent"], ("peer flags", mode, flags))
        expected = [933, 260] if side else [746, 208] if rear else [622, 173]
        expected[1] *= water
        check(
            amount[:3] == expected + [sum(expected)] and result[0] == sum(expected),
            ("peer damage", mode, amount),
        )
        check(bool(result[-1]) == own, ("attacker-specific seed", mode, result))
        check(
            vm.run(0x20E748, rcx=PEER) & 255 == int(mode in ("mark", "both", "other")), "all slots"
        )
        check(vm.run(0x9812A8, rcx=PEER, rdx=ACTOR) & 255 == own, "selected slot")
        rows.append([water, rear, mode, flags, amount, raw, result])
    curves = []
    from combat_stacks import repeat

    for i in (0, 1):
        key = owner(vm, i, peer=False, elapsed=999.0)[-1]
        setup_peer(vm)
        toggle(vm, True)
        vm.put(TARGET + 0xB4C4, f(0.0))
        imbue(vm, 1, 1.0)
        state0 = snapshot(vm, key)
        seq = repeat(vm, i, key, 9)
        final = snapshot(vm, key)
        check(
            state0[1][:3] == [622, 173, 795]
            and final[1][:3] == ([877, 245, 1122], [846, 236, 1082])[i],
            "water scale",
        )
        check(state0[1][5] == final[1][5] > 0, "same buildup")
        check(
            [r[0] for r in seq]
            == (
                [795, 851, 907, 954, 994, 1026, 1050, 1074, 1090],
                [795, 875, 907, 939, 971, 994, 1018, 1034, 1050],
            )[i],
            "water timeline",
        )
        curves.append([i, state0, seq, final])
    values = {
        hex(k): vm.options[k]
        for k in (0xCCC1, 0x561E, 0xDC18, 0xEBDB, 0x3C85, 0x6737, 0x6AFE, 0x7717)
        if k in vm.options
    }
    check(len(values) == 8 and values["0xccc1"] == values["0xdc18"] == 1.5, "selected damage keys")
    write(
        "peer-states.json",
        dict(
            scope="Controlled table links and flags, scorer and post-contact callbacks. No inferred AI timeline.",
            parameters=values,
            columns="water rear peer flags packet raw grant".split(),
            flag_columns="rear no_peer modified eligible lookup alternate_value".split(),
            rows=rows,
            coated=curves,
        ),
    )
    write("peer-states-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
