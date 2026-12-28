"""Cross-check the unsplit hit computation on a minimal two-actor, two-bank scene."""

import json
from collections import Counter
from itertools import product

from attack_defense import ATK, LIFE, coefficient, corrected
from contacts import prepare
from lab import RECORDS, check, p16, p32, write
from machine import (
    ACTOR,
    BANK,
    END,
    NODE,
    PACKET,
    SCRATCH,
    STACK,
    STATE,
    STORE,
    ContextError,
    Lab,
    f,
    fl,
    q,
    same,
)
from neutral import reset, reset_ranges
from packet_filters import DESC, ROW, TARGET
from packet_filters import setup as orient
from status_factory import permit

MAIN = 0x69A814
FIRST = 0x6A4901
OTHER = BANK + 0x2000
INCOMING = STATE + 0x4000
TGT = NODE + 0xB000
WORLD = SCRATCH + 0x15000
COLUMNS = ["physical", "elemental", "total", "ki", "guard", "ailment", "max_ki"]
OFFSETS = (0x224, 0x228, 0x218, 0x220, 0x22C, 0x238, 0x250)


def direct_scope(vm):
    log = json.loads((RECORDS / "rea-seeds.json").read_bytes())
    requested = {
        int(x[0], 16) for g in log["runs"] for x in g["entries"] if x[1] != "excluded_interior"
    }
    addresses = Counter()
    indirect = []
    for x in vm.image.dis(MAIN):
        if x.mnemonic == "call":
            if x.op_str.startswith("0x"):
                addresses[int(x.op_str, 16)] += 1
            else:
                indirect.append(hex(x.address))
    check(
        not addresses.keys() - requested, ("unreviewed direct calls", addresses.keys() - requested)
    )
    vm.allow(MAIN)
    missing = []
    for k in sorted(addresses):
        if any(p.start == k for p in vm.scope):
            continue
        if vm.image.fnat(k):
            permit(vm, k)
            continue
        end = None
        for i in vm.image.dis(k, k + 512):
            if i.mnemonic == "int3":
                break
            if i.mnemonic in ("ret", "jmp"):
                end = i.address + i.size
        if end:
            vm.allow(k, end, "direct leaf " + hex(k))
        else:
            missing.append(hex(k))
    bounds = {p.start: p.end for p in vm.scope}
    secondary = Counter()
    for k in sorted(addresses):
        if k not in bounds:
            continue
        for i in vm.image.dis(k, bounds[k]):
            if i.mnemonic in ("call", "jmp") and i.op_str.startswith("0x"):
                a = int(i.op_str, 16)
                if not k <= a < bounds[k] and a not in bounds and vm.image.fnat(a) in (a, None):
                    secondary[a] += 1
    for a in sorted(secondary.keys() & requested):
        if vm.image.fnat(a) == a and vm.image.fn[a] - a < 8192:
            permit(vm, a)
    check(
        (len(addresses), sum(addresses.values()), len(indirect), len(missing))
        == (247, 1740, 10, 0),
        "static call inventory",
    )
    return dict(
        targets=len(addresses),
        direct_calls=sum(addresses.values()),
        indirect_sites=indirect,
        unbound=missing,
    )


def blank_tree(vm, at, root):
    vm.put(at, q(root) + q(0))
    vm.put(root, q(root) * 3 + b"\1\1" + bytes(6))


