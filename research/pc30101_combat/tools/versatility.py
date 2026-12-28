"""Versatility event history, source selection, active statuses and the next contact."""

from collections import Counter
from itertools import product
from struct import pack

from attack_packet import prepare
from lab import check, p16, p32, u16, write
from machine import ACTOR, BANK, NODE, PACKET, SCRATCH, STACK, STATE, Lab, f, q
from ownership import emit, enable
from player_packet import bind, make, record, release, sample
from status_domain import MEM
from status_factory import mirror, permit, pointer, slot
from status_insert import reset, tick, walk
from unified import CHAIN

HISTORY = MEM + 0x408
TOKEN = SCRATCH + 0x15400
TYPE = 0x72
TABLE = 0x3DCD210
APPEND = 0x230C3D8
EVENT = 0x230C4F8
SELECT = 0x230EEF0
SOURCES = (0x1BD, 0x135, 0x13E, 0x270, 0x4B, 0x3C0, 0x300, 0x251, 0x2CF)


def entry(skill, family=0x1909, flags=0, special=0):
    return pack("<H2xIB3xI", skill, family, flags, special)


def known(vm, ids):
    from machine import PLAYER

    base = 0x3D800000
    check(vm.pages.isdisjoint(range(base, base + 0x30000, 4096)), "known registry")
    vm.buffer(base, 0x30000)
    vm.put(PLAYER + 0x6928 + 8, q(base))
    vm.put(PLAYER + 0x6928 + 0x18, q(base + 4096))
    vm.put(PLAYER + 0x6928 + 0x30, q(4095))
    vm.put(base + 4096, q(base) * 8192)
    for j, key in enumerate(ids):
        vm.put(TOKEN, p16(key))
        bucket = base + 4096 + 16 * (vm.run(0x252C84, rdx=TOKEN) & 4095)
        check(pointer(vm, bucket) == base, ("registry collision", key))
        node = base + 0x20000 + 64 * j
        vm.put(node, q(base) * 2 + p16(key))
        vm.put(node + 0x20, b"\1\1")
        vm.put(bucket, q(node) * 2)
        check(
            vm.run(0x252C04, rcx=PLAYER + 0x6928, rdx=TOKEN, r8=(bucket - base - 4096) // 16)
            == (node & 0xFFFFFFFF),
            "lookup",
        )


def setup(vm):
    bind(vm)
    enable(vm)
    for x in (
        APPEND,
        EVENT,
        0x23139DC,
        0x580A20,
        0x230DD9C,
        0x2545FC,
        0x2319F5C,
        0x252A28,
        0x252B64,
        0x252C04,
        0x252C84,
        0x2300B9C,
        0x1BDDB8E,
    ):
        permit(vm, x)
    for x in (0x69A2C0, 0x228E22C, 0x25FBB4, 0x5995F4):
        permit(vm, x)
    known(
        vm,
        (
            0x3F9,
            0x206,
            0xD8,
            0x374,
            0x2B4,
            0x29A,
            0x178,
            0x1CA,
            0x18F,
            0x63,
            0x2DC,
            0x97,
            0x10B,
            0x3F3,
            0xA6,
            0x90,
            0x262,
            0x2E8,
        ),
    )
    vm.allow(0x938ECE, 0x939003, "event gate and token")
    vm.allow(0x939242, 0x939244, "rejected event stop")
    vm.allow(SELECT, 0x230F456, "source by stack count")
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
        0x58,
        0x60,
        0x68,
        0x70,
        0x78,
        0x80,
        0xC8,
        0xD8,
        0xE0,
        0xE8,
        0xF0,
        0xF8,
        0x100,
        0x108,
    ):
        mirror(vm, TABLE, off)
        mirror(vm, 0x3DCD100, off)
    check(slot(vm, TABLE, 0xF8) == 0x2319F5C, "retirement")


