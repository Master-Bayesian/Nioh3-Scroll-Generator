"""Original contact triggers, source selection and curves for Ame-no-Uzume and Acala."""

from combat_sets import sources, wear
from event_trigger import H, tick
from ki_cast import Agent
from lab import check, p16, p32, u16, write
from machine import ACTOR, PACKET, SCRATCH, STACK, f, q, same
from packet_filters import TARGET
from peak_commands import start
from polish import CTRL
from scene_contact import VITAL, init, lookup, strike
from status_factory import mirror, permit, pointer
from status_insert import walk

TABLES = (0x3DC99B8, 0x3DC98A8)
FIRST = (0x19E, 0x1C3)
LINK = 0x4F000000


def configure(vm, *, commands=True):
    if commands:
        start(vm)
    vm.constant(0x4900010, q(0), "no optional deferred-contact service")
    vm.allow(0x9324CC, 0x93299B, "entry through source handler")
    sources(vm)
    vm.buffer(LINK, 0x20000)
    vm.allow(0x6B6F75, 0x6B6FCD, "selected guard dispatch after timing checks")
    vm.allow(0x938337, 0x938599, "two post-contact triggers and refresh")
    vm.allow(0x3DB45C, 0x3DB482, "accumulate Acala event clock")
    for k in (
        0x930484,
        0xAE2DFC,
        0x551B98,
        0x599D8C,
        0x6FC560,
        0x599578,
        0x1CBDC20,
        0xCFD54,
        0x25F4700,
        0x1CB5FC0,
        0x699BD0,
        0x582118,
        0x6F9C20,
        0x2307A14,
        0x23079A0,
        0x93046C,
        0x9812A8,
        0x211100,
        0x1A20FC,
        0x1A2174,
        0x231925C,
        0x2319150,
        0x2319804,
        0x23199A0,
        0x23198D4,
        0x189E70,
        0x2325464,
        0x23253B0,
        0x6FD6F8,
        0x6FD834,
        0x231CA08,
        0x231C97C,
        0x230EE88,
        0x230EE70,
    ):
        permit(vm, k)
    vm.stat_edges = {**getattr(vm, "stat_edges", {}), 0x1CBDCF2: 0xB5}
    vm.stack_sources = []
    for i, table in enumerate(TABLES):
        for d in range(0, 0x110, 8):
            mirror(vm, table, d)
        selected = [vm.run(0x230EEF0, rcx=FIRST[i], rdx=n) & 0xFFFF for n in range(12)]
        check(len(set(selected)) == 9, "source selection")
        vm.stack_sources.append(selected)
    return vm


def owner(vm, i, slots=None, peer=True, elapsed=0.0):
    proof = wear(vm, i, slots)
    link(vm, vm.val(VITAL + 0x2C), peer, elapsed)
    return proof


def link(vm, style, peer=True, elapsed=0.0):
    vm.put(ACTOR + 0x3B0, q(CTRL))
    check(pointer(vm, CTRL + 8) == Agent, "timing owner")
    vm.put(CTRL + 0x1C0, p32(style))
    vm.put(CTRL + 0x380, b"\0")
    vm.put(VITAL + 0x1E0, q(VITAL))
    vm.put(VITAL + 0x3900, q(ACTOR))
    check(pointer(vm, VITAL + 0x3930) == ACTOR, "player subcontext")
    vm.put(Agent + 0xE0, q(ACTOR))
    vm.put(Agent + 0xEB6, b"\0")
    vm.put(Agent + 0xED4, f(elapsed))
    vm.put(H + 0x380, q(LINK + 0x11000) * 2 + q(LINK + 0x11800))
    root = LINK + 0x2000
    vm.put(root, q(root) * 3 + b"\1\1" + bytes(22))
    vm.put(H + 0x3D8, q(root) + q(0))
    table = LINK + 0x1000
    controller = pointer(vm, TARGET + 0x3B0)
    vm.put(controller + 0x50, q(LINK + 0x40))
    vm.put(LINK + 0x50, q(table))
    vm.put(table, bytes(0x58 * 8))
    for n in range(8):
        vm.put(table + 0x28 + 0x58 * n, q(15))
    refs = pointer(vm, 0x4EADBC8)
    check(refs == SCRATCH + 0x8000, ("peer root", hex(refs)))
    vm.put(refs + 0xBA0, q(LINK + 0x3000) + q(LINK + 0x3100))
    vm.put(LINK + 0x3000, bytes(0x100))
    token = pointer(vm, ACTOR)
    x = ((token & 0xFFFFFFF0) << 12 | token >> 32) & 0xFFFFFFFF
    seq = x * 9 & 0xFFFFFFFF
    bucket = ((seq ^ (seq >> 11)) + (x >> 16)) & 15
    vm.put(LINK + 0x3000 + 16 * bucket, q(ACTOR + 0xE0))
    vm.put(table + 0x28, q(token) + vm.peek(ACTOR + 0x18, 4))
    vm.put(table + 0x10, bytes([peer]))
    check(vm.run(0x211100, rcx=table, rdx=ACTOR) == 0, "identity slot")
    check(vm.run(0x9812A8, rcx=table, rdx=ACTOR) & 255 == peer, "peer flag")


