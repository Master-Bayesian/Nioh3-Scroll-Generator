"""Rebuild a two-hand actor before paying for a held sequence and scoring accepted contacts."""

from arts_contacts import contacts
from coexistence import ATAGO, assemble, build_items, projection
from ki_cast import OBJ, Agent, charge, cost, i16
from ki_cost import predict
from ki_debit import seed, tick
from ki_routes import bump, finished, select
from lab import WORK, check, digest, p16, p32, u16, u32, write
from machine import ACTOR, BANK, HANDLE, STATE, Lab, f, fl, q
from panel import stage
from passive_skills import GLOBAL, VERS, setskill
from polish import SECRET, active, begin, fire
from stat_builder import BASE
from status_factory import pointer
from targets import rows as descriptors
from water_replay import FIRST, next_phase, prepare
from wear import identify

VITAL = 0x4B000000
KI = VITAL + 0x98


def reset_actor(vm):
    vm.put(ACTOR + 0x3A0, q(ACTOR))
    vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
    vm.put(ACTOR + 0x2DF4, f(0))
    vm.put(ACTOR + 0x37A8, p32(0))
    active(vm, False)
    vm.put(ACTOR + 0x3B0, q(0))
    setskill(vm, None)


def equipped(vm, armor, stats=BASE, held=0, passive=True):
    reset_actor(vm)
    data = projection(vm, armor, "equipment", direct=True)
    items = assemble(data)
    actual = identify(items)
    path = WORK / ("eleven-atago.bin" if armor else "eleven-eccentric.bin")
    check(actual == path.read_bytes(), "direct equipment")
    vm.projection = digest(actual)
    result = build_items(vm, items, held, passive, stats)
    return result


def context(vm, passive=True, meter=0.0, upgrade=True, *, first=False, bound_hand=None):
    from ki_cast import ARENA, SLOTS

    maximum = vm.val(STATE + 0x1C)
    begin(vm, passive, 0, meter)
    vm.buffer(VITAL, 0x10000)
    vm.put(VITAL, bytes(0x10000))
    vm.put(VITAL, q(ACTOR))
    vm.put(VITAL + 0x20, p32(1))
    vm.put(VITAL + 0x2C, p32(vm.val(ACTOR + 0x2C)))
    vm.put(VITAL + 0x40, q(VITAL))
    vm.put(VITAL + 0x50, q(vm.val(STATE + 0x18)) * 2)
    vm.put(VITAL + 0x70, f(1.0))
    vm.put(VITAL + 0xA0, q(VITAL))
    vm.put(VITAL + 0x590, vm.peek(ACTOR + 0x590, 0x1EE8))
    vm.put(VITAL + 0x25A8, vm.peek(STATE, 0x7E8))
    vm.put(VITAL + 0x2D90, q(STATE))
    vm.put(VITAL + 0x2DC0, vm.peek(ACTOR + 0x2DC0, 0x1000))
    vm.put(VITAL + 0x2E94, f(1) * 4)
    vm.put(ACTOR + 0x3A0, q(VITAL))
    seed(vm, maximum, maximum, pool=KI)
    check(
        pointer(vm, VITAL + 0x2D90) == STATE and pointer(vm, STATE + 0x7C0) == BANK, "stat sources"
    )
    vm.put(pointer(vm, ACTOR + 0xE8), descriptors(vm.ar)[0])
    vm.put(Agent + 0x258, q(0))
    vm.put(Agent + 0x758, q(0))
    vm.held = True
    if upgrade:
        node = GLOBAL + 0x400
        last = pointer(vm, GLOBAL + 0x1008)
        vm.put(node, q(GLOBAL + 0x100) + q(last) + p16(0x2E74) + bytes(6) + p16(1) * 3)
        vm.put(last, q(node))
        vm.put(GLOBAL + 0x1008, q(node))
    for k, on in ((SECRET, False), (VERS, passive), (0x2E74, upgrade)):
        check(vm.run(0x31A0B8, rcx=HANDLE, rdx=k) & 255 == on, ("skill input", hex(k)))
    if bound_hand is not None:
        style = vm.val(ACTOR + 0x2C)
        check(style in (0, 1) and bound_hand in (0, 1), "unknown held position")
        check(
            vm.peek(ACTOR + 0x14F8 + 0xF70 * style, 1) == bytes([1 - bound_hand]),
            "selected melee position",
        )
        slot = 15 + style + 2 * bound_hand
        check(pointer(vm, SLOTS + 8 * slot) == ARENA, "bound action library")
        return
    if first:
        style = vm.val(ACTOR + 0x2C)
        check(
            style in (0, 1) and vm.peek(ACTOR + 0x14F8 + 0xF70 * style, 1) == b"\x01",
            "first weapon",
        )
        check(pointer(vm, SLOTS + 8 * (15 + style)) == ARENA, "bound first library")
        return
    check(vm.peek(ACTOR + 0x14F8, 1) == b"\0" and vm.val(ACTOR + 0x2C) == 0, "dual is held")
    vm.put(SLOTS + 8 * 15, q(0))
    vm.put(SLOTS + 8 * 17, q(ARENA))


