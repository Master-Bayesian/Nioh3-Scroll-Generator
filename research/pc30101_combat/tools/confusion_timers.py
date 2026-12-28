"""Distinguish ordinary expiry, confusion level, duration and renewal."""

from channel_contact import TARGET, H, advance_target, fresh, lookup, strike
from channel_mix import observe_periodic
from confusion import award, setup, state
from lab import check, write
from machine import fl, q, same


def timers(vm, p, source, delayed=None):
    key = fresh(vm, coating=None, profile=p)
    vm.put(H, q(TARGET))
    vm.pulses.clear()

    def add(group):
        for c in group:
            award(vm, c)
        return advance_target(vm, 0.0)

    add(source)
    ticks = []
    old = None
    current = 100.0
    mixed = len(source) > 1
    renewal = bool(delayed and not set(delayed).issubset(source))
    duration = 911 if not mixed else 702 if renewal else 502
    last = -1
    for i in range(0, 1451):
        if i:
            advance_target(vm, 1.0)
            current = fl(current - fl(0.11))
            if delayed and i == 200:
                add(delayed)
                if 1 in delayed:
                    current = 100.0
        s = state(vm)
        rows = [a for a in s[0] if a[1] == 1]
        if i < duration:
            same(next(r[2] for r in rows if r[0] == 1), current, "independent saturation decay")
            if mixed:
                age = i - 200 if i >= 200 and renewal else i
                last = 100.0 if not age else fl(last - fl(0.2))
                same(rows[-1][2], last, "confusion decay")
                check(rows[-1][0] == 9, "confusion identity")
        else:
            check(not rows, "all released")
        signal = [s[-1], [(r[0], r[7]) for r in rows], [item[0] for item in s[1]]]
        if i in (0, 1, 2, 199, 200, 201, 400, 600, 900) or signal != old:
            result = strike(vm, *lookup(vm, key))[4][:3]
            ticks.append([i, s, result])
            check(
                result[2]
                == (
                    555
                    if i >= duration or not mixed and i == duration - 1
                    else 873
                    if not mixed or i == duration - 1
                    else 1222
                    if len(source) == 2 and (not renewal or i < 200)
                    else 1484
                ),
                ("instant strike", i, result),
            )
        old = signal
        if not rows:
            break
    check(i == duration and ticks[-2][0] == duration - 1 and not s[1], "retirement order")
    return [source, delayed, ticks, list(vm.pulses)]


def main():
    vm, stage, p = setup()
    from status_factory import permit

    permit(vm, 0x1C5B8FE)
    permit(vm, 0x2305ABC)
    observe_periodic(vm)
    rows = [
        timers(vm, p, k, d)
        for k, d in [
            ((1,), None),
            ((1, 2), None),
            ((1, 2, 22), None),
            ((1, 2, 22, 0), None),
            ((1, 2), (22,)),
            ((1, 2), (1,)),
            ((1, 2, 22), (0,)),
        ]
    ]
    write(
        "confusion-timers.json",
        dict(
            scope="Primary and confusion lifetimes at 741/4, level 565. Single-step f32 clocks. Later 100-unit direct deposit after update 200, if specified. Fire dispatch counts only, no target HP decrement.",
            columns="initial later steps fire".split(),
            steps="update state packet".split(),
            rows=rows,
        ),
    )
    write("confusion-timers-native.json", vm.receipt())
    write("confusion-timers-placement-native.json", stage.receipt())
    print("PASS", len(rows), [r[2][-1][0] for r in rows])


if __name__ == "__main__":
    main()
