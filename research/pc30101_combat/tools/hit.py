"""Replay the weapon component through the first materialized multi-channel hit packet."""

import json
import struct
from itertools import product
from random import Random

from arts import EMITTER, FRAME, WEAPON, emitted
from curves import by_key, interp
from lab import RECORDS, check, f32, i32, p16, p32, u32, write
from machine import (
    ACTOR,
    NODE,
    PACKET,
    SCRATCH,
    Lab,
    f,
    fl,
    q,
    same,
)
from options import targets
from resources import OPTION_SHARDS, extras, option_rows

WORLD = NODE
TARGET = NODE + 0x5000
DETAIL = NODE + 0x9000
TARGET_AGENT = NODE + 0xA000
TARGET_ACTOR = NODE + 0xC000
TRAIT = SCRATCH + 0x8000
EVENT = SCRATCH + 0xA000
E = 0x6A4901


def setup(vm):
    extras(vm)
    vm.allow(0x3F3190)
    vm.allow(*EMITTER)
    for a in (0x698CCC, 0x698DBC):
        vm.allow(a)
    for a, b in (
        (0x6A4101, E),
        (0x69A094, 0x69A0A9),
        (0x699BD0, 0x699BFA),
        (0x699BC4, 0x699BCF),
        (0x4E9B84, 0x4E9B8B),
        (0x1A2234, 0x1A2257),
        (0x5391EC, 0x539200),
        (0x698DB4, 0x698DBC),
        (0x6E0020, 0x6E0032),
        (0x4E97D0, 0x4E97DA),
        (0xAB7D44, 0xAB7D64),
        (0xAB7D64, 0xAB7D70),
        (0x699534, 0x69953F),
    ):
        vm.allow(a, b)
    vm.constant(0x48F1640, q(WORLD), "fixed synthetic world")
    vm.constant(0x4EADBC8, q(0), "no world actor registry or world suppression")
    vm.put(WORLD, q(WORLD + 0x100))
    vm.put(WORLD + 0x100 + 0x2690, b"\x01")
    vm.put(WORLD + 0x110, q(WORLD + 0x3000))
    vm.put(WORLD + 0x3000, q(WORLD + 0x3000))
    vm.put(TARGET + 0x3A0, q(TARGET_ACTOR))
    vm.put(TARGET + 0x3B0, q(DETAIL))
    vm.put(TARGET + 0xE8, q(TRAIT))
    vm.put(DETAIL + 8, q(TARGET_AGENT))
    vm.put(TARGET_AGENT + 0xE0, q(TARGET))
    vm.put(PACKET + 0x1C8, q(TARGET))
    vm.put(PACKET + 0x190, q(EVENT))
    vm.put(WEAPON, p32(1))
    vm.put(WEAPON + 0xF68, b"\x01")
    vm.put(ACTOR + 0x2E6C, f(1))
    vm.put(PACKET + 0x198, q(0))
    values = {u32(b, 20): fl(i32(b, 16) * f32(b, 24)) for b in option_rows(vm.ar)}
    vm.matrix = by_key(vm.ar, True)
    vm.values = values
    check(len(values) == 3120, "option count")
    return vm


def mul(a, b):
    return fl(fl(a) * fl(b))


def total(a, b):
    return fl(fl(a) + fl(b))


def scaled(x, existing, packet=1, skill=1):
    up, down = map(fl, existing)
    for factor in (skill, packet):
        if factor >= 1:
            up = total(up, fl(fl(factor) - 1))
        else:
            down = mul(down, factor)
    return mul(x, mul(up, down))


