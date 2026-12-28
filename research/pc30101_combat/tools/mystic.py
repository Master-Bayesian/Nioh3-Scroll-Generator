"""Read the primary selection and the separate Mystic Dyad slot through the current collector."""

from groups import add
from lab import check, p16, p32, u32, write
from machine import ACTOR, BANK, PLAYER, STACK, STATE, STORE, Lab, q
from passive_skills import LOCAL, configure, entries, pairs, presented
from stat_builder import build
from status_factory import permit

FIRST = 0xC723
OTHER = 0xD609


def setup(vm):
    configure(vm)
    vm.allow(0x3199AC, 0x319A16, "four selection invocations")
    vm.allow(0xD10EE0, 0xD110C7, "selection including unwind continuations")
    for a in (0x59A40C, 0x59A478, 0x59A4E8):
        permit(vm, a)
    vm.put(PLAYER + 0x6110, bytes(24 * 8))
    vm.buffer(0x3F000000, 0x2000)
    vm.put(0x3F0003B0, q(0x3F001000))


def choose(vm, style, kind):
    vm.run(
        0x3199AC,
        0x319A16,
        rsi=STORE,
        rdi=0,
        rbx=ACTOR,
        r13=kind & 0xFFFFFFFF,
        rbp=STACK + 0x100,
        frame={0x30: p32(style), 0x38: q(LOCAL), 0x48: q(ACTOR)},
        limit=300000,
    )
    return entries(vm, style)


WEAPONS = (
    0x9F24,
    0x39D9,
    0xF49C,
    0xD6B,
    0xCBB2,
    0x2FC2,
    0xF835,
    0xB11C,
    0x86F3,
    0x9C80,
    0x5EF1,
    0x61B2,
    0x5EF,
    0x6081,
    0xD76F,
    0x8256,
)
INDIVIDUAL = (
    0xE16D,
    0x336F,
    0x75B8,
    0xB6E8,
    0xFDDA,
    0xB932,
    0x3B94,
    0x87E3,
    0x58FA,
    0x337B,
    0x6AFB,
    0x5F71,
    0x7321,
    0xBA9A,
    0xB2C9,
    0x8414,
)
WIDE = (0xF0E7, 0x8CE2, 0xAFD5)


def role(family):
    return int(not (1 << family) & 0x54B5)


def choose_pair(vm, style, kind, first, second, group=0, slot=None):
    family = presented(vm, style, WEAPONS[kind])
    check(kind == family, ("family", kind, family))
    vm.put(PLAYER + 0x6110, bytes(24 * 8))
    vm.put(PLAYER + 0x6110 + (kind if slot is None else slot) * 8, p16(first) + p16(second))
    if group:
        add(vm, group, 0, style)
    initial = choose(vm, style, family)
    data = build(vm)
    check(initial == data[-1], ("unexpected group", initial, data[-1]))
    ok = bool(vm.run(0x59A40C, rcx=STATE, rdx=family) & 255)
    old = vm.peek(ACTOR, 8)
    vm.put(ACTOR, q(0x3F000000))
    vm.run(0x59A248, rcx=STATE)
    vm.put(ACTOR, old)
    return initial, entries(vm, style), ok


def selected(vm):
    from groups import group_rows, model

    r = group_rows(vm.ar)
    out = []
    dyads = []
    for key, rule in vm.rules.items():
        if rule[0xB9] != 1 or not u32(rule, 28) & 1:
            continue
        index = rule[0xAC]
        j = index if index < 16 else 0
        s = role(j)
        give = pairs(vm.levels[key], 1)
        p, m, g = choose_pair(vm, s, j, key, 0, slot=index)
        check(model(r, give) == p == m and not g, ("primary", s, index, hex(key), p, m, g, give))
        a, b, g = choose_pair(vm, s, j, 0, key, 0xAFD5, slot=index)
        expected = model(r, [(0xAFD5, 0)] + (give if index < 16 else []))
        check(
            g and b == expected and a == expected[:1],
            ("secondary", s, index, hex(key), a, b, g, expected),
        )
        out.append([index, hex(key), s, p, a, b])
    for j, key in enumerate(WEAPONS):
        options = [int(row[1], 16) for row in out if row[0] == j]
        check(len(options) == 2, (j, options))
        for k in (0,) + INDIVIDUAL + WIDE:
            s = role(j)
            x, y = options
            if not pairs(vm.levels[y], 1):
                x, y = y, x
            a, b, g = choose_pair(vm, s, j, x, y, k)
            allowed = k in (INDIVIDUAL[j], WIDE[s], WIDE[2])
            initial = ([(k, 0)] if k else []) + pairs(vm.levels[x], 1)
            final = initial + (pairs(vm.levels[y], 1) if allowed else [])
            check(
                g == allowed and a == model(r, initial) and b == model(r, final),
                ("gate", s, j, hex(k), g, a, b, initial, final),
            )
            dyads.append([j, hex(key), s, hex(k), hex(x), hex(y), g, a, b])
    return out, dyads


