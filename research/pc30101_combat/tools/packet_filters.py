"""Hit-source ownership and directional flags from the packet producer."""

from collections import Counter
from itertools import product
from math import atan2, cos, pi, radians, sin

from lab import check, p16, p32, write
from machine import ACTOR, BANK, NODE, PACKET, PLAYER, STACK, STORE, Lab, f, fl, q
from status_factory import permit

TARGET = 0x4D000000
ROW = NODE
DESC = NODE + 0x2000
INFO = NODE + 0x8000
AUX = NODE + 0x9000
PI = fl(pi)
DEG = fl(pi / 180)
VETO = {0x84E6, 0x84E7, 0x84E8, 0x8506, 0x8507, 0x850A, 0x850B, 0x850C, 0x8512}


def configure(vm):
    vm.buffer(TARGET, 0x10000)
    check(TARGET != PLAYER, "separate player progression and receiver entity")
    vm.permitted = set()
    for a in (
        0x9312A8,
        0x930490,
        0x9324B4,
        0x699100,
        0x699158,
        0x69A094,
        0x109B7A0,
        0x260DA8,
        0x25FBB4,
        0xA53778,
        0x1C4CB42,
        0xABB608,
        0x92F91C,
        0x4E184,
        0x92E764,
        0x93046C,
        0x9303EC,
        0x23C5D0,
        0x167B28,
        0xC8C848,
        0xCA919C,
        0xCB7CE0,
        0xCB7CF0,
        0x3D9CB4,
        0x9304F4,
        0x165F20,
    ):
        permit(vm, a)
    vm.constant(0x4A0F970, p32(0), "zero vector ready")
    vm.constant(0x4A0F8B0, p32(0), "forward vector ready")
    vm.constant(0x4A0F960, q(0), "initialized zero vector xy")
    vm.constant(0x4A0F968, q(0), "initialized zero vector zw")
    vm.constant(0x4A0F8A0, q(0), "initialized forward vector xy")
    vm.constant(0x4A0F8A8, f(1) + f(0), "initialized forward vector zw")
    vm.constant(0x4EC2958, q(0), "current positions")
    vm.put(PACKET + 0x190, q(ROW) + q(ACTOR))
    vm.put(PACKET + 0x1C8, q(TARGET))
    for who in (ACTOR, TARGET, STORE):
        vm.put(who + 0x3A0, q(who))
        vm.put(who + 0x25A8 + 0x7C0, q(BANK))
        vm.put(who + 0xAB94, p32(0xFFFFFFFF))
        vm.put(who + 0x120, b"".join(f(i % 5 == 0) for i in range(16)))
    vm.put(ACTOR + 0x260, q(STORE))
    vm.put(TARGET + 0xE8, q(DESC))
    vm.put(TARGET + 0x3B0, q(NODE + 0x4000))
    vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
    vm.put(NODE + 0x5008, q(NODE + 0x6000))
    vm.put(NODE + 0x60E8, q(NODE + 0x7000))
    vm.put(NODE + 0x7020, q(INFO))


def provenance(vm):
    outcomes = Counter()
    actions = sorted({k + d for k in VETO for d in (-1, 0, 1)} | {0, 65535})
    for kind, origin, receiver, code, explicit, flag59 in product(
        (0, 4), (0, 1), (0, 1), (0, 0x58E, 0x7149, 0x714A), (0, 1), (0, 1)
    ):
        vm.put(ACTOR, p32(kind))
        for actor, alive in ((ACTOR, origin), (STORE, origin), (TARGET, receiver)):
            vm.put(actor + 0xAB94, p32(0 if alive else 0xFFFFFFFF))
        vm.put(PACKET + 0x136, p16(code))
        vm.put(PACKET + 0x13C, p32(explicit << 9))
        vm.put(ROW, q(flag59 << 59))
        for item in actions if kind == 0 else (0, 1, 2, 3):
            vm.put(INFO + 12, p16(item if not kind else 0))
            vm.put(ACTOR + 0x5EC, p32(item if kind else 0))
            vm.run(0x931795, 0x931878, rdi=PACKET, r14=1, r12=0xFFFFFFFF)
            got = tuple(vm.peek(PACKET + k, 1)[0] for k in (0x287, 0x288, 0x289, 0x296))
            common = kind == 0 or code in (0x58E, 0x7149)
            veto = item == 2 if kind else origin and item in VETO
            exp = (
                origin and receiver,
                common and not flag59,
                (common or explicit) and not veto,
                flag59,
            )
            check(
                got == exp,
                (
                    "source",
                    kind,
                    origin,
                    receiver,
                    hex(code),
                    explicit,
                    flag59,
                    hex(item),
                    got,
                    exp,
                ),
            )
            outcomes["".join(map(str, got))] += 1
    vm.put(PACKET + 0x136, p16(0))
    vm.put(PACKET + 0x13C, p32(0))
    vm.put(ACTOR, p32(0))
    vm.put(INFO + 12, p16(0))
    vm.put(ACTOR + 0x5EC, p32(0))
    for who in (ACTOR, TARGET, STORE):
        vm.put(who + 0xAB94, p32(0xFFFFFFFF))
    vm.put(ROW, q(0))
    return dict(
        flag_order=["287", "288", "289", "296"],
        cases=sum(outcomes.values()),
        outcomes=outcomes,
        veto_ids=sorted(map(hex, VETO)),
        action_controls=sorted(map(hex, actions)),
    )


