"""Replay an installed projectile's conditional block and its native script callbacks."""

import unicorn as u
from lab import Archive, check, digest, p16, p32, u16, u32, write
from machine import STACK, Lab, q
from motion_native import AUTHOR, DAMAGE, ROOT
from motion_source import i16, source
from names import labels
from projectile_scripts import ADD, Program, catalog
from status_factory import PT, permit, pointer

VM = 0x42000000
HDR = VM + 0x200
SCOPE = VM + 0x800
MODULE = VM + 0x1000
META = VM + 0x1200
PTRS = VM + 0x2000
SYMS = VM + 0x3000
TOP = VM + 0x8000
CODE = VM + 0x10000
CELLS = VM + 0x30000
OBJ = VM + 0x40000
LINK = OBJ + 0x1000
VIEWS = {ADD: 0x3C9C100, "Object::GetType": 0x3C9AF40}
WATER = {224: 519, 225: 520, 226: 522, 228: 521}


def bind(vm, views=None):
    vm.permitted = set()
    vm.buffer(VM, 0x50000)
    for k in (
        0x60DD0,
        0x61C04,
        0x61BEC,
        0x61778,
        0x61C54,
        0x61A4C,
        0x6007C,
        0x61D00,
        0x60410,
        0x63244,
        0x62344,
        0x63290,
        0x632B4,
        0x60224,
        0x3F490C,
        0x4EE180,
    ):
        permit(vm, k)
    vm.allow(0x1B05BC2, 0x1B05BE8, "scope lookup")
    vm.allow(0x3F4940, 0x3F49AF, "global attack records")
    vm.constant(0x48F1A28, q(OBJ), "active instance owner")
    vm.constant(0x4EADB60, q(ROOT), "motion resources")
    vm.buffer(ROOT, 0x6000)
    vm.buffer(AUTHOR, 0x1000)
    vm.buffer(DAMAGE, 0x40000)
    ar = Archive(1)
    _, _, tab = source(ar)
    r = tab["0x5525"]
    check((r["index"], r["rows"]) == (277, 877), "global array shape")
    vm.damage = ar[r["index"]]
    vm.put(DAMAGE, vm.damage)
    vm.put(ROOT + 0x5BD0, q(AUTHOR))
    vm.put(AUTHOR + 0x468, q(DAMAGE) + q(DAMAGE + len(vm.damage)))
    bank, vm.shots, vm.refs = catalog(vm.ar)
    vm.programs = {j: Program.parse(j, bank[j]) for j in (230, 178, 168, 315)}
    vm.registry = {}
    for name, address in {**VIEWS, **(views or {})}.items():
        text = pointer(vm, address) - PT
        check(vm.peek(text, len(name) + 1) == name.encode() + b"\0", ("registry", name))
        fn = pointer(vm, address + 8) - PT
        permit(vm, fn)
        vm.registry[name] = fn
    vm.trace = []

    def observe(uc, pc, n, _):
        vm.trace.append([hex(pc), vm.val(HDR + 0x80), vm.reg_get("edx"), vm.reg_get("r8d")])

    for a in (*vm.registry.values(), 0x3F490C):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=a, end=a)


def install(vm, program, pc, kind):
    x = program
    vm.trace.clear()
    vm.put(VM, bytes(0x10000))
    vm.put(CELLS, bytes(0x10000))
    vm.put(VM + 8, q(HDR))
    for a, base in (
        (0x18, CELLS),
        (0x30, VM + 0x28000),
        (0x48, VM + 0x4000),
        (0x60, VM + 0x5000),
        (0x78, VM + 0x6800),
        (0x90, VM + 0x6000),
        (0xA8, VM + 0x7000),
    ):
        top = TOP + a
        vm.put(VM + a, q(base) + q(top))
        vm.put(top, q(int(a == 0x60)) + q(128))
    vm.put(VM + 0x5000, p16(1))
    vm.put(VM + 0xD0, q(SCOPE))
    vm.put(SCOPE + 0xC0, q(MODULE) + q(MODULE))
    vm.put(META + 0x40, q(CODE) + p32(0) + p32(len(x.data)) + p32(pc))
    vm.put(MODULE + 8, q(META))
    vm.put(MODULE + 0x18, q(PTRS))
    vm.put(META, q(128))
    vm.put(META + 0x20, q(SYMS))
    vm.put(META + 0x2C, p16(len(x.names) + 1))
    for cell, name in x.names.items():
        if x.kinds[cell] == 5:
            vm.put(SYMS + 8 * cell, p32(x.payloads[cell]) + p16(5) + p16(0))
        if name in vm.registry:
            check(x.kinds[cell] == 6, "external")
            vm.put(SYMS + 8 * cell, p16(1) + p16(15 + cell) + p16(6) + p16(0))
            vm.put(PTRS + 8 * cell, q(vm.registry[name]))
    vm.put(HDR + 0x70, q(CODE) + p32(0) + p32(len(x.data)) + p32(pc))
    vm.put(CODE, x.data)
    vm.put(OBJ, p32((kind << 4) | 4))
    vm.put(OBJ + 0xC0, q(LINK))
    vm.put(LINK, q(OBJ))


