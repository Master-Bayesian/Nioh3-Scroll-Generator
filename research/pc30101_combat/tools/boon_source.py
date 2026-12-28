"""Separate earned thresholds from spendable balance and purchased War Realm ranks."""

import json
from bisect import bisect_right

from groups import clear, entries, group_rows, model
from lab import WC, check, digest, p32, u16, u32, write
from machine import HANDLE, MANAGER, PLAYER, STACK, STORE, Lab, q
from snapshot_more import verify
from snapshot_region import buckets
from snapshot_wire import ARRAY, CURSOR, LIMIT, OUTPUT, prepare, split
from status_factory import permit, pointer

MAP = (0xFB55CEF0, 10, 12, [(0x388F86A2, 0, 4), (0x1274AC5C, 4, 4), (0xC8482764, 8, 4)])
TAGS = (0xD0B555FA, 0x85C4FDB4, 0x62918096, 0x23F034B1)


def setup(vm):
    prepare(vm)
    vm.buffer(0x4F100000, 0x80000)
    vm.put(HANDLE + 8, q(HANDLE + 0x300))
    vm.put(HANDLE + 0x328, b"\1")
    vm.groups = group_rows(vm.ar)
    vm.gifts = vm.ar.rows(243, 520, 6)
    vm.earned = vm.ar.rows(990, 24, 100)
    source = (WC / "packages/contracts/shura-jade-rules.json").read_bytes()
    contract = json.loads(source)
    vm.contract = digest(source)
    vm.cuts = [u32(r, 20) for r in vm.earned]
    check(vm.cuts == contract["thresholds"] == sorted(set(vm.cuts)), "all native thresholds")
    check(
        all(
            u16(b, 12) == (0x6A7C if j % 2 == 0 else 0x4BB6)
            and u32(b, 16) == contract["bonusPerTier"] == 3
            for j, b in enumerate(vm.earned)
        ),
        "alternating collection",
    )
    vm.resource(0x39600000, 0xB60, vm.ar[243], 520, 8, 4, 43)
    vm.resource(0x39800000, 0xB68, vm.ar[990], 24, 8, 4, 257)
    for k in (
        0xA6FF3C,
        0xA73CF8,
        0xA790B0,
        0xA2DE8C,
        0xA2DF74,
        0x1E498A0,
        0x1E49B10,
        0xF208B4,
        0x1DCBF38,
        0x1E49780,
        0x114AF14,
        0xAA5420,
        0xAED714,
        0xAA32A4,
        0xAC9218,
        0xAA331C,
        0xAA32FC,
        0xAED79C,
        0x703B0C,
        0x703DC8,
    ):
        permit(vm, k)
    vm.allow(0x1C5102E, 0x1C511F1, "split rank value branches through 29")
    vm.allow(0x1DCF624, 0x1DCFA37, "incremental prices")
    vm.allow(0x319181, 0x319261, "both War Realm groups")
    vm.allow(0x1139C14, 0x1139D22, "War Realm map and four fields")
    return vm


def rank_rows(vm):
    cases = []
    for b in vm.gifts:
        key = u32(b, 8)
        maximum = u32(b, 20)
        check(maximum <= 30 and u16(b, 12) in vm.groups, "maximum and group")
        total = 0
        ranks = []
        for rank in range(maximum + 1):
            total += u32(b, 36 + 8 * rank)
            cost = vm.run(0x1E49B10, rcx=key, rdx=rank)
            amount = vm.run(0x1E498A0, rcx=key, rdx=rank)
            check(
                cost == total and amount == u32(b, 32 + 8 * rank),
                ("gift values", hex(key), rank, cost, total, amount),
            )
            ranks.append([rank, cost, amount])
        check(vm.run(0x1E49B10, rcx=key, rdx=maximum + 1) == 0, "outside price range")
        cases.append([key, hex(u16(b, 12)), ranks])
    return cases


