"""Player-side cost latch for ordinary paid actions on PC 3.01.01."""

import struct

from ki_debit import K, enable, seed
from lab import check, p32, u16, u32, write
from machine import ACTOR, BANK, STACK, STATE, Lab, f, fl, q, same
from motion_index import split_action, split_binding
from motion_source import i16
from polish import CTRL, PARAM, POOL, STEP, Agent, arm, begin, configure
from status_factory import permit, pointer

DUAL = "0x60000019f"


def configure_cost(vm):
    configure(vm)
    enable(vm)
    from motion_source import directory, name_reference

    refs = name_reference()
    names = directory(vm.ar)
    check(names.index(refs[0x3995]) == 562, "action category table")
    raw = vm.ar.rows(562, 20, 111)
    check(
        len({r[16] for r in raw}) == 111 and all(u32(r, 16) <= 254 for r in raw),
        "byte category key",
    )
    vm.resource(0x4A000000, 0x8A8, vm.ar[562], 20, 16, 1, 257, include_zero=True)
    for a in (
        0x175DF0,
        0x9FDBFC,
        0x3DB628,
        0x18C150,
        0x32F43C,
        0xACD870,
        0x6FD834,
        0x18C15C,
        0xAD3A04,
        0x319F00,
        0xAC383C,
        0x3F3184,
        0x19A780,
        0x32F450,
        0x166EF8,
        0x4E9B84,
        0x228CD8C,
        0xA9B074,
        0x257EDC,
        0xAB9BA4,
        0x69A2CC,
        0x1217790,
        0x2311CC4,
        0x21D660,
        0x210C10,
        0x25010C,
        0x35533C,
        0x6E0020,
        0x2EB800,
        0x2EB850,
        0x2EB8E0,
        0xAD3AB4,
        0x318E5C,
        0x318E70,
        0x1C5CCDC,
        0x31AD90,
    ):
        permit(vm, a)
    for j, r in enumerate(raw):
        vm.run(0x2EB800, rcx=0x4A000000, rdx=r[16])
        check(vm.reg_get("rax") == 0x4A001008 + 20 * j, "category lookup")
    vm.run(0x2EB800, rcx=0x4A000000, rdx=255)
    check(vm.reg_get("rax") == 0, "unassigned category")
    vm.allow(0x6B838D, 0x6B83B4, "signed action debit parameter")
    vm.allow(0x6B860D, 0x6B930C, "ordinary cost latch")


def base(vm, p, stance=0, kind=0):
    vm.put(STEP, p32(u16(p, 12)))
    vm.put(STEP + 0x20, q(PARAM))
    vm.put(PARAM, p)
    vm.put(Agent + 0xA68, struct.pack("<i", kind))
    vm.put(Agent + 0x85C, p32(stance))
    vm.run(0x6B838D, 0x6B83B4, rsi=Agent)
    amount = vm.fp(Agent + 0x100C)
    same(amount, float(i16(p, 22)), "action base")
    return amount


def cost(vm, p, stance=0, kind=0, *, owner=ACTOR):
    base(vm, p, stance, kind)
    bp = 0x180
    vm.run(
        0x6B860D,
        0x6B930C,
        frame={
            bp + 0x88: q(owner),
            bp - 0x20: q(owner + 0x98),
            bp - 0x68: q(PARAM),
            0x50: q(owner + 0x2DC0),
        },
        rsi=Agent,
        r12=owner,
        r15=PARAM,
        rbx=0,
        rbp=STACK + bp,
        xmm11=0.01,
        xmm12=1.0,
        xmm13=0.0,
    )
    return vm.fp(Agent + 0x100C)


def controls(vm, score=20, maximum=1237):
    begin(vm, False, 0)
    seed(vm, maximum, maximum)
    vm.put(K + 8, q(POOL + 0x18000))
    vm.put(POOL + 0x18000, q(ACTOR))
    vm.put(ACTOR + 0x2C, p32(0))
    vm.put(ACTOR + 0x2E94, f(1) * 4)
    vm.put(STATE + 0x79C, p32(score))
    vm.put(BANK + 0x2F8, p32(0xFFFFFFFF))
    check(
        pointer(vm, ACTOR + 0x2D90) == STATE and pointer(vm, STATE + 0x7C0) == BANK, "stat sources"
    )
    from targets import rows as descriptors

    player = descriptors(vm.ar)[0]
    check(u32(player, 100) == 100 and u32(player, 104) == 0x8002003F, "player reference descriptor")
    vm.put(pointer(vm, ACTOR + 0xE8), player)


def modifiers(vm, sources=()):
    from machine import SCRATCH
    from status_insert import tick, walk
    from status_source import apply_source
    from unified import populate

    for a in (
        0x231190C,
        0x1B3DADC,
        0x1B3DB0A,
        0xA583A8,
        0xA58444,
        0x24F8D8,
        0x24F90C,
        0xAF8900,
        0x2323904,
        0x2323DB8,
        0x230659C,
        0x230668C,
        0x2313354,
        0x24F4B0,
        0x18889C,
    ):
        permit(vm, a)
    vm.allow(0x1AFF5B8, 0x1AFF5EB, "ordered status lookup")
    populate(vm, [])
    vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty actor list")
    vm.put(ACTOR + 0x3B0, q(0))
    for k in sources:
        apply_source(vm, k)
    if sources:
        tick(vm, 0.0)
    vm.put(ACTOR + 0x3B0, q(CTRL))
    return walk(vm)