def configure(vm):
    prepare(vm)
    reset_ranges(vm)
    scope = direct_scope(vm)
    for a in (
        0x9F59C0,
        0x4F228C,
        0x6FC750,
        0x210C90,
        0x356058,
        0x18889C,
        0x32BEF0,
        0x2422AD0,
        0x2422F54,
        0xE9E498,
        0x174100,
        0x955F60,
        0x631CC,
        0x18E22C,
        0x109AA30,
        0x21A864,
        0x699888,
        0x6FB6B4,
        0x322520,
        0x2291124,
        0x633E0,
        0x92E734,
        0x1C5D3C8,
        0x3580CC,
        0x358188,
        0x35542C,
        0x250194,
        0x25035C,
        0x581BAC,
        0x581C20,
        0x5995F4,
        0x59973C,
        0xA0F70C,
        0xAFEDC0,
        0x231104C,
        0x2312588,
        0x23135C4,
        0x320A18,
        0x5391EC,
    ):
        permit(vm, a)
    vm.allow(0x1BAA544, 0x1BAA568, "two split branches of 599064")
    vm.allow(0x109B777, 0x109B780, "cold return of 109afb0")
    vm.constant(0x48F3848, q(0), "no optional short condition")
    vm.constant(0x48F1D64, p32(0), "optional condition clear")
    vm.constant(0x48F1640, q(WORLD), "synthetic world")
    vm.constant(0x4EADBC8, q(0), "no additional registered actors")
    vm.put(WORLD, q(WORLD + 0x100))
    vm.put(WORLD + 0x110, q(WORLD + 0x3000))
    vm.put(WORLD + 0x3000, q(WORLD + 0x3000))
    vm.put(WORLD + 0x100 + 0x2690, b"\1")
    vm.put(WORLD + 0x100 + 0x2838 + 8, q(WORLD + 0x3200))
    vm.put(WORLD + 0x100 + 0x2838 + 0x18, q(WORLD + 0x3300))
    vm.put(WORLD + 0x3300, q(WORLD + 0x3200) * 2)
    for j, (actor, state, bank, agent) in enumerate(
        ((ACTOR, STATE, BANK, LIFE), (TARGET, INCOMING, OTHER, TGT))
    ):
        reset(vm, state, bank, actor + 0x2DC0)
        vm.put(actor + 0x2D90, q(state))
        vm.put(state + 8, q(actor))
        vm.put(state + 0x7D8, q(STORE + j * 0x8000))
        vm.put(STORE + j * 0x8000 + 8, q(actor))
        vm.put(actor + 0x50, q(100000) + q(100000))
        vm.put(actor + 0xAC, f(10000))
        vm.put(actor + 0x3120, q(actor))
        vm.put(actor + 0x377C, f(1))
        vm.put(actor + 0x3798, f(1))
        vm.put(actor + 0x37A0, f(1))
        for idx, off in enumerate((0x3128, 0x3160, 0x3170, 0x3188, 0x3198, 0x31A8, 0x31B8)):
            blank_tree(vm, actor + off, SCRATCH + 0xB000 + j * 0x1000 + idx * 0x80)
        sentinel = SCRATCH + 0xD000 + 0x1000 * j
        vm.put(actor + 0x34F0, q(sentinel) + q(8))
        vm.put(sentinel, q(sentinel + 0x100) + q(sentinel + 0x800))
        for n in range(8):
            link = sentinel + (n + 1) * 0x100
            vm.put(
                link,
                q(link + 0x100 if n < 7 else sentinel) + q(link - 0x100) + q(0) + q(link + 0x30),
            )
            vm.put(link + 0x30 + 0x54, p32(n))
        vm.put(agent, q(NODE + 0xC000))
        vm.put(agent + 0xE0, q(actor))
        vm.put(agent + 0xE34, f(1) * 11)
        vm.put(agent + 0xE98, f(1) * 3)
    vm.put(TGT + 0xE8, q(NODE + 0x12000))
    vm.put(NODE + 0x12020, q(NODE + 0x13000))
    vm.put(INCOMING + 0x1C8, p32(2636))
    vm.put(ACTOR + 0x110, f(0) + f(0) + f(100) + f(0))
    vm.put(ACTOR + 0x2E6C, f(1))
    vm.put(ROW, bytes(192))
    vm.put(ROW + 0x10, p16(26))
    vm.put(ROW + 0x1E, p16(100))
    vm.put(ROW + 0x20, b"\xff")
    vm.put(ROW + 0x56, b"\xff" * 6)
    vm.put(PACKET + 0x14, p32(0xFFFFFFFF))
    vm.put(PACKET + 0x158, f(1) * 4)
    vm.put(PACKET + 0x1EC, p32(0xFFFFFFFF))
    vm.put(PACKET + 0x1E4, p32(0xFFFFFFFF))
    vm.put(PACKET + 0x288, bytes([1, 1]))
    orient(vm, 90, 0, 0)
    vm.put(NODE + 0x10000 + 0x31A, p16(100) * 2)
    vm.put(DESC + 0x31A, p16(100) * 4)
    return scope


