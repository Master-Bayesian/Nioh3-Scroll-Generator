"""Original temporary weapon element constructor, admission and materialization."""

from lab import check, p16, p32, u16, u32, write
from machine import (
    ACTOR,
    NODE,
    PLAYER,
    SCRATCH,
    STACK,
    STATE,
    Lab,
    f,
    fl,
    q,
)
from status_domain import MEM
from status_factory import mirror, permit, pointer
from status_insert import reset, walk
from status_source import sources

TV = 0x3DD1B68
ITEMS = (0xF481, 0x304E, 0xC389, 0x72BC)
ELEMENTS = (0, 1, 2, 22)


def seen_entries(vm):
    """Populate the separate player notification book with previously observed keys."""
    base = 0x49200000
    head = base + 0x110000
    vm.buffer(base, 0x126000)
    vm.put(PLAYER + 0x6930, q(head))
    vm.put(PLAYER + 0x6940, q(base))
    vm.put(PLAYER + 0x6958, q(65535))
    vm.put(head, q(head) * 2)
    buckets = set()
    for i, k in enumerate(vm.desc):
        pos = head + 64 * (1 + i)
        word = p16(k)
        h = 0xCBF29CE484222325
        for b in word:
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        slot = base + 16 * (h & 65535)
        check(slot not in buckets, "notification bucket collision")
        buckets.add(slot)
        vm.put(pos, q(head) * 2 + word + bytes(14) + b"\1\1")
        vm.put(slot, q(pos) * 2)


def allow(vm):
    seen_entries(vm)
    mirror(vm, TV, 0)
    vm.allow(0x1C58D0C, 0x1C58D27, "existing type-2 object")
    vm.allow(0x1B3FBAE, 0x1B3FBBB, "coating slot cleanup")
    for k in (
        0x230BDD8,
        0x32927C,
        0x3291E4,
        0x56DFC0,
        0x56E020,
        0x175DF0,
        0x32F458,
        0x3DB5F4,
        0x25FBB4,
        0x329038,
        0x303BAC,
        0x7C5888,
        0x252C04,
        0x252C84,
        0x252A28,
        0x252B64,
        0xAF8900,
        0x230B768,
        0xAB6438,
        0x23086D0,
        0x22FD60C,
        0x230BB6C,
        0x6F95F8,
        0x32B4E0,
        0x3033E4,
        0x59A4A4,
        0x3026F4,
        0x2324A7C,
        0x2320954,
        0x230E468,
        0x30264C,
    ):
        permit(vm, k)
    for k in (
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
        0x80,
        0xA0,
        0xA8,
        0xC0,
        0xC8,
        0xE0,
        0xE8,
        0xF0,
        0xF8,
        0x100,
        0x108,
    ):
        mirror(vm, TV, k)


def setup():
    vm = Lab()
    sources(vm)
    allow(vm)
    reset(vm)
    vm.put(MEM + 0xF4, p32(0xFFFFFFFF) * 2 + p32(100) * 2)
    vm.put(MEM + 0x7C, f(1))
    vm.put(STATE + 0x1AC, f(1))
    return vm


def apply(vm, index, damage=30, dur=1800.0, flag=0, scale=1.0, h=MEM):
    item = ITEMS[index]
    sel = ELEMENTS[index]
    ok = (
        vm.run(
            0x230BDD8,
            rcx=h,
            xmm1=float(dur),
            r8=sel,
            r9=damage,
            frame={0x28: f(scale), 0x30: p32(flag), 0x38: p16(item)},
            limit=150000,
        )
        & 255
    )
    obj = pointer(vm, h + 0x398)
    return ok, obj


CORE_ITEMS = (0xD810, 0xCBC3, 0xF450, 0xF36A)
KEYS = (0x2FB1, 0x52D9, 0x0618, 0xC3EB, 0x3AE8, 0xE208, 0x1E09, 0x32CC)
OPS = (3, 4, 5, 0x1C4)
IDS = (0x279, 0x274, 0x325, 0x328)


def commands(vm, standalone=True):
    from lab import i32

    vm.resource(0x49500000, 0x1E0, vm.ar[1112], 44, 0, 4, 8191)
    vm.command_rows = {u32(r): r for r in vm.ar.rows(1112, 44)}
    vm.command_items = {u16(r, 0x152): r for r in vm.ar.rows(282, 416)}
    vm.allow(0x56E0F8, 0x576652, "original item command dispatcher excluding prologue and epilogue")
    vm.allow(0x1BA6CDC, 0x1BA6D12, "command hash probe")
    for j, k in enumerate(KEYS):
        item = (ITEMS + CORE_ITEMS)[j]
        b = vm.command_items[item]
        row = vm.command_rows[k]
        check(
            [i32(row, t) for t in range(4, 36, 4)]
            == [OPS[j % 4], 30, 100 if j >= 4 else 0, 100, 1800, 5, 100, 2],
            "current spell operands",
        )
        check(
            u32(row, 4) == OPS[j % 4] and k in [u32(b, x) for x in (0x114, 0x118, 0x11C)],
            "item opcode",
        )
    if not standalone:
        return
    mirror(vm, 0x3C14CB8, 0xC0)
    vm.put(NODE + 0x18200, q(0x3C14CB8))
    vm.put(ACTOR + 0x3B0, q(NODE + 0x18000))