def block(vm, p, pc, stop, kind, expected):
    install(vm, p, pc, kind)
    if stop is not None:
        vm.put(HDR + 0x7C, p32(stop))
    if expected is None:
        vm.run(0x60DD0, 0x6150C, stack=STACK - 8, stop_sp_delta=-0x58, rcx=VM)
        check(
            vm.val(HDR + 0x80) == stop and all(e[0] == "0xaa5820" for e in vm.trace),
            ("miss", kind, p.ordinal, vm.trace),
        )
        return [len(vm.trace), stop, None, None, None, None, None, None, None, None]
    vm.run(0x60DD0, 0x4EE49C, stack=STACK - 8, stop_sp_delta=-0x2B0, rcx=VM)
    cursor = vm.val(HDR + 0x80)
    seen = vm.trace[-1]
    check(
        vm.reg_get("rcx") == OBJ
        and vm.reg_get("r8") == DAMAGE + 192 * expected
        and seen == ["0x3f490c", cursor, expected, 0],
        ("selected line", p.ordinal, hex(kind), expected, seen),
    )
    check(p.calls[cursor - 4] == ADD and vm.trace[-2][0] == hex(vm.registry[ADD]), "script call")
    r = vm.peek(DAMAGE + 192 * expected, 192)
    check(r == vm.damage[192 * expected : 192 * (expected + 1)], "global bytes")
    return [
        sum(t[0] == "0xaa5820" for t in vm.trace),
        cursor - 4,
        expected,
        vm.reg_get("edx"),
        i16(r, 16),
        i16(r, 18),
        u16(r, 30),
        r[32],
        r[152],
        digest(r),
    ]


def sample(vm):
    items = vm.ar.rows(282, 416, 3785)
    terms = labels()
    result = []
    for j, low, high, mapping in [
        (230, 16426, 16948, {**WATER, 227: None}),
        (178, 16384, 16906, {115: 396, 116: 397, 117: 398, 118: None, 119: 400}),
        (168, 12096, 12202, {54: 17, 55: 17, 206: 53, 207: 54}),
    ]:
        check(set(mapping) == {row[0] for row in vm.refs[j]}, "membership")
        x = vm.programs[j]
        for i, h in mapping.items():
            kind = u32(vm.shots[i], 0x14)
            links = [
                [n, hex(u16(b, 0x152)), *[terms[k].get(u32(b, 104)) for k in ("zh", "en")]]
                for n, b in enumerate(items)
                if u32(b, 288) == kind
            ]
            out = block(vm, x, low, high, kind, h)
            print(i, links[:1], out[:-1], flush=True)
            result.append([j, low, high, i, hex(kind), links, *out])
    check([v[13] for v in result[:4]] == [0, 1, 22, 2], "type order")
    rows = [vm.damage[i * 192 : (i + 1) * 192] for i in range(519, 523)]
    check(
        [j for j in range(192) if len({r[j] for r in rows}) > 1] == [32],
        "element is the sole difference",
    )
    check([r[32] for r in rows] == [0, 1, 2, 22] and all(r[152] == 78 for r in rows), "shot origin")
    for i in [224, 225, 226, 227, 228]:
        kind = u32(vm.shots[i], 0x14)
        h = WATER.get(i)
        block(vm, vm.programs[178], 16384, 16906, kind, h)
    return result


def main():
    vm = Lab()
    bind(vm)
    results = sample(vm)
    write(
        "shot-program.json",
        dict(
            scope="Bounded interpreter from an installed type switch to the global attack builder entry or the supplied end of the switch. Synthetic call tables resolve names to original callbacks. No item-use or hit scheduling.",
            columns="member begin end prototype type items tests call_or_end global mode physical element ki kind flag sha256".split(),
            rows=results,
        ),
    )
    write("shot-program-native.json", vm.receipt())


if __name__ == "__main__":
    main()