def prime(vm, grade=None, enabled=True, rebuilt=False):
    if not rebuilt:
        prepare(vm, n=0)
    else:
        from unified import populate

        populate(vm, [])
    reset(vm)
    vm.put(MEM + 8, p32(0x1E))
    vm.put(ACTOR + 0x3B0, q(0))
    vm.put(MEM + 0x360, q(ACTOR))
    vm.put(ACTOR + 0x3A0, q(ACTOR))
    vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty peer list for original access")
    if enabled and not rebuilt:
        vm.run(0x6FDB28, rcx=STATE, rdx=0x8235, r8=80)
    if not rebuilt:
        check(vm.peek(BANK + 0x6E3, 1) == bytes([int(enabled)]), "versatility enabled")
    vm.run(0x2545FC, rcx=HISTORY)
    vm.run(0x2545FC, rcx=HISTORY + 0x98)
    if grade is not None:
        vm.run(0x6FDB28, rcx=STATE, rdx=0xE2CD, r8=grade)


def event(vm, token):
    vm.put(TOKEN, token)
    vm.run(EVENT, rcx=MEM, rdx=TOKEN, limit=240000)
    return vm.val(HISTORY + 0x90), walk(vm)


def after(vm, alt=0):
    vm.constant(0x4EADBC8, q(0), "no registered peers")
    vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
    a = make(vm, record(vm, alt << 59))
    flag, _ = emit(vm)
    ret, res, _, _ = sample(
        vm, (CHAIN + 0x12, p16(14)), (CHAIN + 0x20, b"\0"), (PACKET + 0x18, p32(100))
    )
    asked = 0x230DD9C in vm.history
    release(vm)
    vm.put(ACTOR + 0x3B0, q(0))
    vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty peers")
    return [a[2], flag, ret, *res[:4], asked]


def packet_event(vm, first, second, family=1, dispatch=True):
    vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
    vm.put(PACKET, vm.reference)
    vm.put(PACKET + 0x136, p16(first) + p16(second))
    vm.put(PACKET + 0x148, p32(family))
    vm.run(
        0x938ECE,
        0x939003 if dispatch else 0x939242,
        limit=300000,
        rcx=STATE,
        rax=STATE,
        rsi=ACTOR,
        r13=PACKET,
        r15=0,
        rbp=STACK + 0x200,
        xmm12=0.0,
    )
    tok = vm.peek(STACK + 0x258, 16)
    check((EVENT in vm.history) == dispatch, ("call", vm.history[-8:]))
    if dispatch:
        check(tok == entry(first or second, family, 2), ("packet token", tok.hex()))
    vm.put(ACTOR + 0x3B0, q(0))
    return tok, vm.val(HISTORY + 0x90), vm.val(HISTORY + 0x128), walk(vm)


def clock_input(vm):
    import unicorn as u

    def mark(uc, addr, size, context):
        v = vm.reg_get("r13")
        vm.events.append(
            [
                vm.fp(STATE + 0x1AC),
                vm.fp(MEM + 0x1C),
                vm.fp(v + 0x24),
                vm.xmm(2),
                vm.xmm(4),
                vm.fp(vm.reg_get("rbp") - 0x71),
            ]
        )

    vm.events = []
    vm.uc.hook_add(u.UC_HOOK_CODE, mark, begin=0x25144E, end=0x25144E)


KEYS = (0x60C7, 0x454C, 0x17FA, 0xAC06, 0x91B3, 0x5646, 0x375, 0xDF3C, 0x3748)
SUBS = (0x28E, 0x15CC, 0x3FAC, 0x62CC, 0x7BD5, 0x8706, 0x94AF, 0xE01E)
DOWN = (0x20A, 0x1ED, 0x34F, 0x3A4, 0x3D7, 0x1AB, 0x8B, 0xE1, 0x3C4)
RATE = (1042, 1084, 1126, 1168, 1210, 1252, 1294, 1336, 1420)
COST = (50, 90, 130, 170, 210, 250, 300, 350, 400)


def equivalent(a, b):
    key, fam, flags, tag = a
    other, fam2, flags2, tag2 = b
    if tag or tag2:
        return tag == tag2
    return key == other and (fam == fam2 or bool(flags & flags2 & 2)) and not ((flags ^ flags2) & 1)