def observe(vm):
    return [
        [
            hex(k),
            hex(u16(vm.peek(p + 0x74, 2))),
            vm.fp(p + 0x20),
            vm.fp(p + 0x24),
            vm.val(p + 0xA8),
            vm.fp(p + 0xAC) if pointer(vm, p) == TABLES[0] else vm.val(p + 0xAC),
            *[vm.fp(p + delta) for delta in (0xB0, 0xB8, 0xBC, 0xC0)],
        ]
        for k, p in walk(vm, H)
        if pointer(vm, p) in TABLES
    ]


def grant(vm):
    vm.run(0x938337, 0x938599, r13=PACKET, r15=0, rsi=1, rbp=STACK + 0x100, limit=500000)
    vm.external_status[VITAL] = set(walk(vm, H))


def notice(vm):
    vm.run(0x9324CC, 0x93299B, stack=STACK - 8, stop_sp_delta=-0x1628, rcx=PACKET, limit=300000)
    check(0x582118 in vm.history, "source notice")


def incoming(vm, i, kind):
    # Supply the return packet only at the receiver callback, leaving the scored strike intact.
    (p,) = [p for k, p in walk(vm, H) if pointer(vm, p) == TABLES[i]]
    check(pointer(vm, p) == TABLES[i] and pointer(vm, p + 8) == ACTOR, "recipient binding")
    check(pointer(vm, ACTOR + 0x3B0) == CTRL, "recipient action controller")
    old = vm.peek(PACKET + 0x190, 0x130)
    vm.put(PACKET + 0x198, q(TARGET))
    vm.put(PACKET + 0x1C8, q(ACTOR))
    vm.put(PACKET + 0x1E4, p32(kind))
    check(vm.run(0x93046C, rcx=PACKET) == ACTOR, "recipient")
    vm.run(pointer(vm, TABLES[i] + 0xA8), rcx=p, rdx=PACKET)
    vm.put(PACKET + 0x190, old)


def contact(vm, key, mode="plain"):
    log = []

    def settle(vm, res):
        check(
            pointer(vm, PACKET + 0x198) == ACTOR and pointer(vm, PACKET + 0x1C8) == TARGET,
            "origin and receiver",
        )
        kind = vm.val(PACKET + 0x1E4)
        flag = vm.peek(PACKET + 0x288, 1)[0]
        check(kind != 1 and flag, "regular hit")
        if mode == "blocked":
            vm.put(PACKET + 0x1E4, p32(1))
        if mode == "ineligible":
            vm.put(PACKET + 0x288, b"\0")
        a = pointer(vm, PACKET + 0x190) + 0x10
        prior = vm.peek(a, 2)
        if mode == "zero":
            vm.put(a, p16(0))
        notice(vm)
        log.append(observe(vm))
        grant(vm)
        log.append(observe(vm))
        vm.put(a, prior)
        vm.put(PACKET + 0x1E4, p32(kind))
        vm.put(PACKET + 0x288, bytes([flag]))

    a = strike(vm, *lookup(vm, key), settle=settle)
    return [int(a[4][2]), *log]


def guard(vm, kind=1, flag=True):
    event = LINK + 0x7000
    desc = LINK + 0x7800
    old = vm.peek(PACKET + 0x190, 0x130)
    vm.put(PACKET + 0x198, q(TARGET))
    vm.put(PACKET + 0x1C8, q(ACTOR))
    vm.put(PACKET + 0x1E4, p32(kind))
    vm.put(event + 0x40, q(PACKET))
    vm.put(desc + 0xF8, q(int(flag) << 48))
    eligible = kind == 1 and flag
    vm.uc.ctl_flush_tb()
    vm.run(
        0x6B6F75,
        0x6B6FCD if eligible else 0x6B73F2,
        r14=event,
        rsi=Agent,
        frame={0x50: q(desc)},
        limit=300000,
    )
    vm.put(PACKET + 0x190, old)
    check((0x25F4700 in vm.history) == eligible, "guard reset callback")
    vm.external_status[VITAL] = set(walk(vm, H))
    for _, p in walk(vm, H):
        mirror(vm, pointer(vm, p), 0xA0)
    return vm.fp(Agent + 0xED4)


def advance(vm, delta):
    old = vm.peek(0x4EC2130, 8)
    clock = LINK + 0x6000
    vm.put(clock + 0x61C, p32(60))
    vm.put(clock + 0x62C, f(delta))
    vm.put(0x4EC2130, q(clock))
    vm.run(0x3DB45C, 0x3DB482, rdi=Agent)
    vm.put(0x4EC2130, old)
    return vm.fp(Agent + 0xED4)


