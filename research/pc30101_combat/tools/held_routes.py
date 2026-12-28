"""Check the primary continuation and end choice against each sampled hold after payment."""

from itertools import product

from lab import check, p16, write
from machine import STATE, STORE, Lab
from passive_skills import setskill
from scene_weapons import load_record
from status_factory import pointer
from sustain_choices import PLANS, Agent, check_case, command, setup
from sustain_decisions import init


def install(vm, name, upgraded=True, assigned=True, stance=2):
    vm.stance = stance
    vm.transition_kind = vm.kind
    vm.inputs = set() if "madspinner" in name else command(name)
    key = 0
    if "madspinner" in name:
        key = 0x809B
    if "ninja_water" in name:
        key = 0x0FBF
    if name == "reaper":
        key = 0x9D10
        family = vm.run(0x31AD98, rcx=vm.kind) & 0xFFFFFFFF
        pos = vm.run(0x31AE74, rcx=stance) & 0xFFFFFFFF
        check(family == 6 and pos == stance, "stance table")
        vm.put(STORE + 0x7D0 + 512 * family + 2 * pos, p16(key if assigned else 0))
        check(
            (vm.run(0x318260, rcx=STATE, rdx=family, r8=pos, r9=key) & 255) == int(assigned),
            "assigned",
        )
    setskill(vm, key, enabled=int(upgraded))
    actor = pointer(vm, pointer(vm, Agent + 0xE0) + 0x3A0)
    check(actor and not vm.val(actor + 0x188) & 2, ("controller", hex(actor)))


def clock(name, offset, value):
    if name == "reaper":
        return 41 if not offset else 13
    if "ninja_water" in name:
        return 43 if not offset else 15 if offset % 2 else 31
    if "moushin" in name:
        return 66 if not offset else 40 if value <= 0 else 57
    if "madspinner" in name:
        return 21 if not offset else 60
    if name == "axe_gouatsu":
        return 11 if not offset else 33
    if name == "soryu":
        return 45 if not offset else 100
    return 100


def chosen(vm, row, ki, now, counter=0, end=True):
    slot, cnt, _ = check_case(vm, row, ki, now, counter, end)
    return [slot[0], slot[1], cnt, int(slot[2])] if slot else [None] * 4


def verify(vm, name, rows, phases):
    install(vm, name)
    first = PLANS[name][1]
    counter = 0
    trace = []
    for i, p in enumerate(phases):
        key = p[0]
        balance = p[10]
        nxt = (
            phases[i + 1][0]
            if i < len(phases) - 1
            else 2
            if name == "reaper"
            else 25420
            if "moushin" in name
            else None
        )
        if nxt is None:
            break
        when = clock(name, key - first, balance)
        end = not ("moushin" in name and when == 40)
        slot = chosen(vm, rows[key], balance, when, counter, end)
        check(slot[1] == nxt, ("route", name, i, key, balance, counter, when, nxt, slot))
        trace.append([key, balance, when, counter, int(end), *slot])
        counter = slot[2]
    return trace


def controls(vm):
    out = []
    for name in PLANS:
        rows = setup(vm, name)
        first = PLANS[name][1]
        for offset, r in enumerate(rows.values()):
            if offset >= (
                12
                if "madspinner" in name
                else len(rows) - (0 if name == "reaper" or "moushin" in name else 1)
            ):
                break
            install(vm, name)
            cases = []
            for level, down in product((1, 0, -1), (True, False)):
                vm.inputs = command(name) if down != ("madspinner" in name) else set()
                when = clock(name, offset, level)
                result = chosen(vm, r, level, when)
                cases.append([level, int(down), when, *result])
            out.append([name, first + offset, cases])
        print(
            "matrix",
            name,
            *[s[1:] for s in [[p[1], *[q[4] for q in p[2]][:4]] for p in out if p[0] == name]],
            flush=True,
        )
    return out


def main():
    vm = Lab()
    init(vm)
    baseline = load_record("sustain-runs")["rows"]
    traces = {}
    for name in PLANS:
        rows = setup(vm, name)
        phases = baseline[name]["phases"]
        trace = verify(vm, name, rows, phases)
        print(name, len(trace), trace[0], trace[-1], flush=True)
        traces[name] = trace
    probes = controls(vm)
    write(
        "held-routes.json",
        dict(
            scope="One supplied held command predicate or suppressed release predicate. Primary selection after each sampled payment interval. Explicit clocks and end flags, no claim of animation, collision or natural input.",
            columns="action Ki now counter end edge destination after fallback".split(),
            traces=traces,
            probes=probes,
        ),
    )
    write("held-routes-native.json", vm.receipt())


if __name__ == "__main__":
    main()
