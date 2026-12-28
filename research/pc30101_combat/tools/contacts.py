"""Replay original rows through the unbroken pre-pool path. The actor is held neutral."""

import sys
from collections import Counter

from attack_defense import (
    ALT,
    ATK,
    FRAME,
    LIFE,
    ROW,
    STATS,
    TARGET,
    coefficient,
    corrected,
    setup,
)
from lab import check, p16, p32, write
from machine import ACTOR, LINE, NODE, PACKET, Lab, f, fl, q, same
from motion_index import i16, motion, split_action, split_binding
from status_factory import permit

ATK_BASE = 2632
DEF_BASE = 2636


def prepare(vm):
    setup(vm)
    for a in (0x261700, 0x69A2CC, 0x3540C8, 0x22877AC):
        permit(vm, a)
    vm.allow(0x109AD60, 0x109AE6F)
    vm.allow(0x69ABAA, 0x69BEE8)
    vm.put(ACTOR + 0xE8, q(NODE + 0x10000))
    vm.put(ACTOR + 0x25A8 + 0x1A8, f(1))
    vm.put(LIFE + 0xE0, q(ACTOR))
    vm.put(PACKET + 8, p32(ATK_BASE))
    vm.put(STATS + 0x1C8, p32(DEF_BASE))
    vm.put(PACKET + 0x288, b"\0\1")


def pre(vm, r, paired=False, a=ATK_BASE, d=DEF_BASE, table=None):
    vm.put(ROW, r)
    vm.put(PACKET + 0x287, bytes([paired]))
    vm.run(
        0x69ABAA,
        0x69BEE8,
        r14=PACKET,
        rbp=FRAME,
        r12=TARGET,
        r13=TARGET,
        rsi=ACTOR,
        rdi=ACTOR,
        frame={0x40: q(ACTOR), 0x68: q(ACTOR)},
        xmm12=0.0,
    )
    m, e, k = motion(r)
    over = paired and i16(r, 0x56) >= 0
    scale = fl(fl(m * fl(0.01)) * 500) if over else 500.0
    b = fl(fl(m * fl(0.01)) * scale)
    elem = fl(fl(e * fl(0.01)) * scale)
    ki = i16(r, 90) if paired and i16(r, 90) >= 0 else k
    factor = coefficient(vm.table[ATK], a) if table is None else table
    coeff = fl(b * factor)
    term, delta, _ = corrected(vm, coeff, a, d)
    vals = [vm.fp(FRAME - 0x24), vm.fp(FRAME + 0xE0), vm.xmm(9), vm.xmm(10)]
    for actual, exp, name in zip(
        vals, (b, elem, float(ki), term), ("physical rate", "second rate", "ki", "corrected")
    ):
        same(actual, exp, (name, m, e, k, i16(r, 86), i16(r, 90), paired))
    return [m, e, k, i16(r, 86), i16(r, 90), paired, b, elem, ki, coeff, delta, term]


def raw_controls(vm):
    raw = vm.ar.rows(228, 12)
    check(not vm.sorted_raw, "check whether raw is now sorted")
    examples = []
    for key, x in ((ATK, 2632), (ALT, 145)):
        for p in (LINE + 0x1000, LINE + 0x20000):
            vm.put(LINE, q(p) + q(p + 12 * len(raw)))
            vm.run(0x109A530, rcx=key, xmm2=float(x))
            examples.append([hex(key), x, "raw" if p == LINE + 0x1000 else "ordered", vm.xmm()])
    return examples


def main(full):
    vm = Lab()
    prepare(vm)
    examples = raw_controls(vm)
    print("ordering", examples, flush=True)
    r = bytearray(192)
    r[16:20] = p16(26) + p16(14)
    r[30:32] = p16(100)
    for t in (0, 1):
        print("seed", pre(vm, r, t), flush=True)
    if not full:
        return
    bank, tab, binding, _ = split_binding()
    out = Counter()
    hot = []
    mask = Counter()
    samples = []
    patches = []

    def examine(r, kind, tag):
        out[kind] += 1
        m, e, k = motion(r)
        mask[(kind, i16(r, 86) >= 0, i16(r, 90) >= 0)] += 1
        for name, v in (
            ("negative_p", m < 0),
            ("negative_e", e < 0),
            ("negative_mask", i16(r, 86) < 0),
            ("zero", m == 0),
            ("under_100", 0 < m < 100),
            ("high", m > 100),
        ):
            if v:
                out[kind + "_" + name] += 1
        clean = pre(vm, r)
        other = pre(vm, r, True)
        if other[6] != clean[6]:
            out[kind + "_paired_changed"] += 1
            if len(samples) < 4:
                samples.append([*tag, clean, other])
        if tag[:2] == ["0x600000158", 25296]:
            hot.append([*tag, clean, other])

    for key, (_, old, now) in binding.items():
        for row in split_action(now)[0]:
            for pos, r in enumerate(row[1]):
                examine(r, "direct", [key, row[-1], pos])
        if key == "0x600000158":
            for row in split_action(old)[0]:
                if row[-1] == 25296:
                    for pos, r in enumerate(row[1]):
                        patches.append([pos, pre(vm, r)])
    block = bank[tab["0x5525"]["index"]]
    for i in range(0, len(block), 192):
        examine(block[i : i + 192], "global", ["0x5525", -1, i // 192])
    print(out, mask, flush=True)
    check(
        out["direct"] == 12505 and out["global"] == 877 and len(hot) == len(patches) == 5, "binding"
    )
    write(
        "contacts.json",
        dict(
            scope="Isolated source type 0, target type 0, ordinary physical rate, neutral pre-pool, no active elemental flag. Paired overrides injected separately.",
            start="0x69abaa",
            exclusive_end="0x69bee8",
            attack=ATK_BASE,
            defense=DEF_BASE,
            counts=out,
            overrides=[[a, b, c, n] for (a, b, c), n in sorted(mask.items())],
            order_controls=examples,
            columns=[
                "motion",
                "elemental",
                "ki",
                "signed56",
                "signed5a",
                "paired",
                "raw",
                "raw_secondary",
                "selected_ki",
                "scaled",
                "absolute_delta",
                "physical_before_pools",
            ],
            paired_cases=samples,
            deadly_spiral=hot,
            previous_rows_in_current_code=patches,
        ),
    )
    write("contacts-native.json", vm.receipt())


if __name__ == "__main__":
    main("full" in sys.argv)
