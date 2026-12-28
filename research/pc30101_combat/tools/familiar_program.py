"""Follow the two non-immediate collision calls through the installed interpreter."""

from lab import check, p32, u32, write
from machine import Lab, q
from shot_program import HDR, OBJ, VM, bind, block
from status_factory import permit

PARENT = VM + 0x43000
FAMILIAR = {
    663: (543, 544, 396),
    1285: (545, 546, 397),
    1286: (547, 548, 400),
    1474: (717, 718, 398),
}


def nested(vm):
    bind(vm, {"Shot::IsParentPlayer": 0x3C9EF10})
    for a in (0x628D0, 0x62B08, 0x60558, 0x62ED4, 0x62240, 0x9A8E90, 0x633E0, 0x60AD8, 0x60B50):
        permit(vm, a)
    vm.allow(0x62844, 0x6287E, "program descriptor")
    vm.allow(0x1B05BE8, 0x1B05C13, "module program path")
    vm.put(OBJ + 0x260, q(PARENT))


def run(vm):
    x = vm.programs[315]
    check(set(FAMILIAR) == {v[0] for v in vm.refs[315]}, "script users")
    rows = []
    for i, targets in FAMILIAR.items():
        kind = u32(vm.shots[i], 0x14)
        for player in (0, -1, 1):
            vm.put(PARENT + 0xAB94, p32(player & 0xFFFFFFFF))
            for pc in (12642, 13658):
                expected = targets[0 if pc == 12642 else (1 if player == 0 else 2)]
                try:
                    result = block(vm, x, pc, None, kind, expected)
                except Exception:
                    print(
                        "stop",
                        vm.val(HDR + 0x80),
                        hex(vm.reg_get("rip")),
                        vm.trace[-5:],
                        flush=True,
                    )
                    raise
                print(i, pc, player, result[:-1], flush=True)
                expected_values = [3, 5] if pc == 12642 else ([35, 50] if player == 0 else [17, 30])
                check(
                    result[3:7] == [0, 0, *expected_values]
                    and result[7] == {663: 0, 1285: 1, 1286: 2, 1474: 22}[i],
                    ("shape", result),
                )
                check(
                    [a[0] for a in vm.trace].count(hex(vm.registry["Shot::IsParentPlayer"]))
                    == int(pc == 13658),
                    "parent gate",
                )
                rows.append([i, hex(kind), player, pc, *result])
    return rows


def main():
    vm = Lab()
    nested(vm)
    rows = run(vm)
    write(
        "familiar-program.json",
        dict(
            scope="Two script slices to the original global builder. Controlled parent and active projectile, independently of status generation.",
            columns="prototype type parent_marker start tests call global mode physical elemental ki kind flag sha256".split(),
            rows=rows,
        ),
    )
    write("familiar-program-native.json", vm.receipt())


if __name__ == "__main__":
    main()
