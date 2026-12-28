"""Carry real coated-hit payloads into native target records and the status tree."""

from ailment_records import HEAD, install, materialize
from coating_contact import imbue
from combat_stacks import configure, init, lookup, owner, strike
from contact_chain import INCOMING
from lab import check, p32, u16, write
from machine import ACTOR, PACKET, STACK, q
from packet_filters import DESC
from peer_states import install as peer_support
from peer_states import setup_peer, toggle
from received import OWNER, receive
from status_factory import permit, pointer
from status_insert import walk
from target_status import CTX, TARGET, TREE, reset, setup, tick

INDEX = OWNER + 0x34D0
H = OWNER + 0x2DC0


def register(vm):
    install(setup(vm))
    configure(vm, commands=False)
    peer_support(vm)
    for k in (
        0x250A40,
        0x230B0A0,
        0x1CB68FC,
        0x1748F0,
        0x3D4950,
        0x5F7F04,
        0x699B34,
        0xB00FD4,
        0x1C66852,
        0x1B3DB32,
        0x32D694,
        0x188DC0,
        0x18939C,
        0x189FC0,
        0x1CB6D48,
        0x1CB69F4,
        0x1CB6718,
        0x1CB5088,
        0x1CBE79C,
        0x2308BB4,
        0x260E44,
        0x230D89C,
        0x22925FC,
        0x2291124,
        0x6B53EC,
        0x1B3FBE8,
        0x2320554,
        0x22FC710,
        0x2304374,
        0x23043AC,
        0x23043E4,
        0x31224C,
        0x2301354,
        0x230494C,
        0xA8977C,
        0x230139C,
        0x2304BD4,
        0xA8973C,
        0x23013E4,
        0x2304E5C,
        0xA8975C,
        0x2305B74,
        0x2305B90,
        0x2305BAC,
        0x1B3FBBC,
        0x1B3FBD2,
        0x23206D0,
        0x2320400,
        0x22FC6F0,
        0x22FC6D0,
        0x57F514,
        0xA762CC,
        0x22FC750,
        0x22FC730,
        0x22FBD0C,
        0x22FBCD8,
        0x1BDDC66,
        0x1BDDC7C,
        0x3206C0,
        0x3206F0,
        0x320A2C,
        0x320754,
        0x320578,
        0x2421DE8,
        0x2421A68,
        0x2311C90,
        0x2311CC4,
        0xD106C0,
        0x69A0CC,
        0x69A0AC,
        0x257734,
        0x6973A4,
        0x4E9B84,
        0x3DB5F4,
        0xA81580,
        0xA580D4,
        0xA58344,
        0xA582B0,
        0x5A6BAC,
        0xB0D260,
        0xACF62C,
        0x1888CC,
        0x2506D0,
        0x24FC24,
        0x6F9D90,
        0x6F9C84,
        0x1A2258,
        0x212CF8,
        0x30A804,
        0xADF5EC,
        0x210C10,
        0x18779C,
        0x5EE108,
        0xA58364,
        0xB0BE8C,
        0x320A54,
        0x2500D0,
        0x250194,
        0x6FAFDC,
    ):
        permit(vm, k)
    vm.allow(0x932B03, 0x932B53, "ordinary selector and buildup")
    vm.allow(0x932D9A, 0x932DFF, "alternate selector and buildup")
    vm.allow(0x934DCA, 0x9350DA, "incoming channel award")
    vm.buffer(OWNER, 0x30000)
    vm.target_base = vm.peek(TARGET, 0x4000)
    vm.incoming_base = vm.peek(INCOMING, 0x7E8)
    # Route the native allocator's release slot to the same checked private disposal service.
    manager = pointer(vm, 0x4E3C630)
    vm.buffer(manager + 0x3F9000, 0x1000)
    check(pointer(vm, manager + 0x3F96C0) == 0, "unbound target release service")
    vm.put(manager + 0x3F96C0, q(CTX + 0x8100))
    vm.put(CTX + 0x8100, q(CTX + 0x8200))
    vm.put(CTX + 0x8258, q(0xA882DC))
    vm.deposits = []
    import unicorn as u

    for k in (0xA8977C, 0xA8973C, 0xA8975C):
        vm.uc.hook_add(u.UC_HOOK_CODE, vm.release_boundary, begin=k, end=k)

    def sample(uc, rip, n, info):
        vm.deposits.append(
            [vm.reg_get("rcx"), vm.xmm(1), vm.reg_get("r8") == ACTOR, vm.reg_get("r9") == PACKET]
        )

    vm.uc.hook_add(u.UC_HOOK_CODE, sample, begin=0xA580D4, end=0xA580D4)
    return vm