def compare(vm):
    def trace(seq):
        vm.run(0x2545FC, rcx=HISTORY)
        mem = []
        last = 0
        rows = []
        for token in seq:
            key, _, _, special = token
            ok = False
            if (special or key and key != last) and len(mem) < 9:
                last = key
                if not any(equivalent(prev, token) for prev in mem):
                    ok = True
                    mem.append(token)
            vm.put(TOKEN, entry(*token))
            got = vm.run(APPEND, rcx=HISTORY, rdx=TOKEN) & 255
            check(
                got == int(ok)
                and vm.val(HISTORY + 0x90) == len(mem)
                and u16(vm.peek(HISTORY + 0x94, 2)) == last,
                ("append", token, seq, mem, last, got),
            )
            if mem:
                check(
                    vm.peek(HISTORY, 16 * len(mem)) == b"".join(entry(*x) for x in mem),
                    ("stored", seq),
                )
            rows.append([got, len(mem), last])
        return rows

    count = 0
    result = Counter()
    for a, b, flags, other, tag, tag2, sep in product(
        (0, 1, 2), (0, 1, 3), range(4), range(4), (0, 7, 8), (0, 7, 9), (0, 1)
    ):
        seq = (
            [(a, 1, flags, tag)]
            + ([(5, 2, 0, 0)] if sep else [])
            + [(b, 2, other, tag2), (b, 1, other, 0)]
        )
        r = trace(seq)
        count += len(r)
        result[r[-1][1]] += 1
    samples = []
    for seq in (
        [(1, 1, 0, 0), (1, 2, 0, 0), (2, 1, 0, 0), (1, 2, 0, 0)],
        [(1, 1, 0, 0), (2, 1, 0, 0), (1, 1, 0, 0), (1, 2, 0, 0)],
        [(1, 1, 2, 0), (2, 2, 0, 0), (1, 2, 2, 0)],
        [(1, 1, 2, 0), (2, 2, 0, 0), (1, 2, 3, 0)],
        [(0, 1, 0, 7), (0, 2, 0, 7), (0, 2, 0, 8)],
        [(i, 1, 0, 0) for i in range(1, 12)],
    ):
        samples.append([seq, trace(seq)])
    return dict(paths=sum(result.values()), decisions=count, final_size=result, samples=samples)


def gates(vm):
    prime(vm)
    vm.put(PACKET, vm.reference)
    ok = []
    for key in range(65536):
        vm.put(PACKET + 0x136, p16(0) + p16(key))
        if vm.run(0x228E22C, rcx=PACKET) & 255:
            ok.append(key)
    check(tuple(ok) == SUBS, "secondary keys")
    for key in KEYS + SUBS + (0xFFFF,):
        vm.put(PACKET + 0x136, p16(key) + p16(0))
        check(vm.run(0x228E22C, rcx=PACKET) & 255 == 1, "first pass")
    out = []
    for enabled, secondary, grade in product((False, True), (False, True), (None, 200)):
        for first, second in [(0, 0), (0, KEYS[0]), (KEYS[0], 0), (KEYS[0], KEYS[1])] + [
            (0, k) for k in SUBS
        ]:
            prime(vm, grade, enabled)
            if secondary:
                vm.run(0x6FDB28, rcx=STATE, rdx=0xD227, r8=80)
            dispatch = bool((enabled or secondary) and (first or second in ok))
            tok, n, m, rows = packet_event(vm, first, second, dispatch=dispatch)
            check(
                (n, m) == (int(dispatch and enabled), int(dispatch and secondary))
                and len(rows) == n + m,
                "history sizing",
            )
            out.append(
                [enabled, secondary, grade, hex(first), hex(second), dispatch, tok.hex(), n, m]
            )
    return dict(
        secondary_inputs=65536,
        accepted_without_primary=list(map(hex, ok)),
        primary_with_zero_secondary=len(KEYS + SUBS) + 1,
        columns="damage cost grace_raw primary secondary call token damage_count cost_count".split(),
        cases=out,
    )


