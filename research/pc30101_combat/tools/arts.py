"""Probe every skill at the PC 3.01.01 weapon emitter, separate consumer and Arts gate."""

from collections import Counter, defaultdict

from curves import by_key, interp
from groups import add, clear, dispatch
from lab import check, f32, i32, p16, p32, u16, u32, write
from machine import (
    ACTOR,
    BANK,
    NODE,
    PACKET,
    SCRATCH,
    STACK,
    STATE,
    Lab,
    f,
    fl,
    q,
    same,
)
from names import skills
from resources import extras

ONE = f(1) + f(1)
WEAPON = ACTOR + 0x590
FRAME = SCRATCH + 0x1000
EMITTER = (0x931878, 0x93195D)
CONSUMER = (0x6A4101, 0x6A4214)
ARTS = (0x69E707, 0x69E858)


def branch(vm, atk, hell, enh):
    vm.put(PACKET + 0x136, p16(atk))
    vm.put(PACKET + 0x29B, bytes([int(hell), int(enh)]))
    fields = (FRAME + 0x20, FRAME + 0x48, FRAME + 0x98)
    for a in fields:
        vm.put(a, ONE)
    vm.run(*CONSUMER, r14=PACKET, rdi=0, rbp=FRAME, frame={0x68: q(ACTOR)})
    for a in fields:
        same(vm.fp(a + 4), 1, ("negative side", atk, hell, enh))
    return tuple(vm.fp(a) for a in fields)


def emitted(vm, atk, weapon, hell_on_record=0, crucible=0, **gate):
    vm.put(WEAPON + 0x10, p16(hell_on_record) + p16(weapon))
    vm.put(WEAPON + 0x18, p32(crucible << 20))
    vm.put(PACKET + 0x136, p16(atk))
    vm.put(PACKET + 0x29A, b"\xff\xff\xff")
    vm.run(
        *EMITTER,
        rdi=PACKET,
        r15=0,
        r14=1,
        rbx=gate.get("eligible", 1),
        rcx=gate.get("other", 0),
        r11=gate.get("source", ACTOR),
    )
    return tuple(vm.peek(PACKET + 0x29A, 3))


def rules(vm):
    ar = vm.ar
    rows = {u16(r, 24): r for r in ar.rows(351, 196, 1191)}
    check(len(rows) == 1191, "rule key")
    names = skills(ar, rows)
    child = defaultdict(list)
    for k, b in rows.items():
        for j in (0x70, 0x74, 0x78):
            x = u16(b, j)
            if x:
                child[x].append(k)
    hell_table = {u16(r, 24): [u16(r, 26), u16(r, 28)] for r in ar.rows(827, 32, 43)}
    candidates = {
        k for k, r in rows.items() if r[0xAC] < 16 and (u32(r, 28) & 0x300000) and k not in child
    }
    check(len(candidates) > 300, "candidate size")
    print("candidates", len(candidates), "child", len(child), "hell", len(hell_table), flush=True)
    vm.put(WEAPON, p32(1))
    vm.put(WEAPON + 0xF68, b"\x01")
    vm.put(WEAPON + 0x14, p32(99900))
    vm.put(WEAPON + 0x30, b"\x05")
    values = {u32(r, 20): fl(i32(r, 16) * f32(r, 24)) for r in ar.rows(616, 32)}
    hp, ki = values[0xB6EC], values[0x2D09]
    matrix = by_key(ar, True)
    hell_factor = interp(matrix[0x4058], 4, 5)
    hist = Counter()
    out = []
    links = {}
    for k, row in rows.items():
        flags = u32(row, 28)
        direct = (flags >> 20) & 3
        hell = bool(flags & 0x8000)
        mapped = k if k != 0x40BA else 0x578B
        parent = u16(row, 36)
        resolved = u16(rows[mapped], 36)
        root = resolved if resolved and resolved in rows else mapped
        mode = (u32(rows[root], 28) >> 20) & 3
        pred = (hp if mode & 1 else 1, hp if mode & 1 else 1, ki if mode & 2 else 1)
        for h, e in ((0, 0), (0, 1), (1, 0), (1, 1)):
            got = branch(vm, k, h, e)
            expected = (hell_factor, 1, 1) if h else pred if e and k else (1, 1, 1)
            for a, b in zip(got, expected):
                same(a, b, (hex(k), h, e, hex(root), direct, mode))
            hist["consumer_checks"] += 1
        accepted = ({mapped, parent} | set(child.get(mapped, []))) - {0}
        trial = accepted | {0, k, 0xFFFF}
        if k == 0:
            accepted = set()
        for weapon in sorted(trial):
            emitted_flags = emitted(vm, k, weapon, hell_on_record=k, crucible=k % 2)
            expected = (k % 2, int(hell and k != 0), int(weapon in accepted))
            check(
                emitted_flags == expected, ("packet", hex(k), hex(weapon), emitted_flags, expected)
            )
            hist["emitter_checks"] += 1
        valid = sorted(accepted & candidates)
        for a in valid:
            links.setdefault(a, []).append(k)
        if direct:
            hist["flagged"] += 1
            hist[f"raw_mode_{direct}"] += 1
            hist[
                "candidate" if k in candidates else "derived" if k in child else "outside_melee"
            ] += 1
            if k in candidates:
                hist[f"candidate_{direct}"] += 1
                hist[f"family_{row[172]}"] += 1
        if hell:
            hist["hell_tagged"] += 1
        if valid:
            hist["matched_by_candidate"] += 1
            hist[f"matched_mode_{mode}_hell_{int(hell)}"] += 1
        out.append(
            [
                hex(k),
                names["en"].get(k),
                names["zh"].get(k),
                row[172],
                hex(flags),
                direct,
                hex(parent),
                [hex(a) for a in child.get(k, [])],
                k in candidates,
                hell,
                hell_table.get(k),
                hex(root),
                mode,
                [hex(a) for a in valid],
            ]
        )
    for a in (0x606, 0x6EB6, 0x40BA, 0x578B):
        print("edge", next(r for r in out if int(r[0], 16) == a))
        for other in (0, 0xFFFF, a):
            expected = emitted(vm, a, a)
            check(emitted(vm, a, a, other) == expected, "Hell slot changed branch")
            for inputs in ({"source": 0}, {"other": 1}, {"eligible": 0}):
                check(emitted(vm, a, a, other, 1, **inputs) == (0, 0, 0), "gate")
    print("summary", hist)
    write(
        "martial.json",
        dict(
            scope="Full static PC 3.01.01 rules with isolated packet emitter and consumer. Table membership does not establish drops, reachability, equipped state or complete hit damage.",
            summary=hist,
            option_factors=[hp, ki, hell_factor],
            columns=[
                "skill",
                "en",
                "zh",
                "family_u8",
                "flags",
                "direct_mode",
                "parent",
                "listed_by",
                "melee_candidate",
                "hell_bit",
                "ord827_kind_min",
                "consumer_key",
                "consumer_mode",
                "matching_candidates",
            ],
            mode_bits={"1": "physical and elemental", "2": "Ki"},
            rows=out,
            candidates_without_a_packet_match=[hex(k) for k in sorted(candidates - set(links))],
            hell_table_not_flagged=[
                hex(k) for k in hell_table if k and k in rows and not u32(rows[k], 28) & 0x8000
            ],
            hell_flag_not_in_827=[r[0] for r in out if r[9] and not r[10]],
            candidate_matches={hex(k): [hex(x) for x in v] for k, v in sorted(links.items())},
        ),
    )