def writer(vm, rows, counters):
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    vm.put(ARRAY, bytes(120))
    vm.run(
        0x1139C14,
        0x1139D22,
        r14=HANDLE,
        rsi=CURSOR,
        rbp=STACK + 0x119,
        frame={0x100: q(ARRAY)},
        limit=300000,
    )
    raw = vm.peek(OUTPUT, pointer(vm, CURSOR) - OUTPUT)
    fields = split(raw)
    check(tuple(fields) == (MAP[0], *TAGS), ("tags", list(map(hex, fields))))
    verify(fields, b"".join(p32(x) for row in rows for x in row).ljust(120, b"\0"), MAP)
    check([int.from_bytes(fields[t], "little") for t in TAGS] == list(counters), "four fields")
    return digest(raw)


def probe(vm, style, rows, counters, serialize=True):
    buckets(vm, 0, rows, offset=0x5E30)
    vm.put(PLAYER + 0x5E70, b"".join(map(p32, counters)))
    hashed = writer(vm, rows, counters) if serialize else None
    held, notification, count, spent = counters
    remaining = vm.run(0x1E49780)
    check(remaining == max(0, held - spent - sum(r[2] for r in rows)), "separate balance")
    if not rows:
        rows = [(u32(b, 8), 0, 0) for b in vm.gifts]
        buckets(vm, 0, rows, offset=0x5E30)
    clear(vm)
    vm.run(
        0x319181, 0x319261, rbx=MANAGER, rsi=STORE, rdi=0, frame={0x30: p32(style)}, limit=300000
    )
    actual = entries(vm, style)
    check(not entries(vm, 1 - style), "style isolation")
    n = bisect_right(vm.cuts, count)
    expect = [
        (u16(b, 12), u32(b, 32 + 8 * x[1])) for b, x in zip(vm.gifts, rows, strict=True) if x[1]
    ]
    expect.extend((u16(r, 12), u32(r, 16)) for r in vm.earned[:n])
    check(actual == model(vm.groups, expect), ("two collections", style, count, actual))
    return [style, counters, remaining, n, actual, hashed]


def main():
    vm = setup(Lab())
    cases = rank_rows(vm)
    data = [(k, x[-1][0], x[-1][1]) for k, _, x in cases]
    check(sum(row[2] for row in data) == 8960, "six purchases")
    zero = [(k, 0, 0) for k, _, _ in data]
    purchase = []
    for j, (key, _, ranks) in enumerate(cases):
        for r, cost, _ in ranks:
            row = zero.copy()
            row[j] = (key, r, cost)
            purchase.append([key, r, probe(vm, j % 2, row, (10000, j, 9999, 75))])
    probes = []
    for j, t in enumerate(vm.cuts):
        for delta in (-1, 0, 1):
            row = probe(vm, j % 2, [], (10000, 0, t + delta, 75), False)
            n = row[3]
            check(
                row[4]
                == [
                    (k, v, 0)
                    for k, v in [(0x6A7C, 3 * ((n + 1) // 2)), (0x4BB6, 3 * (n // 2))]
                    if v
                ],
                "alternating levels",
            )
            probes.append([j + 1, delta, row])
    paired = []
    for style in (0, 1):
        for rows in ([], zero, data):
            for inputs in (
                (10000, 1, 9999, 75),
                (10000, 0, 0, 75),
                (10000, 0, 9999, 0),
                (1, 2, 9999, 1),
            ):
                paired.append(probe(vm, style, rows, inputs))
            a, b, c, d = paired[-4:]
            check(
                a[4] == c[4] == d[4]
                and b[4] == a[4][:-2]
                and a[2] == b[2] == c[2] - 75
                and not d[2],
                "independent balance and collection",
            )
    check(
        len(purchase) == 95 and len(probes) == 300 and len(paired) == 24, "boundaries and controls"
    )
    write(
        "boon-source.json",
        dict(
            contract=vm.contract,
            tags=[MAP, *TAGS],
            cuts=vm.cuts,
            ranks=cases,
            purchases=purchase,
            thresholds=probes,
            paired=paired,
            schema="style [count_a adjacent count_b merchant_spent] remaining tiers groups writerSHA256",
            scope="PC 3.01.01 original gift ranks, cumulative prices, earned-tier collector, independent remaining balance and nested field writer. Pre-initialize all six empty ranks before lookup. No allocator emulation. Synthetic counters include unreachable contrasts. No account or unlock claim.",
        ),
    )
    write("boon-source-native.json", vm.receipt())
    print("PASS", len(purchase), len(probes), len(paired), paired[-4])


if __name__ == "__main__":
    main()
