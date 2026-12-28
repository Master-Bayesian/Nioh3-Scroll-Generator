"""Isolate per-channel runtime adjustments from the panel and the tick-damage correction."""

from itertools import product

from lab import check, f32, p32, write
from machine import STATE, Lab, fl, q
from placed_enemy import CASES, A, prepare
from status_factory import permit
from vitals import bind

SLOTS = {0: 0, 1: 1, 2: 2, 22: 3, 3: 4, 4: 5, 6: 8, 23: 9, 25: 17}
REC = A + 0x12000
ENV = A + 0x14000
META = A + 0x15000


def main():
    vm = Lab()
    bind(vm)
    for a in (0x320754, 0x320A18, 0x320578, 0x2421DE8, 0x2421A68, 0x2311C90, 0x2311CC4, 0xD106C0):
        permit(vm, a)
    vm.put(ENV + 0x360, q(A))
    vm.put(META + 0x10, p32(1))
    results = []
    source = {}
    for loc, grade in product(CASES, [None, *range(10)]):
        vm.put(A + 0xB0, q(0))
        j, m, resolved_level, r, marker, v, s = prepare(vm, loc, grade=grade)
        vm.put(A + 0xB0, q(META))
        row = None if grade is None else vm.ar.rows(1258)[(28 if marker[5] else 38) + grade]
        primary = 0.0 if row is None else fl(f32(row, 20) / 100.0)
        secondary = 0.0 if row is None else fl(f32(row, 24) / 100.0)
        panel = vm.peek(STATE + 0x4C4, 24)
        for channel, slot in SLOTS.items():
            addr = STATE + 0x224 + 32 * slot
            before = vm.fp(addr)
            runtime = vm.fp(addr + 12)
            vm.put(REC, bytes(256))
            vm.put(REC + 0x48, q(ENV))
            vm.put(REC + 0x54, p32(channel))
            vm.run(0x320754, rcx=REC, rdx=addr)
            after = vm.fp(addr)
            applied = vm.fp(REC + 0x28)
            check(panel == vm.peek(STATE + 0x4C4, 24), ("panel", j, grade, channel))
            row_id = (*loc, channel)
            if grade is None:
                source[row_id] = [after, applied]
            off_a, off_b = source[row_id]
            check(
                [after, applied] == [fl(off_a + primary), fl(off_b + secondary)],
                (
                    "fields",
                    loc,
                    grade,
                    channel,
                    before,
                    runtime,
                    off_a,
                    off_b,
                    after,
                    applied,
                    primary,
                    secondary,
                ),
            )
            results.append(
                [
                    *loc,
                    grade,
                    channel,
                    slot,
                    before,
                    runtime,
                    after,
                    applied,
                    f32(panel, 4 * slot) if slot < 6 else None,
                ]
            )
        if grade in (None, 9):
            print("profile", loc, results[-9], results[-5], flush=True)
    write(
        "resistance-setup.json",
        dict(
            scope="One initialization for each named channel, four-difficulty placement role, no party or additional task modifier. A changed field alone does not determine a proc count.",
            columns="ordinal row grade channel slot source0 source12 stored0 record40 panel".split(),
            rows=results,
        ),
    )
    write("resistance-setup-native.json", vm.receipt())


if __name__ == "__main__":
    main()
