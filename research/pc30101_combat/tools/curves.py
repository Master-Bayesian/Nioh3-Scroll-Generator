"""Independent f32 curve, flag, and rarity checks with full pinned current tables."""

import struct
from bisect import bisect_left, bisect_right
from collections import Counter, defaultdict
from hashlib import sha256

from lab import check, f32, i32, p32, u16, write
from machine import CURVE, LINE, SCRATCH, Lab, fl, rounded, same


def by_key(ar, matrix):
    curves = defaultdict(list)
    size = 84 if matrix else 12
    for j, row in enumerate(ar.rows(1333 if matrix else 228, size)):
        key = u16(row, 80 if matrix else 8)
        x = i32(row, 4 if matrix else 0)
        channels = u16(row, 82) if matrix else 1
        check(0 < channels <= 18, ("channels", matrix, j, channels))
        ys = [f32(row, 8 + 4 * i if matrix else 4) for i in range(channels)]
        curves[key].append((x, ys, 1 if matrix else row[10], j))
    for pts in curves.values():
        pts.sort(key=lambda pair: pair[0])
    return curves


def interp(pts, x, grade=0, matrix=True):
    abscissa = [r[0] for r in pts]
    j = (bisect_left if matrix else bisect_right)(abscissa, x)

    def y(i):
        row = pts[i][1]
        return row[min(len(row) - 1, grade)]

    if j == 0:
        return y(0)
    if j == len(pts):
        return y(j - 1)
    if not pts[j][2]:
        return y(j - 1)
    a, b = abscissa[j - 1], abscissa[j]
    t = fl(fl(x - a) / fl(b - a))
    return rounded(y(j - 1), y(j), max(0, min(t, 1)))


def domain(pts):
    xs = [p[0] for p in pts]
    grid = set()
    for x in xs:
        grid.update((x - 1, x, x + 1))
    for x, y in zip(xs, xs[1:]):
        grid.add((x + y) // 2)
    return sorted(x for x in grid if -2147483648 <= x <= 2147483647)


def compare(vm, matrix):
    curves = by_key(vm.ar, matrix)
    duplicates = {}
    log = []
    total = 0
    counts = Counter()
    for k, pts in sorted(curves.items()):
        repeated = [x for x, n in Counter(p[0] for p in pts).items() if n > 1]
        if repeated:
            for x in repeated:
                matches = [(ys, mode) for xx, ys, mode, j in pts if xx == x]
                check(all(r == matches[0] for r in matches), "disagreeing duplicate knot")
            duplicates[hex(k)] = repeated
        digest = sha256()
        tested = 0
        maximum = max(len(p[1]) for p in pts)
        for x in domain(pts):
            columns = range(maximum + 1) if matrix else (0,)
            for g in columns:
                if matrix:
                    vm.run(0x716BE4, rcx=CURVE, rdx=k, r8=x & 0xFFFFFFFF, r9=g, limit=1500)
                else:
                    vm.run(0x6FD6F8, rcx=LINE, rdx=k, r8=x & 0xFFFFFFFF, limit=1500)
                got = vm.xmm()
                want = interp(pts, x, g, matrix)
                same(got, want, (matrix, hex(k), x, g))
                digest.update(struct.pack("<iHf", x, g, got))
                tested += 1
        total += tested
        counts[maximum] += 1
        log.append([hex(k), len(pts), pts[0][0], pts[-1][0], maximum, tested, digest.hexdigest()])
    return dict(
        columns=["key", "knots", "min_x", "max_x", "maximum_width", "tests", "sample_sha256"],
        keys=len(curves),
        checked=len(log),
        identical_duplicate_abscissas=duplicates,
        calls=total,
        columns_histogram=counts,
        index=log,
    )


def hell(vm):
    table = by_key(vm.ar, True)
    rows = []
    for rarity in range(6):
        breaks = [int(interp(table[0x3464], i, rarity)) * 100 for i in range(5)]
        samples = sorted({max(0, b + d) for b in breaks for d in (-1, 0, 1)} | {0, 99900})
        runs = []
        for value in samples:
            vm.put(SCRATCH + 0x14, p32(value))
            vm.put(SCRATCH + 0x30, bytes([rarity]))
            tier = vm.run(0x716B38, rcx=SCRATCH)
            check(tier == sum(value >= b for b in breaks), ("hell tier", value, tier))
            vm.run(0x25078D4, rcx=SCRATCH)
            same(vm.xmm(), interp(table[0x4058], tier - 1, rarity), ("hell", rarity, value))
            runs.append([value, tier, round(vm.xmm(), 6)])
        rows.append(dict(rarity=rarity, thresholds_raw=breaks, boundary_cases=runs))
    for bad in (6, 255):
        vm.put(SCRATCH + 0x30, bytes([bad]))
        vm.run(0x25078D4, rcx=SCRATCH)
        same(vm.xmm(), 1.0, "out-of-range rarity")
    return rows


def main():
    vm = Lab()
    matrix = compare(vm, True)
    line = compare(vm, False)
    example = {}
    for flag, keys in (
        (False, (0x7982, 0xD6A4, 0xA784)),
        (
            True,
            (
                0xB554,
                0xDD41,
                0x4058,
                0x3464,
                0xEF,
                0x882C,
                0x8E2D,
                0x4F75,
                0x5731,
                0x4354,
                0xF361,
                0xA7C5,
            ),
        ),
    ):
        curves = by_key(vm.ar, flag)
        for k in keys:
            example[hex(k)] = [
                [x, [round(v, 7) for v in ys], mode, j] for x, ys, mode, j in curves[k]
            ]
    print(
        "curve checks",
        [(r["keys"], r["calls"], r["identical_duplicate_abscissas"]) for r in (matrix, line)],
    )
    samples = []
    for x in (0, 100, 4100, 7700, 7800, 7900, 9000, 9200, 10900, 11000, 11100, 12000):
        vm.run(0x6FD6F8, rcx=LINE, rdx=0x7982, r8=x)
        samples.append([x, vm.xmm()])
    write(
        "curves.json",
        dict(
            matrix=matrix,
            linear=line,
            focus_rows=example,
            focus_columns=["x", "rounded_y", "interpolated", "row"],
            attack_samples=samples,
            hell=hell(vm),
        ),
    )
    write("curves-native.json", vm.receipt())


if __name__ == "__main__":
    main()
