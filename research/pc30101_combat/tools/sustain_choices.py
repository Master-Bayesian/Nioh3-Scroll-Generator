"""Probe staged holds with the unmodified local primary selector and explicit input modes."""

from ki_cast import Agent, K
from ki_routes import bump, select
from lab import u16, write
from machine import Lab, f, q
from status_factory import permit
from sustain_edges import initialize
from sustain_profile import PLANS, i16, setup


def command(name):
    if name == "reaper" or name.startswith("ninja_water"):
        return {(1, 6)}
    if name == "soryu":
        return {(211, 6)}
    if "moushin" in name or "gouatsu" in name:
        return {(211, 0)}
    if "madspinner" in name:
        return {(1, 3)}
    return {(1, 0)}


def check_case(vm, r, ki, now, counter=0, end=True):
    vm.put(K + 0x14, f(ki))
    vm.queries = []
    vm.put(Agent + 0x258, q(counter))
    vm.put(Agent + 0x758, q(0))
    vm.put(Agent + 0x348, q(0))
    vm.put(Agent + 0xA8, q(int(end)))
    slot = select(vm, r, now)
    return [slot, bump(vm) if slot else None, vm.queries]


def timings(active, r):
    times = {0, 100}
    for t in r[3][0]:
        if u16(t) in active:
            for x in (i16(t, 12), i16(t, 14) + 1):
                if 0 <= x < 300:
                    times.add(x)
    return sorted(times)


def main():
    vm = Lab()
    initialize(vm)
    for a in (0x2B833DC, 0x182764, 0x32CD10):
        permit(vm, a)
    out = {}
    for name, (_, first, last, style) in PLANS.items():
        group = setup(vm, name)
        vm.transition_kind = vm.kind
        active = set(group) | ({25420} if "moushin" in name else set())
        vm.inputs = command(name)
        rows = []
        print("start", name, vm.inputs, flush=True)
        for a, r in group.items():
            if not any(u16(t) in active for t in r[3][0]):
                continue
            trials = []
            for now in timings(active, r):
                results = []
                for ki in (1.0, 0.0):
                    slot, cnt, queries = check_case(vm, r, ki, now)
                    results.append([slot, cnt, queries])
                trials.append([now, results])
            print(
                a,
                [[x[0]] + [v[0][1] if v[0] else None for v in x[1]] for x in trials],
                sorted(set(tuple(i) for x in trials for v in x[1] for i in v[2]))[:10],
                flush=True,
            )
            rows.append([a, trials])
        out[name] = rows
    write(
        "sustain-choices.json",
        dict(
            scope="Controlled end clocks. Local primary selector only. No motion duration, prequeued transition, hits or owner acceptance inferred.",
            rows=out,
        ),
    )
    write("sustain-choices-native.json", vm.receipt())


if __name__ == "__main__":
    main()
