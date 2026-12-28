"""Run unchanged contact records through the original input builder, then the complete hit."""

import sys
from collections import Counter

import unicorn as u
from attack_packet import (
    ACTOR,
    NODE,
    PACKET,
    STATE,
    WRITER,
    Lab,
    lock_pairs,
    make,
    prepare,
    release,
    sample,
)
from contact_chain import MAIN
from full_rows import rows
from lab import check, digest, write
from machine import BANK, STORE, ContextError
from motion_index import compact, motion
from packet_filters import TARGET
from player_packet import bind as player


def classify(r):
    first = int.from_bytes(r[:8], "little")
    return [(first >> n) & 1 for n in (39, 48, 59)] + [(r[0x44] >> 2) & 1, (r[0x48] >> 2) & 1]


def run(full):
    vm = Lab()
    player(vm)
    data = prepare(vm)
    alternate = data[2][5][0]
    check(alternate == 2442, "player unarmed control")
    out = []
    touched = Counter()
    counts = Counter()
    diff = {}
    examples = {}
    protected = [
        (p, vm.peek(p, n))
        for p, n in (
            (STATE, 0x10000),
            (ACTOR, 0x10000),
            (BANK, 0x4000),
            (STORE, 0x10000),
            (NODE, 0x14000),
            (TARGET, 0x10000),
            (0x3D001000, len(vm.ar[1346])),
            (0x3D201000, len(vm.packet_policy)),
        )
    ]

    def seen(uc, access, a, n, value, ctx):
        if not PACKET <= a < PACKET + 0x400 and (a, n) not in diff:
            diff[a, n] = vm.peek(a, n)

    vm.uc.hook_add(u.UC_HOOK_MEM_WRITE, seen, begin=0x20000000, end=0x3FFFFFFF)
    done = set()
    for tag, r in rows():
        kind, key, idx, action, pos, hit = tag
        flags = classify(r)
        shape = (*flags, r[32], r[0x94], r[0x98], kind)
        if not full and shape in done and action != 25296:
            continue
        done.add(shape)
        try:
            got = make(vm, r)
            before = vm.val(PACKET + 0x168)
            ret, front, initial, _ = sample(vm)
            rear_ret, rear, _, _ = sample(vm, (PACKET + 0x282, b"\1"))
            release(vm)
        except (ValueError, ContextError):
            print("record", tag, motion(r), shape, digest(r), flush=True)
            raise
        check(
            got[2] == (2542 if flags[2] else alternate if flags[0] else 2670),
            ("controlled inputs", kind, flags, got),
        )
        check(
            got[0] == (5 if flags[0] else 0) and got[1] == (alternate if flags[0] else 2670),
            ("record selection", tag, got),
        )
        if not flags[2] and not flags[3]:
            check(got[1] == got[2], ("unexplained attack replacement", tag, flags, got))
        check(
            initial
            and ret in (0, 2)
            and rear_ret in (0, 2)
            and front[2] == sum(front[:2])
            and rear[2] == sum(rear[:2]),
            ("channel sum", tag, front, rear),
        )
        for n, flag in zip(("slot5", "bypass", "replace", "extra", "skip"), flags):
            if flag:
                counts[kind + "_" + n] += 1
        counts[kind] += 1
        counts[kind + "_input_" + str(got[2])] += 1
        counts[kind + "_front_" + str(ret)] += 1
        counts[kind + "_rear_" + str(rear_ret)] += 1
        if front[3] != rear[3]:
            counts[kind + "_different_ki"] += 1
        item = [
            *tag,
            *motion(r),
            r[32],
            digest(r)[:16],
            *flags,
            *got[:4],
            before,
            *front[:4],
            ret,
            *rear[:4],
            rear_ret,
        ]
        out.append(item)
        examples.setdefault((kind, *flags), item)
        for (a, n), prior in reversed(tuple(diff.items())):
            if vm.peek(a, n) != prior:
                touched[hex(a) + "/" + str(n)] += 1
                vm.put(a, prior)
        diff.clear()
        if len(out) % 2500 == 0:
            print(len(out), flush=True)
    locks = lock_pairs(vm, len(out))
    for p, b in protected:
        check(vm.peek(p, len(b)) == b, ("resource stability", hex(p)))
    print("coverage", len(out), touched.most_common(4), counts, flush=True)
    if full:
        check(
            (counts["direct"], counts["global"], counts["previous"]) == (12505, 877, 5), "coverage"
        )
        check(
            counts["direct_bypass"] == 242
            and counts["direct_replace"] == 234
            and counts["global_bypass"] == 60,
            "current flags",
        )
        check(
            vm.totals[hex(WRITER)] == len(out) and vm.totals[hex(MAIN)] == 2 * len(out),
            "terminal counts",
        )
        detail = compact("packet-rows", out)
        write(
            "packet-catalog.json",
            dict(
                scope="Synthetic +20/24=1/0, side 1, six sources, 2670 at weapon 0 and unarmed 180/+30 for slot 5. Full input builder and two full hits for each unmodified row. Rear marker forced, no geometry or action scheduling. The held level and upgrade supply the alternate attack, with empty reaction lists. No equipment, boss or skill legality claimed.",
                detail=detail,
                counts=counts,
                scratch=touched,
                locks=locks,
                columns="source resource parameter_index action local_position hit_index motion secondary ki_input type row_hash slot5 bypass replace extra skip record getter attack type2 alternate front_physical front_elemental front_total front_ki front_return rear_physical rear_elemental rear_total rear_ki rear_return".split(),
                examples=list(examples.values()),
            ),
        )
        write("packet-catalog-native.json", vm.receipt())


if __name__ == "__main__":
    run("full" in sys.argv)