def wrap(a):
    if a > PI:
        return fl(a - 2 * PI)
    if a <= -PI:
        return fl(a + 2 * PI)
    return a


def inside(bearing, yaw, width, bias, extended):
    direction = wrap(fl(fl(bearing) + PI))
    width = fl(width * DEG)
    if extended:
        width = min(2 * PI, fl(width * 2))
    center = wrap(fl(fl(yaw) + fl(bias * DEG)))
    return abs(wrap(fl(center - direction))) <= width / 2


def setup(vm, width, bias, yaw):
    vm.put(DESC + 0x324, p16(width & 65535) + p16(bias & 65535))
    vm.put(TARGET + 0xB4C4, f(yaw))


def direction(vm):
    counts = Counter()
    for width, bias, yaw, extended in product(
        (-1, 0, 30, 60, 90, 120, 180, 270, 360), (-45, 0, 30), (-180, -38, 0, 90, 176), (0, 1)
    ):
        setup(vm, width, bias, radians(yaw))
        for deg in sorted(
            set(range(-180, 181, 15)) | {x / 10000 for x in (-1350001, -1349999, 1349999, 1350001)}
        ):
            theta = radians(deg)
            ok = vm.run(0xA53778, rcx=TARGET, xmm1=theta, xmm2=float(extended)) & 255
            exp = inside(theta, radians(yaw), width, bias, extended)
            check(ok == exp, ("geometry", width, bias, yaw, extended, deg, ok, exp))
            counts["extended" if extended else "ordinary"] += 1
    vm.put(TARGET + 0xE8, q(0))
    for i in range(-180, 181):
        vm.put(TARGET + 0xB4C4, f(0))
        ok = vm.run(0xA53778, rcx=TARGET, xmm1=radians(i), xmm2=0.0) & 255
        check(ok == inside(radians(i), 0, 90, 0, False), ("width fallback", i))
        counts["no_descriptor"] += 1
    vm.put(TARGET + 0xE8, q(DESC))
    return counts


def flags(vm):
    counts = Counter()
    examples = []
    setup(vm, 90, 0, 0)
    for mode, actor, target, extended, disabled, weapon, trigger, angle in product(
        ("baseline", "row16", "row19", "byte4c", "status9", "status35", "desc25", "aux"),
        (0, 1),
        (0, 1),
        (0, 1),
        (0, 1),
        (0, 1),
        (0, 1),
        (0, 100, 134, 136, 180),
    ):
        vm.put(ROW, q((mode == "row16") << 16 | (mode == "row19") << 19))
        vm.put(ROW + 0x4C, bytes([mode == "byte4c"]))
        vm.put(PACKET + 0x2C8, q(AUX if mode == "aux" else 0))
        vm.put(AUX + 0xD4, p32(16))
        vm.put(PACKET + 0x286, bytes([mode == "status9"]))
        vm.put(DESC + 0x68, p32((mode == "desc25") << 25))
        vm.put(ACTOR + 0xAB94, p32(0 if actor else 0xFFFFFFFF))
        vm.put(TARGET + 0xAB94, p32(0 if target else 0xFFFFFFFF))
        vm.put(TARGET + 0x2DC8, q(extended << 42))
        vm.put(BANK + 0x349, bytes([disabled]))
        vm.put(PACKET + 0x148, p32(0x33C9 if weapon else 0))
        vm.put(INFO + 0x18, q(trigger << 11))
        vm.run(
            0x931495,
            0x9316B0,
            rdi=PACKET,
            r14=1,
            r12=0xFFFFFFFF,
            rax=int(mode == "status35"),
            xmm6=radians(angle),
        )
        got = tuple(vm.peek(PACKET + k, 1)[0] for k in (0x282, 0x292, 0x2AD))
        eligible = (
            mode not in ("row16", "row19", "status9", "desc25")
            and (mode != "byte4c" or actor)
            and (mode != "status35" or not target)
        )
        active = eligible and mode != "aux" and inside(radians(angle), 0, 90, 0, extended)
        special = eligible and not active and not disabled and weapon and trigger
        expected = (not disabled and (active or special), extended and active, special)
        check(
            got == expected,
            (
                "flags",
                mode,
                actor,
                target,
                extended,
                disabled,
                weapon,
                trigger,
                angle,
                expected,
                got,
            ),
        )
        counts["".join(map(str, got))] += 1
        if (
            mode == "baseline"
            and actor == target == 0
            and weapon == trigger
            and angle in (0, 100, 180)
        ):
            examples.append([angle, extended, disabled, weapon, *got])
    for who in (ACTOR, TARGET):
        vm.put(who + 0xAB94, p32(0xFFFFFFFF))
    vm.put(ROW, bytes(0x100))
    vm.put(PACKET + 0x2C8, q(0))
    vm.put(PACKET + 0x286, b"\0")
    vm.put(DESC + 0x68, p32(0))
    vm.put(TARGET + 0x2DC8, q(0))
    vm.put(BANK + 0x349, b"\0")
    vm.put(PACKET + 0x148, p32(0))
    vm.put(INFO + 0x18, q(0))
    return dict(
        counts=counts,
        columns=[
            "bearing_deg",
            "extended",
            "owner_disable",
            "weapon_and_status",
            "282",
            "292",
            "2ad",
        ],
        examples=examples,
    )


