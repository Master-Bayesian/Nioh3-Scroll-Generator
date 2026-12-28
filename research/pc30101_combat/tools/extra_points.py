"""Follow the four separately purchased axes to live stat fields and ordinary hit outcomes."""

import struct
from collections import Counter
from itertools import product
from math import isclose

from groups import clear, entries
from lab import check, p32, write
from machine import BANK, PLAYER, STATE, STORE
from point_budget import packed
from scene_weapons import load_record
from status_factory import permit
from stock import lab, make, pieces
from water_loadout import context, series

KEYS = (0x0860, 0x6A7C, 0xB148, 0xEA06)
DIVISORS = (2, 5, 10, 10)


def prepare(vm):
    for a in (0x599700, 0x59973C, 0x18864C):
        permit(vm, a)
    vm.allow(0x319261, 0x319369, "four separate extra bonuses")
    check(
        [struct.unpack("<d", vm.image.at(addr, 8))[0] for addr in (0x3EFCC20, 0x3F2CE90, 0x3F2CE70)]
        == [0.5, 0.2, 0.1],
        "binary64 factors",
    )


def collect(vm, values, style=0):
    vm.put(PLAYER + 0x5E80, packed([*values, sum(values)]))
    vm.run(0x319261, 0x319369, rsi=STORE, frame={0x30: p32(style)})
    active = [(k, n) for k, n, q in entries(vm, style) if k in KEYS]
    want = [(key, n // d) for n, key, d in zip(values, KEYS, DIVISORS) if n >= d]
    check(sorted(active) == sorted(want), ("projection", values, style, active, want))


def grid(vm):
    counts = Counter()
    for style, n in product((0, 1), range(1001)):
        clear(vm)
        v = (n,) * 4
        collect(vm, v, style)
        check(not entries(vm, 1 - style), "no leak to other style")
        counts.update(k for k, s, t in entries(vm, style))
    check([counts[k] for k in KEYS] == [1998, 1992, 1982, 1982], "direct thresholds")
    return [counts[k] for k in KEYS]


def evaluate(vm, bag, v, full=False):
    def apply(context):
        collect(context, v)

    t = make(vm, bag, 31, 1, 1, collect_more=apply)
    p = t["summary"]
    attack = [vm.val(STATE + 0x2C + 64 * j) for j in range(6)]
    h = vm.val(STATE + 0x18)
    r = [vm.fp(STATE + 0x7A4), vm.fp(STATE + 0x7A8)]
    luck = [vm.val(BANK + 0x224), vm.run(0x599700, rcx=STATE)]
    context(vm)
    result = series(vm, limit=None if full else 3)
    damage = [x[12][2] for x in result["packets"]]
    return [
        list(v),
        h,
        attack,
        r,
        luck,
        p[1],
        p[4],
        len(damage),
        damage[0],
        sum(damage[:6]),
        sum(damage),
    ]


def main():
    vm = lab()
    vm.budget = load_record("reset-points")
    bag = pieces()
    prepare(vm)
    counts = grid(vm)
    print("grid", counts, flush=True)
    conditions = [[0] * 4, [1, 4, 9, 9], [2, 5, 10, 10], [999] * 4, [1000] * 4]
    conditions += [
        [n if i == j else 0 for i in range(4)]
        for j, d in enumerate(DIVISORS)
        for n in (d - 1, d, 1000)
    ]
    out = []
    for v in conditions + [[0] * 4]:
        item = evaluate(vm, bag, v, max(v) in (0, 1000))
        print("test", item, flush=True)
        out.append(item)
    check(out[0] == out[-1], "post-award reset")
    base = out[0]
    for v, h, a, r, luck_vector, ki, shown, n, first, six, total in out:
        dh, da, dr, dl = [x // y for x, y in zip(v, DIVISORS)]
        check(h - base[1] == dh and [x - y for x, y in zip(a, base[2])] == [da] * 6, "raw fields")
        check(
            ki == base[5] and all(x - y == dl for x, y in zip(luck_vector, base[4])),
            "capacity and luck",
        )
        check(isclose(r[1] - base[3][1], dr / 60, abs_tol=5e-6), "derived recovery")
    write(
        "extra-points.json",
        dict(
            scope="Full original stat rebuild after controlled allocation and original extra group collection. One owned selection at stage input 4 with separate progress totals. Paid route without in-combat recovery. No unlock, drops or sustain inference.",
            columns="axes hp six_attack_deltas recovery luck capacity panel count first six sum".split(),
            thresholds=DIVISORS,
            collection=counts,
            rows=out[:-1],
        ),
    )
    write("extra-points-native.json", vm.receipt())


if __name__ == "__main__":
    main()