def rear(vm):
    from versatility import (
        CHAIN,
        NODE,
        PACKET,
        SCRATCH,
        emit,
        make,
        prime,
        q,
        record,
        release,
        sample,
    )

    result = []
    for fst, snd, modifier in (
        (0, 0, 0),
        (FIRST, 0, 0),
        (OTHER, 0, 0),
        (FIRST, OTHER, 0),
        (FIRST, OTHER, 0xE16D),
        (FIRST, OTHER, 0x336F),
        (FIRST, OTHER, 0xF0E7),
        (FIRST, OTHER, 0x8CE2),
        (FIRST, OTHER, 0xAFD5),
    ):
        a, b, dyad = choose_pair(vm, 0, 0, fst, snd, modifier)
        flags = vm.peek(BANK + 0x460, 2).hex()
        prime(vm, rebuilt=True)
        for family, rear_bit, alt in (
            (0x1909, 0, 0),
            (0x1909, 1, 0),
            (0x1909, 1, 1),
            (0x5FFF, 1, 0),
        ):
            vm.constant(0x4EADBC8, q(0), "no registered peers")
            vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
            src = make(vm, record(vm, alt << 39))
            flag, _ = emit(vm)
            ret, z, _, _ = sample(
                vm,
                (CHAIN + 0x12, p16(14)),
                (CHAIN + 0x20, b"\0"),
                (PACKET + 0x18, p32(100)),
                (PACKET + 0x148, p32(family)),
                (PACKET + 0x282, bytes([rear_bit])),
            )
            got = 0x6A050D in vm.history
            release(vm)
            vm.put(ACTOR + 0x3B0, q(0))
            vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty peers")
            result.append(
                [
                    hex(fst),
                    hex(snd),
                    hex(modifier),
                    dyad,
                    flags,
                    hex(family),
                    rear_bit,
                    alt,
                    got,
                    src[2],
                    ret,
                    *z[:4],
                ]
            )
    return result


def main():
    vm = Lab()
    setup(vm)
    rows, matrix = selected(vm)
    hits = rear(vm)
    check(len(rows) == 36 and sum(bool(x[3]) for x in rows) == 28, "selected rows")
    check(len(matrix) == 320 and sum(x[6] for x in matrix) == 48, "dyad rows")
    check(len(hits) == 36 and sum(x[8] for x in hits) == 4, "rear controls")
    for r in hits:
        x, y, k, b, flags, family, back, alt, got, source, ret, ph, el, hp, ki = r
        active = x == hex(OTHER) or y == hex(OTHER) and b
        check(flags == bytes([int(x == hex(FIRST)), int(active)]).hex(), "flag state")
        check(got == bool(active and family == "0x1909" and back and not alt), ("rear", r))
        base = hits[hits.index(r) % 4]
        if got:
            check(
                [ph, el, hp] == [792, 414, 1206] and [*base[11:14]] == [660, 345, 1005],
                ("bonus", r, base),
            )
        else:
            check(r[9:] == base[9:], ("inactive", r, base))
    print(
        "rows",
        len(rows),
        len(matrix),
        sum(z[6] for z in matrix),
        vm.combat_rates.get(0x75D),
        flush=True,
    )
    write(
        "mystic.json",
        dict(
            scope="Primary and secondary selection words injected into a fixture with empty learned maps. Secondary collector invoked separately with a player-shaped owner. No skill acquisition, universal validity of pairs or complete skill effects.",
            primary_fields="slot skill style initial secondary_before secondary_after".split(),
            primary=rows,
            matrix_fields="family weapon style group primary secondary allowed early late".split(),
            matrix=matrix,
            rear_fields="primary secondary grant dyad bytes_460_461 family rear row_bit39 read_bonus attack ret physical elemental hp ki".split(),
            rear_rate=vm.combat_rates.get(0x75D),
            rear=hits,
        ),
    )
    write("mystic-native.json", vm.receipt())


if __name__ == "__main__":
    main()
