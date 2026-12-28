"""Exercise the alternate non-player builder with real actor and resource rows."""

from cores import RULES
from lab import check, f32, i32, p16, p32, u16, u32, write
from machine import (
    ACTOR,
    MANAGER,
    NODE,
    STATE,
    Lab,
    f,
    fl,
    q,
)
from neutral import reset_ranges
from stat_builder import PRESET, SOCIAL, STAGE
from status_factory import permit
from targets import rows as templates

LEVELS = 0x3EA00000
DESC = 0x3EC00000
WORLD = 0x3EE00000
BUILDER = 0x315898
BOSSES = (63, 34)


def configure(vm, equipment=False):
    if not equipment:
        from resources import extras

        extras(vm)
        vm.permitted = set()
        reset_ranges(vm)
        vm.buffer(RULES, 0x3000)
        vm.put(RULES + 8, q(RULES + 0x1000))
        vm.constant(0x4EB9D50, q(RULES), "difficulty")
        vm.buffer(STAGE, 0x2000)
        vm.put(STAGE, q(STAGE + 0x1000))
        vm.put(STAGE + 0x1000, vm.ar[420])
        vm.put(MANAGER + 0x10, q(STAGE))
        vm.buffer(WORLD, 0x40000)
        vm.constant(0x4A41B90, q(0), "no party modifiers")
        vm.constant(0x48F1640, q(WORLD), "local session")
        vm.put(WORLD, q(WORLD + 0x100))
        vm.put(WORLD + 0x110, q(WORLD + 0x3000))
        vm.put(WORLD + 0x3000, q(WORLD + 0x3000))
    for a in (
        BUILDER,
        0x6FC830,
        0x6FC818,
        0x174100,
        0xA00918,
        0x1C85DAC,
        0x69A340,
        0x69A3A0,
        0x69A4A8,
        0x69A53C,
        0x69A6B0,
        0x315C90,
        0x1AEA8E2,
        0x3142EC,
        0x315C18,
        0x315C40,
        0x3142C4,
        0x31433C,
        0x3205F0,
        0x320640,
        0x1B5E578,
        0x3206A0,
        0x2619DC,
        0x320AA0,
        0x262B1C,
        0x320B1C,
        0x321E1C,
        0x322520,
        0x32BEF0,
        0x313CA0,
        0x31419C,
        0x3141F0,
        0x314280,
        0x31415C,
        0x1B5CDB2,
        0x262EC0,
        0x6FD994,
        0x6FD92C,
        0x1748F0,
        0x211024,
        0x1CB566C,
        0x315F0C,
        0x1B5CF4E,
        0x955F60,
        0x320BB8,
        0x2619DC,
        0xA17248,
    ):
        permit(vm, a)
    vm.templates = templates(vm.ar)
    vm.levels = vm.ar.rows(294, 64, 3534)
    vm.buffer(LEVELS, 0x80000)
    vm.put(LEVELS, q(LEVELS + 0x1000))
    vm.put(LEVELS + 0x20, p32(16))
    vm.put(LEVELS + 0x1000, vm.ar[294])
    vm.put(MANAGER + 0x298, q(LEVELS))
    vm.resource(SOCIAL, 0x200, vm.ar[1435], 152, 0, 4, 251, True)
    vm.resource(PRESET, 0x158, vm.ar[1247], 82, 80, 2, 11, True)
    vm.buffer(DESC, 0x200000)
    vm.put(DESC, vm.ar[1155])


def read_actor(vm, j, level=400, stage=1, role=0, flags=(), stat=STATE, owner=ACTOR):
    vm.put(owner, q(NODE + 0x18000))
    vm.put(owner + 0x18, q(DESC + 8 + j * 924))
    vm.put(owner + 0x24, p32(role))
    vm.put(owner + 0x34, p32(level))
    vm.put(owner + 0x2D90, q(stat))
    vm.put(owner + 0x3788, f(1.0) + f(1.0) + f(1.0) + f(0.0) + f(1.0) + f(1.0))
    vm.put(owner + 0x3779, bytes(2))
    vm.put(owner + 0x37A4, bytes(32))
    for k, v in flags:
        vm.put(owner + k, v)
    vm.put(stat + 8, q(owner))
    vm.put(stat + 0x7D8, q(0))
    vm.put(RULES + 0x1010, p16(stage))
    vm.run(BUILDER, rcx=stat, limit=220000)
    check(
        0x31569C in vm.history and 0x313CA0 in vm.history and vm.history.count(0x315C18) == 6,
        "builder",
    )
    vals = [vm.val(stat + x) for x in (24, 28, 36, 456, 32, 52)]
    return vals