def clear_receiver(vm):
    vm.put(TARGET + 0x3A0, q(TARGET))
    vm.put(TARGET + 0xE8, q(DESC))
    vm.put(INCOMING, vm.incoming_base)


def fresh(vm, i=2, coating=1, profile=None):
    clear_receiver(vm)
    proof = owner(vm, i, peer=False)
    setup_peer(vm)
    toggle(vm, True)
    if coating is not None:
        imbue(vm, coating, 1.0)
    receiver(vm, profile)
    return proof[-1]


def receiver(vm, profile):
    if profile is None:
        vm.put(OWNER, vm.target_base)
        vm.put(OWNER, q(TARGET))
        vm.put(TARGET + 0x3A0, q(OWNER))
        vm.put(INCOMING + 8, q(OWNER))
    else:
        receive(vm, profile)
    reset(vm, H)
    materialize(vm, INDEX, H)
    vm.put(INDEX + 8, q(OWNER))
    check(vm.run(0x1748F0, rcx=INDEX) == TARGET, "record owner")
    buckets = CTX + 0x3000
    vm.put(INDEX + 0x30, q(buckets) + q(buckets + 512) * 2 + q(31) + q(32))
    vm.put(buckets, q(HEAD) * 64)
    extra = CTX + 0x2700
    vm.put(extra, q(extra) * 2)
    vm.put(INDEX + 0x58, q(extra) + q(0))
    for j in range(21):
        index = 0xCBF29CE484222325
        for part in p32(j):
            index = ((index ^ part) * 0x100000001B3) & 31
        check(pointer(vm, buckets + 16 * index) == HEAD, "individual bucket")
        node = HEAD + 0x40 * (j + 1)
        vm.put(buckets + 16 * index, q(node) * 2)
        vm.put(CTX + 0x2840, p32(j))
        vm.run(0x189FC0, rcx=INDEX + 0x18, rdx=CTX + 0x2850, r8=CTX + 0x2840)
        check(pointer(vm, CTX + 0x2850) == node, "native node resolution")
    if profile is not None:
        vm.run(0x3206C0, rcx=OWNER, limit=180000)
        check(vm.history.count(0x320754) == 20, "twenty incoming rows")
        for j in range(21):
            if j == 14:
                continue
            rec = pointer(vm, HEAD + 0x40 * (j + 1) + 0x18)
            addr = INCOMING + 0x224 + 32 * j
            check(vm.peek(rec + 0x38, 4) == vm.peek(addr + 0x1C, 4), "delay input")
            if vm.val(rec + 0x54) not in (9, 26):
                check(vm.peek(rec + 0x14, 8) == vm.peek(addr + 4, 8), "channel decay")
    controller = pointer(vm, TARGET + 0x3B0)
    agent = pointer(vm, controller + 8)
    check(agent, "controller")
    vm.put(agent + 0xE0, q(TARGET))
    vm.put(agent + 0xEB6, b"\0")


def describe(vm, t=1):
    p = vm.entries[t]
    return [
        vm.val(p),
        vm.val(p + 4),
        vm.fp(p + 12),
        vm.fp(p + 16),
        vm.fp(p + 0x90),
        vm.peek(p + 0x5E, 1)[0],
        [
            [hex(k), hex(u16(vm.peek(x + 0x74, 2))), vm.peek(x + 0x14, 1)[0], vm.fp(x + 0x20)]
            for k, x in walk(vm, H, TREE)
        ],
    ]


