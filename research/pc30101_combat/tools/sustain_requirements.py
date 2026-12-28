"""Retain candidate transition inputs for the current action route tests."""

from itertools import product

from lab import digest, u16, u32, write
from machine import Lab
from motion_source import i16
from passive_skills import setskill
from sustain_choices import PLANS, check_case, command, setup
from sustain_decisions import PROBES, init


def main():
    vm = Lab()
    init(vm)
    out = []
    for name, (_, first, last, style) in PLANS.items():
        rows = setup(vm, name)
        vm.transition_kind = vm.kind
        tags = {u16(t, 0x3C) for a, r in rows.items() for t in r[3][0] if u16(t) in rows}
        print(name, [hex(x) for x in tags], flush=True)
        info = []
        for a, r in rows.items():
            p = r[0]
            edges = []
            for j, t in zip(r[4][1], r[3][0]):
                if (
                    u16(t) in rows
                    or (name == "reaper" and u16(t) < 10)
                    or ("moushin" in name and 25410 <= u16(t) < 25800)
                ):
                    edges.append(
                        [
                            j,
                            u16(t),
                            i16(t, 12),
                            i16(t, 14),
                            i16(t, 16),
                            i16(t, 18),
                            t[22],
                            t[25],
                            u16(t, 32),
                            hex(u16(t, 60)),
                            hex(u32(t, 72)),
                            digest(t),
                        ]
                    )
            info.append([a, i16(p, 236), edges])
        out.append([name, info])
        for step in range(last - first + 1):
            if not any(s == name and j == step for s, j, _ in PROBES):
                continue
            r = rows[first + step]
            now = next(t for s, j, t in PROBES if name == s and j == step)
            inputs = command(name)
            if "madspinner" in name:
                inputs = set()
            vm.inputs = inputs
            answers = {}
            for skill, n in product(sorted({0, *tags} - {65535}), (0, 1, 2, 8)):
                setskill(vm, skill)
                slot, cnt, _ = check_case(vm, r, 1.0, now, n, False)
                answers.setdefault(tuple(slot[:2]) if slot else (), []).append((hex(skill), n))
            print(first + step, [(a, b[0]) for a, b in answers.items()], flush=True)
            setskill(vm, None)
    write(
        "sustain-requirements.json",
        dict(
            scope="Local transition conditions in the ordinary primary list. Final column identifies the transition by SHA-256.",
            rows=out,
        ),
    )
    write("sustain-requirements-native.json", vm.receipt())


if __name__ == "__main__":
    main()