def options(ar):
    from lab import f32, i32
    from resources import option_rows

    keys = (
        0xFD4A,
        0xFEB9,
        0x3312,
        0x55E5,
        0x322F,
        0x5A3B,
        0x17D8,
        0x82B4,
        0x4A39,
        0xEEB1,
        0xAA4E,
        0x6DE1,
        0x254E,
        0xC35D,
    )
    opts = {u32(b, 20): fl(i32(b, 16) * f32(b, 24)) for b in option_rows(ar) if u32(b, 20) in keys}
    check(len(opts) == len(keys), "Ki constants")
    return opts


def agility(options, score, unlocked=False, dodge=False):
    if unlocked and score >= options[0x3312]:
        key = 0x55E5 if dodge else 0x322F
    elif score >= options[0x5A3B]:
        key = 0x17D8 if dodge else 0x82B4
    elif score >= options[0x4A39]:
        key = 0xEEB1 if dodge else 0xAA4E
    elif score > 0:
        key = 0x6DE1 if dodge else 0x254E
    else:
        key = 0xC35D
    return options[key]


def product32(*values):
    out = 1.0
    for v in values:
        out = fl(out * v)
    return out


def predict(vm, p, negative=False, *, owner=ACTOR):
    """Independent model of the ordinary paid high-stance Water Sword fixture only."""
    from curves import interp
    from lab import i32

    check(25329 <= u16(p, 12) <= 25338, "unsupported action family")

    def field(i):
        return vm.fp(BANK + i)

    def enabled(i):
        return vm.peek(BANK + i, 1)[0] != 0

    raw = i16(p, 22)
    score = vm.val(STATE + 0x79C)
    maximum = vm.fp(owner + 0x98 + 0x18)
    fraction = fl(vm.fp(owner + 0x98 + 0x14) / maximum) if maximum > 0 else 0.0
    general = field(0x1AC)
    factor = fl(1.0 - fl(general + field(0x1B0)))
    if field(0x844) > 0:
        factor = fl(factor * fl(1.0 - field(0x844)))
    factor = product32(factor, fl(1.0 - field(0x1BC)), fl(1.0 + field(0x864)))
    if enabled(0xD7):
        factor = fl(factor * fl(1.0 - interp(vm.ki_history, vm.val(owner + 0x3258), matrix=False)))
    factor = fl(factor * fl(1.0 - field(0x5BC)))
    factor = fl(factor * fl(1.0 - field(0x38)))
    if enabled(0x71C):
        factor = fl(factor * fl(1.0 - fl(vm.ki_opts[0xFEB9] * fl(0.01))))
    extra = field(0x2F4) if negative and field(0x2F4) > 0 else 0.0
    grade = i32(vm.peek(BANK + 0x2F8, 4))
    if grade >= 0:
        x = int(fl(fl(1.0 - fraction) * 100))
        extra = fl(extra + fl(interp(vm.ki_low, x, grade) / 100.0))
    factor = max(vm.ki_opts[0xFD4A], fl(factor * fl(1.0 - extra)))
    ag = (
        agility(vm.ki_opts, score, enabled(0x71D))
        if u32(vm.peek(pointer(vm, ACTOR + 0xE8) + 104, 4)) >> 31
        else 1.0
    )
    own = product32(*(vm.fp(owner + i) for i in (0x2E94, 0x2E98, 0x2EA0)))
    return fl(max(0.0, product32(factor, ag, own)) * raw)


