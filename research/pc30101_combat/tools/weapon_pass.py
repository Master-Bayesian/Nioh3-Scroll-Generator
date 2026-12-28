"""Run all six attack columns from the original weapon collector."""

import struct
from itertools import product

from attributes import AV, attenuate, convert, mask, projected, vector
from attributes import bind as setup
from lab import check, p32, u16, write
from machine import ACTOR, SCRATCH, STATE, STORE, Lab, f, fl, q
from neutral import reset, reset_ranges
from panel import fixture, requirements, scalar
from status_factory import permit

INVENTORY = ACTOR + 0x590
RATIO = SCRATCH + 0x3000
ORDER = (0, 1, 2, 3, 13)
FIXED = (0x9F24, 0xF49C, 0xF68C, 0x54EF, 0x32A1)
STATS = [100, 25, 50, 200, 130, 1, 82]


def bind(vm):
    setup(vm)
    reset_ranges(vm)
    for a in (
        0x314F80,
        0x315BD8,
        0x262EC0,
        0x262EFC,
        0x315D34,
        0x315D4C,
        0x1CBEA24,
        0x1CB9DC0,
        0x1CB54EC,
        0x316BEC,
        0x313588,
        0x313684,
        0x313780,
        0x313798,
        0x3137B0,
    ):
        permit(vm, a)
    vm.allow(0x3485E0, 0x348708, "item lane copy")
    check(struct.unpack("<5I", vm.image.at(0x3EFFAF8, 20)) == ORDER, "physical slot order")
    reset(vm)
    vm.put(ACTOR + 0x2D90, q(STATE))
    vm.put(ACTOR + 0x2D80, q(STORE))
    vm.put(ACTOR + 0x24, p32(1))
    vm.put(STATE + 8, q(ACTOR))
    vm.put(STATE + 0x7D8, q(STORE))
    vm.put(STORE + 8, q(ACTOR))


def pack(vm, items, stats=STATS, style=0, held=0, ratios=None, mode=1, skip=1):
    vm.put(ACTOR + 0x2C, p32(style))
    vm.put(INVENTORY, bytes(0x1EE8))
    vm.put(INVENTORY + 0x1EE0, p32(style))
    vm.put(INVENTORY + style * 0xF70 + 0xF68, bytes([held]))
    for (bank, idx), buf in items.items():
        vm.put(INVENTORY + bank * 0xF70 + idx * 0xE8, buf)
    vm.put(AV, vector(stats))
    vm.put(STORE + 0x14, vector(stats))
    vm.put(RATIO, b"".join(f(x) for x in (ratios or [1] * 17)))
    vm.put(STATE + 0x24, bytes(0x180))
    vm.run(
        0x314F80,
        rcx=STATE,
        rdx=INVENTORY,
        r8=RATIO,
        r9=mode,
        frame={0x28: q(AV), 0x30: p32(skip)},
        limit=360000,
    )
    return [list(struct.unpack("<6I", vm.peek(STATE + 0x24 + j * 64, 24))) for j in range(6)]


def predict(vm, b, stats, mode=1, ratio=1.0, forced=None):
    k = u16(b)
    permitted = ratio >= 1 and all(a >= r for a, r in zip(stats, requirements(vm, b)))
    points = convert(vm, stats)
    bits = forced if forced is not None else mask(vm, b)
    extra = projected(vm, k, bits, points)
    base = [scalar(vm, b, side, mode, permitted)[0] for side in (0, 1)]
    capped = [attenuate(s, extra) for s in base]
    attack = [int(fl(fl(s + x) * fl(ratio))) for s, x in zip(base, capped)]
    return [*base, bits, extra, *capped, *attack]


