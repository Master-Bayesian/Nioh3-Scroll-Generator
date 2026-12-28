"""Track the same equipped sword and command across receiver profiles and time grids."""

from channel_contact import (
    advance_target,
    describe,
    fresh,
    hit,
    init,
    lookup,
    register,
    strike,
)
from lab import check, write
from machine import fl, same
from received import VISITS, extract
from training_targets import TARGETS, create


def rates(vm):
    t = vm.entries[1]
    return [vm.fp(t + k) for k in (0x10, 0x14, 0x18, 0x38, 0x1C, 0x28, 0x34)]


def steady(vm, profile):
    key = fresh(vm, profile=profile)
    snapshot = rates(vm)
    loc = profile[0]["loc"]
    expected = {
        (741, 4): 13,
        (741, 0): 14,
        (146, 50): 45,
        (34, 40): 59,
        (688, 34): None,
        (688, 35): None,
        (820, 16): 45,
        (1186, 38): 45,
    }
    steps = []
    proc = None
    value = 0.0
    for n in range(1, 65):
        z = hit(vm, key, 0.0)
        charge = z[0][5]
        check(z[1][0][0] == 1 and z[1][0][1] == charge, "water selector")
        check(not steps or z[0] == steps[0][0], "pre-threshold packet stable")
        value = min(fl(value + charge), snapshot[0])
        same(z[1][1][2], value, "award")
        same(z[2][2], value, "immediate update")
        check((value >= 100.0) == (z[2][0] == 1) == bool(z[1][0][3]), ("active", loc, n, z[2]))
        steps.append([z[0], z[1][0][3], z[2][:5]])
        if value >= 100.0:
            proc = n
            break
        if charge <= 0:
            break
        wait = advance_target(vm, 15.0)[-1]
        same(wait[2], value, "grace interval preserved")
        same(wait[4], 105.0, "15 elapsed")
    after = strike(vm, *lookup(vm, key))[4]
    print(loc, proc, steps[0][0][:3], after[:3], snapshot, flush=True)
    check(proc == expected[loc] and snapshot[3] == 120.0, ("placement", loc, proc))
    check((after[2] > steps[0][0][2]) == bool(proc), "next hit")
    return dict(target=profile[0], rates=snapshot, steps=steps, first_proc=proc, next_hit=after)


def delay(vm, profile, gap):
    fresh(vm, profile=profile)
    t = vm.entries[1]

    def apply(amount):
        vm.run(0xA581D0, rcx=t, xmm1=float(amount))
        return describe(vm)

    amount = apply(40.0)
    same(amount[4], 120.0, "copied delay")
    advance_target(vm, 0.0)
    for _ in range(gap):
        advance_target(vm, 1.0)
    before = describe(vm)
    check(before[0] == 0, "pending state")
    expected = 40.0
    for _ in range(max(0, gap - 120)):
        expected = fl(expected - fl(0.2))
    same(before[2], expected, "per-frame decay")
    second = apply(60.0)
    prior = vm.run(0x189304, rcx=t) & 255
    check(prior == (gap <= 120), "legacy threshold")
    check(second[0] == 0, "no immediate activation")
    topped = apply(1.0)
    repeated = vm.run(0x189304, rcx=t) & 255
    check(repeated and topped[0] == 0, "pending threshold")
    confirmed = advance_target(vm, 0.0)[-1]
    check(confirmed[0] == 1 and vm.run(0x189304, rcx=t) & 255 == 0, "confirmed once")
    after = advance_target(vm, 1.0)[-1]
    same(after[2], fl(100.0 - fl(0.11)), "active decay")
    return [gap, amount, before, second, prior, repeated, confirmed, after]


def main():
    vm = register(init())
    stage = create()
    profiles = [extract(stage, loc, 565 if loc in TARGETS else 0) for loc in VISITS]
    records = [steady(vm, p) for p in profiles]
    check(
        [(s["steps"][0][0][2], s["next_hit"][2]) for s in records[:2]]
        == [(734, 1096), (751, 1111)],
        "training anchors",
    )
    rows = [delay(vm, profiles[0], n) for n in (0, 1, 23, 119, 120, 121, 124)]
    write(
        "channel-cases.json",
        dict(
            scope="Fixed accepted sword contacts at 15-unit intervals. One gear and coating owner. Scalar placement transfer with no task or party adjustments. No receiver HP debits or wall-clock forecast.",
            rate_columns="threshold pending_rate active_rate delay resistance applied reserved".split(),
            step_columns="packet threshold state".split(),
            cases=records,
            delay_columns="gap first before_second second proc pending_again confirmed one_update".split(),
            timing=rows,
        ),
    )
    write("channel-cases-native.json", vm.receipt())
    write("channel-placements-native.json", stage.receipt())
    print("PASS", len(records), sum(len(x["steps"]) for x in records), len(rows))


if __name__ == "__main__":
    main()
