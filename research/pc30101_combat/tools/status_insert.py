"""Use the original ordered status tree and its replacement and expiry operations."""

import unicorn as u
from lab import check, p32, u16
from machine import NODE, STACK, f, q
from status_atlas import bank, count
from status_domain import MEM
from status_factory import mirror, permit, pointer
from status_race import RANGE, setup


def storage(vm):
    setup(vm)
    for x in (
        0x251F04,
        0x4EE090,
        0x2527B4,
        0x252CCC,
        0x252D74,
        0x252DE8,
        0x252EB8,
        0x253020,
        0x24FBD8,
        0x24F334,
        0x24FBC0,
        0x250AC4,
        0x25314C,
        0x250ADC,
        0x250AFC,
        0x250B3C,
        0x253284,
        0x253240,
        0x2531FC,
        0x25352C,
        0x6FA87C,
        0x6FA8F0,
        0x6FA964,
    ):
        permit(vm, x)
    for n in (0, 0x18, 0x100):
        mirror(vm, RANGE, n)
    vm.arena.aux[0x254178] = 0x30
    vm.allow(0x254178, label="ordered container node allocation")
    vm.uc.hook_add(u.UC_HOOK_CODE, vm.arena.alloc, begin=0x254178, end=0x254178)
    vm.retired = {}

    def dispose(uc, addr, size, user_data):
        p = vm.reg_get("rbx" if addr == 0x253191 else "rdx")
        heap = getattr(vm, "spirit_heap", None)
        if heap and p in heap.active and heap.dispose(addr, p):
            return
        if p in vm.retired or not any(o[0] == p for o in reversed(vm.arena.objects)):
            vm.error = f"unbound release {p:x} by {addr:x}"
            uc.emu_stop()
            return
        vm.retired[p] = addr
        if addr == 0x253191:
            vm.reg_set("rip", 0x2531A3)
        else:
            sp = vm.reg_get("rsp")
            ret = pointer(vm, sp)
            vm.reg_set("rsp", sp + 8)
            vm.reg_set("rip", ret)

    vm.release_boundary = dispose
    for a in (0xA85B88, 0xA882FC, 0xA882DC, 0xA82A70, 0x253191):
        if a != 0x253191:
            permit(vm, a)
        vm.uc.hook_add(u.UC_HOOK_CODE, dispose, begin=a, end=a)
    reset(vm)


def reset(vm):
    bank(vm, [])
    vm.put(NODE + 0x18, b"\1\1")
    vm.put(MEM + 8, p32(0))


def walk(vm, mem=MEM, sentinel=NODE):
    check(pointer(vm, mem + 0x368) == sentinel, "unbound tree")
    rows = []
    nodes = set()

    def visit(p, parent):
        if p == sentinel:
            return 1
        check(
            len(nodes) < 255
            and p not in nodes
            and p not in vm.retired
            and pointer(vm, p + 8) == parent
            and not vm.peek(p + 0x19, 1)[0],
            "tree node",
        )
        nodes.add(p)
        left, right = pointer(vm, p), pointer(vm, p + 16)
        depth = visit(left, p)
        obj = pointer(vm, p + 40)
        row = (u16(vm.peek(p + 32, 2)), obj)
        check(obj not in vm.retired, "retired object in tree")
        rows.append(row)
        check(visit(right, p) == depth, "black height")
        color = vm.peek(p + 24, 1)[0]
        if not color:
            check(vm.peek(left + 24, 1)[0] == vm.peek(right + 24, 1)[0] == 1, "two red")
        return depth + color

    root = pointer(vm, sentinel + 8)
    visit(root, sentinel)
    check(vm.peek(root + 24, 1)[0] == 1 and len(rows) == pointer(vm, mem + 0x370), "tree size")
    check(sorted(k for k, p in rows) == [k for k, p in rows], "tree order")
    for n, i in ((0, 0), (16, -1)):
        edge = pointer(vm, sentinel + n)
        check(
            (not rows and edge == sentinel) or (rows and pointer(vm, edge + 40) == rows[i][1]),
            "edge",
        )
    return rows


def insert(vm, item):
    key, p = item
    vm.run(
        0x251F04,
        0x2523BB,
        stack=STACK - 8,
        stop_sp_delta=-0xA8,
        rcx=MEM,
        rdx=key,
        r8=p,
        r9=0,
        limit=90000,
        frame={0x28: q(0), 0x30: q(0), 0x38: f(1.0), 0x40: q(0)},
    )
    check(vm.reg_get("rax") and 0x252DE8 in vm.history and 0x252EB8 in vm.history, "insertion")
    return walk(vm)


def tick(vm, dt):
    vm.put(MEM + 0x80, f(1.0))
    vm.put(MEM + 0x3C, f(1.0) + f(1.0))
    vm.run(0x210440, rcx=MEM, xmm1=float(dt), limit=120000)
    rows = walk(vm)
    return dict(
        coefficient=vm.fp(MEM + 0x80),
        received=[vm.fp(MEM + 0x3C), vm.fp(MEM + 0x40)],
        count=count(vm),
        entries=[
            dict(
                key=hex(k),
                value=vm.fp(p + 0xA8),
                source=hex(u16(vm.peek(p + 0x74, 2))),
                suppressed=bool(vm.peek(p + 0x15, 1)[0] & 8),
                time=vm.fp(p + 0x20),
            )
            for k, p in rows
        ],
    )