def verify(vm, i, n):
    rows = observe(vm)
    check(len(rows) == int(n != 0), ("stack presence", i, n, rows))
    if not rows:
        return []
    row = rows[0]
    check(row[4] == n and int(row[1], 16) == vm.stack_sources[i][n], ("level and source", n, row))
    curve = vm.linear[(0x1822, 0x5B15)[i]][n - 1][1][0]
    same(row[6 + i], curve, "individual multiplier")
    same(vm.fp(H + 0x78), curve, "physical applied")
    same(vm.fp(H + 0x7C), curve, "second bank applied")
    if i:
        for j, k in enumerate((0x7081, 0xDCE6)):
            same(row[8 + j], vm.linear[k][n - 1][1][0], "secondary multiplier")
    return row


def repeat(vm, i, key, steps):
    rows = []
    for j in range(steps):
        if i:
            if j:
                incoming(vm, i, 1)
            same(guard(vm), 0.0, "deflect reset")
            same(advance(vm, 8.0), 8.0, "response latency")
            tick(vm)
        step = contact(vm, key)
        tick(vm, 181.0)
        state = verify(vm, i, min(9, j + 1))
        if i:
            advance(vm, 181.0)
        rows.append([*step, state])
    return rows


def main():
    vm = configure(init())
    sequences = []
    expires = []
    for i in (0, 1):
        proof = owner(vm, i, elapsed=999.0)
        key = proof[-1]
        seq = repeat(vm, i, key, 11)
        scores = [step[0] for step in seq]
        print(i, "scores", scores, flush=True)
        check(
            scores
            == (
                [622, 665, 709, 746, 777, 802, 821, 840, 852, 877, 877],
                [622, 684, 709, 734, 759, 777, 796, 808, 821, 846, 846],
            )[i],
            scores,
        )
        sequences.append([proof, seq])
        active = observe(vm)[0]
        tick(vm, active[2])
        zero = observe(vm)[0]
        same(zero[2], 0.0, "end boundary")
        last = strike(vm, *lookup(vm, key))[4][2]
        tick(vm)
        first = strike(vm, *lookup(vm, key))[4][2]
        check(
            not observe(vm) and last == scores[-1] and first == scores[0], ("expires", last, first)
        )
        expires.append([active, zero, last, first])
    gates = []
    from spell_sets import SLOTS

    for i in (0, 1):
        for mode in (
            "plain",
            "absent",
            "blocked",
            "ineligible",
            "zero",
            "no-preparation",
            "wrong-generation",
            "other-index",
            "late",
            "exact",
            "no-flag",
            "other-type",
        ):
            key = owner(
                vm,
                i,
                slots=SLOTS[:6] if mode == "absent" else None,
                peer=mode != "no-preparation",
                elapsed=999.0,
            )[-1]
            table = LINK + 0x1000
            if mode == "wrong-generation":
                vm.put(table + 0x30, p32(vm.val(table + 0x30) + 1))
            elif mode == "other-index":
                vm.put(table + 0x80, vm.peek(table + 0x28, 12))
                vm.put(table + 0x28, q(15))
                check(vm.run(0x211100, rcx=table, rdx=ACTOR) == 1, "different slot")
            if mode != "no-preparation":
                elapsed = guard(vm, kind=int(mode != "other-type"), flag=mode != "no-flag")
                check(
                    (elapsed == 0.0) == (i and mode not in ("absent", "no-flag", "other-type")),
                    ("reset", i, mode, elapsed),
                )
                advance(vm, 481.0 if mode == "late" else 480.0)
                tick(vm)
            result = contact(vm, key, mode)
            tick(vm)
            expected = mode not in (
                (
                    "absent",
                    "blocked",
                    "ineligible",
                    "no-preparation",
                    "wrong-generation",
                    "other-index",
                )
                if not i
                else (
                    "absent",
                    "blocked",
                    "ineligible",
                    "zero",
                    "no-preparation",
                    "late",
                    "no-flag",
                    "other-type",
                )
            )
            state = verify(vm, i, int(expected))
            gates.append([i, mode, vm.fp(Agent + 0xED4), result, state])
        print("checked", i, len(gates), flush=True)
    write(
        "combat-stacks.json",
        dict(
            scope="Scored katana strike, source callback, grant and reset. Selected guard branch after timing. Peer slot and receiver events are inputs. No natural frequency.",
            stack_columns="key source remaining duration count elapsed_or_ready factorA factorB modifierB1 modifierB2".split(),
            sequence_columns="packet after_notice after_grant after_tick".split(),
            gate_columns="family mode elapsed action after_tick".split(),
            sequences=sequences,
            expiration=expires,
            gates=gates,
        ),
    )
    write("combat-stacks-native.json", vm.receipt())
    print("PASS", len(sequences), len(gates))


if __name__ == "__main__":
    main()
