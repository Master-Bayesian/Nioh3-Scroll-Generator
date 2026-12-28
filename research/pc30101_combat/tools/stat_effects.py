"""Expand the earlier write-only group survey into the stat and store on populated actors."""

import json
from collections import Counter

import unicorn as u
from equipment import INVENTORY, fixture, initialize
from groups import group_rows
from lab import RECORDS, check, p32, u16, u32, write
from machine import BANK, PLAYER, STORE
from player_packet import ACTOR, BASE, STATE, Lab, bind
from stat_builder import build, loadout
from status_factory import permit


def trials(vm):
    for x in (0x230E004, 0x230DFD4, 0x230E9D8, 0x230F52C, 0x230EDD0):
        permit(vm, x)
    groups = group_rows(vm.ar)
    previous = {
        int(r[0], 16): r[10] for r in json.loads((RECORDS / "groups.json").read_bytes())["rows"]
    }
    regions = [
        (STATE, 0x800, "state"),
        (STORE, 0x6000, "store"),
        (BANK, 0x4000, "bank"),
        (ACTOR, 0x10000, "actor"),
        (PLAYER, 0x10000, "player"),
    ]
    changes = {}
    entries = []
    locations = Counter()
    activated = Counter()

    tracking = False

    def observed(uc, access, addr, n, value, _):
        if not tracking:
            return
        region = next(
            (
                (start, label)
                for start, length, label in regions
                if start <= addr and addr + n <= start + length
            ),
            None,
        )
        check(region is not None, ("unexpected write", hex(addr), n, hex(vm.reg_get("rip"))))
        start, label = region
        prior = vm.peek(addr, n)
        changes.setdefault((addr, n), prior)
        entries.append(
            [
                label,
                hex(addr - start),
                n,
                prior.hex(),
                int(value & ((1 << (8 * n)) - 1)).to_bytes(n, "little").hex(),
                hex(vm.reg_get("rip")),
            ]
        )

    vm.uc.hook_add(u.UC_HOOK_MEM_WRITE, observed, begin=0x20000000, end=0x3FFFFFFF)
    out = {}
    for style in (0, 1):
        items = loadout(style, style, 5, False, False, True, True, 1)
        initialize(vm, items, style, BASE, held=1)
        data = build(vm)
        baseline = [vm.peek(a, n) for a, n, _ in regions]
        print("style", style, data[1:3], flush=True)
        for k in groups:
            for v in (1, 200):
                tracking = True
                entries.clear()
                try:
                    vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=v, limit=12000)
                except Exception:
                    print("failed group", hex(k), v, style, flush=True)
                    raise
                finally:
                    tracking = False
                if entries:
                    seen = set(row[0] for row in entries)
                    locations.update(seen)
                    if previous[k] == "no_observed_write":
                        activated.update(seen)
                    out.setdefault(hex(k), []).append([style, v, entries.copy()])
                for (a, n), prior in reversed(tuple(changes.items())):
                    vm.put(a, prior)
                changes.clear()
        for (a, n, region), prior in zip(regions, baseline):
            check(vm.peek(a, n) == prior, ("unrestored", region))
    new = sorted(k for k in out if previous[int(k, 16)] == "no_observed_write")
    missing = sorted(hex(k) for k in previous if hex(k) not in out)
    distinct = {
        label: sum(any(w[0] == label for row in values for w in row[-1]) for values in out.values())
        for _, _, label in regions
    }
    print("new", len(new), distinct, "missing", len(missing), flush=True)
    return dict(
        scope="Two populated styles and raw values 1/200. Each group begins on the same state per style. Counts include a write of an unchanged value. Consumer use and natural acquisition require independent checks.",
        probes=len(groups) * 4,
        groups_with_writes=len(out),
        regions=distinct,
        visits=locations,
        further_observed=new,
        no_write=missing,
        probe_columns=["style", "value", "writes"],
        write_columns="region relative_offset size before_bytes after_bytes site".split(),
        rows=out,
    )


def categories(vm):
    groups = group_rows(vm.ar)
    direct = list(groups)[328:342]
    expected = {key: u32(groups[key], 0x20) for key in direct}
    check(
        direct[0] == 0x5631 and direct[-1] == 0xF59 and len(set(expected.values())) == 14,
        "class vector",
    )
    items = [k for k in vm.by_item if vm.items[k][0x182] in (1, 2)] + [0]
    counts = Counter()
    outcomes = []

    def compare(key, mask):
        original = [100, 200, 300, 400, 500, 600]
        for i, n in enumerate(original):
            vm.put(STATE + 0x2C + 64 * i, p32(n))
        vm.run(0x6FDB28, rcx=STATE, rdx=key, r8=37, limit=12000)
        after = [vm.val(STATE + 0x2C + 64 * i) - n for i, n in enumerate(original)]
        want = [37 if mask >> i & 1 else 0 for i in range(6)]
        check(after == want, ("class mask", hex(key), after, want, idx, style))

    for idx, item in enumerate(items):
        style = idx & 1
        arr = {(style, 0): fixture(item), (style, 1): fixture(items[-1 - idx])}
        initialize(vm, arr, style, BASE, held=(idx // 2) % 2)
        kinds = []
        for i, b in enumerate(arr.values()):
            k = u16(b)
            kind = u32(vm.items[k], 0x58) if k else 0x3C2E
            check(vm.run(0x3026F4, rcx=INVENTORY, rdx=i) == kind, ("item class", hex(k)))
            kinds.append(kind)
        hit = []
        for key, need in expected.items():
            mask = int(kinds[0] == need) + 2 * int(kinds[1] == need)
            compare(key, mask)
            if mask:
                hit.append([hex(key), mask])
                counts[hex(key)] += mask.bit_count()
        for key, mask in (
            (0xF919, 3 * (style == 0)),
            (0x52D, 3 * (style == 1)),
            (0x8703, 0),
            (0x8C47, 3),
            (0x8459, 63),
            (0x6A7C, 63),
        ):
            compare(key, mask)
        outcomes.append([style, hex(item), hex(items[-1 - idx]), *map(hex, kinds), hit])
    gates = []
    for busy in range(8):
        for base in (0, 1, 2500):
            for j, i in enumerate((0, 1, 4)):
                vm.put(STATE + 0x24 + 64 * i, p32(base))
                vm.put(STATE + 0x61 + 64 * i, bytes([busy >> j & 1]))
            for key, mask in (
                (0x8C47, 3 & ~busy),
                (0x8703, 16 if base and not busy & 4 else 0),
                (0xF919, 3 * (style == 0)),
                (0x52D, 3 * (style == 1)),
                (0x6A7C, 63),
            ):
                compare(key, mask)
                gates.append([hex(key), busy, base, mask])
    print("families", len(outcomes), counts, flush=True)
    return dict(
        gate_columns="group flags014 base record_mask".split(),
        gates=gates,
        cases=len(outcomes) * 20,
        keys={hex(k): hex(v) for k, v in expected.items()},
        observations=counts,
        columns="style first second first_family second_family groups_and_slot_bits".split(),
        rows=outcomes,
    )


def main():
    vm = Lab()
    bind(vm)
    data = trials(vm)
    data["categories"] = categories(vm)
    write("stat-effects.json", data)
    write("stat-effects-native.json", vm.receipt())


if __name__ == "__main__":
    main()
