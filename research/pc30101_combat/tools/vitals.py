"""HP and Ki limits after placement, separated from current available resources."""

from lab import check, p32, write
from machine import Lab, f, fl, q
from placed_enemy import CASES, OPPONENT, SESSION, A, configure, prepare
from status_factory import permit, pointer


def bind(vm):
    configure(vm)
    for a in (
        0x25893C,
        0x320A54,
        0x327F88,
        0x257118,
        0x257158,
        0x3D4950,
        0x30A804,
        0x25887C,
        0x258184,
        0x2577C0,
        0x189E70,
        0x1B40108,
        0x1B4024A,
        0x6F9118,
        0x1EBFE0,
        0x5383AC,
    ):
        permit(vm, a)
    vm.put(OPPONENT + 0x40, q(OPPONENT))
    vm.put(OPPONENT + 0xA0, q(OPPONENT))
    vm.put(OPPONENT + 0x48, p32(1))
    vm.put(OPPONENT + 0x70, f(1.0))
    vm.put(OPPONENT + 0x30D4, f(1.0))


def limits(vm, group=None, peers=1):
    if group is None:
        group = vm.run(0x5383AC, rcx=A)
    vm.put(OPPONENT + 0x20, p32(group))
    vm.put(OPPONENT + 0x50, bytes(32))
    vm.put(OPPONENT + 0xB0, bytes(8))
    vm.put(SESSION + 0x16A8, q(A + 0x10000) + q(A + 0x10000 + 4 * peers))
    vm.run(0x25893C, rcx=OPPONENT)
    vm.run(0x258184, rcx=OPPONENT)
    vm.run(0x6F9118, rcx=OPPONENT + 0x38)
    return [
        pointer(vm, OPPONENT + 0x50),
        vm.fp(OPPONENT + 0xB0),
        pointer(vm, OPPONENT + 0x68),
        vm.reg_get("rax"),
        vm.fp(OPPONENT + 0xB4),
    ]


