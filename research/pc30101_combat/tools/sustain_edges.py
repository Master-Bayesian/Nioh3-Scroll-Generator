"""Resolve local primary transition records for the staged actions."""

from ki_cast import K, admit, controls, split_binding
from ki_routes import configure_routes
from lab import check, digest, u16, u32, write
from machine import BANK, Lab, f
from status_factory import permit
from sustain_profile import PLANS, VECTOR, setup


def initialize(vm):
    configure_routes(vm)
    permit(vm, 0x32DF78)
    vm.buffer(VECTOR, 0x20000)
    vm.resources = split_binding()[2]
    controls(vm)
    vm.blank = vm.peek(BANK, 0xC00)


def main():
    vm = Lab()
    initialize(vm)
    out = {}
    for name, (_, first, last, style) in PLANS.items():
        group = setup(vm, name)
        vm.transition_kind = vm.kind
        active = set(group)
        rows = []
        for a, r in group.items():
            p, h, ex, trans, g, _, _ = r
            for j, t in zip(g[1], trans[0]):
                b = u16(t)
                if b not in active and b != 25420:
                    continue
                results = []
                for cur in (1.0, 0.0, -1.0):
                    vm.put(K + 0x14, f(cur))
                    idx, passed, normal = admit(vm, t)
                    check(
                        vm.cast_rows[idx][-1] == b,
                        ("destination", a, b, idx, vm.cast_rows[idx][-1]),
                    )
                    results.append([passed, normal])
                rows.append([a, b, j, u32(t, 0x48), digest(t[:32]), results])
        print(
            name,
            len(rows),
            [[v[0], v[1], v[2], v[3], "".join(str(x[0]) for x in v[5])] for v in rows[:5]],
            flush=True,
        )
        out[name] = rows
    write(
        "sustain-edges.json",
        dict(
            scope="Declared primary local transitions and ordinary Ki gate. No input priority or destination commitment claim.",
            columns="source destination transition flags prefix_sha256 accept_at_positive_zero_negative".split(),
            rows=out,
        ),
    )
    write("sustain-edges-native.json", vm.receipt())


if __name__ == "__main__":
    main()
