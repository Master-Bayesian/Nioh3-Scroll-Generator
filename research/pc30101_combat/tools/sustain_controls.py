"""Adversarial inputs for staged costs, conditional skill tests, rank-sensitive breakpoints."""

from itertools import product

from lab import check, p32, write
from machine import BANK, STATE, Lab, f
from sustain_profile import PLANS, action, prepare, setup
from sustain_runs import Hold, replay, seal


def reaper(vm):
    out = []
    for active, weapon in product((True, False), (True, False)):
        rows = setup(vm, "reaper", boost=active)
        if not weapon:
            vm.kind = 0x5455
        for key, row in rows.items():
            check(len(row[1]) == 2, "two attack references")
            for filter_ in ("all", "primary", "secondary", "none"):
                parts = {"all": row[1], "primary": row[1][:1], "secondary": row[1][1:], "none": ()}[
                    filter_
                ]
                c, bonus = action(vm, (row[0], parts))
                expected = active and weapon and filter_ in ("all", "primary")
                check(
                    bonus == expected,
                    ("weapon and attack gate", active, weapon, key, filter_, c, bonus),
                )
                out.append([active, weapon, key, filter_, c, bonus])
    positives = [v for v in out if v[-1]]
    check(len(positives) == 6, "positive eligibility")
    return out


def spinner(vm):
    observed = []
    for name in ("axe_madspinner_base", "axe_madspinner_wind"):
        for initial, agility, red0, red1, bits in (
            (1255, 80, 0x3D3851EC, 0x3D4CCCCD, 0xC383F570),
            (1285, 50, 0x3EE3D70B, 0x3EE66667, 0x4439F911),
        ):
            rows = setup(vm, name, initial)
            vm.put(STATE + 0x79C, p32(agility))
            vm.put(BANK + 0x1AC, p32(red0))
            vm.put(BANK + 0x1BC, p32(red1))
            h = Hold(vm, name, rows).run()
            sha = seal(h.trace)
            print(name, initial, h.current, sha, flush=True)
            check(
                len(h.trace) == 293 and f(h.current) == p32(bits) and len(h.hits) == 13,
                "spinner boundary",
            )
            check(
                [v[2] for v in h.phases[-4:]] == [255, 273, 291, 293] and h.phases[-1][8] == 1,
                "carry and final",
            )
            if initial == 1285:
                check(
                    sha == "8276166e580e05f4bc7aa6af9bc8538d3ae0ad37a0a9464c9cf723f55db054c9",
                    "historical wind trace",
                )
            observed.append([name, initial, agility, red0, red1, sha, h.current, h.phases[-4:]])
    return observed


def summarize(h):
    return [
        len(h.phases),
        len(h.trace),
        len(h.hits),
        h.phases[0][6],
        h.trace[-1],
        seal(h.trace),
        [p[0] for p in h.phases],
    ]


def main():
    vm = Lab()
    prepare(vm)
    gates = reaper(vm)
    print(gates[:4], flush=True)
    cases = spinner(vm)
    grid = {}
    for name in PLANS:
        a = replay(vm, name)
        b = replay(vm, name, 1500)
        c = replay(vm, name, grade=-1)
        d = replay(vm, name, boost=False)
        rows = setup(vm, name)
        vm.put(BANK + 0x1AC, f(0.25))
        e = Hold(vm, name, rows).run()
        print(name, [len(h.hits) for h in (a, b, c, d, e)], flush=True)
        check(
            len(b.hits) >= len(a.hits) and len(e.hits) >= len(a.hits),
            "non-decreasing count in fixed cell",
        )
        if PLANS[name][3] == 1:
            check(1 <= len(c.hits) <= len(a.hits) and c.trace != a.trace, "low-Ki gate")
        else:
            check(c.trace == a.trace, "grade neutral")
        check((a.trace != d.trace) == (name == "reaper"), "isolated branch")
        grid[name] = list(map(summarize, (a, b, c, d, e)))
        check(summarize(replay(vm, name)) == grid[name][0], "held repeat")
    write(
        "sustain-controls.json",
        dict(
            scope="Historical continuous phase timing. Hit totals count templates when contacts land. The 1,285 Ki Wind trace uses the old full digest. Its sibling and 1,255 Ki cases provide additional endpoint checks.",
            columns="phases debits templates first_cost signed_remaining trace actions".split(),
            cases="base capacity_1500 grade_minus_one no_reaper_skill common_25_percent".split(),
            rows=grid,
            reaper_columns="active kusarigama action attacks cost triggered".split(),
            reaper=gates,
            spinner_columns="plan start agility reduction_bits secondary_reduction_bits trace signed_remaining final_phases".split(),
            spinner=cases,
        ),
    )
    write("sustain-controls-native.json", vm.receipt())


if __name__ == "__main__":
    main()
