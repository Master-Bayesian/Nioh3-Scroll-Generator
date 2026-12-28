"""Construct the optimizer receiver's selected status objects and dispatch them in order."""

from contact_chain import INCOMING, OTHER, blank_tree
from lab import check, p16, p32, u16, write
from machine import ACTOR, PACKET, SCRATCH, fl, q
from packet_filters import TARGET
from peak_commands import start
from scene_contact import arm, init, lookup, strike
from status_factory import permit, pointer
from status_insert import walk

H = TARGET + 0x2DC0
TREE = SCRATCH + 0xC000
CTX = 0x4F400000


def setup(vm):
    start(vm)
    import unicorn as u

    def service(uc, ip, n, data):
        vm.services.append(hex(vm.reg_get("rdx") & 0xFFFFFFFF))

    def probe(uc, ip, n, data):
        vm.probed.append([hex(ip), vm.reg_get("rdi") == ACTOR, vm.reg_get("r13") == TARGET])

    def read(uc, access, address, n, value, data):
        vm.consumers.append([hex(vm.reg_get("rip")), address - H, n])

    vm.services = []
    vm.probed = []
    vm.consumers = []
    vm.uc.hook_add(u.UC_HOOK_MEM_READ, read, begin=H + 0x350, end=H + 0x357)
    vm.uc.hook_add(u.UC_HOOK_CODE, probe, begin=0x69B519, end=0x69B519)
    vm.uc.hook_add(u.UC_HOOK_CODE, service, begin=0x2321380, end=0x2321380)
    vm.buffer(CTX, 0x10000)
    vm.constant(0x4EC2130, q(CTX + 0x4000), "nominal presentation clock")
    vm.put(CTX + 0x461C, p32(60))
    for k in (
        0x231E3D8,
        0x1C4CF48,
        0x2303F3C,
        0x22FBD98,
        0x6B31C8,
        0xA3088,
        0x23212D8,
        0x22FBC70,
        0x22FB4C0,
        0x22FAC04,
        0x64E3D4,
        0x2143C0,
        0x2321380,
        0x64EB00,
        0x6B3138,
        0x6B31F8,
        0x6B2FCC,
        0x231B6EC,
        0x10D3840,
        0xA58078,
    ):
        permit(vm, k)
    check(
        pointer(vm, TARGET + 0x3A0) == TARGET and pointer(vm, H + 0x360) == TARGET, "target owner"
    )
    check(
        pointer(vm, TARGET + 0x2D90) == INCOMING and pointer(vm, INCOMING + 0x7C0) == OTHER,
        "independent receiver",
    )
    check([u16(vm.sources[k], 42) for k in SOURCES] == [0x22F, 0x2E9, 0x347], "source identity")
    return vm


def reset(vm, container=H):
    vm.run(0x253E74, rcx=container)
    vm.put(container + 8, p32(0x1E))
    vm.put(container + 0x360, q(TARGET))
    blank_tree(vm, container + 0x368, TREE)
    blank_tree(vm, container + 0x3D8, CTX + 0x300)
    root = CTX + 0x500
    keys = sorted((0xA241DDA2, 0xA25A3679, *getattr(vm, "extra_services", ())))
    nodes = [CTX + 0x580 + j * 0x80 for j in range(len(keys))]

    def plant(i, j, up):
        if i == j:
            return root
        m = (i + j) // 2
        here = nodes[m]
        left = plant(i, m, here)
        right = plant(m + 1, j, here)
        vm.put(
            here,
            q(left)
            + q(up)
            + q(right)
            + bytes([int(up == root)])
            + bytes(7)
            + p32(keys[m])
            + p16(0xFFFF)
            + bytes(2)
            + p32(1)
            + bytes(20),
        )
        return here

    top = plant(0, len(keys), root)
    vm.put(container + 0x3F8, q(root) + q(len(keys)))
    vm.put(root, q(nodes[0]) + q(top) + q(nodes[-1]) + b"\1\1" + bytes(6))
    vm.put(container + 0x380, q(CTX + 0x1000) * 2 + q(CTX + 0x2000))
    check(not walk(vm, container, TREE), "empty")


def seed(vm, src):
    vm.put(CTX, bytes(64))
    vm.run(0x580A20, rcx=CTX)
    check(vm.peek(CTX, 2) == b"\0\1", "default args")
    vm.run(
        0x251108,
        rcx=TARGET,
        rdx=src,
        r8=ACTOR,
        r9=CTX,
        limit=400000,
        frame={0x28: q(0), 0x30: q(0)},
    )
    rows = walk(vm, H, TREE)
    check(vm.reg_get("rax"), "inserted")
    found = [p for k, p in rows if k == u16(vm.sources[src], 42)]
    check(len(found) == 1, "seed")
    p = found[0]
    check(u16(vm.peek(p + 0x74, 2)) == src, "selected cause")
    return p


