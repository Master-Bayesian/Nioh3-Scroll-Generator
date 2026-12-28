"""Execute the current status factories with a bounded, local object arena."""

import json
from collections import Counter

import unicorn as u
from lab import RECORDS, check, i32, p16, p32, u32, write
from machine import ACTOR, NODE, STACK, STATE, Lab, f, q
from status_domain import ALLOC, ALLOC_AUX, COLD, CORE, MEM, WRAPPER, configure, graph

POOL = 0x37000000
VIEW = 0x38800000
PT = 0x7FF608570000
VN = (0x10, 0x20, 0x28, 0x30, 0x38, 0x40, 0x48, 0x50, 0x78, 0xE8, 0xF0)
PINS = (0x3DD2608, 0x3DCC220)


def pointer(vm, where):
    return int.from_bytes(vm.peek(where, 8), "little")


def slot(vm, table, off):
    raw = int.from_bytes(vm.image.at(table + off, 8), "little")
    rva = raw - PT
    check(vm.image.lo <= rva < vm.image.hi, ("vtable", hex(table), hex(off), hex(raw)))
    return rva


def permit(vm, rva):
    if rva in vm.permitted:
        return
    owner = vm.image.fnat(rva)
    check(owner in (None, rva), ("interior", hex(rva), hex(owner or 0)))
    if owner:
        vm.allow(rva)
    else:
        end = None
        for x in vm.image.dis(rva, rva + 256):
            if x.mnemonic == "int3":
                break
            if x.mnemonic in ("ret", "jmp"):
                end = x.address + x.size
        check(end is not None, ("leaf", hex(rva)))
        vm.allow(rva, end, "bounded leaf " + hex(rva))
    vm.permitted.add(rva)


class Arena:
    def __init__(self, vm):
        self.vm = vm
        self.objects = []
        self.stack_floor = STACK - 0x1000
        self.traces = Counter()
        self.aux = {k: 0x40 for k in (*ALLOC_AUX, 0x2306A0C)}
        self.start = POOL
        self.upper = POOL + 0x800000
        vm.buffer(self.start, self.upper - self.start)
        for a in (ALLOC, *self.aux):
            vm.allow(a, label="allocation boundary " + hex(a))
            vm.uc.hook_add(u.UC_HOOK_CODE, self.alloc, begin=a, end=a)

    def alloc(self, uc, addr, size, user_data):
        v = self.vm
        heap = getattr(v, "spirit_heap", None)
        if heap and heap.service(addr):
            return
        vector = getattr(v, "vector", None)
        if vector and addr in vector.callbacks and v.reg_get("rcx") == vector.control:
            return vector.handle(uc, addr, size, user_data)
        n = v.reg_get("ecx") if addr == ALLOC else self.aux[addr]
        sp = v.reg_get("rsp")
        ret = pointer(v, sp)
        if not (
            0 < n <= 0x4000
            and self.start + n < self.upper
            and self.stack_floor <= sp < STACK
            and v.image.at(ret - 5, 1) == b"\xe8"
            and ret + i32(v.image.at(ret - 4, 4)) == addr
        ):
            v.error = f"unbound allocation {addr:x} {ret:x} {n}"
            uc.emu_stop()
            return
        obj = self.start
        self.start += (n + 31) & ~15
        v.put(obj, bytes(n))
        self.objects.append((obj, n, addr, ret - 5))
        self.traces[hex(addr)] += 1
        v.reg_set("rax", obj)
        v.reg_set("rsp", sp + 8)
        v.reg_set("rip", ret)


