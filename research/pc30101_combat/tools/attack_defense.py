"""Independent current-build pre-pool terms, residuals and signed attack/defense correction."""

from collections import Counter
from itertools import product
from random import Random

from arts import FRAME
from curves import by_key
from lab import check, f32, i32, p16, p32, u16, u32, write
from machine import ACTOR, LINE, NODE, PACKET, STACK, Lab, f, fl, q, same
from packet_filters import DESC, ROW, TARGET, configure, empty_queries
from resources import extras, option_rows
from status_factory import permit

ATK = 0x7982
ALT = 0xD6A4
ADV = (0xFC65, 0xB6E6, 0x206E)
DIS = (0x411, 0x1822, 0xFF18)
STATS = TARGET + 0x25A8
LIFE = NODE + 0x6000
RATES = (0x347, 0x62D5, 0x2B7C, 0x82F1, 0x6BD8, 0x3A67, 0x3ECD, 0x715A)


def setup(vm):
    configure(vm)
    empty_queries(vm)
    extras(vm)
    vm.rates = {u32(r, 20): fl(fl(i32(r, 16)) * f32(r, 24)) for r in option_rows(vm.ar)}
    check(all(k in vm.rates for k in ADV + DIS + RATES), "required damage rates")
    for a in (0x109A530, 0xDCF200, 0x4CFD10):
        permit(vm, a)
    vm.allow(0x109A5F0, 0x109A710, "residual across three consecutive unwind records")
    vm.allow(0x69ABAA, 0x69B6E8)
    vm.allow(0x69BE05, 0x69BEE8)
    raw = vm.ar.rows(228, 12)
    vm.table = by_key(vm.ar, False)
    vm.sorted_raw = raw == sorted(raw, key=lambda b: (u16(b, 8), i32(b)))
    arranged = sorted(raw, key=lambda b: (u16(b, 8), i32(b)))
    vm.put(LINE + 0x20000, b"".join(arranged))
    vm.put(LINE, q(LINE + 0x20000) + q(LINE + 0x20000 + 12 * len(raw)))
    vm.put(NODE + 0xB0E0, q(TARGET))
    vm.put(ACTOR + 0x2DD0, f(1))
    vm.put(TARGET + 0x2DD4, f(1) + f(0))
    vm.put(TARGET + 0x377C, f(1))
    vm.put(LIFE + 0xE9C, f(1) + f(1))
    vm.put(FRAME - 0x70, q(NODE + 0xF000))
    vm.put(NODE + 0xF000, q(TARGET))
    vm.put(TARGET + 0xB0, q(NODE + 0xE000))


def coefficient(pts, value):
    x = fl(value)
    a = b = 0.0
    for x1, ys, *_ in pts:
        y1 = ys[0]
        if x <= x1:
            if a <= 0 and b <= 0:
                return y1
            t = fl(fl(x - a) / fl(x1 - a))
            return fl(b + fl(t * fl(y1 - b)))
        a, b = x1, y1
    return b


def correction(terms, base, a, d):
    first, repeat, ratio = terms
    block = fl(first * base)
    remainder = abs(fl(a - d))
    amount = 0.0
    n = 0
    while remainder >= 1:
        n += 1
        check(n <= 512, "noncontracting residual")
        if remainder <= block:
            return fl(amount + remainder), n
        amount = fl(amount + block)
        remainder = fl(fl(remainder - block) * ratio)
        block = fl(repeat * base)
    return amount, n


def corrected(vm, value, attack, defense):
    terms = ADV if attack > defense else DIS
    c, n = correction([vm.rates[k] for k in terms], value, attack, defense)
    return fl(value + (-c if defense > attack else c)), c, n


def endpoints(vm):
    n = 0
    for key in (ATK, ALT):
        pts = vm.table[key]
        for value in sorted(
            {x[0] + d for x in pts for d in (-1, -0.25, 0, 0.25, 1)}
            | {0, 1, 2632, 6000, 10000, 11000, 999999}
        ):
            vm.run(0x109A530, rcx=key, xmm1=54.0, xmm2=float(value))
            same(vm.xmm(), coefficient(pts, value), ("table", hex(key), value))
            n += 1
    vm.run(0x109A530, rcx=0xFFFF, xmm2=20.0)
    same(vm.xmm(), 0, "unknown curve")
    return n


