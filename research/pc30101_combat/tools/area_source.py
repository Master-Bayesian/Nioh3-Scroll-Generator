"""Resolve area completions, category minima and difficulty gates on the original collection path."""

from groups import clear, entries, group_rows, model
from lab import check, p16, p32, u16, u32, write
from machine import MANAGER, STACK, STORE, Lab, q
from snapshot_area import BASE, ROOT
from snapshot_area import setup as maps
from status_factory import permit, pointer

WORLD = BASE + 0x3000
STAGE = BASE + 0x3500
GROUPS = 0x39C00000
COUNTS = 0x39A00000


def setup(vm):
    maps(vm)
    vm.groups = group_rows(vm.ar)
    vm.counts = vm.ar.rows(720, 216, 42)
    vm.areas = vm.ar.rows(1139, 56, 5)
    vm.resource(COUNTS, 0x278, vm.ar[720], 216, 0x88, 2, 223)
    vm.resource(GROUPS, 0x268, vm.ar[1139], 56, 0x10, 1, 53)
    vm.constant(0x4EBA0C8, q(WORLD), "progression registry")
    vm.constant(0x4EB9D50, q(WORLD + 0x200), "current difficulty")
    vm.put(WORLD + 8, q(ROOT))
    vm.put(WORLD + 0x208, q(STAGE))
    vm.allow(0x3194E6, 0x3196DD, "completion, category and difficulty rewards")
    for a in (
        0x58A0D4,
        0x589C28,
        0x58A1BC,
        0x5DD30,
        0x71D3BC,
        0x71D1F0,
        0x791690,
        0x9D3A84,
        0x1DCF4E8,
        0x1DCF510,
        0x589D58,
        0x589C48,
        0x5DC9C,
        0x71D48C,
        0x262C44,
        0xA5F990,
        0xA5F9E8,
        0x58A10C,
        0x58A190,
    ):
        permit(vm, a)
    import unicorn as u

    vm.submitted = []

    def record(uc, ip, n, info):
        vm.submitted.append((vm.reg_get("r8d") & 0xFFFF, vm.reg_get("r9d")))

    vm.uc.hook_add(u.UC_HOOK_CODE, record, begin=0x317F58, end=0x317F58)
    return vm