def init(vm):
    configure(vm)
    check(
        int(json.loads((RECORDS / "pointer-check.json").read_bytes())["pointer_base"], 16) == PT,
        "pointer basis",
    )
    wrappers, ctors, third, special = graph(vm.image)
    vm.wrappers = wrappers
    vm.ctors = ctors
    vm.permitted = set()
    vm.relocations = {}
    vm.arena = Arena(vm)
    for addr in (WRAPPER, COLD, *sorted(wrappers), *sorted(ctors), *CORE, 0x2303E7C, 0x22FBF38):
        machine = vm.image.fn[addr]
        check(machine - addr < 8192, ("unexpected factory size", hex(addr)))
        vm.allow(addr)
        vm.permitted.add(addr)
    for k in sorted(third):
        a = int(k, 16)
        if a == 0x6172CC:
            continue
        if a in vm.image.fn:
            vm.allow(a)
    for a, b in ((0x70C360, 0x70C38B), (0x23255A0, 0x23255CF), (0x232173C, 0x232176D)):
        vm.allow(a, b)
    vm.allow(0x148A20, 0x148AB4, "vector constructor including split prologue")
    vm.allow(0x617284, 0x6172A9, "option integer narrowing")
    for addr in (0x9EFD70, 0xB0FF40, 0xB1CA40):
        permit(vm, addr)
    for table, target in ((0x3DC98A8, 0x230EE70), (0x3DC99B8, 0x230EE88)):
        check(mirror(vm, table, 0x48) == target, "constructor option slot")
    for table, target in ((0x3DC9248, 0x2313F70), (0x3DC9358, 0x2313FA8)):
        check(mirror(vm, table, 0x38) == target, "constructor factor slot")
        mirror(vm, table, 0x48)
    action_view = NODE + 0x18000
    vm.put(ACTOR + 0x3B0, q(action_view))
    vm.put(action_view + 8, q(action_view + 0x200))
    vm.put(ACTOR + 0x3A0, q(ACTOR))
    vm.put(MEM + 0x360, q(ACTOR))
    vm.put(ACTOR + 0x2D90, q(STATE))


def mirror(vm, table, off, enable=True):
    dest = slot(vm, table, off)
    if enable:
        permit(vm, dest)
    key = table + off
    if key not in vm.relocations:
        check(pointer(vm, key) == PT + dest, ("retained address", hex(key)))
        vm.put(key, q(dest))
        vm.relocations[key] = dest
    return dest


def make(vm, key, applied=0.10, comparison=0.0, duration=300.0, source=0, alt=0):
    prior = len(vm.arena.objects)
    ret = vm.run(
        WRAPPER,
        rcx=ACTOR,
        rdx=key,
        xmm2=float(duration),
        xmm3=float(applied),
        frame={0x28: p32(0), 0x30: q(0), 0x38: f(comparison), 0x40: q(0), 0x48: q(0)},
    )
    path = vm.history[:]
    if not ret:
        return None
    created = vm.arena.objects[prior:]
    check(created and ret == created[0][0], ("allocation chain", hex(key), hex(ret), created))
    actual, size, origin, site = created[0]
    check(origin == ALLOC and size >= 0xA8, ("factory", hex(key), size, origin))
    at = pointer(vm, actual)
    w = vm.image.fnat(site)
    chain = [a for a in path if a in vm.ctors]
    check(
        vm.const_min <= at < vm.const_max and w in vm.wrappers,
        ("constructor", hex(key), hex(at), hex(w or 0)),
    )
    if source:
        vm.put(ret + 0x74, p16(source))
    return dict(
        ptr=actual, table=at, wrapper=w, allocation=size, ctor=chain, subcalls=len(created) - 1
    )


def row(vm, k, desc):
    state = make(vm, k)
    if not state:
        return [hex(k), "null"]
    t = state["table"]
    return [
        hex(k),
        hex(t),
        hex(state["wrapper"]),
        list(map(hex, state["ctor"])),
        state["allocation"],
        state["subcalls"],
        [hex(slot(vm, t, j)) for j in VN],
        hex(u32(desc, 8)),
        hex(pointer(vm, state["ptr"] + 8)),
        vm.fp(state["ptr"] + 0x20),
    ]


def run():
    vm = Lab()
    init(vm)
    entries = []
    stops = Counter()
    for k, d in vm.desc.items():
        try:
            r = row(vm, k, d)
            entries.append(r)
        except (ValueError, KeyError, IndexError) as exc:
            key = str(exc)
            if not stops[key] and len(stops) < 10:
                print(hex(k), key, flush=True)
            stops[key] += 1
    print(
        "created",
        len(entries),
        "tables",
        len({e[1] for e in entries}),
        "null",
        [x[0] for x in entries if x[1] == "null"][:20],
        "stops",
        len(stops),
        sum(stops.values()),
        flush=True,
    )
    for field in (0, 1, 6, 8, 9):
        data = Counter(x[6][field] for x in entries if len(x) > 2)
        print(hex(VN[field]), len(data), data.most_common(6))
    print("sample", entries[:2])
    check(
        len(entries) == 289
        and not stops
        and sum(r[1] == "null" for r in entries) == 40
        and len({e[1] for e in entries if len(e) > 2}) == 122,
        "incomplete constructor census",
    )
    write(
        "status-construction.json",
        dict(
            slots=list(map(hex, VN)),
            rows=entries,
            stops=dict(stops),
            allocator=dict(vm.arena.traces),
        ),
    )


if __name__ == "__main__":
    run()
