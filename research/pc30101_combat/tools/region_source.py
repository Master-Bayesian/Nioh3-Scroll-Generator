"""Two separate player maps, explicit world eligibility and unmodified SOURCE collection."""

from itertools import product

from groups import clear, entries, group_rows, model
from lab import check, p32, u16, u32, write
from machine import ACTOR, HANDLE, STORE, Lab, q
from progress_bonus import CONTROL
from snapshot_region import buckets
from snapshot_region import setup as maps
from status_factory import permit

SESSION = 0x4F200000
FLAGS = SESSION + 0x5000
CLOCK = SESSION + 0x6000
PROFILE = CONTROL + 0x1000


def setup(vm):
    maps(vm)
    vm.buffer(SESSION, 0x8000)
    vm.put(SESSION, q(SESSION + 0x100))
    vm.constant(0x48F1640, q(SESSION), "world state")
    vm.constant(0x4EC2980, q(FLAGS), "world conditions")
    vm.constant(0x4EC2130, q(CLOCK), "global state gate")
    vm.groups = group_rows(vm.ar)
    vm.branches = vm.ar.rows(1121, 120, 36)
    vm.stages = vm.ar.rows(408, 208, 59)
    vm.resource(0x39600000, 0x7C8, vm.ar[1121], 120, 8, 4, 139)
    vm.resource(0x39800000, 0x260, vm.ar[408], 208, 202, 1, 251, include_zero=True)
    vm.allow(0x319048, 0x319181, "world qualification and both progress collections")
    for k in (
        0x580BC0,
        0xA73D80,
        0x9A5680,
        0x58B184,
        0x58132C,
        0x589798,
        0xA41408,
        0xA3074,
        0xE9D57C,
        0x1BA8952,
        0xA3C27C,
        0x9A5784,
    ):
        permit(vm, k)
    vm.allow(0x1C4A352, 0x1C4A38E, "late regional lookup steps")
    for i, r in enumerate(vm.stages):
        a = vm.run(0x589798, rcx=0x39800000, rdx=r[202])
        check(vm.peek(a, 208) == r, ("region table", i))
    return vm


def make(vm, j, k, investment):
    vm.ranks = (j, k)
    a = [(u32(r, 8), j, investment) for r in vm.gifts.values()]
    b = [(u32(r, 8), k, investment) for r in vm.branches]
    buckets(vm, 0, a)
    buckets(vm, 1, b)
    for code, items in ((0xA73D80, a), (0xA3C27C, b)):
        for key, rank, spent in items:
            check(vm.run(code, rcx=HANDLE, rdx=key) == rank, "award reads rank")
    check(
        all(vm.run(0x24017C8, rcx=HANDLE, rdx=key) == investment for key, _, _ in a),
        "amount reader",
    )


def run(vm, style, place, unlock, flags, blocked=False, masked=False):
    clear(vm)
    vm.put(ACTOR + 0x2C, p32(style))
    vm.put(SESSION + 0x3126, bytes([blocked]))
    vm.put(PROFILE + 0x11, bytes([place]))
    vm.put(PROFILE + 0x44, bytes([unlock]))
    vm.put(FLAGS + 8, q(flags))
    vm.put(CLOCK + 0x3C, bytes([masked]))
    vm.run(0x319048, 0x319181, rsi=STORE, r14=ACTOR, rdi=0, rbx=0, limit=550000)
    check(not entries(vm, 1 - style), "opposite style")
    actual = entries(vm, style)
    gate = flags if not masked else 0
    use = next((r[203] or place for r in vm.stages if r[202] == place), place)
    check(vm.run(0x58B184) & 255 == use, ("region lookup", place, use))
    inputs = []
    j, k = vm.ranks
    for r in vm.gifts.values():
        bits = r[16]
        if (
            blocked
            or not j
            or (not bits & 1 and not unlock)
            or (bits & 2 and not gate & 256)
            or (bits & 4 and not gate & 512)
        ):
            continue
        inputs.append((u16(r, 12), u32(r, 32 + 8 * j)))
    for r in vm.branches:
        if k and r[20] == use:
            inputs.append((u16(r, 24), u32(r, 40 + 8 * k)))
    expected = model(vm.groups, inputs)
    check(actual == expected, ("two source maps", use, gate, expected, actual))
    return [use, actual]


def main():
    vm = setup(Lab())
    modes = []
    for place in range(256):
        vm.put(PROFILE + 0x11, bytes([place]))
        mode = next((r[203] or place for r in vm.stages if r[202] == place), place)
        check(vm.run(0x58B184) & 255 == mode, ("mode", place))
        modes.append([place, mode, sum(r[20] == mode for r in vm.branches)])
    valid = sorted({r[20] for r in vm.branches})
    print("regions", valid, flush=True)
    cases = []
    make(vm, 3, 4, 800)
    for style, unlock, flags, blocked, masked in product(
        range(2), (0, 1, 3), (0, 256, 512, 768, 0xD0F), (False, True), (False, True)
    ):
        cases.append(
            [
                style,
                unlock,
                flags,
                blocked,
                masked,
                *run(vm, style, valid[0], unlock, flags, blocked, masked),
            ]
        )
    print("gate", len(cases), flush=True)
    scenarios = [50, *valid, *[a for a, b, n in modes if a != b]]
    trials = []
    for rank, amount in product(range(10), (0, 800)):
        make(vm, rank, rank, amount)
        for place in scenarios:
            trials.append([rank, amount, place, *run(vm, rank % 2, place, 3, 0xD0F)])
    check(
        [r[2:] for r in trials if not r[1]] == [r[2:] for r in trials if r[1]],
        "independent investment",
    )
    write(
        "region-source.json",
        dict(
            scope="Synthetic maps with all seven and all 36 rows, paired ranks and mismatched spending. No claim that every level can be bought. Rank 6 to 9 on the regional map is a lookup stress control.",
            gifts=[[u32(b, 8), hex(g), b[16]] for g, b in vm.gifts.items()],
            regional=[[u32(r, 8), r[20], hex(u16(r, 24))] for r in vm.branches],
            selectors=modes,
            guard_columns="style unlock conditions blocked masked effective groups".split(),
            cases=cases,
            trial_columns="rank amount place effective groups".split(),
            trials=trials,
        ),
    )
    write("region-source-native.json", vm.receipt())
    print("PASS", len(cases), len(trials), [r for r in modes if r[2]])


if __name__ == "__main__":
    main()