def main():
    from enemy_builder import model
    from lab import f32, u16
    from placed_enemy import STONE

    vm = Lab()
    bind(vm)
    vm.allow(0x69C18D, 0x69C261, "enemy outgoing Stone terms")
    other = A + 0x10000
    vm.put(other + 0xB0, q(other + 0x1200))
    vm.put(A + 0xB0, q(other + 0x1000))

    def outgoing():
        vm.put(other + 0x1010, p32(1))
        try:
            vm.run(
                0x69C18D,
                0x69C261,
                r13=other,
                rdi=A,
                rbx=0,
                xmm8=1.0,
                xmm10=1000.0,
                xmm13=100.0,
                xmm9=100.0,
            )
        finally:
            vm.put(other + 0x1010, p32(0))
        return [vm.xmm(k) for k in (10, 13, 9)]

    actual = []

    def get(row, col):
        vm.run(0xE9E498, rcx=STONE, rdx=u16(row, 292), r8=row[0], r9=col)
        return vm.xmm()

    for index in (0, 12, 28, 36, 37, 38, 47):
        row = vm.stones[index]
        start = STONE + 0x1008 + index * 296
        try:
            vm.put(start + 4, b"".join(f(float(i)) for i in range(1, 73)))
            picked = [get(row, col) for col in range(1, 73)]
            check(all(int(i) == i for i in picked), "integral fields")
            actual.append([int(i) for i in picked])
        finally:
            vm.put(start, row)
    columns = actual[0]
    print("field routing", columns[:8], flush=True)
    check(
        sorted(columns) == list(range(1, 73)) and all(v == columns for v in actual),
        "all lookup routes",
    )
    for row in vm.stones:
        for col, pos in enumerate(columns, 1):
            check(
                get(row, col) == f32(row, 4 * pos),
                ("lookup", col, pos, row[0], vm.xmm(), f32(row, 4 * pos)),
            )
    check(columns == [1, 3, 4, 2, *range(5, 73)], "column map")
    keys = {(u16(row, 292), row[0]): i for i, row in enumerate(vm.stones)}
    check(len(keys) == 48, "stone identity")
    difficulty = vm.ar.rows(420, 220, 6)

    def mix(base, ratios):
        a = b = 1.0
        for ratio in ratios:
            if ratio < 1.0:
                b = fl(b * ratio)
            else:
                a = fl(a + fl(ratio - 1.0))
        return int(fl(fl(base) * fl(a * b)))

    def measure(loc, delta=0, grade=None):
        j, m, resolved_level, r, flags, v, s = prepare(vm, loc, delta=delta, grade=grade)
        base = model(vm, j, resolved_level)
        key = 0xA33F if flags[5] else 0x21CB
        row = None if grade is None else keys[key, grade]

        def rate(col):
            if row is None:
                return 1.0
            return fl(1.0 + fl(f32(vm.stones[row], 4 * columns[col - 1]) / 10000.0))

        factors = [rate(1), rate(2 if flags[6] else 3), rate(4), rate(8)]
        expected = []
        for ix in (0, 1):
            a = [factors[ix]]
            if flags[4]:
                a.append(f32(difficulty[4], 0x88 + 4 * ix))
            if flags[1]:
                a.append(f32(difficulty[4], 0x9C + 4 * ix))
            expected.append(mix(base[ix], a))
        check(
            expected == s[:2],
            ("scale", loc, grade, delta, flags, base[:2], s[:2], expected, factors),
        )
        z = limits(vm)
        o = outgoing()
        check(
            o == [fl(1000.0 * factors[2]), fl(100.0 * factors[2]), fl(100.0 * factors[3])],
            ("out", loc, grade, o, factors),
        )
        peers = limits(vm, peers=2)
        for party, x in enumerate((z, peers)):
            pf = fl(0.8) if party and flags[5] else 1.0
            hp = int(fl(fl(fl(s[0]) * v[0]) * pf))
            ki = fl(fl(fl(s[1]) * v[1]) * pf)
            check(
                x == [hp, ki, min(hp - 1, int(fl(hp * 0.5))), hp, fl(s[4] * pf)],
                ("limits", x, hp, ki, pf, loc, grade, delta, s),
            )
        return [
            *loc,
            j,
            m,
            resolved_level,
            delta,
            grade,
            row,
            flags,
            v,
            base,
            s,
            factors,
            z,
            peers,
            o,
            vm.val(OPPONENT + 0x20),
        ]

    records = []
    for loc in CASES:
        for delta in (0, 1, 25, 1600):
            for grade in (None, *range(10)):
                records.append(measure(loc, delta, grade))
        print(loc, [[x[6], *x[13][:2]] for x in records[-44:-33]], flush=True)
    check(len(records) == 264, "grid")
    check(
        records[10][13][:2] == [607708, 5304.0] and records[54][13][:2] == [344739, 4680.0],
        "paired bosses",
    )
    check(records[50][13][1] == 4055.0, "truncation")
    check(
        records[10][15] == [1350.0, 135.0, 200.0]
        and records[54][15] == [1175.0, fl(fl(1.175) * 100.0), 140.0],
        "channels",
    )
    crossover = [records[88 + n][13][0] - records[44 + n][13][0] for n in range(11)]
    check(
        crossover == [6208, 21078, 13938, 9282, 5557, 2452, -31, -2515, -4377, -5930, -6861],
        "Mezuki crossover",
    )
    check([records[i][-1] for i in range(0, 264, 44)] == [2, 2, 2, 2, 2, 4], "class IDs")
    role_tests = []
    for loc in CASES[:2]:
        for role in range(7):
            v = [prepare(vm, loc, grade=x, role=role)[-1][:2] for x in (None, 0, 9)]
            check((v[0] != v[-1]) == (role in (2, 4)), ("class", loc, role, v))
            role_tests.append([*loc, role, v])
    mask = []
    for j, m in enumerate(vm.atlas.missions):
        from lab import u32

        vm.put(SESSION + 0x64, p32(u16(m, 344)))
        ok = vm.run(0x2422F54) & 255
        check(ok == int(not bool(u32(m, 64) & 0x800000)), ("map switch", j, ok))
        if not ok:
            mask.append(j)
    write(
        "vitals.json",
        dict(
            scope="Role 4 with the placement-adjusted template class, fixed local session. Second list entry is a gate control, not a network claim.",
            logical_to_physical=columns,
            lookups=len(vm.stones) * len(columns),
            marker_tests=7 * 72,
            suppressed_in=mask,
            role_controls=role_tests,
            role_fields="ordinal row role off_zero_nine".split(),
            columns="ordinal row template mission level add grade stone_row flags placement neutral built stone_factors limits two_entries outgoing class_id".split(),
            placement_fields="hp ki attack_delta defense field34 field37a0".split(),
            flag_fields="3779 37a4 37a5 37a6 37a7 37b0 37bb".split(),
            limits_fields="hp ki auxiliary_hp available_hp secondary_ki".split(),
            factor_fields="hp ki damage primary_ki_damage".split(),
            outgoing_inputs=[1000, 100, 100],
            values=records,
            mezuki_hp_difference=crossover,
            stone_columns="row key grade logical_1_to_8".split(),
            stone_rows=[
                [n, hex(u16(r, 292)), r[0], [f32(r, 4 * t) for t in columns[:8]]]
                for n, r in enumerate(vm.stones)
            ],
        ),
    )
    write("vitals-native.json", vm.receipt())


if __name__ == "__main__":
    main()
