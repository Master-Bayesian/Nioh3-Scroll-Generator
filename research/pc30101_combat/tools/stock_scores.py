"""Check every projection against the editor and run Water Sword on the same selected bytes."""

import json
import sys
from itertools import product
from time import monotonic

from cores import contribution
from lab import RECORDS, check, digest, write
from machine import ACTOR, STATE
from stock import ATTRS, CONTROL, GUARDS, PAIRS, lab, make, pieces
from water_loadout import context, profile, series


def witnesses(bag):
    r = json.loads((RECORDS / "owned-replay.json").read_bytes())
    check(r["source_sha256"] == digest(b"".join(bag)), "editor bag digest")
    check([list(row) for row in ATTRS] == r["attributes"], "points")
    by_case = {tuple(s[:3]): s[3:] for s in r["rows"]}
    check(
        len(by_case) == len(r["rows"]) == 384 and len({x[2] for x in r["baseline"]}) == 1,
        "witness coverage",
    )
    check(set(by_case) == set(product(range(2), range(32), range(6))), "enumeration")
    return by_case


def evaluate(vm, bag, expected, key, roster):
    attr, mask, pair = key
    state = make(vm, bag, mask, pair, attr, roster=roster)
    w = expected[key]
    check(w[0] == state["refs"] and w[1] == state["payload"], ("selection", key))
    check(sorted(w[2]) == sorted(state["keys"]), "editor and original eight core outputs")
    p = profile(vm)
    check(p[1] > 0 and p[8] == 1, "Ki and versatility")
    frozen = vm.peek(ACTOR + 0x590, 0x1EE8)
    extra = vm.val(STATE + 0x1B0)
    context(vm)
    result = series(vm)
    check(frozen == vm.peek(ACTOR + 0x590, 0x1EE8) and result["finished"], "finite route")
    hits = result["packets"]
    check(all(t[7] == p[4] for t in hits), "held weapon")
    damage = [t[12][2] for t in hits]
    check(sum(damage) == result["sums"][2], "ordered hit total")
    score = [damage[0], sum(damage[:6]), sum(damage)]
    return [
        *key,
        w[1],
        p[0],
        p[1],
        p[4],
        p[5],
        p[6],
        extra,
        state["common"],
        result["steps"][0][3],
        len(hits),
        *score,
        digest(bytes(t[0] for t in hits)),
        damage,
    ], result


def execute(roster, smoke):
    vm = lab(roster != CONTROL)
    vm.budget = json.loads((RECORDS / "reset-points.json").read_bytes())
    bag = pieces()
    expected = witnesses(bag)
    start = monotonic()
    rows = []
    probes = [(0, 0, 0), (1, 31, 5), (0, 11, 4), (1, 23, 2), (0, 0, 0)]
    for key in probes if smoke else sorted(expected):
        row, trial = evaluate(vm, bag, expected, key, roster)
        rows.append(row)
        if smoke or len(rows) == 1 or len(rows) % 32 == 0:
            print(
                "projection",
                len(rows),
                row[:3],
                row[4:16],
                round(monotonic() - start, 2),
                flush=True,
            )
    if smoke:
        check(rows[0] == rows[-1], "revisit")
        return
    check(len(rows) == 384, "complete")
    bykey = {tuple(x[:3]): x for x in rows}
    flat = [contribution(vm, b) for b in bag[17:20]]
    for i, mask in product(range(2), range(32)):
        head = bykey[i, mask, 0]
        for j, (a, b) in enumerate(PAIRS):
            row = bykey[i, mask, j]
            tie = bykey[i, mask, PAIRS.index((b, a))]
            check(row[4:] == tie[4:], "ordered pair combat parity")
            for col, k in ((6, 0), (7, 1)):
                shift = flat[a][k] + flat[b][k] - flat[0][k] - flat[1][k]
                check(
                    row[col] == head[col] + shift, ("core shift", col, head[col], row[col], shift)
                )
    for key in reversed(probes[1:]):
        row, _ = evaluate(vm, bag, expected, key, roster)
        check(row == bykey[key], "repeat after changing all axes")
    name = "stock-control" if roster == CONTROL else "stock-scores"
    write(
        name + ".json",
        dict(
            scope="Level 577 with 612 allocated points and stage input 4. Two fee-checked reset vectors, 32 physical armor choices and six ordered Yang pairs, fixed six Yin and off-page bow. No recovery, fixed receiver, guaranteed contacts, paid full route, no HP depletion. No player save.",
            roster=roster,
            flat=flat,
            reset=vm.budget["respec"][-2:],
            columns="allocation mask pair projection hp ki attack defense agility spirit_attack common cost contacts first six total path damage".split(),
            rows=rows,
        ),
    )
    write(name + "-native.json", vm.receipt())


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "main"
    check(mode in ("control", "smoke", "main", "check"), "mode")
    execute(CONTROL if mode in ("control", "smoke") else GUARDS, mode in ("smoke", "check"))