def arts(vm):
    vm.put(ACTOR + 0x2D90, q(STATE))
    vm.put(PACKET + 0x1C8, q(NODE))
    vm.put(NODE + 0x3B0, q(NODE + 0x800))
    vm.put(PACKET + 0x17C, p32(123) + p32(456))
    samples = []
    for raw in (0, 100, 200, 300):
        vm.put(BANK, bytes(0x4000))
        clear(vm)
        add(vm, 0x62C5, raw)
        dispatch(vm)
        gain = vm.fp(BANK + 0x168)
        same(gain, fl(raw * fl(0.001)), ("Arts group", raw))
        for start in (1, 1.6):
            for action in (-0.05, 0, 0.0001, 0.22625, 0.344, 0.5):
                for actor in (0, 0.11):
                    vm.put(ACTOR + 0x2DF4, f(actor))
                    vm.put(PACKET + 0x178, f(action))
                    vm.put(PACKET + 0x2A9, b"\x00")
                    vm.put(PACKET + 0x2F4, bytes(8))
                    vm.put(NODE + 0x88A, b"\x00")
                    vm.put(FRAME - 0x80, ONE)
                    vm.put(FRAME + 0x40, ONE)
                    vm.run(
                        *ARTS,
                        rbp=FRAME,
                        rsi=STATE,
                        r14=PACKET,
                        xmm8=1.0,
                        xmm15=0.0,
                        frame={0x30: f(start) + f(1), 0x38: ONE, 0x40: q(ACTOR)},
                    )
                    active = action > 0
                    factor = fl(fl(fl(fl(action) + fl(actor)) + gain) + 1) if active else 1.0
                    same(vm.fp(STACK + 0x30), fl(fl(start) + fl(factor - 1)), "physical pool")
                    same(vm.fp(STACK + 0x38), factor, "elemental pool")
                    for off in (-0x80, 0x40):
                        check(vm.peek(FRAME + off, 8) == ONE, "other pools modified")
                    check(
                        vm.peek(PACKET + 0x2A9, 1)
                        == vm.peek(NODE + 0x88A, 1)
                        == bytes([int(active)]),
                        "art gate marker",
                    )
                    check(
                        vm.val(PACKET + 0x2F4) == 123 * int(active)
                        and vm.val(PACKET + 0x2F8) == 456 * int(active),
                        "metadata",
                    )
                    samples.append(
                        [
                            raw,
                            start,
                            action,
                            actor,
                            vm.fp(STACK + 0x30),
                            vm.fp(STACK + 0x38),
                            active,
                        ]
                    )
    write(
        "arts-gate.json",
        dict(
            scope="PC 3.01.01 original gate on a synthetic eligible hit. No premise that a skill always supplies packet +0x178.",
            columns=[
                "raw_62c5",
                "physical_initial",
                "packet_178",
                "actor_2df4",
                "physical_after",
                "elemental_after",
                "active",
            ],
            rows=samples,
        ),
    )
    print("Arts gate", len(samples))


def main():
    vm = Lab()
    extras(vm)
    vm.allow(0x3F3190)
    for span in (EMITTER, CONSUMER, ARTS):
        vm.allow(*span)
    rules(vm)
    arts(vm)
    write("martial-native.json", vm.receipt())


if __name__ == "__main__":
    main()
