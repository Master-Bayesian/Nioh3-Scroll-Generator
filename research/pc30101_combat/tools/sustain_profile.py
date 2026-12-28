"""Resolve current action families and reconstruct the previous ordinary Ki inputs."""

from ki_cast import bind, charge, configure_cast, split_binding
from ki_cost import STEP, controls, cost, i16
from ki_debit import seed
from lab import check, digest, p16, p32, write
from machine import ACTOR, BANK, Lab, f, q
from status_factory import permit

VECTOR = 0x4BB00000
# Comparison sample name, resource suffix, first action, last action, style.
PLANS = {
    "reaper": (0x1EA, 25192, 25194, 1),
    "ninja_water_sword_base": (0x099, 25238, 25247, 1),
    "ninja_water_sword_water": (0x099, 25248, 25257, 1),
    "samurai_switchglaive_moushin": (0x0C5, 25599, 25600, 0),
    "axe_gouatsu": (0x131, 25292, 25294, 0),
    "axe_madspinner_base": (0x131, 25261, 25276, 0),
    "axe_madspinner_wind": (0x131, 25543, 25558, 0),
    "talons_ranretsu_base": (0x139, 25191, 25194, 1),
    "talons_ranretsu_ren": (0x139, 25308, 25311, 1),
    "uzushio": (0x100, 25263, 25265, 1),
    "soryu": (0x100, 25198, 25200, 1),
}


def prepare(vm):
    configure_cast(vm)
    permit(vm, 0x32DF78)
    vm.buffer(VECTOR, 0x20000)
    vm.resources = split_binding()[2]
    controls(vm)
    vm.blank = vm.peek(BANK, 0xC00)


def setup(vm, name, maximum=1220, *, boost=True, grade=None):
    resource, first, last, ninja = PLANS[name]
    code = hex((6 << 32) | resource)
    meta, previous, entry = vm.resources[code]
    vm.kind = int(meta["token"], 16)
    controls(vm, 80 if ninja else 20, maximum)
    rows, ids = bind(vm, entry, ninja)
    from polish import SEQ

    vm.put(SEQ + 0x10, f(0.0))
    vm.put(BANK, vm.blank)
    vm.put(BANK + 0x1AC, f(0.0 if ninja else 0.125))
    vm.put(BANK + 0x1BC, f(0.0 if ninja else 0.05))
    vm.put(BANK + (0x84C if ninja else 0x844), p32(0x3D1374BD))
    vm.put(BANK + 0x2F8, p32((grade if grade is not None else 0 if ninja else -1) & 0xFFFFFFFF))
    vm.put(BANK + 0x468, bytes([name == "reaper" and boost]))
    check(vm.val(ACTOR + 0x2C) == ninja, "school")
    check(
        all(len(ids[x]) == 1 for x in range(first, last + 1)),
        ("occurrences", name, [(x, len(ids[x])) for x in range(first, last + 1)]),
    )
    return {x: rows[ids[x][0]] for x in range(first, last + 1)}


def action(vm, row, *, owner=ACTOR):
    p, h, *_ = row
    check(len(h) < 256 and all(len(t) <= 512 for t in h), "contact budget")
    vm.put(STEP + 0x40, q(VECTOR) + p16(0) + p16(len(h)))
    for j, t in enumerate(h):
        dst = VECTOR + 0x1000 + 512 * j
        vm.put(VECTOR + 8 * j, q(dst))
        vm.put(dst, t)
    c = cost(vm, p, kind=vm.kind, owner=owner)
    bonus = 0x6B8EDF in vm.history
    return c, bonus


def main():
    vm = Lab()
    prepare(vm)
    out = {}
    for name, (_, first, last, school) in PLANS.items():
        rows = setup(vm, name)
        print(
            name,
            hex(vm.kind),
            [(x, i16(r[0], 18), i16(r[0], 20), i16(r[0], 22), len(r[1])) for x, r in rows.items()],
            flush=True,
        )
        ledger = []
        for x, r in rows.items():
            seed(vm, 1220, 1220)
            c, bonus = action(vm, r)
            trigger = i16(r[0], 18)
            duration = i16(r[0], 20)
            result = charge(vm, r[0], max(0, trigger))
            if x == first:
                print("charge", c, bonus, result, flush=True)
            check(
                result[0] and not result[1] and (result[2][3] != 0 or c == 0),
                ("active debit", name, x, c, result),
            )
            check(bonus == (name == "reaper"), "armed collision tag")
            ledger.append([x, digest(r[0]), trigger, duration, i16(r[0], 22), c, bonus, *result])
        out[name] = [vm.kind, ledger]
    write("sustain-profile.json", dict(plans=PLANS, rows=out))
    write("sustain-profile-native.json", vm.receipt())


if __name__ == "__main__":
    main()
