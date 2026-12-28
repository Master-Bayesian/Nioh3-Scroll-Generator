"""Validated table managers and the narrow PC 3.01.01 code ranges using them."""

from lab import MAGIC, check, f32, i32, p32, u16, u32
from machine import MANAGER, fl, q, same

OPTION = 0x31C00000
ITEM = 0x32000000
RULE = 0x32400000
BONUS = 0x32800000
LVL = 0x32A00000
EFFECT = 0x32C00000


OPTION_SHARDS = (616, 934, 958, 1022, 1079, 1336, 1449, 1473, 1484)


def option_rows(ar):
    rows = []
    for member in OPTION_SHARDS:
        data = ar.rows(member, 32)
        check(
            all(
                0 < u32(r, 20) <= 65535
                and 0 < f32(r, 24) < 10000
                and not u32(r, 4)
                and not u32(r, 12)
                for r in data
            ),
            f"option layout {member}",
        )
        rows.extend(data)
    check(len({u32(b, 20) for b in rows}) == len(rows) == 3120, "option keys")
    return rows


def extras(vm):
    options = option_rows(vm.ar)
    vm.resource(OPTION, 0x230, MAGIC + p32(len(options)) + b"".join(options), 32, 20, 4, 8191)
    vm.resource(ITEM, 0x68, vm.ar[282], 416, 0x152, 2, 8191)
    vm.resource(RULE, 0x130, vm.ar[351], 196, 0x18, 2, 4099)
    vm.buffer(0x32E00000, 0x10000)
    vm.put(MANAGER + 0x90, q(0x32E00000))
    vm.put(0x32E00000, q(0x32E01000))
    vm.put(0x32E01000, vm.ar[455])
    for fn in (
        0x1C4CCCE,
        0xA864C8,
        0x230E9D8,
        0x3018B4,
        0x3026F4,
        0x230E140,
        0x230DF54,
        0x230EDD0,
        0x230E78C,
        0x230F52C,
        0x6172AC,
        0x6172D4,
        0x1CB72E4,
        0x230F6B0,
        0x23111E0,
        0x3033E4,
        0x3034C4,
        0x319F28,
        0xA54D98,
        0x230E684,
    ):
        vm.allow(fn)
    for start, end in [
        (0x21D660, 0x21D66F),
        (0x301894, 0x3018B4),
        (0x30354C, 0x303558),
        (0x6FD98C, 0x6FD994),
        (0x1C6CDE0, 0x1C6CDE5),
        (0x315F24, 0x315F52),
        (0x26309C, 0x2630A4),
        (0x348B00, 0x348B10),
        (0x189E70, 0x189E84),
        (0x2032C4, 0x2032D3),
        (0x315F90, 0x315FA1),
        (0x315F70, 0x315F7F),
        (0x6FDB10, 0x6FDB1A),
        (0xAC5180, 0xAC51A3),
        (0x6B4D0C, 0x6B4D2F),
        (0x315694, 0x31569C),
        (0x315BF8, 0x315C0F),
        (0x19A780, 0x19A78F),
        (0xD0DE38, 0xD0DE57),
        (0xD0DE58, 0xD0DE77),
        (0x31A090, 0x31A0AF),
        (0x319F00, 0x319F0F),
        (0x3F3184, 0x3F318E),
        (0x262EC0, 0x262EFC),
        (0x303730, 0x30374B),
        (0x9324B4, 0x9324C9),
        (0x320A54, 0x320A68),
        (0x2311358, 0x2311376),
        (0x2311274, 0x2311292),
    ]:
        vm.allow(start, end)
    for i, r in enumerate(options):
        key = u32(r, 20)
        actual = vm.run(0x6172D4, rcx=OPTION, rdx=key)
        check(actual == OPTION + 0x1008 + 32 * i, ("option", i, hex(key)))
        vm.run(0x6172AC, rcx=OPTION, rdx=key)
        same(vm.xmm(), fl(i32(r, 16) * f32(r, 24)), ("option", i, key))
    for table, base, w, off, step, fn in (
        (282, ITEM, 2, 0x152, 416, 0x3033E4),
        (351, RULE, 2, 0x18, 196, 0x319F28),
    ):
        rows = vm.ar.rows(table, step)
        for i, r in enumerate(rows):
            key = u32(r, off) if w == 4 else u16(r, off)
            if key:
                actual = vm.run(fn, rcx=base, rdx=key)
                check(
                    actual == base + 0x1008 + step * i,
                    ("resource lookup", table, i, key, hex(actual)),
                )


def set_inputs(vm):
    vm.resource(BONUS, 0x138, vm.ar[273], 220, 4, 4, 271)
    vm.buffer(LVL, 0x10000)
    vm.put(MANAGER + 0x140, q(LVL))
    vm.put(LVL, q(LVL + 0x1000))
    vm.put(LVL + 0x1000, vm.ar[143])
    for fn in (0x317D08, 0x315E50, 0x314E0C, 0x3149C8, 0x3143C4, 0x314CF8, 0x314D50):
        vm.allow(fn)
    for start, end in [
        (0x314DEC, 0x314E0C),
        (0x316CF4, 0x316D20),
        (0x314E90, 0x314EAF),
        (0xA5E8D8, 0xA5E900),
        (0xA1EFA8, 0xA1F040),
    ]:
        vm.allow(start, end)
