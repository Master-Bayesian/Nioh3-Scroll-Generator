"""Current Arts Proficiency producer, weight table, release filter, clock and skill/class pair."""

from collections import Counter
from itertools import product

from lab import check, p16, p32, u32, write
from machine import ACTOR, BANK, Lab, f, q
from names import skills
from polish import (
    FLASH,
    IAI,
    OBJ,
    PARAM,
    arm,
    begin,
    build_case,
    commit,
    configure,
    lifecycle,
    step,
    tick,
    transition,
)
from status_factory import pointer

LONG = (295, 356, 344, 455, 493, 472, 443, 430, 431, 47, 176, 300, 295)
FAMILY = 0x1909


def before(vm, j=295):
    p, h = vm.sk[j][:2]
    reply = commit(vm, p, h[0])
    check(reply["active"] and reply["constructed"] == 1 and not reply["keys"], "fresh state")
    return reply


def all_weights(vm):
    labels = skills(vm.ar, vm.rules)
    seen = {}
    for secret in (0, 1):
        begin(vm, False, secret)
        before(vm)
        for k, data in vm.rules.items():
            vm.put(PARAM + 0xDC, p32(k))
            ok = vm.run(0x18BC18, rcx=PARAM) & 255
            check(
                ok
                == int(
                    (bool(u32(data, 0x1C) & 0x400) and data[0xB9] == 0) or k in (0x457F, 0x8677)
                ),
                ("gate", k, data[0xB9], ok),
            )
            if k not in seen:
                seen[k] = [
                    hex(k),
                    labels["zh"].get(k),
                    labels["en"].get(k),
                    data[0xB9],
                    hex(u32(data, 0x1C)),
                    ok,
                    data[0xC0],
                ]
            check(seen[k][5] == ok, "membership")
            old = pointer(vm, OBJ + 0x98)
            vm.put(old, q(old) * 3)
            vm.put(OBJ + 0xA0, q(0))
            rows = transition(vm, (k, FAMILY), (IAI if k != IAI else FLASH, FAMILY), dispatch=True)
            expected = data[0xC0] if secret else 1
            check(
                rows == ([(k, FAMILY, float(expected))] if k else []),
                ("weight", hex(k), rows, expected),
            )
            seen[k].append(rows[0][2] if k else None)
    hist = Counter(x[6] for x in seen.values())
    controls = []
    for signed, bit in product((0, 1), (0, 1)):
        vm.put(PARAM + 0xDC, p32(0x80000000 * signed | IAI))
        vm.put(PARAM + 0xF8, p32(bit << 21))
        result = vm.run(0x18BC18, rcx=PARAM) & 255
        check(result == (bit if signed else 1), "high bit")
        controls.append([signed, bit, result])
    check(
        len(seen) == 1191 and hist == {1: 1173, 2: 1, 0: 17} and seen[FLASH][6] == 2, "weight table"
    )
    print("lookup", len(seen), hist, sum(t[5] for t in seen.values()), flush=True)
    return dict(
        columns=[
            "key",
            "zh",
            "en",
            "branch",
            "flags",
            "eligible",
            "slot_c0",
            "without_secret",
            "with_secret",
        ],
        controls=controls,
        counts=dict(hist),
        eligible=sum(t[5] for t in seen.values()),
        rows=list(seen.values()),
    )


def clocks(vm):
    out = []
    for secret, bonus in product((0, 1), (0.0, 0.25, -0.25)):
        begin(vm, False, secret)
        vm.put(BANK + 0x8C4, f(bonus))
        a = before(vm)
        full = (60.0 if secret else 50.0) * (1 + max(0.0, bonus))
        check(a["timer"] == full, ("timer", secret, bonus, a))
        rows = [tick(vm, 1.0), tick(vm, full, 13), tick(vm, 1.0, 13), tick(vm, 1.0, 13)]
        check(
            [r[3] for r in rows] == [full, 0.0, -1.0, -1.0]
            and [r[6] for r in rows] == [False, False, False, True],
            ("clock", rows),
        )
        check(all(v[-3:] == [1, True, 1] for v in rows), "retention")
        flags = [lifecycle(vm, i) for i in (1, 0)]
        check(flags == [[1, 0, False, True, 0, 1], [0, 1, True, False, 1, 0]], ("release", flags))
        out.append(dict(secret=secret, bonus=bonus, full=full, ticks=rows, match=flags))
        vm.put(BANK + 0x8C4, f(0.0))
    return out


def triggers(vm):
    results = []
    for n in (0.0, 99.0, 100.0):
        for role in (0, -1):
            for physical, elemental in ((170, 100), (0, 100), (0, 0), (-1, 0), (1, 0)):
                begin(vm, False, 1, meter=n)
                vm.put(ACTOR + 0xAB94, p32(role & 0xFFFFFFFF))
                p, h = vm.sk[295][:2]
                row = bytearray(h[0])
                row[0x10:0x14] = p16(physical & 65535) + p16(elemental)
                r = commit(vm, p, bytes(row))
                results.append(
                    [
                        n,
                        role,
                        physical,
                        elemental,
                        r["activation_path"],
                        r["constructed"],
                        r["active"],
                    ]
                )
    print("triggers", results[-10:], flush=True)
    return results


def pairs(vm):
    out = []
    for signed in (-1, 0, 1, 0x1909, 0x4E6):
        begin(vm, False)
        before(vm)
        first = transition(vm, (IAI, FAMILY), (IAI, signed), True)
        second = transition(vm, (IAI, FAMILY), (FLASH, signed), True)
        last = transition(vm, (IAI, FAMILY), (FLASH, 1), True)
        check(
            len(first) == int(FAMILY != signed) and len(second) == len(last) == 1,
            ("pairs", signed, first, second, last),
        )
        out.append([signed, len(first), len(second), len(last)])
    events = []
    for j, k in product((295, 356), (0x1909, 0x4E6)):
        begin(vm, False)
        step(vm, 295)
        b = step(vm, j, kind=k)
        events.append(
            [
                j,
                k,
                b["transition"],
                b["requested"],
                b["keys"],
                b["packet"]["art"],
                b["packet"]["kind"],
            ]
        )
    print("pairs", events, flush=True)
    return dict(handler=out, actions=events)


def main():
    vm = Lab()
    configure(vm)
    arm(vm)
    from status_factory import permit

    permit(vm, 0x210890)
    build_case(vm, passive=False)
    gates = triggers(vm)
    cases = pairs(vm)
    times = clocks(vm)
    w = all_weights(vm)
    write(
        "arts-state.json",
        dict(
            scope="Native list, direct callbacks and action transitions. Clock tested on retained local objects, no elapsed-seconds inference.",
            timers=vm.times,
            parameters=[t if t < 0x80000000 else t - 0x100000000 for t in vm.arts_parameters],
            ticks=[
                "eligible",
                "step",
                "before",
                "after",
                "decrement",
                "refresh",
                "request",
                "valid",
                "listed",
                "flag50",
            ],
            filter=[
                "flag50",
                "accepted",
                "deactivation",
                "listed",
                "destruction_requests",
                "node_count",
            ],
            activation=["meter", "role", "physical", "elemental", "reached", "made", "active"],
            controls=gates,
            clock=times,
            weights=w,
            pairs=cases,
        ),
    )
    print("arts state", len(gates), len(cases["actions"]), len(times), w["eligible"], flush=True)


if __name__ == "__main__":
    main()