def trial(
    vm,
    ph=100.9,
    el=14.6,
    ki=30.25,
    guard=5.75,
    ail=12.4,
    pairs=((1, 1),) * 4,
    pkt=(1, 1, 1, 1),
    minimum=(True, True),
    eligible=True,
    block_minimum=False,
    clear_all=False,
    hp_override=0,
    ki_left=10000,
    flags=0,
    kind=1,
    elem_tag=0,
    override=0,
    exposed=0,
    ki_mult=1.0,
    extra=1.0,
    extra_off=False,
    muted=False,
    skill=0,
    equipped=0,
    familiarity=99900,
    rarity=5,
    forced=None,
):
    v = vm.values
    vm.put(WEAPON + 0x14, p32(familiarity))
    vm.put(WEAPON + 0x30, bytes([rarity]))
    if forced is None:
        flags3 = emitted(vm, skill, equipped)
    else:
        flags3 = (0, *forced)
        vm.put(PACKET + 0x136, p16(skill))
        vm.put(PACKET + 0x29A, bytes(flags3))
    _, hell, enh = flags3
    vm.put(PACKET + 0x298, b"\0")
    vm.put(PACKET + 0x158, struct.pack("<4f", *pkt))
    vm.put(PACKET + 0x28A, bytes((int(bool(hp_override)), int(muted))))
    vm.put(PACKET + 0x1E4, p32(0))
    vm.put(PACKET + 0x2A2, bytes([int(block_minimum)]))
    vm.put(PACKET + 0x2AE, bytes([int(clear_all)]))
    vm.put(PACKET + 0x13C, p32(elem_tag))
    vm.put(PACKET + 0x250, f(-99))
    vm.put(EVENT, q(flags))
    vm.put(EVENT + 0x88, struct.pack("<h", override))
    vm.put(TRAIT + 0x80, p32(kind))
    vm.put(TARGET + 0x8AC, bytes([exposed]))
    vm.put(TARGET_ACTOR + 0xAC, f(ki_left))
    vm.put(TARGET_ACTOR + 0x50, q(hp_override))
    vm.put(TARGET_AGENT + 0xE98, f(ki_mult))
    vm.put(TARGET_AGENT + 0xEB6, bytes([int(not eligible)]))
    vm.put(ACTOR + 0x2E6C, f(extra))
    vm.put(FRAME + 0x520, bytes([int(extra_off)]))
    vm.put(FRAME + 0x88, f(1 if minimum[0] else 0))
    vm.put(FRAME + 0x10, f(1 if minimum[1] else 0))
    vm.put(FRAME + 0x528, bytes([int(minimum[1])]))
    vm.put(FRAME + 0x538, b"\x00")
    vm.put(FRAME - 0x70, q(TARGET + 0x3A0))
    vm.put(FRAME + 0xC, f(ail))
    for off, pair in zip((0x20, 0x48, 0x98, 0x1B8), pairs):
        vm.put(FRAME + off, struct.pack("<ff", *pair))
    vm.run(
        0x6A4101,
        E,
        r14=PACKET,
        rdi=0,
        r12=TARGET_AGENT,
        r13=TARGET,
        rbp=FRAME,
        r15=0,
        xmm8=1.0,
        xmm15=0.0,
        xmm12=float(ph),
        xmm13=float(el),
        xmm14=float(ki),
        frame={0x68: q(ACTOR), 0x78: f(guard)},
    )
    enhancement = [1] * 4
    if hell and rarity < 6:
        tier = sum(familiarity >= int(interp(vm.matrix[0x3464], i, rarity)) * 100 for i in range(5))
        enhancement[0] = interp(vm.matrix[0x4058], tier - 1, rarity)
    elif enh and not hell:
        mode = vm.skill_modes.get(skill, 0)
        if mode & 1:
            enhancement[0] = enhancement[1] = v[0xB6EC]
        if mode & 2:
            enhancement[2] = v[0x2D09]
    p, e, k, a = [
        scaled(x, pair, packet, s)
        for x, pair, packet, s in zip((ph, el, ki, ail), pairs, pkt, enhancement)
    ]
    g = fl(guard)
    if muted:
        p = e = k = 0
    if p < 1:
        p = int(not muted and minimum[0] and eligible and not block_minimum)
    if e < 1:
        e = int(not muted and minimum[1] and eligible and not block_minimum)
    p = min(p, v[0xFE0A])
    e = min(e, v[0x254F])
    if total(k, g) > 9999:
        k = mul(fl(k / total(k, g)), 9999)
        g = total(9999, -k)
    if hp_override:
        p = fl(hp_override)
    p = fl(int(max(p, 0)))
    e = fl(int(max(e, 0)))
    k = max(0, k) if g >= 0 else 0
    if flags & 0x4000 and total(k, g) > 0 and total(k, g) >= ki_left:
        if k <= 0:
            g = total(ki_left, -1)
        elif g <= 0:
            k = total(ki_left, -1)
        else:
            k = mul(fl(k / total(k, g)), total(ki_left, -1))
            g = total(total(ki_left, -1), -k)
    if clear_all:
        p = e = k = g = a = 0
    combined = total(g, k)
    if combined >= ki_left:
        if flags & (1 << 35):
            e = mul(e, v[0x6331])
        if flags & (1 << 36):
            e = mul(e, v[0xB4FE])
    max_ki = -99
    if kind == 1:
        if override > 0:
            rate = mul(override, 0.01)
        else:
            rate = v[
                0x70FA
                if elem_tag & 0x40
                else 0xD0DE
                if elem_tag & 2
                else 0xAB6B
                if elem_tag & 1
                else 0x4108
            ]
        if exposed or ki_left <= 0:
            rate = mul(
                rate, v[0xFFE9 if exposed and ki_left <= 0 else 0xBD9F if exposed else 0x74F]
            )
        rate = mul(rate, ki_mult)
        if extra != 1 and not extra_off:
            rate = mul(rate, extra)
        max_ki = total(mul(combined, rate), 0)
    record = []
    for off, expected in zip(
        (0x224, 0x228, 0x218, 0x220, 0x22C, 0x238, 0x250),
        (p, e, total(e, p), max(k, 0), max(g, 0), a, max_ki),
    ):
        got = vm.fp(PACKET + off)
        same(
            got,
            expected,
            ("first packet", hex(off), ph, el, ki, guard, skill, elem_tag, flags, kind, pairs, pkt),
        )
        record.append(got)
    return record


