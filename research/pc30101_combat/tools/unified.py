"""Replay status construction and the entire contact routine with one consistent actor."""

import json

from clan_switch import K
from contact_chain import configure
from groups import add, clear, dispatch, selected
from lab import RECORDS, check, p16, p32, write
from machine import (
    ACTOR,
    BANK,
    NODE,
    PACKET,
    SCRATCH,
    STATE,
    Lab,
    fl,
    q,
    same,
)
from status_timeline import at, bind

CHAIN = NODE + 0x14000
ORDER = [0x31, 0x30, 0x39, 0x2DF, 0xFF, 0x6A, 0x3DB, 0x11F, 0x336, 0x334, 0x1C8, 0xB6, 0x27D, 0x134]


def scene(vm):
    bind(vm)
    scope = configure(vm)
    vm.put(CHAIN, vm.peek(NODE, 192))
    vm.put(PACKET + 0x190, q(CHAIN))
    vm.put(ACTOR + 0x590 + 0xF68, b"\x01")
    vm.put(ACTOR + 0x590, p32(1))
    vm.put(ACTOR + 0x590 + 0x14, p32(99900) + p32(0))
    vm.packet = vm.peek(PACKET, 0x400)
    vm.stat = vm.peek(STATE, 0x800)
    vm.neutral = vm.peek(BANK, 0xC00)
    vm.owner = vm.peek(ACTOR + 0x2DC0, 0x360)
    return scope


def populate(vm, sources):
    vm.put(ACTOR + 0x2DC0, vm.owner)
    vm.put(ACTOR + 0x3B0, q(0))
    vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty peers for status construction")
    update = at(vm, sources)
    vm.constant(0x4EADBC8, q(0), "no extra registered actors")
    vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
    return update


def equip(vm, clan, grade, fixed):
    vm.put(STATE, vm.stat)
    vm.put(BANK, vm.neutral)
    clear(vm)
    if clan:
        selected(vm, [(clan, grade), (0, 0)])
    if fixed:
        add(vm, K, 10)
    dispatch(vm)


def replay(vm):
    import unicorn as u
    from contact_chain import sample, trace

    trace(vm)

    def pool(uc, ip, size, user_data):
        base = vm.reg_get("rsp")
        vm.pool = [fl(vm.fp(base + off) * vm.fp(base + off + 4)) for off in (0x30, 0x38)]

    vm.uc.hook_add(u.UC_HOOK_CODE, pool, begin=0x6A1819, end=0x6A1819)
    prior = json.loads((RECORDS / "clan-switch.json").read_bytes())
    check(prior["ordered_sources"] == list(map(hex, ORDER)), "same owner sources")
    raw = json.loads((RECORDS / "clans.json").read_bytes())["rows"]
    grades = {int(x[4], 16): x[9] for x in raw if x[3] == 0 and x[0] in (13, 45, 50)}
    rows = []
    owners = []
    last = -1
    for idx, (n, fixed, step, clan, grade, direct, counted, points, combined) in enumerate(
        prior["rows"]
    ):
        if n != last:
            owner = populate(vm, ORDER[:n])
            check(owner["count"] == n and n == last + 1, "same ordered population")
            owners.append(owner)
            last = n
        equip(vm, int(clan, 16), grades.get(int(clan, 16), [0] * 8)[step], fixed)
        check(vm.val(BANK + 0x2FC) == grade & 0xFFFFFFFF, "post-dispatch entry")
        for mixed in (0, 1):
            vm.pool = None
            extra = (
                [(CHAIN + 0x12, p16(14)), (CHAIN + 0x20, b"\0"), (PACKET + 0x18, p32(100))]
                if mixed
                else []
            )
            ret, done, first, _ = sample(vm, *extra)
            check(
                first == done and ret == 2 and done[3:] == [100, 0, 0, 0],
                ("neutral target", idx, mixed, first, done),
            )
            check(
                vm.pool
                and vm.pool[0] == vm.pool[1]
                and abs((vm.pool[0] - 1) * 100 - points) < 0.00008,
                ("outgoing", idx, vm.pool, points),
            )
            same(fl(owner["coefficient"] * vm.pool[0]), combined, ("unit replay", idx))
            base = [vm.points[0x69BEE8][i] for i in (0, 3)]
            check(base == [572.1600341796875, 306.2400207519531 if mixed else 0], "reference rate")
            x = vm.points[0x6A4101][2:4]
            for j, b in enumerate(base):
                same(x[j], fl(fl(b * owner["coefficient"]) * vm.pool[j]), ("order", idx, j))
            check(
                done[:3] == [int(x[0]), int(x[1]), int(x[0]) + int(x[1])],
                ("channel truncation", idx),
            )
            check((0x230CDFC in vm.history) == (grade >= 0), "gate")
            rows.append(
                [
                    idx,
                    n,
                    fixed,
                    step,
                    clan,
                    grade,
                    mixed,
                    owner["coefficient"],
                    vm.pool[0],
                    *x,
                    *map(int, done[:3]),
                ]
            )
    check(len(rows) == 1920, "clan population grid")
    return rows, owners


def main():
    vm = Lab()
    scope = scene(vm)
    rows, owners = replay(vm)
    top = [r for r in rows if r[1] in (6, 14) and r[3] == 7 and r[6] == 0]
    print("population", len(rows), [(r[1], r[2], r[4], r[-1]) for r in top], flush=True)
    write(
        "unified.json",
        dict(
            scope="Full function including tail on a deterministic neutral victim; the ordered population is synthetic. The grade-10 equipment contribution is an isolated group. No simultaneous loadout availability claim.",
            static_call_inventory=scope,
            ordered_sources=list(map(hex, ORDER)),
            owners=owners,
            columns=[
                "slice_index",
                "positive",
                "fixed_K10",
                "step",
                "clan",
                "effective_K",
                "mixed",
                "early",
                "later",
                "raw_physical",
                "raw_elemental",
                "physical",
                "elemental",
                "total",
            ],
            rows=rows,
            receipt=vm.receipt(),
        ),
    )


if __name__ == "__main__":
    main()