def sweeps(vm):
    bins = Counter()
    examples = []
    for sign in (-1, 1):
        keys = ADV if sign > 0 else DIS
        terms = [vm.rates[k] for k in keys]
        for base in map(fl, (0, 0.5, 1, 5, 10, 80, 100, 500, 576.160034, 1500, 30000, 999999)):
            first, repeat = (fl(base * x) for x in terms[:2])
            deltas = {0, 0.5, 0.999, 1, 1.0001, 20, 120, 300, 999, 12000, 65000}
            for pivot in (first, first + 1 / terms[2], first + repeat / terms[2]):
                deltas.update(max(0, fl(pivot + d)) for d in (-1, -0.0001, 0, 0.0001, 1))
            for delta in sorted(deltas):
                a, d = (fl(delta), 0.0) if sign > 0 else (0.0, fl(delta))
                out, amount, n = corrected(vm, base, a, d)
                vm.run(0x109A5F0, xmm0=base, xmm1=a, xmm2=d)
                same(vm.xmm(), amount, ("residual", base, a, d))
                bins[n] += 1
                if base == 500 and delta in (20, 120, 300, 999, 12000):
                    examples.append([base, a, d, amount, n, out])
    check(min(bins) == 0 and max(bins) > 10, "residual range")
    return dict(
        checks=sum(bins.values()),
        loops=bins,
        columns=["base", "attack", "defense", "absolute_correction", "passes", "signed_output"],
        examples=examples,
    )


def check_block(vm, a, d, m, other=0, alt=None, rate=100, enable=False, pre=1.0):
    a, d = fl(a), fl(d)
    b = fl(fl(fl(m * fl(0.01)) * fl(500)) * pre)
    b2 = fl(fl(fl(other * fl(0.01)) * fl(500)) * fl(rate * fl(0.01)))
    vm.put(FRAME - 0x24, f(b))
    vm.put(FRAME + 0x528, bytes([enable]))
    vm.put(PACKET + 0x298, bytes([alt is not None]))
    vm.put(PACKET + 0x168, p32(alt or 0))
    vm.run(0x69BE05, 0x69BEE8, r14=PACKET, rbp=FRAME, xmm14=a, xmm15=d, frame={0x60: f(b2)})
    factor = coefficient(vm.table[ATK if alt is None else ALT], a if alt is None else alt)
    scaled = fl(b * factor)
    phys, c, n = corrected(vm, scaled, a, d)
    element = corrected(vm, fl((b2 if enable else 0) * factor), a, d)[0]
    secondary = corrected(vm, b2, a, d)[0]
    for actual, expected, name in [
        (vm.xmm(10), phys, "physical"),
        (vm.fp(STACK + 0x60), element, "element"),
        (vm.fp(FRAME - 0x58), secondary, "secondary"),
    ]:
        same(actual, expected, (name, a, d, m, other, alt, rate, enable))
    return [a, d, m, alt, pre, b, factor, scaled, c, n, phys]


def inputs(vm):
    result = Counter()
    points = []
    for a, d, m, alt, enable in product(
        (0, 100, 2632, 7800, 11000, 12500),
        (0, 100, 2600, 2636, 8200, 12500),
        (0, 1, 13, 26, 60, 100, 123, 250),
        (None, 0, 145, 300, 2500),
        (0, 1),
    ):
        row = check_block(vm, a, d, m, other=m + 9, alt=alt, rate=40, enable=enable)
        result["alt" if alt is not None else "attack"] += 1
        if (
            a in (2632, 7800, 11000, 12500)
            and d == 2636
            and m == 26
            and not enable
            and alt in (None, 145)
        ):
            points.append(row)
    rng = Random(30101)
    for _ in range(2048):
        check_block(
            vm,
            rng.uniform(1, 12000),
            rng.uniform(1, 12000),
            rng.randint(0, 380),
            other=rng.randint(0, 120),
            rate=rng.randint(1, 220),
            enable=bool(rng.getrandbits(1)),
            pre=fl(rng.uniform(0.4, 1.8)),
        )
        result["fractional"] += 1
    return dict(
        cases=result,
        columns=[
            "attack",
            "defense",
            "motion",
            "alternate_value",
            "pre",
            "input",
            "lookup",
            "scaled",
            "correction",
            "passes",
            "physical",
        ],
        rows=points,
    )


def fold(values):
    a = b = fl(1)
    for x in values:
        x = fl(x)
        if x < 1:
            b = fl(b * x)
        else:
            a = fl(a + fl(x - 1))
    return fl(a * b)


