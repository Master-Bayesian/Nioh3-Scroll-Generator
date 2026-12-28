"""Separate a generated roll's Ki, active-skill damage and threshold-credit effects."""

from credit_routes import (
    CANDIDATES,
    PLANS,
    Ready,
    bind,
    choose,
    create,
    create_vm,
    extract,
    records,
    replay,
    support,
)
from lab import check, i32, p32, write
from machine import BANK, f
from scene_weapons import load_record


class Intervention(Ready):
    def __init__(self, profile, mask, phase):
        super().__init__(profile, 0, 0)
        self.mask = mask
        self.phase = phase

    def bind(self, vm):
        super().bind(vm)
        self.raw = [
            i32(vm.peek(BANK + 0x69C, 4)),
            vm.fp(BANK + 0x1BC),
            vm.fp(BANK + 0x59C),
            vm.fp(BANK + 0x7F0),
        ]
        if self.phase:
            for offset in self.phase:
                vm.put(BANK + offset, p32(8))
        elif self.mask >= 0:
            check(
                self.raw[0] == 8 and self.raw[1] > 0 and self.raw[2] > 0,
                ("selected modifiers", self.raw),
            )
            if self.mask & 1:
                vm.put(BANK + 0x69C, p32(0xFFFFFFFF))
            if self.mask & 2:
                vm.put(BANK + 0x1BC, f(0.0))
            if self.mask & 4:
                vm.put(BANK + 0x59C, f(0.0))


def main():
    vm = bind(support(create_vm()))
    records(vm)
    stage = create()
    p = extract(stage, (741, 4), 565)
    cases = load_record("credit-routes")["rows"]
    rows = {}
    for plan in PLANS:
        code = vm.bindings[plan][1]
        choose(vm, code, CANDIDATES["generic"])
        tests = []
        for mask in range(8):
            c = Intervention(p, mask, None)
            z = replay(vm, plan, c, initial=0.0)
            tests.append(
                [mask, c.raw, z["hits"], z["total"], z["procs"], z["payments"], z["setup"][-1]]
            )
        ref = cases[plan][0]["rows"]["generic"]
        check(
            all(x[-1] == ref["inventory"] for x in tests) and tests[0][3] == ref["score"],
            "same equipment",
        )
        print(plan, tests[0][1], [(r[0], r[2], r[3]) for r in tests], flush=True)
        choose(vm, code, CANDIDATES["base"])
        windows = []
        for offsets in (
            (),
            (0x600,),
            (0x688,),
            (0x674,),
            (0x680,),
            (0x680, 0x674, 0x688, 0x69C, 0x600),
        ):
            c = Intervention(p, -1, offsets)
            z = replay(vm, plan, c, initial=0.0)
            indices = [i + 1 for i, r in enumerate(z["steps"]) if r["channel"][3]["extra"] > 0]
            print(
                "window", list(map(hex, offsets)), z["procs"], indices[:2], len(indices), flush=True
            )
            windows.append([list(map(hex, offsets)), z["procs"], indices, z["total"]])
        n = 18 if plan == PLANS[0] else 12
        hits = 44 if plan == PLANS[0] else 50
        check(
            windows[1][2] == list(range(n + 1, hits + 1)) and windows[2][2] == [n],
            "active and threshold windows",
        )
        check(
            windows[0][2] == []
            and windows[3][2] == windows[4][2] == windows[5][2] == list(range(1, hits + 1)),
            "ordinary awards",
        )
        check(all(x[2] == hits + (0 if x[0] & 2 else 4) for x in tests), "cost horizon")
        check(
            [r[3] for r in tests]
            == (
                [9455, 9347, 8840, 8732, 8751, 8645, 8195, 8089]
                if plan == PLANS[0]
                else [15005, 14955, 13915, 13865, 13645, 13594, 12657, 12606]
            ),
            "ablations",
        )
        rows[plan] = dict(controls=tests, windows=windows)
    write(
        "credit-controls.json",
        dict(
            scope="Conditional interventions on one fixed generated inventory, independent of available rerolls. Mask bits suppress generic proc credit, skill Ki savings and skill damage. Timing controls supply grade eight independently on the unmodified baseline.",
            columns="disable_mask raw hits total procs payments inventory".split(),
            windows="grade_fields crossings contacts_with_extra total".split(),
            rows=rows,
        ),
    )
    write("credit-controls-native.json", vm.receipt())
    write("credit-control-placements-native.json", stage.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