def model(vm, j, level):
    r = vm.templates[j]

    def scaled(col, offset):
        return int(fl(fl(fl(cell(vm, level, col)) * fl(0.001)) * fl(u32(r, offset))))

    hp = max(1, int(fl((u32(r, 0x14) + scaled(2, 24)) & 0xFFFFFFFF)))
    ki = scaled(10 if u32(r, 0x80) else 11, 0x110) & 0xFFFFFFFF
    atk = max(0, i32(r, 0x1C) + scaled(3, 32))
    dfn = max(0, i32(r, 0x28) + scaled(4, 44))
    return [hp, int(fl(ki)), atk, dfn, ki, u32(r, 36)]


def resistance(vm, j, s):
    origin = vm.templates[j]
    ix = [vm.rf[u32(origin, k)] for k in range(224, 272, 4)]
    refs = [
        ix[i + 1] if i < 8 else ix[9] if i == 9 else ix[10] if i == 17 else ix[11]
        for i in range(21)
    ]
    slot = 4 * (max(1, s) - 1)
    rows = [vm.rs[i] for i in refs]
    for h, row in enumerate(rows):
        cols = b"".join(row[k + slot : k + slot + 4] for k in (8, 24, 40, 56, 72, 88, 104, 136))
        actual = vm.peek(STATE + 0x224 + 32 * h, 32)
        check(actual == cols, ("resistance", j, s, h, actual.hex(), cols.hex()))
    panel = [f32(b, 120 + slot) for b in rows[:6]]
    check(
        panel == [vm.fp(STATE + 0x4C4 + 4 * i) for i in range(6)],
        ("panel", j, s, panel, [vm.fp(STATE + 0x4C4 + 4 * i) for i in range(6)]),
    )
    check(
        u16(vm.peek(STATE + 0x21C, 2)) == int(f32(vm.rs[ix[0]], 120 + slot)) & 65535, ("base", j, s)
    )
    return panel


def cell(vm, level, index):
    n = len(vm.levels)
    value = u32(vm.levels[min(n - 1, level)], index * 4)
    if level >= n:
        value = (value + (level - n + 1) * (value - u32(vm.levels[n - 2], index * 4))) & 0xFFFFFFFF
    return value


def tables(vm):
    vm.rs = vm.ar.rows(1435, 152, 99)
    vm.rf = {u32(b): i for i, b in enumerate(vm.rs)}
    check(len(vm.rf) == len(vm.rs), "resistance lookup keys")
    for key, i in vm.rf.items():
        vm.run(0x31419C, rcx=SOCIAL, rdx=key)
        check(vm.reg_get("rax") == SOCIAL + 0x1008 + i * 152, ("resistance index", key))
    for j, b in enumerate(vm.ar.rows(1247, 82, 4)):
        key = u16(b, 80)
        vm.run(0x3205F0, rcx=PRESET, rdx=key)
        check(vm.reg_get("rax") == PRESET + 0x1008 + j * 82, ("secondary index", key))
    print("lookup", len(vm.rs), flush=True)