def earlier(
    vm,
    attack,
    defense,
    m,
    other,
    ki,
    flags=0,
    paired=False,
    mask=False,
    prior=1,
    source=1,
    received=1,
    pre_stat=1,
    def_modifier=1,
    anti=0,
    alt=0,
    clear=0,
):
    vm.put(ROW, q(flags << 28))
    vm.put(ROW + 0x10, p16(m & 65535) + p16(other & 65535))
    vm.put(ROW + 0x1E, p16(ki))
    vm.put(ROW + 0x56, p16(0x8000 if mask else 0))
    vm.put(ROW + 0x5A, p16(0x8000 if mask else 55))
    vm.put(PACKET + 8, p32(attack))
    vm.put(STATS + 0x1C8, p32(defense))
    vm.put(PACKET + 0x287, bytes([paired, 0, 1]))
    vm.put(PACKET + 0x298, bytes([bool(alt)]))
    vm.put(ACTOR + 0x25A8 + 0x1B8, p32(alt))
    vm.put(ACTOR + 0x2DD0, f(pre_stat))
    vm.put(TARGET + 0x2DD4, f(def_modifier) + f(anti))
    vm.put(TARGET + 0x377C, f(received))
    vm.put(LIFE + 0xE9C, f(prior) + f(source))
    vm.put(NODE + 0xE010, p32(1))
    vm.put(DESC + 0x80, p32(1))
    vm.put(DESC + 0x70, p32(1 << 18))
    vm.put(NODE + 0xBEB3, bytes([clear]))
    vm.put(FRAME + 0x528, bytes(12))
    vm.run(
        0x69ABAA,
        0x69B6E8,
        r14=PACKET,
        rbp=FRAME,
        r12=TARGET,
        r13=TARGET,
        rsi=ACTOR,
        rdi=ACTOR,
        xmm12=0.0,
    )
    rates = vm.rates
    effective_attack = fl(fl(attack * fl(pre_stat)) + fl(alt * rates[0x347]))
    mod = fl(fl(def_modifier) - fl(anti)) if fl(anti) > 1 else fl(def_modifier)
    adjustment = fl(fl(mod - 1) * fl(defense))
    if mod > 1:
        adjustment = fl(adjustment + rates[0x62D5])
    effective_defense = fl(defense + min(adjustment, rates[0x2B7C]))

    def both(shift, k):
        return rates[k] if flags & (1 << shift) else 1

    physical = fold(
        [prior, both(0, 0x6BD8), both(2, 0x3A67), both(1, 0x3ECD), both(3, 0x715A), received]
    )
    elemental = fold([source, both(0, 0x6BD8), both(1, 0x3ECD), both(3, 0x715A), received])
    scale = fl(fl(m * fl(0.01)) * 500) if paired and not mask else 500.0
    b = fl(fl(fl(m * fl(0.01)) * scale) * (0 if clear else physical))
    e = fl(fl(fl(other * fl(0.01)) * scale) * (0 if clear else elemental))
    values = [vm.xmm(14), vm.xmm(15), vm.fp(FRAME - 0x24), vm.fp(FRAME + 0xE0), vm.xmm(13)]
    for actual, expected, name in zip(
        values,
        [effective_attack, effective_defense, b, e, 55 if paired and not mask else ki],
        ["a", "d", "p", "e", "k"],
    ):
        same(
            actual,
            expected,
            (
                "early",
                name,
                attack,
                defense,
                flags,
                paired,
                mask,
                clear,
                def_modifier,
                anti,
                prior,
                source,
                received,
            ),
        )
    return values


def prelim(vm):
    checks = 0
    examples = []
    for flags, paired, mask, clear in product(range(16), (0, 1), (0, 1), (0, 1)):
        vals = earlier(vm, 2632, 2636, 26, 14, 18, flags, paired, mask, clear=clear)
        if flags in (0, 1, 2, 4, 8, 15) and not clear:
            examples.append([hex(flags << 28), paired, mask, *vals])
        checks += 1
    for flags, a, d, pri, rec in product(
        (0, 1, 4, 15), (0.75, 1, 1.21), (0.3, 1, 1.27), (0.69, 1, 1.14), (0.8, 1, 1.34)
    ):
        earlier(
            vm,
            2632,
            2636,
            26,
            14,
            18,
            flags,
            prior=pri,
            source=a,
            received=rec,
            pre_stat=a,
            def_modifier=d,
        )
        checks += 1
    setting = []
    for d, m, n, alt in product(
        (0, 100, 2636, 10000), (0.75, 1, 1.05, 1.4, 1.7), (0, 1, 1.1, 1.25), (0, 320)
    ):
        vals = earlier(vm, 2632, d, 26, 14, 18, def_modifier=m, anti=n, alt=alt)
        if d == 2636 and n in (0, 1.1) and not alt:
            setting.append([d, m, n, vals[1]])
        checks += 1
    return dict(
        checks=checks,
        example_columns=[
            "row_flags",
            "paired",
            "mask",
            "attack",
            "defense",
            "physical",
            "elemental",
            "ki",
        ],
        examples=examples,
        defense_columns=["defense", "actor_2dd4", "actor_2dd8", "adjusted"],
        defense=setting,
    )


def main():
    vm = Lab()
    setup(vm)
    print("sorted", vm.sorted_raw, "curve points", endpoints(vm), flush=True)
    ranges = sweeps(vm)
    print("delta", ranges["checks"], flush=True)
    test = inputs(vm)
    print("core", test["cases"], test["rows"][:2], flush=True)
    pre = prelim(vm)
    print("early", pre["checks"], pre["examples"][:2], flush=True)
    write(
        "damage-scale.json",
        dict(
            rates={hex(k): vm.rates[k] for k in ADV + DIS + RATES},
            residual=ranges,
            core=test,
            early=pre,
        ),
    )
    write("damage-scale-native.json", vm.receipt())


if __name__ == "__main__":
    main()
