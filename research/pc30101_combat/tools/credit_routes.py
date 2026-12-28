"""Price a finite menu of generated variations with the actual source, capacity and hit clocks."""

import json

from channel_credit import PLANS, Channel, create, create_vm, extract, replay
from credit_gear import records
from credit_stacking import choose, skill
from ignition import BALANCE, status
from lab import check, digest, write
from sf_source import bind, capacity, copy, support

CANDIDATES = {
    "base": (0, 0, 0, 0, 0, 0),
    "damage": (1, 1, 1, 1, 1, 1),
    "specific": (2, 2, 2, 2, 2, 2),
    "generic": (3, 3, 3, 3, 3, 3),
    "mixed": (1, 3, 1, 2, 3, 0),
    "armor": (0, 0, 1, 2, 3, 0),
}
SCENARIOS = (((741, 4), 0, 0), ((741, 4), 1180, 0), ((741, 4), 1180, 1), ((34, 40), 0, 0))


class Ready(Channel):
    def __init__(self, profile, progression, learned):
        super().__init__(profile)
        self.source = progression
        self.learned = learned

    def bind(self, vm):
        super().bind(vm)
        copy(vm, [0, self.source] + [0] * 7)
        self.cap = capacity(vm)
        check(self.cap[:2] == [5 * self.learned, self.source], ("capacity", self.cap))
        vm.run(0x9A8B40, rcx=BALANCE, xmm1=float(self.cap[-1]))
        check(status(vm)[:2] == [self.cap[-1]] * 2, "full gauge")


def series(vm, plan, profile, progression, learned, picks):
    expected = choose(vm, vm.bindings[plan][1], picks)
    test = Ready(profile, progression, learned)
    z = replay(vm, plan, test, initial=0.0, collect_more=lambda v: skill(v, learned))
    check(z["initial_grades"] == expected, ("matching gear", picks, z["initial_grades"], expected))
    check(z["setup"][1] and z["steps"][0]["before"][0] == test.cap[-1], "active at capacity")
    check(all(row["channel"][3]["grades"] == expected for row in z["steps"]), "grade retention")
    return dict(
        inventory=z["setup"][-1],
        attack=z["setup"][-3],
        grades=expected,
        ki=z["ki"],
        payments=z["payments"],
        capacity=test.cap[-1],
        score=z["total"],
        hits=z["hits"],
        procs=z["procs"],
        frames=z["frames"],
        trace=digest(
            json.dumps(z["steps"], sort_keys=True, separators=(",", ":"), allow_nan=False).encode()
        ),
        steps=[
            [
                x["gap"],
                x["before"][0],
                x["payment"][2],
                x["credited"][0],
                x["output"][2],
                x["channel"][1][1],
                x["channel"][1][3],
                x["channel"][0][0] == 1,
            ]
            for x in z["steps"]
        ],
    )


def main():
    vm = bind(support(create_vm()))
    records(vm)
    stage = create()
    results = {}
    for plan in PLANS:
        cases = []
        for loc, progression, learned in SCENARIOS:
            profile = extract(stage, loc, 565 if loc == (741, 4) else 0)
            rows = {
                name: series(vm, plan, profile, progression, learned, picks)
                for name, picks in CANDIDATES.items()
            }
            order = sorted(rows, key=lambda name: -rows[name]["score"])
            print(
                "score",
                plan,
                loc,
                progression,
                learned,
                [(name, rows[name]["score"], rows[name]["procs"]) for name in order],
                flush=True,
            )
            check(len({v["inventory"] for v in rows.values()}) == len(rows), "unique")
            if cases:
                check(
                    all(
                        v["inventory"] == cases[0]["rows"][k]["inventory"] for k, v in rows.items()
                    ),
                    "same candidates",
                )
            cases.append(
                dict(loc=loc, progression=progression, learned=learned, rows=rows, order=order)
            )
        check(all(case["order"][0] == "generic" for case in cases), "finite winner")
        check(all(not z["procs"] for z in cases[-1]["rows"].values()), "other placement")
        check(
            [case["rows"]["generic"]["score"] for case in cases]
            == ([9455, 12398, 12398, 1599] if plan == PLANS[0] else [15005, 16164, 16193, 6203]),
            "integrated controls",
        )
        results[plan] = cases
    write(
        "credit-routes.json",
        dict(
            scope="Each route uses its own generated primary. Within a route identities stay fixed across targets and progression inputs. Candidate labels describe selected equipment, including all collateral rolls. Held from full, guaranteed coated hits and nominal accepted-contact gaps. No stage drop or player skill claim.",
            candidates=CANDIDATES,
            columns="gap before paid credited damage buildup proc active_before".split(),
            rows=results,
        ),
    )
    write("credit-routes-native.json", vm.receipt())
    write("route-placements-native.json", stage.receipt())
    print("PASS", sum(len(r["rows"]) for cases in results.values() for r in cases))


if __name__ == "__main__":
    main()
