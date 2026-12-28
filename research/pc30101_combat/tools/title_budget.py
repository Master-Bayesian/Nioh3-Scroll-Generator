"""Rank price and category budget are independent of the ordinary combat collector."""

from lab import check, digest, p32, u32, write
from machine import HANDLE, STACK, Lab, q
from snapshot_more import verify
from snapshot_region import BASE, buckets
from snapshot_wire import ARRAY, CURSOR, LIMIT, OUTPUT, split
from status_factory import permit, pointer
from title_source import probe
from title_source import setup as source

MAP = (
    0x60DEA549,
    60,
    16,
    [(0x18F6F37B, 0, 4), (0x1DCDF9F6, 4, 4), (0x3D6805AA, 8, 4), (0x35B04B53, 12, 4)],
)


def setup(vm):
    source(vm)
    vm.put(HANDLE + 8, q(HANDLE + 0x300))
    vm.put(HANDLE + 0x328, b"\1")
    vm.categories = [u32(r, 4) for r in vm.ar.rows(632, 20, 9)]
    check(
        len(set(vm.categories)) == 9
        and set(vm.categories) == {u32(b, 132) for b in vm.titles.values()},
        "category join",
    )
    for a in (
        0x3F1418,
        0x3F145C,
        0x3F14F8,
        0x3F15A0,
        0x3F1770,
        0x3F18D0,
        0x3F1824,
        0x3F1890,
        0x3F168C,
        0x3F1700,
        0x1DCFF00,
        0x2402A30,
        0xA8A6A4,
        0xAED5CC,
        0xA663F8,
        0xA92670,
        0xA66470,
        0xA66450,
        0xAED658,
    ):
        permit(vm, a)
    vm.allow(0x1139E8A, 0x1139F36, "category output block")
    vm.allow(0x1B7ABCE, 0x1B7ADAF, "split title prices")
    vm.allow(0x1AECCB6, 0x1AECCED, "key collision probe")
    return vm


def price(vm):
    table = []
    for i, (key, b) in enumerate(vm.titles.items()):
        end = u32(b, 140)
        cumulative = 0
        costs = []
        for rank in range(end + 1):
            cumulative += u32(b, 148 + 4 * rank)
            cost = vm.run(0x3F168C, rcx=key, rdx=rank)
            check(cost == cumulative, ("rank price", key, rank, cost, cumulative))
            costs.append(cost)
        denied = vm.run(0x3F168C, rcx=key, rdx=end + 1)
        full = vm.run(0x1DCFF00, rcx=0x39C01008 + i * 272)
        check(not costs[0] and full == cumulative and denied == 0, "price cap")
        table.append([key, u32(b, 132), end, costs])
    return table


def wire(vm, accounts):
    entries = [(c, level, value) for c, level, value, earned in accounts]
    buckets(vm, 1, entries, offset=0x5ED8)
    head = BASE + 0x50000
    for i, entry in enumerate(accounts):
        vm.put(head + 64 * (1 + i) + 28, p32(entry[3]))
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    vm.put(ARRAY, bytes(960))
    vm.run(
        0x1139E8A,
        0x1139F36,
        r14=HANDLE,
        rsi=CURSOR,
        rbp=STACK + 0x119,
        frame={0x100: q(ARRAY)},
        limit=250000,
    )
    data = vm.peek(OUTPUT, pointer(vm, CURSOR) - OUTPUT)
    raw = b"".join(p32(x) for r in accounts for x in r).ljust(960, b"\0")
    verify(split(data), raw, MAP)
    return digest(data)


def budget(vm, accounts, rows):
    stamp = wire(vm, accounts)
    projection = probe(vm, 0, rows)
    results = []
    for k, flag, n, paid in rows:
        check(
            vm.run(0x2402A30, rcx=HANDLE, rdx=k) & 255 == flag
            and vm.run(0x3F18D0, rcx=HANDLE, rdx=k) == paid,
            "separate slot fields",
        )
    for category in vm.categories:
        earned = next((r[3] for r in accounts if r[0] == category), 0)
        paid = sum(p for k, _, _, p in rows if u32(vm.titles[k], 132) == category)
        check(
            vm.run(0x3F145C, rcx=HANDLE, rdx=category) == earned
            and vm.run(0x3F1770, rcx=category) == paid,
            "earned vs spent",
        )
        raw = vm.run(0x3F1418, rcx=category)
        check(raw == (earned - paid) & 0xFFFFFFFF, "category subtraction")
        results.append([category, earned, paid, earned - paid])
    return dict(accounts=accounts, titles=projection, wire=stamp, balances=results)


def main():
    vm = setup(Lab())
    costs = price(vm)
    rows = [[k, 1, n, v[-1]] for k, c, n, v in costs]
    accounts = [
        [key, 30, 14000, sum(v[-1] for _, g, _, v in costs if g == key)] for key in vm.categories
    ]
    print(accounts, flush=True)
    cases = []
    for delta in (-1, 0, 1):
        allocation = [[c, level, x, n + delta] for c, level, x, n in accounts]
        cases.append(budget(vm, allocation, rows))
    other = [[k, 0, n, 0] for k, _, n, p in rows]
    cases.append(budget(vm, accounts, other))
    cases.append(budget(vm, [], []))
    check(
        all(all(r[3] == j - 1 for r in z["balances"]) for j, z in enumerate(cases[:3])),
        "price boundary",
    )
    check(
        all(x["titles"][2] == cases[0]["titles"][2] for x in cases[:4])
        and not cases[4]["titles"][2],
        "consumer isolation",
    )
    write(
        "title-budget.json",
        dict(
            scope="Original prices, budgets, nine category balances and both field writers. Synthetic earned totals, one-point deficits and inconsistent spend test field separation. No progression availability or purchase claim.",
            fields="id category cap cumulative_including_zero",
            rows=costs,
            cases=cases,
            tag=MAP,
        ),
    )
    write("title-budget-native.json", vm.receipt())
    print("PASS", len(costs), sum(len(x[-1]) for x in costs), len(cases))


if __name__ == "__main__":
    main()
