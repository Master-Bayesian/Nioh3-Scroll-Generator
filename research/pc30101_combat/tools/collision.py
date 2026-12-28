"""Test receiver-type branches, collision group selection and exact/owner history gates."""

import struct
from collections import Counter, defaultdict
from itertools import product

from lab import check, p32, u16, u32, write
from machine import (
    ACTOR,
    NODE,
    PACKET,
    PLAYER,
    SCRATCH,
    STATE,
    Lab,
    q,
)
from motion_index import split_action, split_binding

CURRENT = NODE + 0xA00
HISTORY = NODE + 0xC00
TRAIT = STATE + 0x2000
ITEM = SCRATCH + 0x1000
REC = SCRATCH + 0x2000
ANCHOR = SCRATCH + 0x3000
MEM = SCRATCH + 0x4000
PARENT0 = PLAYER + 0x2000
PARENT1 = PLAYER + 0x4000
OTHER = ACTOR + 0x2000


def group(row, pkt=0):
    if pkt & (1 << 15):
        return 200
    if pkt & (1 << 23):
        return 201
    return row[165] if row[165] != 255 else (u32(row) >> 17) & 3


def fixture(vm):
    for a in (0x4E966C, 0x930490, 0x4E9700, 0x1B9985A):
        vm.allow(a)
    for a, b in (
        (0x4E97A0, 0x4E97CE),
        (0x4E9A38, 0x4E9A62),
        (0x1B9989C, 0x1B998AB),
        (0x1B99888, 0x1B9989B),
        (0x12207F5, 0x1220835),
    ):
        vm.allow(a, b)
    vm.put(NODE + 0x78, q(ANCHOR))
    vm.put(PACKET + 0xB0, q(REC))
    vm.put(REC, q(CURRENT))
    vm.put(MEM + 0x20, q(HISTORY))
    vm.put(MEM, q(ANCHOR))
    for en in (ACTOR, OTHER):
        vm.put(en, p32(4))
        vm.put(en + 0x260, q(PARENT0))
    vm.put(PLAYER + 0xE8, q(TRAIT))


def predicate(vm, a, b, source, stored, flag=0, old_flag=0, empty=False):
    vm.put(CURRENT, a)
    vm.put(HISTORY, b)
    vm.put(PACKET + 8, q(source))
    vm.put(REC + 0x13C, p32(flag))
    vm.put(MEM + 0x20 + 0x13C, p32(old_flag))
    vm.put(MEM + 0x48, q(stored))
    vm.put(ANCHOR, q(ANCHOR if empty else MEM))
    got = vm.run(0x4E966C, rcx=NODE, rdx=PACKET) & 255
    owners = {ACTOR: PARENT0, OTHER: PARENT0, PARENT0: PARENT0, PARENT1: PARENT1}
    comparable = source == stored or (a[7] & 4 and owners[source] == owners[stored])
    want = int(bool(not empty and comparable and group(a, flag) == group(b, old_flag)))
    check(
        got == want,
        ("history", source, stored, a[7], group(a, flag), group(b, old_flag), empty, got, want),
    )
    return got


def gate(vm, flags, kind):
    vm.put(PLAYER + 0xE8, q(0 if kind is None else TRAIT))
    if kind is not None:
        vm.put(TRAIT + 0x80, p32(kind))
    vm.put(ITEM + 0x48, p32(flags))
    reject = (kind == 0 and bool(flags & 128)) or (kind == 1 and bool(flags & 256))
    vm.run(0x12207F5, 0x122240E if reject else 0x1220835, r13=ITEM, rbx=PLAYER)
    return not reject