def main():
    from collections import Counter

    from explore import texts
    from lab import Archive, digest
    from motion_index import compact

    vm = Lab()
    configure(vm)
    tables(vm)
    for addr in (0xACE8F4, 0x320578):
        permit(vm, addr)
    channels = [0, 1, 2, 22, 3, 4]
    panel_map = dict(zip(channels, range(6)))
    slot_map = {**panel_map, 6: 8, 23: 9, 25: 17}
    for t in range(256):
        for addr, ref in ((0xACE8F4, panel_map), (0x320578, slot_map)):
            check(vm.run(addr, rcx=t) == ref.get(t, 0xFFFFFFFF), ("raw channel", addr, t))
    names = Archive(17)
    zh, en = (dict(texts(names[i])) for i in (441, 144))
    matrix = []
    levels = [1, 400, 1000, 2600]
    different = []
    check(len(vm.templates) == 1163, "template count")
    for j, b in enumerate(vm.templates):
        keys = [vm.rf[u32(b, k)] for k in range(224, 272, 4)]
        title = u32(b, 160)
        prefix = [
            j,
            u32(b, 100),
            zh.get(title) or "",
            en.get(title) or "",
            u32(b, 128),
            hex(u32(b, 104)),
            keys,
            hex(u16(b, 888)),
        ]
        if u32(b, 0x68) & 2:
            different.append(prefix)
            continue
        rows = []
        for s, lev in enumerate(levels, 1):
            v = read_actor(vm, j, lev, s)
            panel = resistance(vm, j, s)
            ref = model(vm, j, lev)
            check(v == ref, ("stats", j, lev, s, v, ref))
            check(
                all(
                    vm.val(STATE + 0x24 + 64 * t) == v[2] == vm.val(STATE + 0x28 + 64 * t)
                    and vm.val(STATE + 0x34 + 64 * t) == v[5]
                    for t in range(6)
                ),
                ("attack mirror", j, lev),
            )
            check(
                vm.fp(STATE + 0x1A8) == fl(fl(0.001) * fl(cell(vm, lev, 8))), ("level scaling", j)
            )
            rows.append([v, panel])
        matrix.append(prefix + [rows])
        if j % 200 == 0:
            print("template", j, flush=True)
    print("template states", len(matrix), len(different), flush=True)
    level_tests = []
    for lev in (*range(3534), 3534, 3535, 4000, 65535):
        if lev % 500 == 0:
            print("level", lev, flush=True)
        for col in range(16):
            v = vm.run(0x315C90, rcx=LEVELS, rdx=col, r8=lev)
            check(v == cell(vm, lev, col), ("level", lev, col, v, cell(vm, lev, col)))
        if lev in (0, 1, 145, 174, 190, 243, 400, 1000, 1016, 2600, 3533, 3534, 4000, 65535):
            level_tests.append([lev, *[cell(vm, lev, col) for col in range(16)]])
    print("level lookups", len(level_tests), flush=True)
    details = []
    for j in BOSSES:
        for lev in (1, 174, 190, 243, 400, 1000, 1016, 2600, 3533, 3534):
            for s in (1, 2, 3, 4):
                v = read_actor(vm, j, lev, s)
                check(v == model(vm, j, lev), "independent difficulty")
                details.append([j, lev, s, v, resistance(vm, j, s)])
    combat = []
    for j in BOSSES:
        for role in (0, 1, 2, 3):
            for x in range(4):
                for s in (1, 2, 3, 4):
                    flags = ((0x37A4, bytes([x & 1])), (0x37A7, bytes([x >> 1])))
                    v = read_actor(vm, j, 400, s, role, flags)
                    combat.append([j, role, x & 1, x >> 1, s, v])
    print("boss controls", len(combat), flush=True)
    check(len(matrix) == 1158 and len(different) == 5, "builder gate")
    binding = compact("enemy-rows", matrix)
    rows = [x for x in matrix if x[0] in BOSSES]
    check(
        rows[0][-1][1][0][:4] == [99414, 2480, 2910, 2251]
        and rows[1][-1][1][0][:4] == [142020, 2480, 2910, 2235],
        "held controls",
    )
    records = dict(
        scope="Builder 315898, controlled owner with empty equipment, no parent or party. Level and difficulty are independent inputs. Pre-placement adjustments only.",
        columns="row prototype zh en mode flags68 resistance_rows preset_key paired_controls".split(),
        stage_level=levels,
        measurements="hp ki attack defense raw_ki stat_34".split(),
        panels="fire water lightning wind poison paralysis".split(),
        panel_types=channels,
        raw_slots=slot_map,
        tables={"actor": 1155, "level": 294, "scaled": 1435, "preset": 1247, "stage": 420},
        level_hash=digest(vm.ar[294]),
        coverage={
            "templates": len(matrix),
            "other": len(different),
            "matrix": len(matrix) * 4,
            "resistance_vectors": len(matrix) * 4 * 21,
            "level_lookups": 3538 * 16,
            "links": len(vm.templates) * 12,
            "resistance_keys": len(set(k for v in matrix + different for k in v[6])),
        },
        binding=binding,
        exceptions=different,
        examples=rows,
        level_rows=level_tests,
        control_fields="row level stage results panel".split(),
        controls=details,
        flag_fields="row role flag37a4 flag37a7 stage results".split(),
        flags=combat,
        modes=dict(Counter(k[4] for k in matrix)),
    )
    write("enemy-builder.json", records)
    write("enemy-builder-native.json", vm.receipt())
    print("enemy matrix", records["coverage"], flush=True)


if __name__ == "__main__":
    main()
