"""Full original STAT build in a controlled offline actor context."""

import struct
from collections import Counter
from itertools import product

from equipment import PEACE, args, fixture, initialize, status
from equipment import bind as equip
from groups import entries
from lab import MAGIC, check, p32, write
from machine import (
    ACTOR,
    MANAGER,
    PLAYER,
    SCRATCH,
    STACK,
    STATE,
    STORE,
    Lab,
    q,
)
from status_factory import permit

SOCIAL = 0x36400000
PRESET = 0x36600000
STAGE = 0x36800000
SHARED = 0x36A00000
BACKPACK = 0x36C00000
OPTIONS = SCRATCH + 0x14800
FULL = 0x317030
BASE = [100, 25, 50, 200, 130, 25, 82]


def bind(vm):
    equip(vm)
    for a in (
        FULL,
        0xC41860,
        0xC41840,
        0xA73C9C,
        0xA929C8,
        0xA8A0A0,
        0xA00918,
        0x1C85DAC,
        0x6FC818,
        0xA729A8,
        0x69A53C,
        0x69A6B0,
        0x3205F0,
        0x320640,
        0x1B5E578,
        0x3206A0,
        0x2619DC,
        0x320AA0,
        0x262B1C,
        0x320B1C,
        0x313CA0,
        0x31419C,
        0x3141F0,
        0x314280,
        0x31415C,
        0x59A3F4,
        0x59A248,
        0x301894,
        0x31AD98,
        0x319F28,
        0xA3FED0,
        0x1EBFE0,
        0x3481BC,
        0x348708,
        0x3487A8,
        0x348824,
        0x348890,
        0x3029AC,
        0x11451A0,
        0x11452E6,
        0x316C08,
        0x315E50,
        0x316CF4,
        0x34825C,
        0x1B62D88,
        0x1CB6EB4,
    ):
        permit(vm, a)
    vm.constant(0x47ECF40, p32(2), "conservative copy feature level")
    vm.constant(0x48EFFC0, b"\x02", "allow original REP MOVSB")
    vm.resource(SOCIAL, 0x200, MAGIC + p32(0), 152, 0, 4, 11)
    vm.resource(PRESET, 0x158, MAGIC + p32(0), 82, 80, 2, 11)
    vm.buffer(STAGE, 0x2000)
    vm.put(STAGE, q(STAGE + 0x1000))
    vm.put(STAGE + 0x1000, vm.ar[420])
    vm.put(MANAGER + 0x10, q(STAGE))
    vm.buffer(SHARED, 0x1000)
    vm.buffer(BACKPACK, 0x240000)
    vm.put(SHARED, q(BACKPACK))
    vm.put(BACKPACK + 0x23B630, b"\xff" * 136)
    vm.constant(0x4EB9DB0, q(SHARED), "empty auxiliary wardrobe")
    vm.put(ACTOR + 0x18, q(PLAYER))
    vm.put(OPTIONS, bytes(128))
    vm.put(STORE + 0x10, p32(400))
    vm.put(STORE + 0x58, struct.pack("<IHHIHH", 1, 1, 0, 1, 1, 0))
    vm.put(STORE + 0x70, bytes(4))


def build(vm):
    vm.put(STACK - 0xE000, bytes(0xE000))
    vm.run(FULL, rcx=STATE, rdx=OPTIONS, limit=1700000)
    return [
        vm.history.count(0x314F80),
        status(vm),
        [args(vm, 0x24 + 64 * i) for i in range(6)],
        entries(vm, vm.val(ACTOR + 0x2C)),
    ]


def special(count, scroll):
    arr = {(0, 0): fixture(0x9F24), (1, 0): fixture(0x39D9)}
    for j, k in enumerate(PEACE[:count]):
        arr[0, 4 + j] = fixture(k, lines=[(0x725A, 0)])
    if scroll:
        arr[1, 15] = fixture(0xE604, 180, 4, 0, lines=[(0xF9DD, 11)])
    return arr


def loadout(style, bank, count, reduced, plus, scroll, filled, held):
    arr = {(0, 0): fixture(0x9F24), (1, 0): fixture(0x39D9)}
    if filled:
        for idx, key in ((1, 0xF49C), (2, 0xF68C), (3, 0x54EF), (13, 0x32A1)):
            arr[style, idx] = fixture(key)
    for j, k in enumerate(PEACE[:count]):
        arr[bank, 4 + j] = fixture(k, flags=(1 << 19) if plus else 0, lines=[(0x725A, 0)])
    if reduced:
        arr[bank, 9] = fixture(0x2B98, lines=[(0x9A06, 1)])
    if scroll:
        arr[style, 15] = fixture(0xE604, 180, 4, 0, lines=[(0xF9DD, 11)])
    return arr


def checkpoints(vm):
    import unicorn as u

    def observe(uc, ip, size, ctx):
        vm.stages.append(
            [hex(ip), vm.val(STATE + 0x24), vm.val(STATE + 0x1C8), vm.peek(STATE + 0x7D1, 1)[0]]
        )

    vm.defense_writes = []

    def value_write(uc, access, addr, size, value, _):
        vm.defense_writes.append([hex(vm.reg_get("rip")), value, hex(vm.reg_get("rdx") & 65535)])

    vm.uc.hook_add(u.UC_HOOK_MEM_WRITE, value_write, begin=STATE + 0x1C8, end=STATE + 0x1CB)
    for ip in (
        0x317637,
        0x317648,
        0x317654,
        0x31765C,
        0x317691,
        0x3176A1,
        0x3176A9,
        0x31775C,
        0x3179C9,
    ):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=ip, end=ip)


