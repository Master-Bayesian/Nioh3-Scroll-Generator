"""Bound water reapplication, single-frame decay and the handoff to the next contact."""

from channel_cases import rates
from channel_contact import (
    advance_target,
    fresh,
    hit,
    init,
    lookup,
    register,
    strike,
)
from lab import check, write
from machine import fl, same
from received import extract
from training_targets import create


def track(vm, profile, refresh):
    key = fresh(vm, profile=profile)
    start = rates(vm)
    import unicorn as u

    t = vm.entries[1]
    ops = set()

    def rec(uc, access, addr, n, value, data):
        ops.add((hex(vm.reg_get("rip")), addr - t, "R" if access == u.UC_MEM_READ else "W", n))

    handle = vm.uc.hook_add(
        u.UC_HOOK_MEM_READ | u.UC_HOOK_MEM_WRITE, rec, begin=t + 0x1C, end=t + 0x2B
    )

    def sequence():
        values = []
        for _ in range(90):
            z = hit(vm, key, 0.0)
            values.append((z[0][:3], z[0][5], z[1][0][3], z[2][:6]))
            if z[2][0] == 1:
                return values
            advance_target(vm, 15.0)
        raise AssertionError("second activation failed")

    a = sequence()
    mid = rates(vm)
    expected = 100.0
    extra = None
    boundary = []
    history = []
    for n in range(1, 1500):
        snap = advance_target(vm, 1.0)[-1]
        if n < 2 or expected <= 1.0 or n in (200, 201):
            history.append([n, snap])
        if snap[0] != 1:
            break
        expected = fl(expected - start[2])
        same(snap[2], expected, "active decrement")
        if expected <= 0.0:
            check(not snap[-1], "expired status tree precedes record reset")
            boundary.append([n, snap, strike(vm, *lookup(vm, key))[4][:3]])
        else:
            check(snap[-1] and snap[-1][0][0] == "0x22f", "status remains")
        if n == 200 and refresh:
            z = hit(vm, key, 0.0)
            extra = [z[0], z[1], z[2]]
            check(not z[1][0][3] and z[2][0] == 1, "no second activation")
            expected = min(100.0, fl(expected + z[0][5]))
            same(z[2][2], expected, "active top-up")
    between = rates(vm)
    check(snap[0] == 0xFFFFFFFF and snap[2] == 0 and not snap[-1], "expiry and release")
    check(
        n == (986 if refresh else 911 if profile[0]["loc"] == (741, 4) else 701), "cycle duration"
    )
    check(
        len(boundary) == 1 and boundary[0][0] == n - 1 and boundary[0][2] == a[0][0],
        ("boundary", boundary),
    )
    print("expiry", profile[0]["loc"], refresh, len(a), n, boundary[0][2], flush=True)
    b = sequence()
    end = rates(vm)
    check(start == mid == between == end and a == b and not ops, "reapplication equivalence")
    check(a[-1][2] == 1 and all(not z[2] for z in a[:-1]), "only crossing")
    vm.uc.hook_del(handle)
    return dict(
        site=profile[0]["loc"],
        first=a,
        second=b,
        rates=[start, mid, between, end],
        ops=sorted(ops),
        refresh=extra,
        history=history,
        boundary=boundary,
    )


def main():
    stage = create()
    vm = register(init())
    rows = [
        track(vm, extract(stage, site, lvl), refresh)
        for site, lvl, refresh in (
            ((741, 4), 565, False),
            ((741, 4), 565, True),
            ((34, 40), 0, False),
        )
    ]
    write(
        "reapply.json",
        dict(
            scope="Target-only single-step decay at a fixed position. Consecutive activations separated by a complete reset. Index of the update after an active hit begins at one. No hidden phase transition or post-combat reset.",
            rows=rows,
        ),
    )
    write("reapply-placements-native.json", stage.receipt())
    write("reapply-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