def confirm(vm, arr, stats=STATS, style=0, held=0, ratios=None, mode=1, skip=1, force=None):
    got = pack(vm, arr, stats, style, held, ratios, mode, skip)
    out = []
    for index, slot in enumerate(ORDER):
        b = arr.get((style, slot))
        if b is None:
            expect = [0, 0] if slot == 13 else [25, 25]
            rec = None
        else:
            coeff = ratios[slot] if ratios else 1.0
            rec = predict(vm, b, stats, mode, coeff, (force or {}).get(slot))
            expect = rec[-2:]
            check(got[index][3] == vm.items[u16(b)][0x19B], ("item +19b", slot, got[index]))
        check(
            got[index][:2] == expect,
            ("weapon pass", mode, slot, hex(u16(b)) if b else "empty", stats, rec, got[index]),
        )
        out.append(rec)
    check(got[5][:2] == [25, 25] and not vm.vector.live, "empty fallback")
    return out


def catalog(vm):
    melee = [k for k in vm.by_item if vm.items[k][0x182] == 1]
    ranged = [k for k in vm.by_item if vm.items[k][0x182] == 2]
    out = []
    for i in range(0, len(melee), 4):
        pack_keys = melee[i : i + 4]
        if i // 4 < len(ranged):
            pack_keys.append(ranged[i // 4])
        pairs = list(zip(ORDER, pack_keys))
        style = (i // 4) % 2
        arr = {(style, slot): fixture(k) for slot, k in pairs}
        result = confirm(vm, arr, style=style)
        for (slot, k), row in zip(pairs, result):
            out.append([hex(k), style, slot, *row])
    check(len(out) == len(melee) + len(ranged) == 643, "weapon catalog")
    return out


def limits(vm):
    out = []
    pos = [
        0,
        1,
        2,
        3,
        4,
        5,
        10,
        20,
        25,
        30,
        40,
        50,
        60,
        70,
        80,
        90,
        99,
        100,
        110,
        120,
        130,
        140,
        150,
        155,
        160,
        170,
        180,
        190,
        199,
        200,
        201,
        999,
        1000,
    ]
    for lv, rarity, plus in ((1, 0, 0), (50, 2, 0), (100, 3, 0), (200, 5, 30)):
        b = fixture(0x9F24, lv, rarity, plus)
        for x in pos:
            data = confirm(vm, {(0, 0): b}, [x] * 7)[0]
            out.append([lv, rarity, plus, x, *data])
    return out


def trials(vm):
    line = next(k for k, g in vm.effects.items() if g == 0x8459)
    rows = []
    for style, held, mode, ratio, stats, active in product(
        (0, 1), (0, 1), range(3), (0.5, 0.99, 1.0, 1.1), ([1] * 7, STATS), [0, 1]
    ):
        arr = {}
        for slot, k in zip(ORDER, FIXED):
            b = fixture(k, lines=[(line, 19)] if active else ())
            arr[style, slot] = b
            arr[style ^ 1, slot] = fixture(k, level=50, rarity=2, plus=0)
        sample = confirm(vm, arr, stats, style, held, [ratio] * 17, mode)
        rows.append([style, held, mode, ratio, stats == STATS, active, sample])
    return rows


def main():
    vm = Lab()
    bind(vm)
    confirm(vm, {})
    data = catalog(vm)
    print("normal", len(data), data[:2], flush=True)
    chart = limits(vm)
    print("from", chart[:1], "to", chart[-1:], flush=True)
    multi = trials(vm)
    print("multiplier", len(multi), flush=True)
    write(
        "weapon-collector.json",
        dict(
            scope="Complete 314f80, both attack columns measured. Neutral profile, direct STAT owner and category mode stated. Input+24 fixed to one. Affix group collector suppressed.",
            order=ORDER,
            stats=STATS,
            points=convert(vm, STATS),
            keys=list(map(hex, FIXED)),
            vector="primary secondary mask bonus grant_1 grant_2 result_1 result_2".split(),
            catalog_prefix=["item", "style", "slot"],
            catalog=data,
            chart_prefix=["level", "rarity", "plus", "equal_attribute"],
            chart=chart,
            multi_prefix=[
                "style",
                "held_state",
                "mode",
                "ratio",
                "mixed_stats",
                "affix",
                "five_vectors",
            ],
            multi=multi,
            calls=vm.totals["0x314f80"],
        ),
    )
    write("weapon-collector-native.json", vm.receipt())


if __name__ == "__main__":
    main()