def profile(vm):
    return [vm.val(STATE + x) for x in (0x18, 0x1C, 0x20, 0x24, 0x64, 0x1C8, 0x79C)] + [
        vm.val(BANK + 0x2F8),
        vm.peek(BANK + 0x6E3, 1)[0],
        vm.fp(BANK + 0xB48),
    ]


def series(vm, limit=None, paid=True, upgraded=True, settle=None):
    from machine import same
    from polish import activate, natural

    phase = 0
    skill = u32(vm.items[0x4167], 0x58)
    actions = []
    total = [0.0] * 4
    packets = []
    for j in range(256):
        row, indices = vm.wet[FIRST + phase]
        p = row[0]
        before = vm.fp(KI + 0x14)
        count = vm.val(Agent + 0x258)
        latch = cost(vm, p, 0, skill, owner=VITAL)
        expected = predict(vm, p, owner=VITAL)
        if paid:
            same(latch, expected, ("held latch", j, phase))
        pre = vm.val(OBJ + 0xB8)
        move = natural(vm, p, vm.prior, skill, VITAL)
        vm.prior = p
        transition = vm.val(OBJ + 0xB8)
        on = i16(p, 18)
        span = i16(p, 20)
        points = [u16(row[1][n], 8) for n in indices]
        check(on < points[0] <= points[1], "trigger order")
        event = charge(vm, p, on, owner=VITAL)
        check(event[0], "debit due")
        if paid:
            check(not event[1] and event[2][2] == -latch, "paid debt")
        charged = vm.val(OBJ + 0xB8)
        windows = []
        g = 0
        for n, now in zip(indices, points):
            h = row[1][n]
            while g < now - on and (vm.fp(KI + 0x28) or not g):
                windows.append(tick(vm, 1.0, KI))
                g += 1
            a = activate(vm, h, move, VITAL)
            start = vm.fp(KI + 0x14)
            hit = fire(vm, h, owner=VITAL, settle=settle)
            check(start == vm.fp(KI + 0x14), "contact modified user Ki")
            total = [fl(t + v) for t, v in zip(total, hit["value"])]
            packets.append(
                [
                    phase,
                    n,
                    now,
                    start,
                    a["constructed"],
                    a["active"],
                    vm.val(OBJ + 0xB8),
                    hit["input"],
                    hit["keys"],
                    hit["art"],
                    hit["before"][:2],
                    hit["after"][:2],
                    hit["value"][:4],
                    hit["pools"],
                    hit["raw"],
                ]
            )
        after = vm.fp(KI + 0x14)
        check(not vm.fp(KI + 0x28), "unpaid finite debt")
        slot = None
        if phase != 9 and j + 1 != limit:
            at = 43.0 if phase == 0 else 15.0 if phase % 2 else 31.0
            check(finished(vm, at, at), "finished")
            slot = select(vm, row, at)
            check(slot, ("no outgoing action", phase))
            if paid:
                check(slot[1] == FIRST + next_phase(phase, upgraded, count, after <= 0), "phase")
            bump(vm)
        actions.append(
            [
                phase,
                count,
                before,
                latch,
                pre,
                transition,
                charged,
                event[1],
                span,
                windows,
                after,
                slot,
            ]
        )
        if slot is None:
            return dict(
                steps=actions,
                packets=packets,
                contacts=len(packets),
                sums=total,
                finished=phase == 9,
            )
        phase = slot[1] - FIRST
    raise ValueError("missing exhaustion bound")