def buckets(vm, which, rows):
    pos = ROOT + (0x388, 0x3C8)[which]
    arena = BASE + 0x10000 + 0x30000 * which
    head = arena + 0x20000
    vm.put(arena, q(head) * 16384)
    vm.put(head, q(head + (64 if rows else 0)) + q(head + 64 * len(rows)))
    vm.put(pos + 8, q(head) + q(len(rows)) + q(arena) + q(head) * 2 + q(8191) + q(8192))
    for i, r in enumerate(rows):
        node = head + 64 * (i + 1)
        h = 0xCBF29CE484222325
        for v in r[: 4 if which else 1]:
            h = ((h ^ v) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        slot = arena + 16 * (h & 8191)
        check(pointer(vm, slot) == head, "fixture key overlap")
        vm.put(slot, q(node) * 2)
        vm.put(node, q(node + 64 if i + 1 < len(rows) else head) + q(node - 64) + r)


def assign(vm, counts, lanes):
    buckets(
        vm,
        1,
        [
            p32(k) + p32(x) + p32(46000 + j) + p32(540 + j)
            for j, (k, x) in enumerate(counts.items())
        ],
    )
    buckets(
        vm,
        0,
        [
            p32(k) + b"".join(p32(n) for n in v) + b"".join(p16(j + i + 500) for i in range(6))
            for j, (k, v) in enumerate(lanes.items())
        ],
    )
    for b in vm.counts:
        key = u16(b, 136)
        n = counts.get(key, 0)
        check(vm.run(0x589D58, rcx=WORLD, rdx=key) == n, "first scalar")
        expected = max([0] + [j for j in range(1, 5) if n >= u32(b, 48 + j * 4)])
        value = vm.run(0x589C28, rcx=key)
        check(value == expected, ("direct lookup", hex(key), value, expected))


def play(vm, level, style):
    vm.put(STAGE + 0x45, bytes([level]))
    clear(vm)
    vm.submitted.clear()
    vm.run(
        0x3194E6,
        0x3196DD,
        rbx=MANAGER,
        rsi=STORE,
        rdi=0,
        rbp=STACK + 0x120,
        frame={0x30: p32(style)},
        limit=1000000,
    )
    check(not entries(vm, 1 - style), "isolated style")
    return entries(vm, style)


def main():
    vm = setup(Lab())
    rows = []
    boundary = []
    maxima = {u16(b, 136): u32(b, 64) for b in vm.counts}
    full = {b[16]: [0, 0, *[u32(b, j * 4) for j in (1, 2, 3)], 77777] for b in vm.areas}
    check(set(full) == {x[138] for x in vm.counts}, "five category bindings")
    for b in vm.counts:
        k = u16(b, 136)
        lim = [u32(b, 48 + j * 4) for j in range(1, 5)]
        check(all(a > 0 for a in lim) and sorted(lim) == lim, "monotone thresholds")
        for tier, cut in enumerate(lim, 1):
            for delta in (-1, 0, 1):
                n = cut + delta
                observed = vm.run(0x589C48, rcx=n, rdx=k)
                expected = max([0] + [i + 1 for i, v in enumerate(lim) if n >= v])
                check(observed == expected, "count gate")
                boundary.append([k, tier, cut, delta, observed])
    print("count", len(boundary), flush=True)
    for label, counts, lanes in (
        ("none", {}, {}),
        ("individual", maxima, {}),
        ("stage", {}, full),
        ("combined", maxima, full),
        (
            "off_by_one",
            {k: v - 1 for k, v in maxima.items()},
            {k: [max(0, n - 1) for n in t] for k, t in full.items()},
        ),
    ):
        assign(vm, counts, lanes)
        for stage in (1, 2, 3, 4, 5):
            for style in (0, 1):
                score = play(vm, stage, style)
                expected, parts = predict(vm, counts, lanes, stage)
                check(
                    expected == vm.submitted,
                    (
                        "individual submissions",
                        label,
                        stage,
                        len(expected),
                        len(vm.submitted),
                        expected[-3:],
                        vm.submitted[-3:],
                    ),
                )
                check(model(vm.groups, expected) == score, "final area merge")
                rows.append([label, stage, style, parts, score])
        print(label, rows[-1], flush=True)
    limits = []
    for k in maxima:
        copy = {i: x for i, x in maxima.items() if i != k}
        assign(vm, copy, full)
        scores = play(vm, 5, 1)
        expected, parts = predict(vm, copy, full, 5)
        check(
            vm.submitted == expected and model(vm.groups, expected) == scores, "one missing record"
        )
        limits.append([k, parts, scores])
    cases = []
    for category in full:
        for n in (2, 3, 4, 5):
            for shift in (-1, 0, 1):
                lanes = {i: list(t) for i, t in full.items()}
                lanes[category][n] += shift
                assign(vm, {}, lanes)
                score = play(vm, 5, 0)
                expected, parts = predict(vm, {}, lanes, 5)
                check(
                    vm.submitted == expected and model(vm.groups, expected) == score,
                    "stage threshold",
                )
                cases.append([category, n, shift, parts, score])
    write(
        "area-source.json",
        dict(
            scope="Known area rows and distinct difficulty lanes, including empty and partial states. Independent category and contribution reconstruction. Synthetic threshold counts are not acquisition claims.",
            counts=[
                [
                    u16(b, 136),
                    b[138],
                    [u32(b, n) for n in (52, 56, 60, 64)],
                    [[u16(b, 146 + j * 8), u16(b, 148 + j * 8)] for j in range(1, 5)],
                ]
                for b in vm.counts
            ],
            categories=[
                [
                    b[16],
                    [u32(b, j * 4) for j in (1, 2, 3)],
                    [[u16(b, 18 + j * 6), u16(b, 20 + j * 6)] for j in range(4)],
                    [[u16(b, 42 + j * 4), u16(b, 44 + j * 4)] for j in range(3)],
                ]
                for b in vm.areas
            ],
            boundaries=boundary,
            columns="label stage style submissions merged".split(),
            rows=rows,
            omitted=limits,
            lane_cases=cases,
        ),
    )
    write("area-source-native.json", vm.receipt())
    print("PASS", len(boundary), len(rows), len(limits), len(cases))


def predict(vm, counts, lanes, stage):
    parts = []
    expected = []
    minimum = {}
    for b in vm.counts:
        cat = b[138]
        x = counts.get(u16(b, 136), 0)
        n = max([0] + [j for j in range(1, 5) if x >= u32(b, 48 + j * 4)])
        minimum[cat] = min(n, minimum.get(cat, 4))
        expected.extend(
            (u16(b, 146 + j * 8), u16(b, 148 + j * 8))
            for j in range(1, n + 1)
            if u16(b, 146 + j * 8)
        )
    parts.append(len(expected))
    for b in vm.areas:
        n = minimum.get(b[16], 0)
        expected.extend(
            (u16(b, 18 + j * 6), u16(b, 20 + j * 6)) for j in range(n) if u16(b, 18 + j * 6)
        )
    parts.append(len(expected) - parts[0])
    for m in range(2, min(4, stage) + 1):
        for b in vm.areas:
            if lanes.get(b[16], [0] * 6)[m] < u32(b, 4 * (m - 1)):
                continue
            pos = 42 + 4 * (m - 2)
            if u16(b, pos):
                expected.append((u16(b, pos), u16(b, pos + 2)))
    parts.append(len(expected) - sum(parts))
    return expected, parts


if __name__ == "__main__":
    main()