def synthetic(vm):
    ids = []
    n = 0
    for rowid, first, second, p0, p1 in product(
        (0, 1, 2, 3, 24, 200, 201, 254, 255), range(2), range(2), range(2), range(2)
    ):
        b = bytearray(192)
        b[165] = rowid
        struct.pack_into("<I", b, 0, first << 17 | second << 18)
        vm.put(CURRENT, b)
        pkt = p0 << 15 | p1 << 23
        vm.put(REC + 0x13C, p32(pkt))
        value = vm.run(0x4E97A0, rcx=REC)
        check(value == group(b, pkt), ("override", rowid, pkt, value))
        n += 1
    trace = []
    for allowed, source, stored, diff, cur, prev, empty in product(
        (0, 1),
        (ACTOR, OTHER, PARENT0),
        (ACTOR, OTHER, PARENT0, PARENT1),
        (0, 1),
        (0, 1 << 15, 1 << 23),
        (0, 1 << 15, 1 << 23),
        (0, 1),
    ):
        a = bytearray(192)
        b = bytearray(192)
        a[7] = allowed << 2
        a[165] = 3
        b[165] = 3 + diff
        actual = predicate(vm, a, b, source, stored, cur, prev, empty)
        if source == ACTOR and not empty and not (cur or prev):
            trace.append(
                [
                    allowed,
                    {ACTOR: "same", OTHER: "sibling", PARENT0: "owner", PARENT1: "different"}[
                        stored
                    ],
                    diff,
                    actual,
                ]
            )
        ids.append(actual)
    return dict(
        group_controls=n,
        history_controls=len(ids),
        history_true=sum(ids),
        example_columns=["bit58", "other_identity", "changed_group", "seen"],
        examples=trace,
    )


def main():
    vm = Lab()
    fixture(vm)
    edges = synthetic(vm)
    print("controls", edges["history_controls"], flush=True)
    _, _, binding, _ = split_binding()
    stats = Counter()
    bins = Counter()
    ids = Counter()
    yes = Counter()
    conditions = Counter()
    split_pairs = 0
    motifs = []
    for k, (_, _, entry) in binding.items():
        rows, _ = split_action(entry)
        for p, h, ex, tx, g, pad, a in rows:
            paths = []
            windows = defaultdict(list)
            for n, b in enumerate(h):
                flags = u32(b, 72)
                vm.put(CURRENT, b)
                vm.put(REC + 0x13C, p32(0))
                cid = vm.run(0x4E97A0, rcx=REC)
                check(cid == group(b), ("group", k, a, n))
                ids[cid] += 1
                bins[flags & 384] += 1
                stats["direct"] += 1
                stats["bit58"] += int(bool(b[7] & 4))
                stats["sentinel_group"] += int(b[165] == 255)
                stats["fallback_zero"] += int(b[165] == 255 and cid == 0)
                stats["actor_0_or_1_explicit_filter"] += int(bool(flags & 384))
                stats["timed_byte_nonzero"] += int(b[14] > 0)
                stats["bit26_at_44_if_byte_zero"] += int(not b[14] and bool(u32(b, 68) & 0x4000000))
                rules = [gate(vm, flags, x) for x in (0, 1, 2, None)]
                conditions[tuple(rules)] += 1
                for x, out in enumerate(rules):
                    yes[x] += int(out)
                same = predicate(vm, b, b, ACTOR, ACTOR)
                shared = predicate(vm, b, b, ACTOR, OTHER)
                check(same and shared == int(bool(b[7] & 4)), "history identity")
                start = u16(b, 8)
                if start != 65535:
                    windows[start].append((n, rules, cid))
                paths.append([n, start, hex(flags), *map(int, rules), cid, b[14], b[15]])
            for start, items in windows.items():
                if len(items) > 1 and {tuple(z[1][:2]) for z in items} >= {
                    (False, True),
                    (True, False),
                }:
                    split_pairs += 1
            if (k, a) in (("0x60000019f", 25330), ("0x600000158", 25296), ("0x600000184", 25358)):
                motifs.append([k, a, paths])
    check(stats["direct"] == 12505 and sum(bins.values()) == 12505, "row coverage")
    print("all", dict(stats), bins, yes, split_pairs, "groups", len(ids), flush=True)
    print(motifs[0], flush=True)
    write(
        "collisions.json",
        dict(
            scope="Two receiver bits only at 12207F5 and history membership on a synthetic list. No claim about actor taxonomy, history insertion, duration, overlap, or full hit acceptance.",
            summary=dict(stats),
            groups={str(k): v for k, v in sorted(ids.items())},
            flags_selected={hex(k): v for k, v in sorted(bins.items())},
            two_bit_pass_counts_by_receiver={
                k: yes[i] for i, k in enumerate(("0", "1", "2", "absent"))
            },
            windows_with_opposite_route_pairs=split_pairs,
            synthetic=edges,
            example_columns=[
                "ref_in_action",
                "start_or_65535",
                "flags",
                "pass_0",
                "pass_1",
                "pass_2",
                "absent",
                "group",
                "byte_0e",
                "byte_0f",
            ],
            examples=motifs,
        ),
    )
    write("collision-native.json", vm.receipt())


if __name__ == "__main__":
    main()