def run_hit(vm, stop=END):
    try:
        ret = vm.run(MAIN, stop, stack=STACK - 8, stop_sp_delta=-0x618, rcx=PACKET, limit=260000)
    except ContextError as exc:
        ip = vm.reg_get("rip")
        print(str(exc), flush=True)
        if vm.image.lo <= ip < vm.image.hi:
            x = next(vm.image.dis(ip, ip + 16))
            print(x.mnemonic, x.op_str, flush=True)
        print(
            {
                r: hex(vm.reg_get(r))
                for r in (
                    "rax",
                    "rbx",
                    "rcx",
                    "rdx",
                    "rdi",
                    "rsi",
                    "r8",
                    "r9",
                    "r10",
                    "r11",
                    "r12",
                    "r13",
                    "r14",
                    "r15",
                )
            }
        )
        raise
    return ret, [vm.fp(PACKET + k) for k in OFFSETS]


def fields(vm):
    return [vm.fp(PACKET + k) for k in OFFSETS]


def trace(vm):
    import unicorn as u

    def observe(uc, ip, size, user_data):
        if ip == FIRST:
            vm.points[ip] = fields(vm)
        else:
            vm.points[ip] = [vm.xmm(i) for i in (10, 9, 12, 13, 14)]

    vm.points = {}
    for ip in (0x69BEE8, 0x69C06A, 0x6A18B0, 0x6A25EA, 0x6A2679, 0x6A2A85, 0x6A4101, FIRST):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=ip, end=ip)


def sample(vm, *changes):
    vm.put(PACKET, vm.packet)
    changes = ((ACTOR + 0x37A8, p32(0)), *changes)
    before = [(p, vm.peek(p, len(blob))) for p, blob in changes]
    for p, blob in changes:
        vm.put(p, blob)
    vm.points.clear()
    ret, out = run_hit(vm)
    reached = [
        hex(k)
        for k in (0x6A49E3, 0x6A4AD3, 0x6A4B18, 0x6A4B93, 0x6A4CC3, 0x6A4D1E)
        if k in vm.history
    ]
    for p, blob in reversed(before):
        vm.put(p, blob)
    return [ret, out, vm.points.get(FIRST), reached]


def templates(vm):
    from motion_index import i16
    from targets import rows

    hist = Counter()
    probes = []
    for row in rows(vm.ar):
        hist[tuple(i16(row, off) for off in range(0x31A, 0x322, 2))] += 1
    check(sum(hist.values()) == 1163 and hist[(100, 100, 100, 100)] == 1120, "role rates")
    for rates, n in hist.most_common():
        for sender in (0, 1):
            base = NODE + 0x10000 if sender else DESC
            payload = b"".join(p16(val & 65535) for val in rates)
            ret, out, first, _ = sample(vm, (base + 0x31A, payload))
            check(ret == 2 and first == out, "neutral rate branch")
            for j, ix in enumerate((0, 1) if sender else (2, 3)):
                expect = fl([572.1600341796875, 100][j] * fl(fl(0.01) * rates[ix]))
                same(
                    out[0 if j == 0 else 3],
                    max(1, int(expect)) if not j else expect,
                    ("role", sender, rates, j),
                )
            probes.append([*rates, n, sender, out[0], out[3]])
    return probes


