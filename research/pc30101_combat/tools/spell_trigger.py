"""Drive the post-use item gates on generated spell set owners."""

from itertools import product

from event_trigger import H, bind_hit, tick, walk
from lab import check, i32, p32, u16, u32, write
from machine import ACTOR, BANK, STACK, STATE, f, fl, q, same
from peak_commands import ROW, factors, start
from scene_contact import VITAL, init, lookup, strike
from scene_weapons import load_record
from spell_sets import SLOTS, equip, load_items
from status_factory import mirror, permit, pointer


def enable(vm):
    start(vm)
    load_items(vm)
    from coating import allow

    allow(vm)
    vm.allow(0x1C5B212, 0x1C5B226, "conditional coating limit")
    # The original nested 56E088 frame alone reserves 0x1E98 bytes.
    vm.arena.stack_floor = STACK - 0x4000
    from machine import MANAGER

    check(not pointer(vm, MANAGER + 0x978), "prior usage table")
    vm.buffer(ROW + 0x1000, 0x2000)
    vm.put(MANAGER + 0x978, q(ROW + 0x1000))
    vm.put(ROW + 0x1000, q(ROW + 0x1100))
    vm.put(ROW + 0x1100, vm.ar[585])
    permit(vm, 0x1BDA94E)
    vm.buffer(0x48FEA2F, 1)
    vm.constant(0x48FFFC0, q(ROW + 0x2000), "no observers in notification service")
    vm.roll_state = pointer(vm, 0x47FA070)
    for start_at in (0xDD5F60, 0xDD6010):
        vm.allow(start_at, start_at + 0xA5, "spell activation scale")
    vm.stat_edges = {0xA80881: 0x253}
    from stat_builder import BACKPACK

    vm.put(BACKPACK + 0x23B6B8, b"\xff" * 32)
    for a in (
        0xA80490,
        0x930490,
        0x582118,
        0xACBD9C,
        0xACBDB8,
        0x1C5B226,
        0x2319328,
        0x231FE70,
        0x250A880,
        0x1DCF01C,
        0x1DCF048,
        0x1DD1640,
        0x4EE090,
        0xAE1848,
        0x186C44,
        0x262B1C,
        0x6FB6B4,
        0x6FC830,
        0x230CEC8,
        0xAE1760,
        0x56E088,
        0x4E92A4,
        0x240AA08,
        0x3488EC,
        0x348F5C,
        0x7167D0,
        0xA81F40,
        0x240AC6C,
        0x9D6990,
        0xA81E90,
        0x1F54F3C,
        0x1F54F18,
        0x1F54F60,
        0x230B4F8,
        0xA815B4,
        0xA81524,
        0x56DF70,
        0x6E1390,
        0x5F7ED8,
        0x5F7F04,
        0x2619DC,
        0x716654,
        0xABD29C,
        0x581140,
        0x250448C,
        0x581A84,
        0x714F3C,
        0x346D04,
        0x346D2C,
        0x3029AC,
        0x23FE76C,
        0x250DD4,
        0x716BE4,
        0x230A604,
    ):
        permit(vm, a)
    tables = {
        int(r[0], 16): int(r[1], 16)
        for r in load_record("status-construction")["rows"]
        if r[1].startswith("0x")
    }
    for k in (0x1AC, 0x4E, 0x32B):
        for off in (
            0,
            0x10,
            0x18,
            0x20,
            0x28,
            0x30,
            0x38,
            0x40,
            0x48,
            0x50,
            0x78,
            0x88,
            0xA0,
            0xC8,
            0xE0,
            0xE8,
            0xF0,
            0xF8,
            0x100,
            0x108,
        ):
            mirror(vm, tables[k], off)
    return vm


def activate(vm, k, amount=1, roll=61777):
    from ki_cast import Agent
    from lab import p16

    if not pointer(vm, H + 0x3D8):
        root = ROW + 0x300
        vm.put(root, q(root) * 3 + b"\0\1" + bytes(22))
        vm.put(H + 0x3D8, q(root) + q(0))
    vm.put(ACTOR + 0x106, b"\1")
    vm.put(vm.roll_state, p32(roll))
    vm.put(Agent + 0x9B0, p16(k) + bytes(6) + p32(amount) + bytes(8))
    vm.put(Agent + 0x9F8, f(0.0))
    check(vm.val(VITAL + 0x48) != 1, "item activation life condition")
    vm.run(0x186F7B, 0x187071, rbx=Agent, xmm6=0.0, r13=0, r15=1, rbp=STACK + 0x99, limit=1300000)
    check(
        0xA80490 in vm.history and 0xA80E84 in vm.history,
        "successful effects and post-use notification path",
    )
    return vm.reg_get("eax") & 255