def current(vm, owner=ACTOR):
    mem = owner + 0x2DC0
    history = mem + 0x408
    from status_atlas import count

    n = vm.val(history + 0x90)
    m = vm.val(history + 0x128)
    rows = walk(vm, mem)
    other = getattr(vm, "external_status", {})
    external_count = 0
    if owner in other:
        from status_factory import pointer

        extra = other[owner]
        check(set(rows).issuperset(extra), "missing explicitly registered external status")
        for _, p in sorted(extra):
            if vm.peek(p + 0x14, 1)[0] & 1:
                external_count += vm.run(pointer(vm, pointer(vm, p) + 0x78), rcx=p) & 255
        rows = [r for r in rows if r not in extra]
    check(
        len(rows) == count(vm, mem) - external_count == bool(n) + bool(m),
        ("classification", n, m, rows),
    )
    vals = [None, None, None, None, 1.0]
    for k, p in rows:
        src = u16(vm.peek(p + 0x74, 2))
        tm = vm.fp(p + 0x20)
        value = vm.fp(p + 0xA8)
        if src in SOURCES:
            check(
                n and src == SOURCES[n - 1] and abs(value - RATE[n - 1] / 1000) < 1e-6,
                "damage mapping",
            )
            vm.run(0x230DD9C, rcx=p)
            vals[0:2] = [tm, value]
            vals[4] = vm.xmm(0)
            check(abs(value * (1 + vm.fp(BANK + 0xB48)) - vals[4]) < 1e-6, "effective")
        else:
            check(
                m and src == DOWN[m - 1] and abs(value - COST[m - 1] / 1000) < 1e-6, "cost mapping"
            )
            vals[2:4] = [tm, value]
    return [n, m, len(rows), *vals]


def probe(vm, alt):
    a = after(vm, alt)
    check(a[2] == 2 and a[3:5] == [int(vm.raw_physical), int(vm.raw_elemental)], "pre floor")
    return [a[0], *a[3:], vm.raw_physical, vm.raw_elemental]


def response(vm):
    from paths import observe

    observe(vm)
    out = []
    for enabled, second, grade in product((0, 1), (0, 1), (None, 200)):
        prime(vm, grade, bool(enabled))
        if second:
            vm.run(0x6FDB28, rcx=STATE, rdx=0xD227, r8=80)
        base = {}
        for i, key in enumerate((None,) + KEYS):
            if key is not None:
                packet_event(vm, key, key, dispatch=bool(enabled or second))
            standing = current(vm)
            check(standing[:2] == [enabled * i, second * i], ("progression", i, standing))
            for alt in (0, 1):
                result = probe(vm, alt)
                if i == 0:
                    base[alt] = result
                want = standing[7] if not alt else 1.0
                check(
                    result[0] == base[alt][0]
                    and result[4] == base[alt][4]
                    and all(abs(want * x - y) < 0.002 for x, y in zip(base[alt][-2:], result[-2:])),
                    ("HP/Ki", i, standing, alt, result, base),
                )
                out.append([enabled, second, grade or 0, i, alt, *standing, *result])
        print("sweep", enabled, second, grade, out[-2][16], out[-1][16], flush=True)
    return out


