"""Bind native stat reads to the original attack input writer."""

import struct
from collections import Counter
from itertools import product

import unicorn as u
from bridge import bind as setup
from contact_chain import sample
from equipment import initialize
from lab import check, p32, u32, write
from machine import (
    ACTOR,
    MANAGER,
    NODE,
    PACKET,
    STACK,
    STATE,
    Lab,
    f,
    fl,
    q,
)
from stat_builder import BASE, build, special
from status_factory import permit, pointer, slot
from unified import CHAIN, ORDER, populate

WRITER = 0x4EEAC8
ACQUIRE = 0xA0950
RELEASE = 0xC0EB34


def bind(vm):
    setup(vm)
    for a in (
        WRITER,
        0x4EFAC8,
        ACQUIRE,
        RELEASE,
        0x393648,
        0x58ED0,
        0x58E78,
        0x4EE8C8,
        0x4EE974,
        0x260E04,
        0x257F50,
        0x18864C,
        0x32B4E0,
        0x4EE9E4,
        0x189E70,
        0x6B4D0C,
        0x4EDEB4,
        0x4EDEFC,
        0x4EDF14,
        0x4EDF2C,
        0x4EE100,
        0x319F28,
        0xACBD9C,
        0x25FBB4,
        0x6B4838,
        0x71B66C,
        0x6C5B6C,
        0x6C5D44,
        0x25ED3B4,
        0x6FC71C,
        0x6C3DEC,
        0x6FD6F8,
        0x6FC844,
        0x6FCFC0,
        0x228997C,
        0x230ED68,
        0xABB50C,
        0x6172AC,
        0x230CE8C,
        0xAFFB4C,
        0x59A4A4,
        0xA9D38C,
        0xAC7E28,
        0x6B47DC,
        0x6B47F0,
        0x211024,
        0xA47DCC,
        0x262EC0,
        0x348B00,
        0x617264,
        0x3487A8,
        0x581A84,
        0x34804C,
        0xC41510,
        0x6F9290,
        0x258598,
        0x6F91DC,
        0x18BC18,
        0x260BC0,
        0x18BC94,
        0x18BCC8,
        0x18BCDC,
        0x32DF78,
        0x1BDAD7A,
        0x1DC64AC,
        0x1DCE5F8,
        0x1DCC578,
        0x261EB0,
        0x6B3C4C,
        0x1BD76B4,
        0x6B3C9C,
        0xA647E8,
        0xDD8BD0,
        0xDD8C40,
        0x1E30D74,
        0x1E30F18,
        0x3137CC,
        0x313840,
        0x3137F8,
        0x716204,
        0xDD4490,
        0xDD4540,
        0x586608,
        0xDD3B40,
        0xDD3B7A,
        0xDD3C15,
        0xDD3C4C,
        0xDD3DFA,
    ):
        permit(vm, a)
    check(
        slot(vm, 0x3C14CB8, 0xC0) == 0x32F444 and slot(vm, 0x3C14CB8, 0x178) == 0x31AD90,
        "agent vector",
    )
    permit(vm, 0x31AD90)
    vm.put(NODE + 0xC178, q(0x31AD90))
    vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
    vm.put(NODE + 0x80DC, p32(0xFFFFFFFF))
    vm.allow(0xDD8BD0, 0xDD8C3B, "first reaction index")
    vm.allow(0xDD8C40, 0xDD8CAB, "second reaction index")
    vm.allow(0x1DB8ADC, 0x1DB90F9, "parameter interpolation at two position anchors")
    vm.allow(0xDD3B40, 0xDD3E25, "four contiguous unwind fragments plus return")
    check(vm.pages.isdisjoint(range(0x3D000000, 0x3D400000, 4096)), "dedicated tables")
    vm.buffer(0x3D000000, 0x10000)
    vm.put(0x3D000000, q(0x3D001000))
    vm.put(0x3D001000, vm.ar[1346])
    check(not pointer(vm, MANAGER + 8) and not pointer(vm, MANAGER + 0x8D0), "auxiliary tables")
    vm.put(MANAGER + 8, q(0x3D000000))
    check(not pointer(vm, MANAGER + 0x2A0), "no earlier reaction table binding")
    vm.put(MANAGER + 0x2A0, q(0x3D009000))
    from lab import MAGIC

    vm.packet_case = 17
    vm.packet_policy = MAGIC + p32(1) + p32(vm.packet_case) + bytes(96)
    vm.resource(0x3D200000, 0x8D0, vm.packet_policy, 100, 0, 4, 103)
    vm.locked = False
    vm.locks = Counter()

    def service(uc, ip, size, ctx):
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        check(
            vm.reg_get("rcx") == 0x4EC0100 and STACK - 0x1000 <= sp < STACK,
            ("owner lock", hex(ret)),
        )
        check(vm.locked == (ip == RELEASE), ("unpaired transfer", hex(ret)))
        vm.locked = ip == ACQUIRE
        vm.locks[(hex(ip), hex(ret))] += 1
        vm.reg_set("rax", 0)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)

    vm.link_service = service
    for a in (ACQUIRE, RELEASE):
        vm.uc.hook_add(u.UC_HOOK_CODE, service, begin=a, end=a)

    def note(uc, ip, size, ctx):
        if ip == 0x4EF473:
            vm.source = [vm.reg_get("rcx"), vm.reg_get("edx")]
        if ip == 0x4EF478:
            vm.source.append(vm.reg_get("eax"))

    for a in (0x4EF473, 0x4EF478):
        vm.uc.hook_add(u.UC_HOOK_CODE, note, begin=a, end=a)
    vm.reference = vm.packet
    vm.row_base = bytearray(vm.peek(CHAIN, 192))
    vm.row_base[0x20] = 0


