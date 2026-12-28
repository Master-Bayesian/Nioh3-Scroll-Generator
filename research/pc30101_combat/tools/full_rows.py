"""Place each real contact row, one at a time, on a completely specified synthetic packet."""

import sys
from collections import Counter

from contact_chain import FIRST, MAIN, configure, run_hit, trace
from lab import check, digest, write
from machine import ACTOR, BANK, NODE, PACKET, STATE, STORE, ContextError, Lab
from motion_index import compact, motion, split_action, split_binding
from packet_filters import ROW, TARGET


def rows():
    bank, tab, binding, _ = split_binding()
    for key, (_, old, now) in binding.items():
        for j, row in enumerate(split_action(now)[0]):
            for pos, r in enumerate(row[1]):
                yield ("direct", key, j, row[-1], pos, row[4][0][pos]), r
        if key == "0x600000158":
            for j, row in enumerate(split_action(old)[0]):
                if row[-1] == 25296:
                    for pos, r in enumerate(row[1]):
                        yield ("previous", key, j, row[-1], pos, row[4][0][pos]), r
    block = bank[tab["0x5525"]["index"]]
    for i in range(0, len(block), 192):
        yield ("global", "0x5525", -1, -1, -1, i // 192), block[i : i + 192]


def main(full):
    vm = Lab()
    configure(vm)
    trace(vm)
    packet = vm.peek(PACKET, 0x400)
    vm.packet = packet
    resources = [
        (ACTOR, 0x10000),
        (TARGET, 0x10000),
        (STATE, 0x10000),
        (BANK, 0x4000),
        (STORE, 0x10000),
        (NODE + 0x1000, 0x13000),
    ]
    reserve = [(p, vm.peek(p, n)) for p, n in resources]
    history = Counter()
    out = []

    unique = set()
    sample = []
    import unicorn as u

    dirty = {}
    writes = Counter()

    def observe(uc, access, addr, size, value, _):
        if PACKET <= addr < PACKET + 0x400:
            return
        key = (addr, size)
        if key not in dirty:
            dirty[key] = vm.peek(addr, size)

    vm.uc.hook_add(u.UC_HOOK_MEM_WRITE, observe, begin=0x20000000, end=0x3FFFFFFF)
    for tag, r in rows():
        kind, key, idx, action, position, hit = tag
        if not full and action != 25296 and kind != "global" and (key, r[32]) in unique:
            continue
        if not full and kind == "global" and hit % 17:
            continue
        unique.add((key, r[32]))
        check(len(r) == 192, "row width")
        vm.put(ROW, r)
        vm.put(PACKET, packet)
        vm.points.clear()
        try:
            ret, done = run_hit(vm)
        except ContextError:
            print("input", tag, motion(r), r[32], digest(r), flush=True)
            raise
        check(
            ret in (0, 2) and FIRST in vm.points,
            ("unresolved", tag, ret, done, vm.points.get(FIRST)),
        )
        history[kind + "_return_" + str(ret)] += 1
        first = vm.points[FIRST]
        check(done == first and done[2] == sum(done[:2]), ("tail", tag, done, first))
        history[kind] += 1
        for j, ch in enumerate(
            ("physical", "elemental", "total", "ki", "guard", "ailment", "max_ki")
        ):
            if done[j]:
                history[kind + "_" + ch] += 1
        record = [*tag, *motion(r), r[32], digest(r)[:16], *done, ret]
        out.append(record)
        if key == "0x600000158" and action == 25296:
            sample.append(record)
        for (addr, n), before in reversed(tuple(dirty.items())):
            if vm.peek(addr, n) != before:
                writes[hex(addr) + "/" + str(n)] += 1
                vm.put(addr, before)
        dirty.clear()
        if len(out) % 2500 == 0:
            print(len(out), flush=True)
    for p, b in reserve:
        check(vm.peek(p, len(b)) == b, ("terminal state", hex(p)))
    print("complete", len(out), writes.most_common(5), history, [x[11] for x in sample], flush=True)
    if full:
        check(
            (history["direct"], history["global"], history["previous"]) == (12505, 877, 5),
            "reference coverage",
        )
        check(len(sample) == 10 and vm.totals[hex(MAIN)] == len(out), "execution count")
        detail = compact("whole-contact-rows", out)
        write(
            "whole-contacts.json",
            dict(
                scope="One unmodified hit row at a time. Synthetic fixed packet +08=2632 +18=0, neutral receiver D=2636. No motion schedule, pair selection, legality, buffs or real ability total. PC202 comparison rows use the same current executable and inputs.",
                detail=detail,
                columns=[
                    "resource_set",
                    "resource",
                    "parameter_index",
                    "action",
                    "local_position",
                    "hit_index",
                    "motion",
                    "secondary",
                    "ki_input",
                    "type",
                    "row_sha256_prefix",
                    "physical",
                    "elemental",
                    "total",
                    "ki",
                    "guard",
                    "ailment",
                    "max_ki",
                    "return",
                ],
                counts=history,
                scratch_writes=writes,
                hatchets=sample,
                receipt=vm.receipt(),
            ),
        )


if __name__ == "__main__":
    main("full" in sys.argv)