def timeline(vm):
    from machine import same

    tests = []
    for steps, scaling, actor in product((1, 5, 9), (1.0, 1.125, 1.5), (1.0, 2.0)):
        prime(vm)
        vm.put(STATE + 0x1AC, f(scaling))
        vm.put(MEM + 0x1C, f(actor))
        for skill in KEYS[:steps]:
            packet_event(vm, skill, skill)
        s = current(vm)
        t = s[3]
        want = 300 * (10 - steps) + (scaling * 100 - 100) * actor
        same(t, want, "extension")
        tick(vm, 1.0)
        early = current(vm)
        packet_event(vm, KEYS[steps - 1], KEYS[steps - 1])
        repeated = current(vm)
        check(early == repeated and early[3] == t - 1, "refresh")
        if steps == 9:
            packet_event(vm, 0xEE16, 0xEE16)
            check(current(vm) == early, "cap refresh")
        at_zero = tick(vm, t - 1)
        stale = current(vm)
        stale_hit = probe(vm, 0)[3]
        next_step = tick(vm, 0.0)
        after_clear = current(vm)
        clean_hit = probe(vm, 0)[3]
        check(
            stale[0] == steps
            and stale[3] == 0
            and at_zero["count"] == 1
            and next_step["count"] == 0
            and not any(after_clear[:3])
            and stale_hit > clean_hit,
            "retirement boundary",
        )
        _, n, _, _ = packet_event(vm, KEYS[steps - 1], KEYS[steps - 1])
        check(n == 1, "reuse after expiry")
        tests.append(
            [
                steps,
                scaling,
                actor,
                t,
                early[3],
                repeated[3],
                stale[3],
                stale[0],
                after_clear[0],
                stale_hit,
                clean_hit,
                n,
            ]
        )
    prime(vm, None)
    vm.run(0x6FDB28, rcx=STATE, rdx=0xD227, r8=80)
    order = []
    for a, b in (
        (0x60C7, 0x60C7),
        (0x454C, 0x454C),
        (0x454C, 0x454C),
        (0x454C, 0x454C),
        (0x17FA, 0x17FA),
        (0x17FA, 0x17FA),
        (0x17FA, 0x17FA),
        (0xAC06, 0xAC06),
        (0xAC06, 0),
        (0xAC06, 0),
        (0xAC06, 0),
    ):
        before = current(vm)
        hit = probe(vm, 0)
        packet_event(vm, a, b)
        after_entry = current(vm)
        order.append(
            [
                hex(a),
                hex(b),
                before[0],
                hit[3],
                after_entry[0],
                after_entry[1],
                after_entry[2],
                after_entry[3],
            ]
        )
    check([r[2] for r in order] == [0, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4], "ordered packets")
    tick(vm, 5000.0)
    tick(vm, 0.0)
    check(current(vm)[:3] == [0, 0, 0], "two expiries")
    return tests, order


def main():
    vm = Lab()
    setup(vm)
    clock_input(vm)
    grades = response(vm)
    times, order = timeline(vm)
    prime(vm, None)
    first_repeat = []
    for idx in range(3):
        count = current(vm)[0]
        total = after(vm)[5]
        if idx < 2:
            packet_event(vm, 0x60C7, 0x60C7)
        first_repeat.append([count, total, current(vm)[0]])
    check(first_repeat == [[0, 624, 1], [1, 650, 1], [1, 650, 1]], ("repeat", first_repeat))
    print("timeline", times[:1], flush=True)
    pairs = compare(vm)
    print("pairs", pairs["paths"], pairs["decisions"], flush=True)
    checks = gates(vm)
    check(len(grades) == 160 and len(times) == 18 and len(checks["cases"]) == 96, "stack coverage")
    write(
        "versatility.json",
        dict(
            scope="Controlled dispatch from the selected state through the first event call at 938FFE. Direct actor helpers return flags 0,1 for DF,E7. The mixed contact follows separately and does not enqueue an event. No claim that all buttons, copies of a skill or hit positions produce these tokens.",
            sources=list(map(hex, SOURCES)),
            cost_sources=list(map(hex, DOWN)),
            skills=list(map(hex, KEYS)),
            pairs=pairs,
            gates=checks,
            columns="damage cost grace_raw requests replacement damage_count cost_count active hp_time hp_value cost_time cost_value multiplier input physical elemental sum ki used_lookup raw_physical raw_elemental".split(),
            rows=grades,
            clock_fields="state_1ac actor_2ddc row_24 extra nominal final_scale".split(),
            clock_examples=vm.events[:10],
            time_fields="steps state_1ac actor_2ddc initial after_tick after_repeat zero clock_zero_count next_count zero_hit next_hit restart".split(),
            time=times,
            order_fields="first second previous contact next next_cost positive time".split(),
            ordered=order,
            initial_repeat=first_repeat,
        ),
    )
    write("versatility-native.json", vm.receipt())
    print("complete", len(grades), len(times), checks["accepted_without_primary"], flush=True)


if __name__ == "__main__":
    main()