CASTS = (
    (0x10DE, 2, 0xEB60),
    (0xD247, 2, 0x62C4),
    (0xD138, 2, 0x9153),
    (0xCBC3, 2, 0xBD34),
    (0xDA70, 0, 0x5FF7),
    (0xF004, 2, 0xDDF1),
)
CLASSES = (0x1AC, 0x4E)
TARGETS = (0x1C6, 0x2E7)


def gate(vm, k):
    return vm.run(0xA81280, rcx=ACTOR, rdx=k, limit=300000) & 255


def permit_items(vm):
    for k in (
        0xA81280,
        0x9C31F4,
        0x3242F4,
        0x717684,
        0x31FDDC,
        0x228D14C,
        0x18886C,
        0xA81580,
        0x56DF70,
        0x56D578,
        0x262B1C,
        0x581A84,
        0x3D4950,
        0xABB5C0,
    ):
        permit(vm, k)
    vm.constant(0x48F3888, bytes(8), "absent mode override")
    return vm


def init_cast():
    from curves import by_key
    from lab import f32
    from prepared_rebuild import enable as prep
    from resources import option_rows

    vm = permit_items(prep(enable(init())))
    vm.points = by_key(vm.ar, True)
    vm.cfg = {u32(b, 20): fl(i32(b, 16) * f32(b, 24)) for b in option_rows(vm.ar)}
    vm.allow(0x9327FC, 0x93299B, "successful source effect update")
    return vm


def owner(vm, j, slots=None, *, familiarity=None):
    from core_keys import clear
    from prepared_rebuild import PREP, SELECT

    vm.put(SELECT, b"\xff" * 32)
    vm.put(PREP, bytes(232 * 200))
    clear(vm)
    proof = equip(vm, j, list(SLOTS[:7] if slots is None else slots), familiarity=familiarity)
    hit = bind_hit(vm, 0)
    return proof, hit


def load(vm, selection, active=True, stage_id=5):
    from core_keys import clear, put
    from cores import fixture
    from prepared_rebuild import rebuild, seed

    slots = {s: fixture(c) if isinstance(c, int) else c for k, s, c in selection}
    check(len(slots) == len(selection), "physical donor identity")
    seed(vm, slots, 82, active=active, stage_id=stage_id)
    built = rebuild(vm)
    clear(vm)
    for k, s, c in selection:
        check(put(vm, s, slots[s]) == k, "spell binding")
    return {int(x[1], 16): (i, x[2]) for i, x in enumerate(built)}


def limit(vm, obj, key, capacity):
    k = vm.cfg
    b = vm.command_items[key]
    expected = fl(k[0x69B7] + fl(k[0x2A5A] / max(1, capacity)))
    if u32(b, 0x108) & 0x80000:
        expected = fl(expected * k[0xB261 if vm.val(obj + 0xA8) else 0x9370])
    same(vm.fp(obj + 0xB4), expected, ("refund goal", hex(key), capacity))
    return expected


def ready(vm):
    from peak_commands import clamp

    if any(k == 0x2BF for k, p in walk(vm, H)):
        clamp(vm)
    tick(vm)


def damage(vm, hit, settle=None):
    return [int(x) for x in strike(vm, *lookup(vm, hit), settle=settle)[4][:3]]


def notice(vm):
    return [(k, p) for k, p in walk(vm, H) if k in CLASSES]


def review(vm, j, key, expected, qty):
    from curves import interp

    rows = notice(vm)
    check(len(rows) == int(expected), ("spell notice", j, hex(key), rows, expected))
    if not rows:
        return []
    k, p = rows[0]
    check(
        k == CLASSES[j]
        and u16(vm.peek(p + 0x74, 2)) == TARGETS[j]
        and u16(vm.peek(p + 0x18, 2)) == key,
        "spell and source identity",
    )
    grade = i32(vm.peek(BANK + (0x728, 0xBE4)[j], 4))
    value = vm.fp(p + 0xAC)
    if j == 0:
        y = interp(vm.points[0xDCF1], vm.val(STATE + 0x1C4), grade)
        same(value, fl(1.0 + fl(y * fl(0.01))), "empower curve")
    check([vm.fp(H + o) for o in (0x78, 0x7C)] == [value] * 2, "merged spell power")
    return [hex(k), hex(TARGETS[j]), hex(key), vm.fp(p + 0x20), value, limit(vm, p, key, qty)]


