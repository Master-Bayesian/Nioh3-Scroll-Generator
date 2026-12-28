"""Resolve first vs subsequent checks, timer windows, cap, source replacement and losses."""

from itertools import product

from combat_stacks import (
    LINK,
    advance,
    configure,
    contact,
    guard,
    incoming,
    init,
    lookup,
    observe,
    owner,
    repeat,
    strike,
    tick,
    verify,
)
from lab import check, write


def branch(vm, i, key, mode, expected):
    row = contact(vm, key, mode)
    tick(vm)
    out = verify(vm, i, expected)
    if mode == "lost-peer":
        vm.put(
            LINK + 0x1010, b"\1"
        )  # Match the receiver context for scoring after the count check.
    next_hit = strike(vm, *lookup(vm, key))[4][:3]
    return [*row, out, next_hit]


def main():
    vm = configure(init())
    wait = []
    for dt, mode in product(
        (0.0, 1.0, 179.0, 180.0, 180.0001, 181.0, 600.0),
        ("plain", "zero", "ineligible", "blocked", "lost-peer"),
    ):
        key = owner(vm, 0)[-1]
        contact(vm, key)
        tick(vm, dt)
        verify(vm, 0, 1)
        if mode == "lost-peer":
            vm.put(LINK + 0x1010, b"\0")
        n = 1 + int(dt > 180.0 and mode in ("plain", "lost-peer"))
        result = branch(vm, 0, key, mode, n)
        check(result[-1][2] == [0, 665, 709][n], ("time threshold", dt, mode, result))
        wait.append([dt, mode, n, result])
    print("wait", len(wait), flush=True)
    response = []
    for dt, mode in product(
        (0.0, 1.0, 479.0, 480.0, 480.001, 481.0, 600.0),
        ("plain", "zero", "ineligible", "blocked", "no-guard", "callback-only", "reset-only"),
    ):
        key = owner(vm, 1, elapsed=999.0)[-1]
        guard(vm)
        advance(vm, 60.0)
        tick(vm)
        contact(vm, key)
        tick(vm)
        verify(vm, 1, 1)
        advance(vm, 500.0)
        if mode not in ("no-guard", "reset-only"):
            incoming(vm, 1, 1)
        if mode not in ("no-guard", "callback-only"):
            guard(vm)
        tick(vm)
        ready = observe(vm)[0][5]
        elapsed = advance(vm, dt)
        n = 1 + int(elapsed <= 480.0 and mode in ("plain", "reset-only"))
        result = branch(vm, 1, key, mode, n)
        check(result[-1][2] == [0, 684, 709][n], ("preparation", dt, mode, result))
        response.append([dt, mode, elapsed, ready, n, result])
    print("response", len(response), flush=True)
    lost = []
    for i, n, kind in product((0, 1), (1, 2, 3, 6, 9), (0, 1)):
        key = owner(vm, i, elapsed=999.0)[-1]
        repeat(vm, i, key, n)
        initial = observe(vm)[0]
        incoming(vm, i, kind)
        immediate = observe(vm)
        remain = max(0, n - ((2 - kind) if not i else (1 - kind)))
        check(immediate and immediate[0][4] == remain, ("receiver loss", i, n, kind, immediate))
        tick(vm)
        present = observe(vm)
        if not remain and present:
            tick(vm)
        after = observe(vm)
        check(
            (after[0][4] if after else 0) == remain and bool(after) == bool(remain),
            ("deactivate", remain, after),
        )
        if remain:
            check(after[0][1] == initial[1], "source changes only on reconciliation")
        value = strike(vm, *lookup(vm, key))[4][:3]
        check(
            value[2]
            == (
                [622, 665, 709, 746, 777, 802, 821, 840, 852, 877],
                [622, 684, 709, 734, 759, 777, 796, 808, 821, 846],
            )[i][remain],
            ("incoming", i, n, kind, value),
        )
        lost.append([i, n, kind, remain, initial, immediate, present, after, value])
    print("loss", len(lost), flush=True)
    write(
        "stack-windows.json",
        dict(
            scope="Counterfactual receiver callbacks or source conditions on the same equipment and motion. No encounter frequencies.",
            loss_parameters=[vm.options[k] for k in (0x98A5, 0xB353, 0xF422)],
            interval_columns="dt mode level result".split(),
            response_columns="dt mode elapsed ready level result".split(),
            result_columns="packet after_notice after_grant after_tick next_packet".split(),
            loss_columns="family level incoming_class remaining initial immediate after_one_tick settled packet".split(),
            interval=wait,
            response=response,
            loss=lost,
        ),
    )
    write("stack-windows-native.json", vm.receipt())
    print("PASS", len(wait) + len(response) + len(lost))


if __name__ == "__main__":
    main()
