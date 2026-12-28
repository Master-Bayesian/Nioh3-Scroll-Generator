"""Complete level-750 progression examples including independently assigned extra points."""

from extra_points import collect, prepare
from lab import check, write
from machine import PLAYER, STATE, STORE, Lab
from point_budget import packed
from reset_points import bind, fees, redistribute
from scene_weapons import load_record
from stock import GUARDS, lab, make, pieces
from water_loadout import context, series

PROFILES = ((155, 110, 70, 200, 150, 40, 60), (155, 140, 70, 170, 150, 40, 60))
START = [5, 5, 5, 6, 5, 5, 5]


def respec(profiles):
    vm = Lab()
    bind(vm)
    vm.allow(0x1FB61F6, 0x1FB6285, "reset from recorded floor")
    values, report = fees(vm)
    data = load_record("reset-points")
    check(report == data["fees"], "schedule identity")
    evidence = []
    for points in profiles:
        result = redistribute(vm, values, 4, 750, points, START)
        check(result == 1108347262400, "expense")
        evidence.append([4, 750, START, list(points), result])
    data["respec"] += evidence
    return data, vm.receipt()


def score(vm, bag, points, v, mask=31, pair=1, roster=GUARDS):
    check(all(0 <= n <= 1000 for n in v) and len(v) == 4, "extra amount")

    def extra(context):
        collect(context, v)

    t = make(vm, bag, mask, pair, roster=roster, allocation=points, collect_more=extra)
    check(
        vm.val(STORE + 0x10) == vm.val(PLAYER + 0x6A60) == 750
        and vm.peek(PLAYER + 0x94, 28) == packed(points),
        "progression",
    )
    p = t["summary"]
    plus = vm.val(STATE + 0x6C)
    r = vm.fp(STATE + 0x7A8)
    luck = vm.run(0x599700, rcx=STATE)
    context(vm)
    trial = series(vm)
    hits = trial["packets"]
    check(all(x[7] == p[4] + plus for x in hits), "offhand attack input")
    return [
        p[0],
        p[1],
        p[5],
        p[4],
        plus,
        r,
        luck,
        len(hits),
        hits[0][12][2],
        sum(t[12][2] for t in hits[:6]),
        trial["sums"][2],
    ]


def main():
    data, proof = respec(PROFILES)
    vm = lab()
    vm.budget = data
    prepare(vm)
    bag = pieces()
    runs = []
    for i, points in enumerate(PROFILES):
        rows = []
        for v in (
            (0, 0, 0, 0),
            (1000, 0, 0, 0),
            (0, 1000, 0, 0),
            (0, 0, 1000, 0),
            (0, 0, 0, 1000),
            (0, 999, 0, 0),
            (0, 995, 0, 0),
            (1000, 1000, 1000, 1000),
            (0, 0, 0, 0),
        ):
            r = score(vm, bag, points, v)
            print(i, v, r, flush=True)
            rows.append([v, r])
        base, hp, attack, regen, luck, a, b, full, again = [x[1] for x in rows]
        check(base == again and a == b, "reset and 995 to 999")
        check(
            base[-4:] == hp[-4:] == regen[-4:] == luck[-4:] and attack[-4:] == full[-4:],
            "ordinary no recovery",
        )
        check(
            hp[0] == base[0] + 500 and attack[4] == base[4] + 200 and luck[6] == base[6] + 100,
            "full extras",
        )
        check(
            full[1] == base[1] and full[3] == base[3] and full[-1] > base[-1],
            "damage through extra attack",
        )
        runs.append(rows[:-1])
    write(
        "endgame-points.json",
        dict(
            scope="Current full reset arithmetic at the level cap for progress input 4. Two checked 785-point vectors. Same owned weapons, cores, selected spirits and armor. Extra allotments supplied independently. No proof of acquisition or unlock. Full paid Water Sword with no regeneration or HP settlement.",
            points=data["respec"][-2:],
            columns="hp ki defense weapon separate_attack recovery luck contacts first six total".split(),
            rows=runs,
        ),
    )
    write("endgame-allocation-native.json", proof)
    write("endgame-points-native.json", vm.receipt())


if __name__ == "__main__":
    main()