def make(vm, record=None):
    vm.put(PACKET, vm.reference)
    vm.put(PACKET + 8, b"\xaa" * 32)
    vm.put(PACKET + 0x28, bytes(24))
    vm.put(CHAIN, record or vm.row_base)
    before = vm.peek(ACTOR + 0x10, 8)
    check(before == q(0), "unexpected synthetic owner links")
    vm.source = []
    vm.run(WRITER, rcx=PACKET, rdx=ACTOR, r8=0, r9=CHAIN, limit=250000)
    check(
        vm.source and vm.source[0] == STATE and 0x4EF414 in vm.history,
        ("getter", vm.source, hex(vm.val(PACKET + 8))),
    )
    check(
        not vm.locked
        and pointer(vm, PACKET + 0x28) == ACTOR
        and pointer(vm, ACTOR + 0x10) == PACKET + 0x28,
        "owner relation",
    )
    vm.packet = vm.peek(PACKET, 0x400)
    return vm.source[1:] + list(struct.unpack("<8I", vm.peek(PACKET + 8, 32)))


def release(vm):
    vm.run(0x58E78, rcx=PACKET + 0x28)
    check(
        not vm.locked and pointer(vm, ACTOR + 0x10) == 0 and pointer(vm, PACKET + 0x28) == 0,
        "release",
    )


def prepare(vm, count=4, scroll=False, style=1, held=1, n=6):
    from panel import fixture

    items = special(count, scroll)
    if not held:
        items[style, 1] = fixture(0xF49C)
    initialize(vm, items, style, BASE, held=held)
    data = build(vm)
    context = populate(vm, ORDER[:n])
    check(context["count"] == n and vm.val(ACTOR + 0x2C) == style, ("active style", context))
    return data


def record(vm, bits=0, add=False, suppress=False):
    row = bytearray(vm.row_base)
    row[:8] = q(bits)
    row[0x44] = 4 * int(add)
    row[0x48] = 4 * int(suppress)
    return bytes(row)


def targets(vm):
    from lab import f32, i32
    from resources import option_rows

    keys = (
        0xA50E,
        0xA1D1,
        0xEB07,
        0x260A,
        0x8B63,
        0xD47F,
        0xDC18,
        0x561E,
        0xEBDB,
        0x3C85,
        0x6737,
        0x6AFE,
        0xCCC1,
    )
    data = {u32(r, 20): [i32(r, 16), f32(r, 24)] for r in option_rows(vm.ar) if u32(r, 20) in keys}
    for k, (raw, rate) in data.items():
        check(
            vm.run(0x617264, rcx=pointer(vm, MANAGER + 0x230), rdx=k) == int(fl(raw * rate)),
            ("option integer", hex(k)),
        )
        vm.run(0x6172AC, rcx=pointer(vm, MANAGER + 0x230), rdx=k)
        check(vm.xmm(0) == fl(fl(raw) * rate) == vm.combat_rates[k], "option rate")
    check(len(keys) == len(data), "keys")
    return [[hex(k), *v, vm.combat_rates[k]] for k, v in data.items()]


