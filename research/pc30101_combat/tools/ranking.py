"""Independent enumerator for the finite inventory branches, including exact ties and floors."""

import json
from itertools import product

from lab import RECORDS, check, digest, write


def identity(row):
    return tuple(row[:3])


def order(rows, index, floor=0, hp=0):
    eligible = [r for r in rows if r[7] >= floor and r[4] >= hp]
    ordered = sorted(eligible, key=lambda r: (-r[index], *identity(r)))
    best = ordered[0][index] if ordered else None
    ties = [list(identity(r)) for r in ordered if r[index] == best]
    return dict(
        min_defense=floor,
        min_hp=hp,
        eligible=len(eligible),
        best=best,
        ties=ties,
        rejected=len(rows) - len(eligible),
        top=ordered[0][:16] if ordered else None,
    )


def check_stream(rows, index, floor, hp, gold):
    for seq in (rows, reversed(rows), rows[217:] + rows[:217]):
        best = None
        choices = []
        n = 0
        for r in seq:
            if r[4] < hp or r[7] < floor:
                continue
            n += 1
            if best is None or r[index] > best:
                best = r[index]
                choices = []
            if best == r[index]:
                choices.append(list(identity(r)))
        check(
            n == gold["eligible"] and best == gold["best"] and sorted(choices) == gold["ties"],
            "reordered stream",
        )


def proof(name, witness):
    raw = (RECORDS / f"{name}.json").read_bytes()
    table = json.loads(raw)
    rows = table["rows"]
    check(
        len(rows) == 384
        and {identity(r) for r in rows} == set(product(range(2), range(32), range(6))),
        "complete domain",
    )
    for r in rows:
        a, m, p = identity(r)
        proof = witness[a, m, p]
        check(proof[4] == r[3] and len(set(proof[3])) == 20, "projected bytes")
        check(
            len(r[17]) == r[12] and [r[17][0], sum(r[17][:6]), sum(r[17])] == r[13:16],
            "contact aggregation",
        )
        check(all(v > 0 and int(v) == v for v in r[17]), "positive integral damage")
        check(r[12] in (42, 46, 48, 52) and r[5] == [1149, 1247][a], "capacity")
        tie = (a, m, [2, 4, 0, 5, 1, 3][p])
        check(
            proof[4] != witness[tie][4] and sorted(proof[5]) == sorted(witness[tie][5]),
            "permutation is physical",
        )
    points = sorted({v[7] for v in rows})
    branches = []
    for floor in range(points[0], points[-1] + 2):
        candidate = order(rows, 15, floor)
        check_stream(rows, 15, floor, 0, candidate)
        if not branches or branches[-1]["ties"] != candidate["ties"]:
            branches.append(candidate)
    score = {}
    for field, index in (("attack", 6), ("first", 13), ("six", 14), ("held", 15)):
        result = order(rows, index)
        check_stream(rows, index, 0, 0, result)
        score[field] = result
    check(score["first"]["ties"] == score["six"]["ties"] == [[0, 31, 1], [0, 31, 4]], "opening set")
    check(
        score["held"]["ties"] == [[1, 31, 1], [1, 31, 4]] and len(score["attack"]["ties"]) == 64,
        "held reversal",
    )
    check(
        [score[k]["best"] for k in ("first", "six", "held")]
        == ([891, 4345, 40973] if name == "stock-scores" else [869, 4237, 39938]),
        "original score",
    )
    check(
        (branches[-1]["eligible"], branches[-1]["best"], branches[-1]["ties"]) == (0, None, []),
        "no silent constraint relaxation",
    )
    health = order(rows, 15, hp=5200)
    check_stream(rows, 15, 0, 5200, health)
    check(health["eligible"] == (372 if name == "stock-scores" else 0), "HP threshold")
    mixed = order(rows, 15, points[-1], max(r[4] for r in rows))
    check_stream(rows, 15, mixed["min_defense"], mixed["min_hp"], mixed)
    check(mixed["eligible"] == 0, "joint infeasible")
    sets = {(r[0], r[12]) for r in rows}
    bins = [[a, n, sum(x[0] == a and x[12] == n for x in rows)] for a, n in sorted(sets)]
    distinct = {tuple(r[17]) for r in rows}
    for k in ("first", "held"):
        print(name, k, score[k]["ties"], score[k]["top"][4:], flush=True)
    print("floors", [(b["min_defense"], b["eligible"], b["best"]) for b in branches], flush=True)
    return dict(
        roster=table["roster"],
        source=digest(raw),
        combinations=len(rows),
        contacts=sum(r[12] for r in rows),
        distinct_sequences=len(distinct),
        bins=bins,
        score=score,
        defense_frontier=branches,
        hp_floor=health,
        infeasible=mixed,
        coverage=[points[0], points[-1] + 1],
    )


def main():
    all_cases = json.loads((RECORDS / "owned-replay.json").read_bytes())
    witness = {identity(row): row for row in all_cases["rows"]}
    out = {n: proof(n, witness) for n in ("stock-control", "stock-scores")}
    check(all(t["contacts"] == 18768 for t in out.values()), "history length")
    write(
        "ranking.json",
        dict(
            scope="Exhaustive within the stated synthetic inventory and two supplied allocations. Order ties retained. No global optimizer bound, legality, landing probability or progression inference.",
            columns="allocation mask pair projection hp ki attack defense agility spirit_attack common cost contacts first six total".split(),
            inputs=digest((RECORDS / "owned-replay.json").read_bytes()),
            rows=out,
        ),
    )


if __name__ == "__main__":
    main()