DEF_BONUS = (0xDCBD, 0xB00A, 0x39B8, 0x24EE, 0xE5B9, 0x9B1, 0x8997)
DEF_CURVE = (0x6498, 0x8D7E, 0x14FD, 0x3B50, 0x52F6, 0x13D0, 0x5BE3)


def defense_gates(vm):
    from attributes import vector
    from curves import interp

    out = []
    for i, (key, curve) in enumerate(zip(DEF_BONUS, DEF_CURVE)):
        for x, grade in product(
            (0, 1, 5, 10, 25, 40, 50, 75, 99, 100, 120, 150, 199, 200, 201, 999), range(15)
        ):
            pts = BASE[:]
            pts[i] = x
            vm.put(STATE + 0x1C8, p32(500))
            vm.put(STORE + 0x34, vector(pts))
            vm.run(0x6FDB28, rcx=STATE, rdx=key, r8=grade)
            delta = vm.val(STATE + 0x1C8) - 500
            expected = int(interp(vm.matrix[curve], x, grade))
            check(
                delta == expected and 0x230E140 in vm.history,
                ("defense scale", i, x, grade, delta, expected),
            )
            out.append([i, x, grade, delta])
    return out


def compare(vm):
    import json

    from curves import interp
    from lab import RECORDS

    inputs = json.loads((RECORDS / "equipment.json").read_bytes())["passes"]
    summary = Counter()
    samples = []
    for line in inputs:
        args_ = line[:8]
        style, bank, count, reduced, plus, scroll, filled, held = args_
        arr = loadout(*args_)
        initialize(vm, arr, style, BASE, held=held)
        vm.stages = []
        vm.defense_writes = []
        got = build(vm)
        check(
            len(vm.stages) == 9 and vm.stages[3][-1] == int(line[8] == 2) and vm.stages[4][-1] == 0,
            "phase markers",
        )
        got[-1] = [list(r) for r in got[-1]]
        correction = (
            int(interp(vm.matrix[0x8D7E], BASE[1], 6))
            if any(r[0] == 0xB00A for r in line[-1])
            else 0
        )
        expect = [line[8], line[9][:], line[10], line[11]]
        expect[1][0] += correction
        check(got == expect, ("comparison", args_, got, expect, vm.defense_writes))
        check(vm.stages[4][2] == line[9][0] and vm.stages[7][2] == got[1][0], "defense phase")
        summary["heart"] += int(bool(correction))
        summary["all"] += 1
        summary["second_weapon"] += got[0] - 1
        if not reduced and not plus and not held and filled and count >= 4:
            samples.append([*line, vm.stages])
    return summary, samples


def core_effect(vm):
    from cores import contribution

    data = []
    pair = [fixture(0x3DA6), fixture(0x9443)]
    vm.put(PLAYER + 0xAC, p32(40))
    for count, scroll, yang, yin in product((4, 5), (False, True), (0, 1, 2), (False, True)):
        initialize(vm, special(count, scroll), 1, BASE, held=1)
        slots = (
            pair[:yang]
            + [bytes(0xE8)] * (2 - yang)
            + [fixture(k) if yin else bytes(0xE8) for k in list(vm.cores)[2:8]]
        )
        vm.put(STORE + 0x80, b"".join(slots))
        vm.stages = []
        n, tot, pairs, groups = build(vm)
        flat = sum(contribution(vm, b)[0] for b in pair[:yang])
        defense = sum(contribution(vm, b)[1] for b in pair[:yang])
        main = 2613 if count == 5 else 2670 + 82 * scroll
        check(
            pairs[0] == [main + flat] * 2 and tot[0] == 45 * scroll + defense,
            ("core", count, scroll, yang, yin, flat, defense, tot, pairs),
        )
        data.append([count, scroll, yang, yin, n, flat, defense, pairs[0][0], tot[0]])
    vm.put(STORE + 0x80, bytes(0xE8 * 8))
    return data


def main():
    vm = Lab()
    bind(vm)
    checkpoints(vm)
    gates = defense_gates(vm)
    print("defense", len(gates), flush=True)
    summary, samples = compare(vm)
    print("complete", summary, flush=True)
    cores = core_effect(vm)
    print("core", cores[-2], flush=True)
    write(
        "stat-builder.json",
        dict(
            scope="Original 317030 to RET. No override, 17 unit ratios, normal actor, empty optional loadout tables and auxiliary wardrobe. ID 1 spirit control. Category and story availability not inferred.",
            stats=BASE,
            defense_keys=list(map(hex, DEF_BONUS)),
            defense_curves=list(map(hex, DEF_CURVE)),
            defense_controls=gates,
            phase_columns=["rva", "attack", "defense", "rerun"],
            counts=summary,
            samples=samples,
            cores=cores,
            core_columns="pieces scroll yang yin passes core_attack core_defense attack defense".split(),
            calls=vm.totals[hex(FULL)],
        ),
    )
    write("stat-builder-native.json", vm.receipt())


if __name__ == "__main__":
    main()