def build_lab():
    vm = Lab()
    prepare(vm)
    stage(vm, 4)
    contacts(vm)
    return vm


def main():
    vm = build_lab()
    out = []
    expected = [(48, 26757), (42, 19224)]
    for num, armor in enumerate((ATAGO, None)):
        b = equipped(vm, armor)
        p = profile(vm)
        grant = [g for g in b[1] if g[0] == "0xe947"]
        check(vm.fp(BANK + 0x38) == (fl(0.1) if armor else 0.0), "common art branch")
        check(p[1] == 1149 and p[4] == 2739 and p[6] == 50, "direct panel")
        print("panel", num, p, grant, flush=True)
        projs = []
        for mode in (
            "paid",
            "opening",
            "full",
            "no-upgrade",
            "remove" if armor else "supply",
            "repeat",
        ):
            first = mode == "full"
            short = mode in ("full", "opening")
            upgrade = mode != "no-upgrade"
            b = equipped(vm, armor)
            check(profile(vm) == p, "repeat construction")
            if mode == "remove":
                vm.put(BANK + 0x38, f(0.0))
            if mode == "supply":
                vm.run(0x6FDB28, rcx=STATE, rdx=0xE947, r8=100)
            context(vm, meter=100.0 if first else 0.0, upgrade=upgrade)
            check(
                pointer(vm, ACTOR + 0x3A0) == VITAL
                and pointer(vm, VITAL) == ACTOR
                and VITAL != ACTOR,
                "owner split",
            )
            check(
                pointer(vm, VITAL + 0x25A8 + 0x7C0) == BANK and pointer(vm, ACTOR + 0xB0) == 0,
                "independent source and vital state",
            )
            frozen = vm.peek(ACTOR + 0x590, 0x1EE8)
            result = series(vm, limit=3 if short else None, paid=not first, upgraded=upgrade)
            check(
                frozen == vm.peek(ACTOR + 0x590, 0x1EE8) and vm.fp(KI + 0x18) == 1149.0,
                "intact owner",
            )
            steps, packets = result["steps"], result["packets"]
            check((len(packets) == 6) == short, "opening boundaries")
            check(all(t[7] == 2739 for t in packets), "same held weapon")
            check(
                packets[0][10][0] == 0 and packets[0][11][0] == 1 and packets[1][10][0] == 1,
                "post-contact effect",
            )
            if not short and upgrade:
                check(
                    packets[6][10][0] == 1
                    and packets[6][11][0] == 2
                    and packets[7][10][0] == 2
                    and max(t[11][0] for t in packets) == 2,
                    "second event key",
                )
            if first:
                check(all(t[7] and t[10] == 1149.0 for t in steps), "free opening")
                check(sum(t[4] for t in packets) == 1 and packets[0][4] == 1, "single activation")
            if mode == "paid":
                check((result["contacts"], result["sums"][2]) == expected[num], "baseline")
            if mode in ("remove", "supply"):
                check(result["contacts"] == expected[1 - num][0], "causal control")
            if mode == "repeat":
                check(result == projs[0]["result"], "deterministic repeated loadout")
                continue
            print(
                "score",
                num,
                mode,
                result["contacts"],
                result["sums"][:4],
                steps[-1][10],
                flush=True,
            )
            projs.append(dict(mode=mode, common=vm.fp(BANK + 0x38), result=result))
        out.append(
            dict(
                name="Atago" if armor else "Eccentric",
                sha256=vm.projection,
                stats=p,
                groups=grant,
                cases=projs,
            )
        )
    write(
        "water-loadout.json",
        dict(
            scope="Separate current 11-position projections with input 8781 selected, dual swords in hand, 98CF with optional 2E74 routing. Full HP and Ki from the panel. No external time, recovery, geometry, special target states or live save. Fixed original contact fixture. Opening truncated after three actions. Remove/supply are scalar controls only.",
            stats=BASE,
            panel="hp ki field20 main dual defense agility low_grade versatility core".split(),
            phases="phase counter entry latch stage_in stage_transition stage_trigger waived duration updates after edge".split(),
            packets="phase hit time Ki created active stage attack keys arts history_in history_out channels pool raw".split(),
            totals="physical elemental hp ki".split(),
            rows=out,
        ),
    )
    write("water-loadout-native.json", vm.receipt())


if __name__ == "__main__":
    main()