def tick(vm, dt=0.0, container=H):
    vm.run(0x1877D8, rcx=container)
    vm.put(container + 8, p32(0x1E))
    vm.run(0x210440, rcx=container, xmm1=float(dt), limit=500000)
    return [vm.fp(container + off) for off in (0x3C, 0x40, 0xD0)] + [
        vm.val(container + off) for off in (0x350, 0x354)
    ]


SOURCES = (0x37A, 0x4C, 0x3DF)
STATES = ((), (0x37A,), (0x37A, 0x4C), SOURCES, (0x3DF,), (0x4C,), tuple(reversed(SOURCES)), ())


def project(vm, selected, *, stack=0):
    reset(vm)
    vm.services.clear()
    registered = {}
    for source in selected:
        ptr = seed(vm, source)
        registered[source] = ptr
        if source == 0x4C:
            vm.put(ptr + 0xAC, p32(stack))
    result = tick(vm)
    rows = walk(vm, H, TREE)
    check(len(rows) == len(selected), "one status key per source")
    details = [
        [
            hex(k),
            hex(u16(vm.peek(p + 0x74, 2))),
            vm.fp(p + 0x20),
            vm.fp(p + 0x24),
            vm.val(p + 0xAC) if k == 0x2E9 else None,
        ]
        for k, p in rows
    ]
    check(all(x[2] > 0 for x in details), "active snapshots")
    check(set(int(r[1], 16) for r in details) == set(selected), "current source labels")
    physical = fl(1.2) if 0x37A in selected else 1.0
    elemental = 1.0
    for src, factor in ((0x4C, fl(1.7 if stack else 1.4)), (0x3DF, fl(1.2))):
        if src in selected:
            physical = fl(physical * factor)
            elemental = fl(elemental * factor)
    check(
        result == [physical, elemental, 0.5 if 0x4C in selected else 1.0, 0, 0],
        ("receiver factors", result, physical, elemental),
    )
    check(
        set(vm.services)
        == ({hex(0xA25A3679)} if 0x37A in selected else set())
        | ({hex(0xA241DDA2)} if 0x4C in selected else set()),
        "presentation keys",
    )
    return [result, details, vm.services[:]]


def trial(vm, key, selected, stack=0, legacy=0):
    p = project(vm, selected, stack=stack)
    if legacy:
        vm.put(H + 0x350, p32(legacy) + p32(0))
    vm.consumers = []
    vm.probed = []

    def after(vm, z):
        vm.last = vm.peek(PACKET + 0x215, 1)[0]

    z = strike(vm, *lookup(vm, key), settle=after)
    return [
        list(map(hex, selected)),
        stack,
        legacy,
        *p,
        z[4][:3],
        z[5],
        vm.last,
        vm.probed,
        vm.consumers,
    ]


def main():
    vm = setup(init())
    entries = vm.scenes["entries"]
    rows = {}
    for name in (
        "katana-light",
        "ninja-type-0-none-quick",
        "ninja-dual-swords-water-sword-water-held",
    ):
        key = entries[name]["templates"][0]["hit"]
        arm(vm, key.split("/")[0])
        controls = []
        for selected in STATES:
            z = trial(vm, key, selected)
            print(name, z[0], z[3], z[6], z[8:], flush=True)
            controls.append(z)
        check(controls[0] == controls[-1], "clear and repeat")
        check(
            controls[3][3:5] == controls[-2][3:5] and controls[3][6:] == controls[-2][6:],
            "ordered source map",
        )
        for stack in (1, 2):
            y = trial(vm, key, SOURCES, stack)
            print("extra", stack, y[3], y[6], flush=True)
            controls.append(y)
        for ix in (1, 3):
            y = trial(vm, key, STATES[ix], legacy=ix)
            check(y[6:] == controls[ix][6:], "mask sensitivity")
            controls.append(y)
        expected = (
            [681, 796, 1115, 1337, 817, 954, 1337, 681, 1624, 1624, 796, 1337],
            [493, 573, 803, 964, 592, 691, 964, 493, 1171, 1171, 573, 964],
            [395, 415, 583, 699, 474, 554, 699, 395, 849, 849, 415, 699],
        )[len(rows)]
        check([t[6][2] for t in controls] == expected, "scored receiver controls")
        check(
            all(t[9] == [["0x69b519", True, True]] and not t[10] for t in controls),
            "attacker test, no target mask reads",
        )
        rows[name] = controls
    write(
        "target-status.json",
        dict(
            scope="Explicit pre-existing status choices from actual source records. No inference of buildup or trigger time. Actor is independent from receiver. Two registered presentation keys avoid creating visual services.",
            columns="sources stack mask observed status services channels raw packet215 status_branch mask_reads".split(),
            rows=rows,
        ),
    )
    write("target-status-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
