"""Trace dual weight thresholds, red armor and the two independent weight consumers."""

from itertools import product

from attack_packet import pointer
from curves import interp
from equipment import fixture, initialize
from groups import add, entries, selected
from lab import check, f32, u32, write
from machine import BANK, MANAGER, STATE, Lab, fl
from player_packet import BASE, bind, make, release, sample
from stat_builder import build
from status_factory import permit
from unified import ORDER, populate

SCORE = 0xA3FED0
KEYS = (0x6652, 0xD08B, 0xA241, 0xC523, 0x222A, 0xA5FD, 0xD84F, 0xDC22)


def setup(vm):
    bind(vm)
    for a in (0x1C48F2A, 0x2311860, 0x2311E18, 0x1CB72E4):
        permit(vm, a)
    opts = {}
    for k in KEYS:
        vm.run(0x6172AC, rcx=pointer(vm, MANAGER + 0x230), rdx=k)
        opts[k] = vm.xmm(0)
    vm.weight_rates = opts
    vm.red = [k for k in vm.by_item if u32(vm.items[k], 0xB0) & 0x100]


def read(vm):
    return [vm.val(STATE + i) for i in (0x7B8, 0x7B4, 0x798, 0x79C)] + [
        f32(vm.peek(STATE + 0x7A0, 4))
    ]


def score(vm, style, weight, limit, boost, allow):
    return vm.run(SCORE, rcx=style, rdx=weight, r8=limit, r9=boost, frame={0x28: bytes([allow])})


def estimate(style, weight, limit, boost, allow):
    if weight > limit:
        return 0
    if limit == 0:
        return 100
    ratio = 1000 * weight // limit
    tier = 0 if allow and ratio <= 200 else 1 if ratio <= 300 else 2 if ratio <= 700 else 3
    return [100, 80, 50, 20][max(1 - allow, tier - max(0, boost))]


def exhaustive(vm):
    expected = [20, 30, 70, 20, 30, 70, 0.75, fl(27 * fl(0.01))]
    check(list(vm.weight_rates.values()) == expected, "weight options")
    counts = {}
    for cap in (0, 1, 19, 237, 285, 503, 999, 1000, 1001, 1024, 1501):
        n = 0
        weights = (
            range(cap + 2)
            if cap in (237, 503, 1000, 1001)
            else sorted(
                {0, cap, cap + 1}
                | {
                    w
                    for point in (200, 300, 700)
                    for w in range(point * cap // 1000 - 1, point * cap // 1000 + 3)
                    if 0 <= w <= cap
                }
            )
        )
        for style, w, boost, allow in product((0, 1), weights, (-1, 0, 1, 2, 4), (0, 1)):
            got = score(vm, style, w, cap, boost, allow)
            check(
                got == estimate(style, w, cap, boost, allow),
                ("discrete", style, w, cap, boost, allow, got),
            )
            n += 1
        counts[str(cap)] = n
    return counts


def curves(vm):
    checks = []
    for group, p, fn, key, abscissa in (
        (0xAE3D, 0x2AC, 0x2311860, 0x4354, (0, 20, 50, 80, 100)),
        (0x267E, 0x368, 0x2311E18, 0x8E2D, range(0, 601)),
    ):
        for x, grade in product(abscissa, range(15)):
            vm.run(fn, rcx=x, rdx=grade)
            delta = vm.xmm(0)
            projected = fl(interp(vm.matrix[key], x, grade) * fl(0.01))
            check(delta == projected, ("response", hex(group), x, grade, delta, projected))
            if x in (0, 20, 47, 50, 80, 100, 150, 200, 299, 300, 400, 500, 501, 600):
                checks.append([hex(group), hex(p), hex(key), x, grade, delta])
    return checks


def traces(vm):
    import unicorn as u

    def observe(uc, ip, size, ctx):
        if ip == 0x6A43D0:
            vm.raw_hp = vm.xmm(10)
        else:
            sp = vm.reg_get("rsp")
            vm.pools[ip] = [vm.fp(sp + o) for o in (0x30, 0x34, 0x38, 0x3C)]

    for ip in (0x69F937, 0x69F976, 0x69F9B5, 0x6A43D0):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=ip, end=ip)