def matrix(vm, rows, ids):
    from curves import by_key
    from status_atlas import count
    from targets import rows as descriptors

    vm.ki_low = by_key(vm.ar, True)[0xB3A8]
    vm.ki_history = by_key(vm.ar, False)[0xF36]
    vm.ki_opts = options(vm.ar)
    p = rows[ids[25329][0]][0]
    controls(vm)
    kind = u32(vm.items[0x4167], 0x58)
    snapshot = vm.peek(BANK, 0xC00)
    desc = pointer(vm, ACTOR + 0xE8)
    data = descriptors(vm.ar)
    compare = []
    for index in (0, 1):
        for toggle in (False, True):
            b = bytearray(data[index])
            if toggle:
                b[107] ^= 128
            vm.put(desc, bytes(b))
            c = cost(vm, p, kind=kind)
            same(c, predict(vm, p), "player trait")
            compare.append([index, u32(b, 100), toggle, hex(u32(b, 104)), c])
    check([r[-1] for r in compare] == [190.0, 200.0, 200.0, 190.0], "agility trait control")
    vm.put(desc, data[0])
    result = []
    specs = (
        (0x30A6, 125, 0x1AC),
        (0xBE59, 125, 0x1B0),
        (0xBF9, 125, 0x1BC),
        (0x4298, 125, 0x5BC),
        (0x5592, 125, 0x864),
        (0xFB2, 36, 0x844),
        (0x83AB, 36, 0x84C),
        (0xE947, 100, 0x38),
        (0x2EB6, 0, 0x2F8),
    )
    for k, v, o in specs:
        vm.put(BANK, snapshot)
        vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=v)
        c = cost(vm, p, kind=kind)
        same(c, predict(vm, p), hex(k))
        result.append([hex(k), v, hex(o), vm.fp(BANK + o) if o != 0x2F8 else vm.val(BANK + o), c])
    check(
        result[2][-1] == 166.25 and result[4][-1] == 213.75 and result[-1][-1] == 180.5,
        "homonyms and enabled zero",
    )
    print("sources", result, flush=True)
    vm.put(BANK, snapshot)
    vm.run(0x6FDB28, rcx=STATE, rdx=0x6DBA, r8=125)
    polarity = []
    for sources in ([], [0x31], [0x172], [0x31, 0x172], [0x172, 0x31]):
        keys = [hex(k) for k, pointer_value in modifiers(vm, sources)]
        negative = vm.run(0xA9B074, rcx=ACTOR + 0x2DC0) & 255
        check(
            (negative, count(vm)) == (int(0x172 in sources), int(0x31 in sources)),
            "positive and negative switches",
        )
        tests = []
        for grade, cur in ((-1, 1237.0), (0, 1237.0), (0, 311.0), (0, 0.0)):
            vm.put(BANK + 0x2F8, p32(grade & 0xFFFFFFFF))
            vm.put(K + 0x14, f(cur))
            c = cost(vm, p, kind=kind)
            same(c, predict(vm, p, negative), "combined depletion and ailments")
            tests.append([grade, cur, c])
        polarity.append([list(map(hex, sources)), keys, count(vm), negative, tests])
    modifiers(vm)
    check(
        [r[-1][0][2] for r in polarity] == [190.0, 190.0, 166.25, 166.25, 166.25],
        "negative-only source condition",
    )
    print("polarity", polarity[-1], flush=True)

    grid = []
    charges = 0
    vm.put(BANK, snapshot)
    # Probe each channel alone, then joint inputs whose operation order affects the last bits.
    sets = [
        (),
        ((0x30A6, 125),),
        ((0xBF9, 50),),
        ((0x30A6, 125), (0xBF9, 50), (0xFB2, 36)),
        ((0x30A6, 117), (0xBE59, 65), (0xBF9, 73), (0x5592, 21), (0xFB2, 36), (0x4298, 137)),
    ]
    for idx, items in enumerate(sets):
        vm.put(BANK, snapshot)
        for k, v in items:
            vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=v)
        for score, unlock, heart in (
            (0, 0, 0),
            (1, 0, 0),
            (20, 0, 1),
            (24, 1, 0),
            (25, 0, 0),
            (74, 1, 1),
            (75, 0, 0),
            (84, 1, 0),
            (85, 0, 0),
            (85, 1, 1),
            (97, 1, 0),
        ):
            vm.put(STATE + 0x79C, p32(score))
            vm.put(BANK + 0x71C, bytes([heart, unlock]))
            for low, cur, rank in (
                (-1, 1237.0, -1),
                (0, 1237.0, -1),
                (1, 525.0, -1),
                (0, 493.0, -1),
                (0, 370.0, -1),
                (0, 1.0, -1),
                (-1, 1237.0, 0),
                (0, 800.0, 3),
                (0, 122.0, 9),
            ):
                vm.put(BANK + 0xD7, bytes([int(rank >= 0)]))
                vm.put(ACTOR + 0x3258, p32(max(0, rank)))
                vm.put(BANK + 0x2F8, p32(low & 0xFFFFFFFF))
                vm.put(K + 0x14, f(cur))
                line = []
                for a in (25329, 25330, 25331, 25338):
                    p = rows[ids[a][0]][0]
                    native = cost(vm, p, kind=kind)
                    want = predict(vm, p)
                    same(native, want, ("cost", idx, score, unlock, heart, low, cur, rank, a))
                    line.append(native)
                    charges += 1
                grid.append([idx, score, unlock, heart, low, cur, rank, *line])
    check(charges == 1980, "reference coverage")
    return dict(
        tests=charges,
        scenarios=len(grid),
        descriptor=compare,
        group_columns="group raw offset field cost".split(),
        groups=result,
        polarity=polarity,
        options={hex(k): v for k, v in vm.ki_opts.items()},
        profile=sets,
        fields="profile score stamina heart lowKi current rank cost25329 cost25330 cost25331 cost25338".split(),
        grid=grid,
        scope="Reference for ordinary high-stance Water Sword. Explicit group and modifier probes, independent of acquisition. Rank -1 disables the rank reduction.",
    )


def main():
    vm = Lab()
    configure_cost(vm)
    arm(vm)
    rows, ids = split_action(split_binding()[2][DUAL][2])
    result = matrix(vm, rows, ids)
    print("matched", result["tests"])
    write("ki-cost.json", result)
    write("ki-cost-native.json", vm.receipt())


if __name__ == "__main__":
    main()