def trial(vm, j, which, slots=None, active=True, *, isolated=False):
    from prepared_rebuild import PREP
    from spell_catalog import family

    k, s, core = CASTS[which]
    proof, hit = owner(vm, j, slots, familiarity=30000 if which == 2 else None)
    i, qty = load(vm, [(k, s, core)], active)[k]
    a = PREP + i * 232
    before = damage(vm, hit)
    check(qty > 0 and gate(vm, k) == 1, ("actor eligibility", hex(k), qty))
    vm.put(0x48FEA2F, b"\0")
    if isolated:
        vm.put(vm.roll_state, p32(61777))
        code = vm.run(0xA80490, rcx=ACTOR, rdx=k, r8=1, r9=0, limit=500000)
    else:
        code = activate(vm, k)
    required = (0x240AC6C, 0x240AA08, 0x347ECC)
    check(
        code == 1 and all(x in vm.history for x in required) and vm.peek(0x48FEA2F, 1) == b"\1",
        (
            "actual decrement",
            j,
            which,
            isolated,
            proof[:5],
            code,
            vm.val(vm.roll_state),
            [hex(i) for i in vm.history[-10:]],
        ),
    )
    remaining = vm.val(a + 4)
    check(remaining == qty - 1, "separate capacity and current quantity")
    ready(vm)
    expected = proof[4][j] >= 0 and family(k, vm.command_items[k]) == ("onmyo", "summon")[j]
    stat = review(vm, j, k, expected, qty)
    m = factors(vm)
    after = damage(vm, hit)
    if isolated and expected:
        check(stat[4] == m[3] == m[4] and m[5:7] == [1.0, 1.0], "status-only accumulator")
    if slots is None:
        check(
            before == ([626, 0, 626] if which == 2 else [622, 0, 622])
            and proof[2:4] == [2613 + 3 * (which == 2), (628, 558)[j]],
            ("isolated inputs", proof[:4], before),
        )
        if not isolated:
            gold = ([1033, 1408, 930, 1011, 622, 622], [940, 1280, 845, 884, 808, 808])[j][which]
            check(after[2] == gold, ("captured hit", proof, which, after, gold))
        elif expected:
            check(
                after[2] == (710 if which == 2 else 706, 808)[j],
                ("notification only", j, which, after),
            )
        else:
            check(after == before, "nonmatching notice")
    state = [
        [hex(v), hex(u16(vm.peek(obj + 0x74, 2))), vm.fp(obj + 0x20)] for v, obj in walk(vm, H)
    ]
    return [
        j,
        proof[1],
        proof[-1],
        proof[3],
        proof[4],
        hex(k),
        s,
        hex(core),
        active,
        isolated,
        qty,
        remaining,
        before,
        stat,
        state,
        m,
        after,
    ]


def main():
    from spell_sets import THRESHOLD

    vm = init_cast()
    rows = []
    for j, which in product((0, 1), range(6)):
        rows.append(trial(vm, j, which))
        print("cast", j, which, rows[-1][-1], flush=True)
    for j, which in reversed(list(product((0, 1), range(6)))):
        check(trial(vm, j, which) == rows[j * 6 + which], "independent reverse order")
    for j, which in product((0, 1), range(6)):
        rows.append(trial(vm, j, which, isolated=True))
    for j in (0, 1):
        n = THRESHOLD[j]
        for slots in (SLOTS[: n - 1], SLOTS[:n], (*SLOTS[: n - 2], 9), (*SLOTS[: n - 2], 10)):
            rows.append(trial(vm, j, 4 if j else 0, slots))
    for which in (0, 1, 2, 3):
        rows.append(trial(vm, 0, which, active=False))
    write(
        "spell-trigger.json",
        dict(
            scope="Generated samurai set owner, synthetic eligible core selection serving only as the cast source. All examples independently pass A81280, with raw familiarity 30000 for D138 and zero otherwise. The nested 186F7B block begins after action admission and ends after A80490. Isolated rows run A80490 alone. The life clamp uses the same boundary as peak commands. No animation, MP gate or summoned entity contact.",
            columns="set_index slots inventory jutsu grades item slot donor active isolated capacity remaining before empowered status_classes factors after".split(),
            empowered="class source item lifetime multiplier refund_threshold".split(),
            rows=rows,
            reverse_repeats=12,
        ),
    )
    write("spell-trigger-native.json", vm.receipt())
    print("PASS", len(rows), "plus 12 reverse")


if __name__ == "__main__":
    main()