def cast(vm, i, k=1.0, target=ACTOR):
    ctx = SCRATCH + 0x500
    vm.put(ctx, bytes(4) + p16((ITEMS + CORE_ITEMS)[i]) + bytes(2) + f(k) + bytes(64))
    vm.run(
        0x56E0F8,
        0x576652,
        rcx=KEYS[i],
        rdx=ACTOR,
        r8=target,
        r9=ctx,
        rbp=STACK + 0x100,
        limit=220000,
    )


def fresh(vm, weapon=True):
    reset(vm)
    vm.put(MEM + 0x398, q(0))
    vm.put(MEM + 0xF4, p32(0xFFFFFFFF) * 2 + p32(100) * 2)
    vm.put(MEM + 0x7C, f(1))
    vm.put(ACTOR + 0x590, p16(0x4BF7 if weapon else 0))
    vm.put(ACTOR + 0x14F8, b"\1")
    vm.put(ACTOR + 0xAB94, p32(0))


def materialize(vm, owner=ACTOR, dt=0.0):
    h = owner + 0x2DC0
    vm.run(0x210440, rcx=h, xmm1=float(dt), limit=120000)
    return [vm.val(h + j) for j in (0xF4, 0xF8, 0xFC, 0x100)]


def check_one(vm, j, stat, scale, player=True, weapon=True):
    fresh(vm, weapon)
    vm.put(STATE + 0x1C4, p32(stat))
    if not player:
        vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
    cast(vm, j, scale)
    x = pointer(vm, MEM + 0x398)
    idx = j % 4
    selected = ELEMENTS[idx]
    amount = stat if player else 0
    power = int(fl(fl(scale) * 30)) + (int(fl(fl(0.01) * amount)) if j >= 4 else 0)
    duration = fl(int(fl(fl(scale) * 1800)) + fl(fl(0.01) * fl(5 * amount)))
    check(
        pointer(vm, x) == TV and pointer(vm, x + 8) == ACTOR and (IDS[idx], x) in walk(vm),
        "slot registration",
    )
    check(
        [vm.val(x + k) for k in (0xA8, 0xAC, 0xB0)] == [selected, selected, power]
        and vm.fp(x + 0x20) == duration,
        ("command", j, stat, scale, vm.fp(x + 0x20), duration),
    )
    check(vm.val(MEM + 0xF4) == 0xFFFFFFFF, "wait for tick")
    active = materialize(vm)
    check(
        0x355B70 in vm.history
        and 0x231B178 in vm.history
        and active == [selected, selected, power, power],
        "apply",
    )
    remaining = vm.fp(x + 0x20)
    check(remaining == (duration if weapon else 0.0), "weapon gate")
    return [
        j,
        stat,
        scale,
        player,
        weapon,
        hex(IDS[idx]),
        selected,
        power,
        duration,
        remaining,
        u16(vm.peek(x + 0x18, 2)),
        vm.val(x + 0x14),
    ]


def main():
    vm = setup()
    commands(vm)
    rows = [
        check_one(vm, j, v, k)
        for j in range(8)
        for v in (0, 99, 100, 635, 1200)
        for k in ([1.0, 1.312] if j >= 4 else [1.0])
    ]
    rows.extend(
        check_one(vm, j, 635, 1.0, a, b) for j in (0, 5) for a, b in ((False, True), (True, False))
    )
    exchanges = []
    for i, dur, old, admit in (
        (0, 1799.0, 1800.0, 0),
        (0, 1800.0, 1800.0, 1),
        (0, 1801.0, 1800.0, 1),
        (0, 0.0, 1800.0, 1),
        (0, -1.0, 1800.0, 1),
        (0, 1801.0, -1.0, 0),
        (1, 100.0, 1800.0, 1),
        (2, 100.0, 1800.0, 1),
        (3, 100.0, 1800.0, 1),
    ):
        fresh(vm)
        _, first = apply(vm, 0, 30, old)
        materialize(vm)
        ok, x = apply(vm, i, 39, dur)
        check(
            ok == admit and bool(x != first) == bool(admit) and list(walk(vm)) == [(IDS[i], x)],
            ("admission", i, dur, old, ok),
        )
        check((first in vm.retired) == bool(ok), "released previous only")
        fields = materialize(vm)
        expected = 39 if admit and dur else 30
        check(
            fields == [ELEMENTS[i]] * 2 + [expected] * 2
            and vm.fp(x + 0x20) == (dur if ok else old),
            "replacement tick",
        )
        exchanges.append([i, dur, old, ok, fields])
    write(
        "coating.json",
        dict(
            items=[hex(k) for k in ITEMS + CORE_ITEMS],
            commands=[hex(k) for k in KEYS],
            columns="index stat coefficient player weapon status selector power duration remaining item_field internal".split(),
            rows=rows,
            exchange_columns="new_index duration previous_fire_duration accepted fields_after_zero_tick".split(),
            exchanges=exchanges,
            scope="Item command body with controlled context and prior notification book. Local arena releases after the original destructor. No cast ownership, application on enemy, cost or input timing.",
        ),
    )
    write("coating-native.json", vm.receipt())
    print("PASS", len(rows), len(exchanges), rows[27])


if __name__ == "__main__":
    main()