def main():
    vm = setup(Lab())
    src = json.loads((RECORDS / "martial.json").read_bytes())
    vm.skill_modes = {int(r[0], 16): r[12] for r in src["rows"]}
    print("example", trial(vm), flush=True)
    operands = targets(vm.image, 0x69A814)
    source = {u32(b, 20): [i, j] for i in OPTION_SHARDS for j, b in enumerate(vm.ar.rows(i, 32))}
    check(set(operands) <= source.keys(), "unknown direct option operand")
    options = {
        hex(k): dict(
            member=source[k][0],
            row=source[k][1],
            value=vm.values[k],
            calls=[hex(a) for a in operands.get(k, [])],
        )
        for k in sorted(
            set(operands)
            | {
                0x4108,
                0x70FA,
                0xD0DE,
                0xAB6B,
                0xFFE9,
                0xBD9F,
                0x74F,
                0x6331,
                0xB4FE,
                0xFE0A,
                0x254F,
                0xBCCC,
            }
        )
    }
    print("metadata", len(operands), len(options), flush=True)
    examples = {}
    for tag, p in [
        ("independent_floors", dict(ph=1.9, el=1.9)),
        ("minimum_both", dict(ph=0.1, el=0.1)),
        ("minimum_suppressed", dict(ph=0.1, el=0.1, eligible=False)),
        ("separate_caps", dict(ph=1000005, el=1000002)),
        ("hp_override", dict(hp_override=1050000)),
        ("ki_shared", dict(ki=8000, guard=4000)),
        ("leave_one", dict(ki=80, guard=40, flags=0x4000, ki_left=100)),
        ("ki_break_both", dict(ki=80, guard=40, flags=3 << 35, ki_left=100)),
        ("ki_below", dict(ki=80, guard=40, flags=3 << 35, ki_left=121)),
        ("meter_only", dict(muted=True)),
        ("suppressed", dict(clear_all=True)),
        ("default_max_ki", dict(elem_tag=1, ki=200, guard=0)),
        ("unavailable_max_ki", dict(kind=0, ki=200, guard=0)),
        ("physical_enhanced", dict(skill=0x454C, equipped=0x60C7)),
        ("ki_enhanced", dict(skill=0x60C7, equipped=0x60C7)),
        ("hell_and_enhanced", dict(skill=0x606, equipped=0x606)),
        (
            "mixed_hit",
            dict(
                skill=0x578B,
                equipped=0x578B,
                ph=1000.0,
                el=100.0,
                pkt=(1.2, 0.8, 1, 1),
                pairs=((1.3, 0.9), (1.3, 1), (1, 1), (1, 1)),
            ),
        ),
    ]:
        examples[tag] = {"inputs": p, "channels": trial(vm, **p)}
    checks = {}
    before = vm.totals["0x6a4101"]
    for ph, el, eligible, m, block in product(
        (-0.1, 0, 0.75, 0.99999, 1, 1.99, 999998.875, 999999, 1200000),
        (0, 0.1, 1.1, 999999, 1000000),
        (True, False),
        ((False, False), (True, False), (False, True), (True, True)),
        (False, True),
    ):
        trial(vm, ph=ph, el=el, eligible=eligible, minimum=m, block_minimum=block)
    checks["hp"] = vm.totals["0x6a4101"] - before
    before = vm.totals["0x6a4101"]
    for tags, o, left, exposed, on in product(
        (0, 1, 2, 3, 64, 67), (-1, 0, 1, 15, 100), (0, 10, 10000), (0, 1), (False, True)
    ):
        trial(
            vm,
            elem_tag=tags,
            override=o,
            ki_left=left,
            exposed=exposed,
            ki_mult=1.17,
            extra=1.23,
            extra_off=on,
        )
    checks["max_ki"] = vm.totals["0x6a4101"] - before
    before = vm.totals["0x6a4101"]
    for k, g, left, flags in product(
        (0, 0.1, 50, 100, 9998, 9999, 10000, 60000),
        (0, 1, 50, 1000, 12000),
        (1, 50, 100, 9999, 20000),
        (0, 0x4000, 1 << 35, 1 << 36, 3 << 35),
    ):
        trial(vm, ki=k, guard=g, ki_left=left, flags=flags)
    checks["ki"] = vm.totals["0x6a4101"] - before
    before = vm.totals["0x6a4101"]
    for r in src["rows"]:
        for weapon in r[13]:
            trial(vm, skill=int(r[0], 16), equipped=int(weapon, 16))
        if r[9]:
            for raw in (0, 29999, 30000, 54999, 55000, 74999, 75000, 89999, 90000, 99899, 99900):
                trial(vm, skill=int(r[0], 16), familiarity=raw)
    checks["skill_linked"] = vm.totals["0x6a4101"] - before
    rng = Random(30101)
    for i in range(1200):
        trial(
            vm,
            ph=rng.uniform(2, 20000),
            el=rng.uniform(2, 2000),
            ki=rng.uniform(2, 6000),
            guard=rng.uniform(0, 500),
            ail=rng.uniform(0, 100),
            pairs=[(rng.uniform(1, 2), rng.uniform(0.3, 1)) for _ in range(4)],
            pkt=[rng.uniform(0.5, 1.5) for _ in range(4)],
            skill=rng.choice([0x606, 0x578B, 0x60C7]),
            forced=(0, 1),
        )
    checks["seeded"] = 1200
    checks["examples_including_smoke"] = 1 + len(examples)
    check(sum(checks.values()) == vm.totals["0x6a4101"], "total")
    print("checked", checks, "linked", examples["mixed_hit"], examples["ki_break_both"], flush=True)
    write(
        "hit-packet.json",
        dict(
            scope="First materialization only. Neutral synthetic world and weapon in a reached path. Status 0x45 absent. Special tail rewrites and in-game display are outside this stop.",
            start="0x6a4101",
            exclusive_end=hex(E),
            options=options,
            direct_keys=len(operands),
            channel_columns=[
                "physical_224",
                "elemental_228",
                "total_218",
                "ki_220",
                "guard_22c",
                "status_238",
                "max_ki_250",
            ],
            skipped_max_ki_sentinel=-99,
            checks=checks,
            examples=examples,
        ),
    )
    write("hit-native.json", vm.receipt())


if __name__ == "__main__":
    main()