def scales(vm):
    rows = []
    for label, addr, pair, integer in [
        ("source descriptor", NODE + 0x10000 + 0x31A, 0, True),
        ("victim descriptor", DESC + 0x31E, 0, True),
        ("victim stat", INCOMING + 0x1CC, 0, True),
        ("victim object", TARGET + 0x3798, 0, False),
        ("victim agent common", TGT + 0xE34, 0, False),
        ("victim agent physical", TGT + 0xE3C, 0, False),
        ("source agent", LIFE + 0xE9C, 0, False),
        ("packet", PACKET + 0x158, 0, False),
        ("source descriptor Ki", NODE + 0x1031C, 3, True),
        ("victim descriptor Ki", DESC + 0x320, 3, True),
        ("victim stat Ki", INCOMING + 0x1D0, 3, True),
        ("victim agent Ki", TGT + 0xE40, 3, False),
        ("packet Ki", PACKET + 0x160, 3, False),
    ]:
        for percent in (0, 50, 80, 100, 150):
            if not integer:
                data = f(percent * 0.01)
            elif addr in (INCOMING + 0x1CC, INCOMING + 0x1D0):
                data = p32(percent)
            else:
                data = p16(percent)
            raw = fl(fl(0.01) * percent) if integer else fl(0.01 * percent)
            ret, out, first, _ = sample(vm, (addr, data))
            expected = [572, 0, 572, 100, 0, 0, 0]
            if addr == LIFE + 0xE9C:
                value = fl(fl(130 * raw) * coefficient(vm.table[ATK], 2632))
                expected[0] = expected[2] = max(1, int(corrected(vm, value, 2632, 2636)[0]))
            elif pair:
                expected[3] = fl(100 * raw)
            else:
                expected[0] = expected[2] = max(1, int(fl(572.1600341796875 * raw)))
            check(ret == 2 and out == first == expected, ("scale", label, percent, expected, out))
            rows.append([label, percent, out[0], out[3]])
    return rows


def elements(vm):
    rows = []
    for by_packet, kind, value in product((0, 1), range(30), (0, 1, 50, 100, 200)):
        extra = [
            (ROW + 0x12, p16(14)),
            (ROW + 0x20, bytes([kind]) if not by_packet else b"\xff"),
            (PACKET + 0x18, p32(value)),
        ]
        if by_packet:
            extra.append((PACKET + 0x14, p32(kind)))
        ret, out, first, _ = sample(vm, *extra)
        check(
            ret == 2 and out == first and out[0] == 572 and out[3] == 100,
            ("element", by_packet, kind, value, out),
        )
        active = kind in (0, 1, 2, 22)
        x = fl(fl(14 * fl(0.01)) * 500)
        raw = fl(fl(fl(value * fl(0.01)) * x) * coefficient(vm.table[ATK], 2632))
        e = corrected(vm, raw, 2632, 2636)[0] if active else 0
        same(vm.points[0x69BEE8][3], e, ("rate", by_packet, kind, value))
        check(
            out[1] == (max(1, int(e)) if active else 0) and out[2] == out[0] + out[1],
            "independent channels",
        )
        rows.append([by_packet, kind, value, e, *out[:6]])
    return rows