def hit(vm):
    vm.pools = {}
    vm.raw_hp = None
    ret, result, _, _ = sample(vm)
    check(ret == 2 and int(vm.raw_hp) == result[0], "ordinary hit")
    return [*result[:4], vm.raw_hp, *[vm.pools[ip] for ip in (0x69F937, 0x69F976, 0x69F9B5)]]


def load(vm, style, count, clan, threshold, point, limit, grade, mask=3):
    points = BASE[:]
    points[2] = point
    lines = [(0x23E8, threshold)] if threshold else []
    lines += [(k, grade) for i, k in enumerate((0x2F43, 0x442C)) if mask >> i & 1]
    gear = {(style, 0): fixture(0x39D9 if style else 0x9F24, lines=lines)}
    for i, k in enumerate(vm.red[:count]):
        gear[style, 4 + i] = fixture(k)
    initialize(vm, gear, style, points, held=1)
    if clan:
        selected(vm, [(0xCBEE, 30), (0xE63F, 1)] * 2, style)
    if limit:
        add(vm, 0xB3FE, limit, style)
    build(vm)
    pre = read(vm)
    markers = entries(vm, style)
    n = vm.val(BANK + 0x668)
    gate = vm.peek(BANK + 0x71D, 1)[0]
    power = vm.fp(BANK + 0x118)
    g1 = vm.val(BANK + 0x2AC)
    g2 = vm.val(BANK + 0x368)
    active = populate(vm, ORDER[:6])
    check(active["count"] == 6, "source count")
    a = make(vm)
    vector = hit(vm)
    release(vm)
    return [pre, markers, n, gate, power, g1, g2, a[2], vector]


def verify(vm):
    result = []
    for style, point in product((0, 1), (49, 50, 51)):
        baseline = load(vm, style, 0, 0, 0, point, 0, 6, mask=0)
        natural = baseline[0][1]
        reference = baseline[8][4]
        for count, clan, threshold, extra, mask in product(
            range(6), (0, 1), (0, 50), (0, 200), range(4)
        ):
            data = load(vm, style, count, clan, threshold, point, extra, 6, mask)
            pre, markers, n, gate, power, g1, g2, attack, output = data
            w, cap, first, second, drag = pre
            check(
                cap == natural + int(fl(fl(natural * extra) * fl(0.001))),
                ("capacity", extra, cap, natural),
            )
            check(
                drag == fl(0.75 + fl(fl(w / natural) * vm.weight_rates[0xDC22])),
                ("early fraction", w, cap, drag, natural),
            )
            expect = clan * (count == 5)
            expected = frozenset(
                k
                for k, trigger in (
                    (0xE63F, clan),
                    (0xCBEE, clan),
                    (0xB3FE, extra),
                    (0x4329, threshold and point >= threshold),
                    (0xAE3D, mask & 1),
                    (0x267E, mask & 2),
                )
                if trigger
            )
            check(
                frozenset(m[0] for m in markers) == expected,
                ("admission", point, threshold, markers),
            )
            check(
                n == expect
                and gate == int(0x4329 in expected)
                and power == fl(fl(30 * fl(0.001)) * count * clan),
                ("red count", n, gate, power),
            )
            check(
                (g1, g2) == (6 if mask & 1 else 0xFFFFFFFF, 6 if mask & 2 else 0xFFFFFFFF),
                "curve admission",
            )
            check(
                first == estimate(style, w, cap, n, 0)
                and second == estimate(style, w, cap, n, gate),
                ("two scores", data),
            )
            a, b = [
                fl(interp(vm.matrix[k], v, 6) * fl(0.01)) if mask & (1 << idx) else 0
                for idx, (k, v) in enumerate(((0x4354, second), (0x8E2D, w)))
            ]
            pool = fl(1 + power)
            for deposit, values in zip((0, a, b), output[5:]):
                pool = fl(pool + fl(fl(1 + deposit) - 1))
                check(values == [pool, 1, pool, 1], ("pools", pool, values))
            check(
                attack == baseline[7] and abs(output[4] - reference * pool) < 0.0005,
                ("scaled final", reference, pool, output),
            )
            result.append(
                [
                    style,
                    point,
                    count,
                    clan,
                    threshold,
                    extra,
                    mask,
                    natural,
                    *pre,
                    n,
                    gate,
                    power,
                    a,
                    b,
                    pool,
                    attack,
                    *output[:5],
                ]
            )
    return result


