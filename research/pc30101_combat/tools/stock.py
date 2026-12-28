"""One synthetic, serial-disjoint owned bag with two alternative armor families."""

import struct
from itertools import permutations

from coexistence import build_items
from core_keys import attach, clear, put
from cores import contribution, fixture
from lab import WORK, check, digest, p16, p32, u16, u32, write
from machine import BANK, PLAYER, STORE
from panel import passes
from water_loadout import build_lab, context, profile, reset_actor, series
from wear import ORDER

YANG = (0xEB60, 0xD0F4, 0x9443)
YIN = (0xB3B0, 0x2350, 0x6E53, 0x53DE, 0x1689, 0xF4F8)
PAIRS = list(permutations(range(3), 2))
ATTRS = ((142, 25, 50, 200, 130, 25, 40), (142, 55, 50, 170, 130, 25, 40))
GUARDS = ((3, 50), (465, 25))
CONTROL = ((1, 1), (1, 1))


def identity(b, k):
    data = bytearray(b)
    struct.pack_into("<I", data, 28, 0x6510 + k)
    struct.pack_into("<Q", data, 40, 0xAFF0000 + k)
    return bytes(data)


def pieces():
    def read(name):
        raw = (WORK / f"eleven-{name}.bin").read_bytes()
        check(len(raw) == 11 * 232, "direct projections")
        return [raw[i : i + 232] for i in range(0, len(raw), 232)]

    a, b = map(read, ("eccentric", "atago"))
    check(
        [i for i, (x, y) in enumerate(zip(a, b)) if x != y] == list(range(3, 8)),
        "exact armor alternatives",
    )
    gear = a + b[3:8] + [a[2]]
    cores = [fixture(k) for k in YANG + YIN]
    all_items = [identity(row, j) for j, row in enumerate(gear + cores)]
    check(
        len(set(u32(row, 28) for row in all_items))
        == len(set(row[40:48] for row in all_items))
        == 26,
        "identities",
    )
    return all_items


def pick(mask, pair):
    check(0 <= mask < 32 and 0 <= pair < 6, "candidate")
    gear = [j + 8 if 3 <= j < 8 and mask & (1 << (j - 3)) else j for j in range(11)] + [16]
    cores = [17 + i for i in PAIRS[pair]] + list(range(20, 26))
    check(len(set(gear + cores)) == 20, "no repeated physical item")
    return gear, cores


def authorize_points(vm, points):
    data = vm.budget
    stage, level, floor, goal, refund = next(
        row for row in data["respec"] if row[3] == list(points)
    )
    check(
        stage == 4
        and (level, refund) in ((577, 167047262400), (750, 1108347262400))
        and sum(goal) == sum(floor) + level - 1,
        "budget",
    )
    check(next(r[2] for r in data["award"] if r[0] == 3) == floor, "selected initial spirit")
    from point_budget import packed

    vm.put(PLAYER + 0x94, packed([*goal, *floor]))
    vm.put(PLAYER + 0xD4, p32(3) + p32(1))
    vm.put(PLAYER + 0x6A60, p32(level))
    vm.put(STORE + 0x10, p32(level))


def make(
    vm,
    bag,
    mask,
    pair,
    attr=0,
    main=0,
    held=0,
    passive=True,
    roster=GUARDS,
    ranks=None,
    threshold=22,
    *,
    collect_more=None,
    allocation=None,
):
    reset_actor(vm)
    idx, slots = pick(mask, pair)
    points = ATTRS[attr] if allocation is None else tuple(allocation)
    if hasattr(vm, "budget"):
        authorize_points(vm, points)
    gear = {(0, k): bag[j] for k, j in zip(ORDER, idx)}
    gear[1, 13] = bag[idx[-1]]
    check(all(passes(vm, gear[0, k], points) for k in range(4, 11)), "native requirements")
    clear(vm)
    vm.put(PLAYER + 0xAC, p32(points[6]))
    keys = [put(vm, s, bag[k]) for s, k in enumerate(slots)]
    check(
        main == 0
        and (
            roster == CONTROL
            or all(u32(vm.guard[k], 0xFC) & 3 == 1 << i for i, (k, lv) in enumerate(roster))
        ),
        "style-respecting guardians",
    )
    vm.put(STORE + 0x58, b"".join(struct.pack("<IHH", k, lv, 0) for k, lv in roster))
    vm.put(STORE + 0x70, bytes([main, 0]) + p16(threshold))
    if roster == CONTROL:
        state = build_items(vm, gear, held, passive, points, collect_more=collect_more)
    else:
        from spirit_context import roster_view

        with roster_view(vm, roster, ranks):
            state = build_items(vm, gear, held, passive, points, collect_more=collect_more)
    check((0x6F7624 in vm.history) == (roster != CONTROL), "temporary entity path")
    return dict(
        refs=idx + slots,
        summary=profile(vm),
        keys=keys,
        groups=state[1],
        common=vm.fp(BANK + 0x38),
        payload=digest(b"".join(bag[i] for i in idx + slots)),
    )


def lab(live_spirits=True):
    vm = build_lab()
    from status_factory import permit

    for rva in (
        0x6F7624,
        0x6F7764,
        0x6F77C4,
        0x21D3FC,
        0x21D488,
        0x256888,
        0x6F9290,
        0x258598,
        0x6F91DC,
        0x4EDEB4,
        0x254AA0,
    ):
        permit(vm, rva)
    from spirit_actor import enable

    if live_spirits:
        enable(vm)
    attach(vm)
    return vm


def main():
    vm = lab()
    bag = pieces()
    check(u16(vm.items[u16(bag[16])], 0xB0) & 0x1800 == 0x1800, "shared category")
    (WORK / "stock-items.bin").write_bytes(b"".join(bag))
    (WORK / "stock-ranks.bin").write_bytes(b"".join(vm.ar.rows(1094, 148, 1191)))
    rows = []
    for i, b in enumerate(bag):
        check(u16(b) in vm.items, "table")
        rows.append(
            [
                i,
                hex(u16(b)),
                u32(b, 28),
                int.from_bytes(b[40:48], "little"),
                digest(b),
                contribution(vm, b) if i >= 17 else None,
            ]
        )
    print("yang", rows[17][-1], rows[18][-1], rows[19][-1], flush=True)
    probes = []
    for args in ((0, 0, 0, 0), (31, 0, 0, 0), (27, 3, 0, 0), (27, 4, 1, 0), (0, 0, 0, 0)):
        state = make(vm, bag, *args)
        print("panel", args, state["summary"], state["common"], flush=True)
        context(vm)
        trial = series(vm)
        print("held", trial["contacts"], trial["sums"], flush=True)
        probes.append([args, state, trial["contacts"], trial["sums"]])
    check(probes[-1] == probes[0], "repeat after changing all inputs")
    write(
        "stock.json",
        dict(
            scope="Synthetic owned bag. Six common direct witnesses, two armor sets, independent second-page bow and nine synthetic cores. Inventory keys and serials supplied. No save or natural progression claim.",
            columns="index key inventory serial hash core_flat".split(),
            rows=rows,
            profiles=ATTRS,
            guardians=GUARDS,
            pairs=PAIRS,
            bag=digest(b"".join(bag)),
            sample=probes[:-1],
        ),
    )
    write("stock-native.json", vm.receipt())


if __name__ == "__main__":
    main()
