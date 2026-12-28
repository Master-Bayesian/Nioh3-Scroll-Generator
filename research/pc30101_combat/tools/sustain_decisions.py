"""Counterfactual primary transitions under explicit per-action input states."""

from itertools import product

from lab import write
from machine import Lab
from sustain_choices import (
    PLANS,
    check_case,
    command,
    initialize,
    permit,
    setup,
)

PROBES = [
    ("reaper", 0, 41),
    ("reaper", 1, 13),
    ("reaper", 2, 13),
    ("samurai_switchglaive_moushin", 0, 66),
    ("samurai_switchglaive_moushin", 1, 57),
    ("axe_gouatsu", 0, 11),
    ("axe_gouatsu", 1, 33),
    ("axe_madspinner_base", 0, 21),
    ("axe_madspinner_base", 1, 62),
    ("axe_madspinner_base", 2, 30),
    ("axe_madspinner_base", 7, 20),
    ("axe_madspinner_base", 11, 18),
    ("talons_ranretsu_base", 0, 16),
    ("talons_ranretsu_base", 1, 50),
    ("talons_ranretsu_base", 2, 4),
    ("uzushio", 0, 12),
    ("uzushio", 1, 12),
    ("soryu", 0, 45),
    ("soryu", 1, 55),
    ("ninja_water_sword_base", 2, 31),
    ("ninja_water_sword_base", 6, 31),
]


def init(vm):
    initialize(vm)
    for a in (0x2B833DC, 0x182764, 0x32CD10):
        permit(vm, a)


def main():
    vm = Lab()
    init(vm)
    out = []
    last = None
    for name, step, now in PROBES:
        if last != name:
            rows = setup(vm, name)
            vm.transition_kind = vm.kind
            last = name
        a = PLANS[name][1] + step
        r = rows[a]
        answers = []
        for end, input_on, alive in product((False, True), (False, True), (True, False)):
            vm.inputs = command(name) if input_on else set()
            slot, cnt, queries = check_case(vm, r, float(alive), now, 0, end)
            answers.append(slot[:2] if slot else [None, None])
        print(a, " ".join(str(x[1]) for x in answers), flush=True)
        out.append([name, a, now, answers])
    write(
        "sustain-decisions.json",
        dict(
            scope="Each cell holds one command predicate or none and a supplied end bit. These boundary probes are separate from input timing and animation progress.",
            rows=out,
        ),
    )
    write("sustain-decisions-native.json", vm.receipt())


if __name__ == "__main__":
    main()