def bearing(vm):
    rows = []
    for dx, dz in product((-10, -1, 0, 1, 10), repeat=2):
        vm.put(ACTOR + 0x110, f(dx) + f(0) + f(dz) + f(0))
        vm.run(0x92F91C, rcx=PACKET, rdx=1)
        got = vm.xmm(0)
        exp = atan2(dx, dz)
        check(abs(got - exp) < 1e-6, ("bearing", dx, dz, got, exp))
        rows.append([dx, dz, got])
    return rows


def empty_queries(vm):
    for a in (0x32F444, 0x32F458):
        permit(vm, a)
    vm.put(ACTOR + 8, q(NODE + 0xA000))
    vm.put(NODE + 0xA000, q(0xB3FA90))
    vm.put(NODE + 0x4008, q(NODE + 0xB000))
    vm.put(NODE + 0xB000, q(NODE + 0xC000))
    vm.put(NODE + 0xC0C0, q(0x32F444))


def scene(vm):
    empty_queries(vm)
    counts = Counter()
    picks = []
    for extra, yaw, width, bias, widen in product(
        (-30, 0, 40), (-60, 0, 90), (60, 90, 140), (0, 25), (0, 1)
    ):
        setup(vm, width, bias, radians(yaw))
        vm.put(TARGET + 0x2DC8, q(widen << 42))
        vm.put(NODE + 0xB310, f(radians(extra)))
        for angle in range(-179, 181, 10):
            dx, dz = fl(10 * sin(radians(angle))), fl(10 * cos(radians(angle)))
            vm.put(ACTOR + 0x110, f(dx) + f(1) + f(dz) + f(0))
            vm.run(0x9312A8, 0x9316B0, rcx=PACKET, stack=STACK - 8, stop_sp_delta=-0x88)
            angle_seen = vm.xmm(6)
            exp = wrap(fl(fl(atan2(dx, dz)) - fl(radians(extra))))
            check(abs(angle_seen - exp) < 1e-6, ("angle", angle, extra, angle_seen, exp))
            ok = int(inside(exp, radians(yaw), width, bias, widen))
            actual = tuple(vm.peek(PACKET + i, 1)[0] for i in (0x282, 0x292, 0x2AD))
            check(
                actual == (ok, ok * widen, 0),
                ("packet", angle, yaw, width, bias, extra, actual, ok),
            )
            counts["hit" if ok else "miss"] += 1
            if angle in (-179, -139, -129, 1, 91, 141, 171) and (yaw, width, bias, extra) == (
                0,
                90,
                0,
                0,
            ):
                picks.append([angle, widen, *actual])
    return dict(
        results=counts, columns=["bearing_degrees", "widen", "282", "292", "2ad"], examples=picks
    )


def main():
    vm = Lab()
    configure(vm)
    source = provenance(vm)
    print("ownership", source["cases"], flush=True)
    geom = direction(vm)
    print("geometry", geom, flush=True)
    bits = flags(vm)
    print("packet flags", bits["counts"], flush=True)
    rays = bearing(vm)
    print("world", len(rays), flush=True)
    batch = scene(vm)
    print(batch["results"])
    write(
        "packet-filters.json",
        dict(provenance=source, direction=geom, flags=bits, bearing=rays, scene=batch),
    )
    write("packet-filters-native.json", vm.receipt())


if __name__ == "__main__":
    main()