def tail(vm):
    cases = {}
    for name, extra in [
        ("baseline", []),
        ("early_control", [(TARGET + 0x48, p32(1))]),
        ("hp_clear", [(NODE + 0x464F, b"\1")]),
        ("skip_clear", [(NODE + 0x464F, b"\1"), (PACKET + 0x28D, b"\1")]),
        (
            "clear_mixed",
            [(NODE + 0x464F, b"\1"), (ROW + 0x12, p16(14)), (PACKET + 0x14, p32(1) + p32(100))],
        ),
        ("back", [(PACKET + 0x282, b"\1")]),
        ("low_hp", [(TARGET + 0x50, q(500) + q(350))]),
    ]:
        cases[name] = sample(vm, *extra)
    check(cases["baseline"][:2] == [2, [572, 0, 572, 100, 0, 0, 0]], "neutral endpoint")
    check(cases["early_control"][:3] == [1, [0] * 7, None], "guard before initial packet")
    check(
        cases["hp_clear"][1] == [0, 0, 0, 100, 0, 0, 0]
        and cases["hp_clear"][2] == cases["baseline"][1],
        "suppression",
    )
    check(
        cases["clear_mixed"][1] == cases["hp_clear"][1] and cases["clear_mixed"][2][2] == 878,
        "suppression, two channels",
    )
    check(
        cases["skip_clear"][1] == cases["baseline"][1] and cases["low_hp"][0] == 0, "tail controls"
    )
    check(cases["back"][1][0] == 686, "back hit")
    grid = []
    for current, value, cached, enabled in product(
        (1, 299, 300, 309, 310, 311, 350, 500, 572, 573, 877, 878, 879, 1000),
        (0, 50, 100, 200),
        (0, 1),
        (0, 1),
    ):
        changes = [
            (TARGET + 0x50, q(1000) + q(current)),
            (OTHER + 0xB20, f(enabled)),
            (TARGET + 0x2DB8, bytes([cached, 1])),
            (ROW + 0x12, p16(14)),
            (PACKET + 0x14, p32(0) + p32(value)),
        ]
        ret, out, first, _ = sample(vm, *changes)
        lethal = current <= first[2]
        rewrite = cached and enabled and lethal and current >= 310
        exp = list(first)
        if rewrite:
            exp[2] = current - 1
            exp[1] = int(fl(fl(first[1] / first[2]) * exp[2]))
            exp[0] = exp[2] - exp[1]
            check([vm.fp(PACKET + j) for j in (0x2B8, 0x2BC)] == first[:2], "old values retained")
        check(
            out == exp and ret == (0 if lethal and not rewrite else 2),
            ("late adjustment", current, value, cached, enabled, first, ret, out, exp),
        )
        check(bool(vm.peek(PACKET + 0x2A4, 1)[0]) == bool(rewrite), "rewrite flag")
        grid.append(
            [
                current,
                value,
                cached,
                enabled,
                *map(int, first[:3]),
                *map(int, out[:3]),
                ret,
                int(rewrite),
            ]
        )
    return dict(
        controls=cases,
        columns=[
            "current_of_1000",
            "element_rate",
            "cached_success",
            "positive_term",
            "initial_physical",
            "initial_element",
            "initial_total",
            "final_physical",
            "final_element",
            "final_total",
            "return",
            "rewritten",
        ],
        grid=grid,
        rewritten=sum(r[-1] for r in grid),
    )


def main():
    vm = Lab()
    scope = configure(vm)
    trace(vm)
    vm.packet = vm.peek(PACKET, 0x400)
    rates = templates(vm)
    mods = scales(vm)
    elem = elements(vm)
    final = tail(vm)
    check(len(mods) == 65 and len(elem) == 300 and len(final["grid"]) == 224, "grid size")
    print(
        "passed",
        len(rates),
        len(mods),
        len(elem),
        len(final["grid"]),
        final["rewritten"],
        vm.totals[hex(MAIN)],
    )
    write(
        "contact-chain.json",
        dict(
            scope="Entire computation up to the real return, synthetic neutral scene. No caller, random draw or live HP mutation. Only the four rate columns of each prototype enter the role test.",
            inventory=scope,
            encoding=COLUMNS,
            prototype_columns=[
                "source_HP",
                "source_Ki",
                "received_HP",
                "received_Ki",
                "raw_records",
                "as_source",
                "physical",
                "ki",
            ],
            prototypes=rates,
            modifier_columns=["input", "percentage", "physical", "ki"],
            modifiers=mods,
            element_columns=[
                "packet_override",
                "type",
                "rate",
                "raw_element",
                "physical",
                "element",
                "total",
                "ki",
                "guard",
                "ailment",
            ],
            elements=elem,
            tail=final,
            receipt=vm.receipt(),
        ),
    )


if __name__ == "__main__":
    main()
