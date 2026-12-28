"""Cross-check the seven scalar terms on a local actor and vary independent rank inputs."""

from itertools import product

from curves import by_key, interp
from guardians import amount
from lab import check, p32, u16, u32, write
from machine import STORE
from stock import GUARDS, lab, make, pieces
from water_loadout import context, series


def verify(vm, curve, threshold, roster):
    k, lv = roster[0]
    source = vm.guard[k]
    proto, level, main, bonus, subtotal, defense, result = vm.spirit_parts[0]
    first = next((j, v) for j, v in vm.guard.items() if u32(v, 0x38) == proto)
    key, row = first
    check(proto == u32(source, 0x38), "selected entity")
    coef = u16(vm.guard_lv[level], 0x14) if level < len(vm.guard_lv) else 0
    base = amount(u32(row, 0x54), u32(row, 0x58), coef)
    gate = int(interp(curve, threshold, matrix=False))
    flat = vm.val(STORE + 0x589C)
    check(
        [main, subtotal, bonus, result] == [flat + gate + base, gate + base, 0, flat + gate + base],
        ("local terms", key, level, threshold, base, gate, flat, vm.spirit_parts),
    )
    return [k, key, lv, level, threshold, flat, gate, base, result, defense]


def main():
    vm = lab()
    bag = pieces()
    curve = by_key(vm.ar, False)[0x2A1F]
    print("curve", curve[:4], curve[-2:], flush=True)
    cases = []

    def one(main=3, level=50, threshold=22, other=25, scalar=0, rank=None):
        vm.put(STORE + 0x589C, p32(scalar))
        roster = ((main, level), (465, other))
        ranks = ((main, rank), roster[1]) if rank is not None else None
        count = vm.spirit_heap.retired
        state = make(vm, bag, 31, 0, roster=roster, ranks=ranks, threshold=threshold)
        terms = verify(vm, curve, threshold, roster)
        contacts = None
        if threshold == 22 and (level in (25, 50) or rank is not None):
            context(vm)
            seq = series(vm, limit=3)
            contacts = seq["sums"][2]
        rec = [terms, other, state["summary"], contacts, vm.spirit_heap.retired - count]
        print(terms, other, rec[2][3:6], contacts, rec[-1], flush=True)
        return rec

    normal = one()
    for kwargs in (
        dict(rank=25),
        dict(level=25),
        dict(scalar=19),
        dict(other=50),
        dict(main=45, level=25),
        dict(main=45, level=50),
        dict(),
    ):
        cases.append(one(**kwargs))
    check(normal == cases[-1] and normal[0][-2] == 171, "full restoration")
    check(
        normal[0][8] == cases[3][0][8] and normal[2] == cases[0][2] == cases[2][2],
        "separate rank paths",
    )
    check(cases[2][0][8] == normal[0][8] + 19 and cases[2][3] == normal[3], "independent scalar")
    check(
        cases[0][0][-2] == cases[1][0][-2] and cases[1][2] != cases[0][2], "separate level channels"
    )
    table = []
    for k, level, gate in product(
        (3, 45), (1, 24, 25, 49, 50, 99, 100), (0, 1, 10, 21, 22, 23, 50, 99, 100)
    ):
        vm.put(STORE + 0x589C, p32(0))
        roster = ((k, level), GUARDS[1])
        state = make(vm, bag, 31, 0, roster=roster, threshold=gate)
        table.append(verify(vm, curve, gate, roster) + state["summary"][3:6])
    check(len(table) == 126, "rank matrix")
    print("matrix", len(table), len({q[8] for q in table}), flush=True)
    write(
        "spirit-attack.json",
        dict(
            scope="Temporary stat object in a synthetic local session with two level entries, ordinary player mode, no co-op or state F3. Independent registry and equipped levels are diagnostic controls. No cap or legal progression is inferred.",
            curve=curve,
            columns="selected first_match equipped_rank registry_rank threshold source_scalar threshold_curve base_growth total spirit_defense".split(),
            example_columns="terms secondary_rank actor_stats first_six_damage released".split(),
            baseline=normal,
            cases=cases[:-1],
            matrix_suffix="primary secondary defense".split(),
            matrix=table,
        ),
    )
    write("spirit-attack-native.json", vm.receipt())


if __name__ == "__main__":
    main()
