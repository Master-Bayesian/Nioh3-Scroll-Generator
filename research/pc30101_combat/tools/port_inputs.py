"""Independent checks for the two assignments and the category condition in the porting notes."""

from itertools import product

from lab import check, p16, p32, u16, u32
from machine import HANDLE, NODE, PLAYER, Lab, q
from status_factory import permit


def validate_assignments(vm):
    for entry in (0x31AEA0, 0x31AF08):
        permit(vm, entry)
    vm.allow(0x31AF50, 0x31AF67, "assignment domain including the rejected path")
    writers = {}
    for start, end in ((0x1138FC7, 0x1138FDE), (0x1138FDE, 0x1138FF5)):
        code = list(vm.image.dis(start, end))
        check(
            len(code) == 5 and [i.mnemonic for i in code] == ["mov", "mov", "add", "mov", "call"],
            "writer layout",
        )
        check(
            code[1].op_str.startswith("edx,")
            and code[2].op_str.startswith("r8,")
            and code[-1].operands[0].imm == 0x703E40,
            "selected writer operands",
        )
        writers[hex(code[2].operands[1].imm)] = hex(code[1].operands[1].imm & 0xFFFFFFFF)
    check(writers == {"0x15c": "0x33966e95", "0x2f5c": "0xbad30588"}, "independent tag association")
    total = 23 * 64 * 4
    vm.put(PLAYER + 0x15C, b"".join(p16(i + 1) for i in range(total)))
    vm.put(PLAYER + 0x2F5C, bytes(2 * total))
    count = 0
    for family, index, lane in product(range(23), (0, 1, 31, 63), range(4)):
        j = (family * 64 + index) * 4 + lane
        for selected in (0, 0x4000 + j):
            vm.put(PLAYER + 0x2F5C + 2 * j, p16(selected))
            got = vm.run(0x31AEA0, rcx=HANDLE, rdx=family, r8=lane, r9=index) & 65535
            check(got == (selected or j + 1), "assignment fallback")
            count += 1
    for family, index, lane in ((23, 0, 0), (0, 64, 0), (0, 0, 4)):
        check(
            vm.run(0x31AEA0, rcx=HANDLE, rdx=family, r8=lane, r9=index) & 65535 == 0,
            "invalid selection",
        )
    return dict(tags=writers, valid=count, invalid=3)


def validate_categories(vm):
    data = vm.ar[574]
    vm.resource(0x36000000, 0x3F0, data, 256, 36, 4, 149)
    categories = {r[24]: r for r in vm.ar.rows(280, 36, 6)}
    links = {r[102] for r in vm.ar.rows(1224, 104, 380)}
    spirits = [data[8 + j * 256 : 8 + (j + 1) * 256] for j in range(u32(data, 4))]
    check(
        links == set(categories) == {b[253] for b in spirits if b[253]} and len(links) == 6,
        "category link",
    )
    vm.allow(0x585194, 0x5851F2, "first guardian with the category key")
    vm.allow(0x204754, 0x204786, "profile progress column")
    vm.put(NODE, b"".join(p32(v) for v in (6001, 7001, 8001, 9001)))
    for k, expected in (
        (6999, 6001),
        (7000, 7001),
        (7999, 7001),
        (8000, 8001),
        (8999, 8001),
        (9000, 9001),
    ):
        check(vm.run(0x204754, rcx=NODE, rdx=k) == expected, "progress lane boundary")
    holder, profile = NODE + 0x1000, NODE + 0x2000
    vm.constant(0x4EB9D50, q(holder), "fixed track source")
    vm.put(holder, b"\1")
    vm.put(holder + 8, q(profile))
    for entry in (0x585038, 0x58511C, 0x585224, 0x5852B0, 0x2043B8, 0x262B30):
        permit(vm, entry)
    rows, calls = [], []
    for key, b in categories.items():
        source = next(r for r in spirits if r[253] == key)
        primary = vm.run(0x585194, rdx=key)
        limit = u16(source, 192)
        check(primary == u32(source, 36) and 0 < limit < 7000, "guardian and first lane")
        check(u16(b, 26) == 0, "no category effect at the selected field")
        rows.append([key, primary, limit, u16(b, 26), u16(b, 28)])
        for mode, first, other, expected in (
            (1, limit - 1, 9999, 0),
            (1, limit, 0, 1),
            (1, limit + 1, 0, 1),
            (1, 0, 0, 0),
            (2, 0, 0, 1),
        ):
            vm.put(profile + 0x10, bytes([mode]))
            for column, value in enumerate((first, other, other)):
                vm.put(profile + 0x208 + 32 * column, p32(value))
            actual = vm.run(0x585038, rdx=primary) & 255
            check(actual == expected, ("guardian threshold input", key, mode, first, actual))
            calls.append([key, mode, first, other, actual])
    return rows, calls


def verify():
    vm = Lab()
    vm.permitted = set()
    assignments = validate_assignments(vm)
    guardians, cases = validate_categories(vm)
    return dict(
        assignments=assignments,
        guardians=guardians,
        gate_columns="category mode first_track both_other_tracks accepted".split(),
        gate_cases=cases,
        columns="category guardian threshold group_1a other_1c".split(),
        receipt=vm.receipt(),
        scope="Operand binding and selected native getters only. Does not grant a skill, a guardian or an action.",
    )