def settle(vm, *, alt=False):
    sp = STACK + 0x140
    a, b = (0x932D9A, 0x932DFF) if alt else (0x932B03, 0x932B53)
    vm.run(a, b, r13=PACKET, rbp=sp, rax=TARGET, xmm13=0.0)
    selector = vm.val(sp - 0x24)
    amount = vm.xmm(10)
    element = vm.xmm(14)
    vm.deposits.clear()
    vm.run(
        0x934DCA,
        0x9350DA,
        r13=PACKET,
        rbp=sp,
        r15=0,
        r12=1,
        xmm12=0.0,
        xmm14=element,
        xmm10=amount,
        frame={0x140 - 0x18: q(TARGET), 0x140 - 0x28: vm.peek(sp - 0x28, 8)},
        limit=500000,
    )
    seen = []
    for address, observed, origin, packet in vm.deposits:
        check(address == vm.entries[selector] and origin and packet, "receiver identity")
        seen.append([selector, observed, origin, packet])
    return [selector, amount, element, vm.peek(PACKET + 0x2B4, 1)[0], seen]


def hit(vm, key, dt=1.0, t=1, *, alt=False):
    rows = []

    def callback(vm, result):
        vm.alternate = [vm.val(PACKET + 0x268), vm.fp(PACKET + 0x270)]
        data = settle(vm, alt=alt)
        rows.append([data, describe(vm, t)])

    a = strike(vm, *lookup(vm, key), settle=callback)
    vm.run(0x188DC0, rcx=INDEX, xmm1=float(dt), limit=500000)
    rec = describe(vm, t)
    base = tick(vm, dt, H)
    return [a[4], *rows, rec, base, describe(vm, t)]


def advance_target(vm, dt, t=1):
    vm.run(0x188DC0, rcx=INDEX, xmm1=float(dt), limit=500000)
    state = describe(vm, t)
    factors = tick(vm, dt, H)
    return [state, factors, describe(vm, t)]


def main():
    vm = register(init())
    rows = {}
    for mode in ("registered", "missing-owner", "no-coating", "alternate", "repeated"):
        key = fresh(vm, coating=None if mode == "no-coating" else 1)
        if mode == "missing-owner":
            vm.put(INDEX + 8, q(0))
        steps = []
        for j in range(11):
            z = hit(vm, key, 1.0, alt=mode == "alternate")
            data, prior = z[1]
            if mode in ("registered", "repeated", "missing-owner"):
                check(
                    data[0] == 1 and len(data[4]) == 1 and data[4][0][1] == data[1] == z[0][5],
                    "native deposit",
                )
                activated = mode != "missing-owner" and j >= 8
                check(data[3] == int(activated and j == 8), ("contact threshold", j, data))
                check((z[2][0] == 1) == activated, ("confirmed", j, z))
                check(
                    z[0][:3] == ([978, 273, 1251] if activated and j >= 9 else [622, 220, 842]),
                    ("scored", j, z[0]),
                )
                if j == 8:
                    check(
                        prior[2] == (100.0 if activated else 0.0),
                        "owner affects entry confirmation",
                    )
                    if activated:
                        check(
                            prior[0] == 0 and prior[-1][0][2] == 0 and z[2][-1][0][2] == 1,
                            "before/after activation",
                        )
            elif mode == "no-coating":
                check(not data[4] and not z[0][5] and z[2][0] == 0xFFFFFFFF, "no command")
            else:
                check(data[0] == vm.alternate[0] and data[1] == vm.alternate[1], "alternate input")
            steps.append(z)
        print(mode, steps[0][0][:3], steps[0][1][0], steps[-1][2][:4], flush=True)
        rows[mode] = steps
    check(rows.pop("repeated") == rows["registered"], "repeated timeline")
    expiration = [advance_target(vm, d) for d in (998.0, 1.0, 0.0, 0.0, 1.0)]
    print("expiry", [x[2][:3] for x in expiration], flush=True)
    check(expiration[-1][2][0] == 0xFFFFFFFF and not expiration[-1][2][-1], "removed")
    write(
        "channel-contact.json",
        dict(
            scope="Unmodified katana water packet and constructor rates, synthetic actor fixed. Alternate copies existing packet fields at the alternate reader. No guard classification claim.",
            packet_columns="physical element total ki auxiliary buildup secondary".split(),
            columns="packet deposit_and_before updated factors evaluated".split(),
            deposit_columns="selector amount element trigger observed".split(),
            state_columns="state previous gauge threshold delay recent tree".split(),
            rows=rows,
            expiration=expiration,
        ),
    )
    write("channel-contact-native.json", vm.receipt())
    print("PASS", sum(map(len, rows.values())))


if __name__ == "__main__":
    main()