def scale(vm):
    from equipment import INVENTORY

    out = []
    for held in (1, 0):
        base = prepare(vm, held=held)
        slot = int(held == 0)
        p = STATE + 0x24 + slot * 64
        inv = INVENTORY + 0xF70 + 0xE8 * slot
        x = vm.val(p)
        y = vm.val(p + 4)
        z = vm.val(p + 8)
        for direct, middle, extra, ratio, suppress in product(
            (0, 148), (0, 90), (0, 148), (1.0, 1.25, 0.75, 0.0), (0, 1)
        ):
            vm.put(p, p32(x + direct) + p32(y + middle) + p32(z + extra))
            vm.put(ACTOR + 0x2DF8, f(ratio))
            got = make(vm, record(vm, suppress=suppress))
            want = x + direct + z + extra
            expected = want if suppress else int(fl(fl(want) * ratio))
            check(got[:3] == [slot, want, expected], ("scale", held, base, got, expected))
            hit = sample(vm)[1]
            out.append([held, direct, middle, extra, ratio, suppress, *got[:3], *hit[:4]])
            release(vm)
        vm.put(p, p32(x) + p32(y) + p32(z))
        for amount, disabled, ratio in product(
            (0, 1, 29999, 30000, 30001, 59999, 60000, 99900, 999999), (False, True), (1.0, 1.25)
        ):
            vm.put(inv + 0x14, p32(amount) + p32(int(disabled) << 23))
            vm.put(ACTOR + 0x2DF8, f(ratio))
            got = make(vm, record(vm, add=True))
            add = (
                0
                if disabled
                else int(fl(fl(fl(amount) * vm.combat_rates[0x8B63]) * fl(amount // 30000)))
            )
            check(
                got[:3] == [slot, x + z, int(fl((x + z) * ratio)) + add],
                ("familiarity", held, amount, disabled, got, add),
            )
            out.append([held, "fam", int(disabled), amount, ratio, 0, *got[:3], *sample(vm)[1][:4]])
            release(vm)
    for a, b in zip(out, out[16:]):
        if a[1] != "fam" and a[2] == 0:
            check(a[:2] + a[3:] == b[:2] + b[3:] and b[2] == 90, "adjacent field must be inert")
    return out


def styles(vm):
    rows = []
    by_key = {}

    def read(uc, ip, size, ctx):
        vm.multipliers[ip] = vm.xmm(1)

    for ip in (0x6A3EB2, 0x6A40BE):
        vm.uc.hook_add(u.UC_HOOK_CODE, read, begin=ip, end=ip)
    prepare(vm)
    for style, bypass in product((0, 1), repeat=2):
        vm.put(ACTOR + 0x2C, p32(style))
        attack = make(vm, record(vm, bits=bypass << 48))
        check(
            attack[:3] == [0, 2670, 2670]
            and vm.val(PACKET + 0x140) == vm.val(PACKET + 0x144) == style,
            ("style bridge", style, attack),
        )
        for route, rear, special_flag, variant in product(range(4), range(2), range(2), range(2)):
            vm.multipliers = {}
            sample_case = sample(
                vm,
                (ACTOR + 0x895, bytes([route & 1])),
                (ACTOR + 0xADC8, p32(vm.packet_case if route >= 2 else 0)),
                (PACKET + 0x282, bytes([rear])),
                (PACKET + 0x285, bytes([special_flag])),
                (PACKET + 0x28E, bytes([variant])),
            )
            use = bool(style and not bypass)
            first = [0xA50E, 0xEB07, 0xA1D1, 0xA1D1][route] if use else 0
            if not rear:
                second = 0xCCC1 if special_flag else 0
            elif special_flag:
                second = 0x561E if use else 0xDC18
            elif variant:
                second = 0xEBDB if use else 0x3C85
            else:
                second = 0x6737 if use else 0x6AFE
            rates = vm.combat_rates
            factors = [rates.get(x, 1.0) for x in (first, second)]
            got = [vm.multipliers.get(x, 1.0) for x in (0x6A3EB2, 0x6A40BE)]
            check(
                factors == got and sample_case[0] == 2,
                (
                    "factors",
                    style,
                    bypass,
                    route,
                    rear,
                    special_flag,
                    variant,
                    factors,
                    got,
                    sample_case,
                ),
            )
            key = (style, bypass, route, rear, special_flag, variant)
            by_key[key] = sample_case[1]
            rows.append([*key, hex(first), hex(second), *factors, *sample_case[1][:4]])
        release(vm)
    check(len({r[3] for r in by_key.values()}) == 1, "Ki invariant")
    for (style, bypass, route, rear, special_flag, variant), res in by_key.items():
        if not style or bypass:
            check(res == by_key[0, 0, 0, rear, special_flag, variant], "style bypass")
    check(
        [by_key[s, 0, 0, r, 0, 0][2] for s, r in product((0, 1), repeat=2)]
        == [830, 996, 539, 1403],
        "style anchor",
    )
    vm.put(ACTOR + 0x2C, p32(1))
    return rows


def equivalent(vm):
    rows = []
    for sources, count, scroll in product((0, 6), (4, 5), (False, True)):
        data = prepare(vm, count, scroll, n=sources)
        got = make(vm)
        check(
            got[:3] == [0, data[2][0][0], data[2][0][0]] and pointer(vm, PACKET) == CHAIN,
            "single actor",
        )
        changes = [
            j
            for j in range(0, 0x400, 4)
            if j != 8 and vm.reference[j : j + 4] != vm.packet[j : j + 4]
        ]
        ret, done, start, _ = sample(vm)
        check(ret == 2 and done == start, ("return", ret, done, start))
        manually = sample(vm, (PACKET, vm.reference), (PACKET + 8, p32(got[2])))[1]
        patched = [
            j for j in changes if sample(vm, (PACKET + j, vm.reference[j : j + 4]))[1] != done
        ]
        check(
            patched == [0x140] and sample(vm, (PACKET + 0x140, p32(0)))[1] == manually,
            ("single field", changes, patched),
        )
        rows.append([sources, count, int(scroll), data[0], *got[:3], int(manually[2]), *done[:4]])
        release(vm)
    check([r[10] for r in rows[4:]] == [539, 608, 483, 483], ("full anchor", rows))
    return rows


def switches(vm):
    prepare(vm)
    rows = []
    for bits in (0, 1 << 39, 1 << 48, 1 << 59, (1 << 39) + (1 << 59)):
        for extra in (0, 148):
            index = 5 if bits & (1 << 39) else 0
            p = STATE + 0x2C + 64 * index
            vm.put(p, p32(extra))
            got = make(vm, record(vm, bits))
            check(got[:2] == [index, vm.val(p - 8) + extra], "getter selection")
            rows.append([hex(bits), extra, *got[:3], vm.val(PACKET + 0x168), *sample(vm)[1][:4]])
            release(vm)
            vm.put(p, p32(0))
    return rows


def lock_pairs(vm, count):
    expected = {
        (hex(a), hex(r)): count
        for a, rs in (
            (ACQUIRE, (0x4EFAF0, 0x58EE5, 0x58E8D, 0x58E8D)),
            (RELEASE, (0x4EFB25, 0x39368B, 0x4EFB45, 0x70000000)),
        )
        for r in rs
    }
    expected[(hex(ACQUIRE), hex(0x58E8D))] = 2 * count
    check(dict(vm.locks) == expected and not vm.locked, ("lock count", vm.locks, count))
    return [[a, r, n] for (a, r), n in vm.locks.items()]


def main():
    vm = Lab()
    bind(vm)
    options = targets(vm)
    stages = equivalent(vm)
    print("chain", stages, flush=True)
    multipliers = styles(vm)
    print("styles", len(multipliers), flush=True)
    variations = scale(vm)
    print("weapon inputs", len(variations), flush=True)
    modes = switches(vm)
    print("flags", modes[::2], flush=True)
    count = vm.totals[hex(WRITER)]
    locks = lock_pairs(vm, count)
    check(
        vm.peek(0x3D001000, len(vm.ar[1346])) == vm.ar[1346]
        and vm.peek(0x3D201000, len(vm.packet_policy)) == vm.packet_policy,
        "table stability",
    )
    write(
        "attack-packet.json",
        dict(
            scope="One synthetic owner, unpaired contact, fixed motion template 26, no external action caller. Complete equipment, statuses, input writer, hit and unlink at original returns. Scope of rates is each named branch.",
            auxiliary_bindings="Manager +8 uses 1346. The single policy row for +8D0 has key 17, condition zero. +ADC8=17 and +895=1 are separate synthetic controls. Both reaction lists are empty.",
            count=count,
            locks=locks,
            options=options,
            stages=stages,
            stage_columns="sources pieces scroll passes slot getter input manual physical element total ki".split(),
            style_columns="style bypass auxiliary rear plus285 plus28e first_key second_key first_factor second_factor physical elemental total ki".split(),
            styles=multipliers,
            scale_columns="held first_add_or_fam middle_add_or_disable extra_or_familiarity ratio skip_scale record getter attack physical elemental total ki".split(),
            variations=variations,
            switches=modes,
            switch_columns="flags extra record getter attack alternate physical elemental total ki".split(),
        ),
    )
    write("attack-packet-native.json", vm.receipt())


if __name__ == "__main__":
    main()