def red_masks(vm):
    from groups import clear
    from stat_builder import PEACE

    checks = []
    for style, mask, reduce, other in product((0, 1), range(32), (0, 1), (0, 1)):
        gear = {}
        for i, k in enumerate(vm.red):
            gear[style, i + 4] = fixture(k if mask >> i & 1 else PEACE[i])
            if other:
                gear[1 - style, i + 4] = fixture(k)
        gear[style, 0] = fixture(0x39D9 if style else 0x9F24)
        if reduce:
            gear[style, 9] = fixture(0x2B98, lines=[(0x9A06, 1)])
        initialize(vm, gear, style, BASE, held=1)
        selected(vm, [(0xCBEE, 30), (0xE63F, 1)] * 2, style)
        build(vm)
        n = vm.val(BANK + 0x668)
        power = vm.fp(BANK + 0x118)
        check(
            n == int(mask == 31) and power == fl(fl(30 * fl(0.001)) * mask.bit_count()),
            ("five flagged pieces", style, mask, reduce, other, n, power),
        )
        checks.append([style, mask, reduce, other, n, power, *read(vm)[:4]])
    clear(vm)
    return checks


def main():
    vm = Lab()
    setup(vm)
    traces(vm)
    check(vm.red == [0x4686, 0xBE08, 0x39F3, 0x2677, 0xF85C], "five marked armor records")
    checks = curves(vm)
    masks = red_masks(vm)
    print("masks", len(masks), flush=True)
    complete = verify(vm)
    print("complete", len(complete), flush=True)
    grid = exhaustive(vm)
    print("grid", sum(grid.values()), flush=True)
    samples = [
        [w, cap, boost, allow, estimate(0, w, cap, boost, allow)]
        for cap in (1000, 1001, 1501)
        for w in sorted(
            {0, cap, cap + 1}
            | {w for x in (200, 300, 700) for w in range(cap * x // 1000 - 1, cap * x // 1000 + 3)}
        )
        for boost, allow in product((0, 1), repeat=2)
    ]
    write(
        "agility.json",
        dict(
            scope="PC 3.01.01, synthetic armor and raw affixes. Dispatch and score through the original stat return. Front controlled hits, 6 source effects. No legality, action commitment or movement estimate.",
            options={hex(k): v for k, v in vm.weight_rates.items()},
            red=[hex(k) for k in vm.red],
            grid=grid,
            grid_total=sum(grid.values()),
            boundary_columns="weight capacity boost unlock score".split(),
            boundaries=samples,
            curve_columns="group offset key x grade delta".split(),
            curve_tests=15 * (5 + 601),
            curves=checks,
            mask_columns="style mask reduction other_full plus668 plus118 weight capacity first second".split(),
            masks=masks,
            columns="style point2 red clan threshold extra_capacity mask initial_capacity weight capacity first second early_float plus668 plus71d plus118 agility_delta weight_delta total_pool input physical element total ki raw_physical".split(),
            complete=complete,
        ),
    )
    write("agility-native.json", vm.receipt())


if __name__ == "__main__":
    main()
