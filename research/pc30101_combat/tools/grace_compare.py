"""Rank the same three generated sets across every observed prefix and the full weight simplex."""

from collections import Counter
from itertools import accumulate

from compare_stock import WEIGHTS, totals
from lab import check, write
from scene_weapons import load_record


def winners(column):
    return [i for i, x in enumerate(column) if x == max(column)]


def compare(cases):
    matrix = {i: [case["totals"][i] for case in cases] for i in range(3)}
    counts = Counter()
    samples = []
    for a in range(101):
        for b in range(101 - a):
            w = (a, b, 100 - a - b)
            points = [sum(x * y for x, y in zip(v, w, strict=True)) for v in matrix.values()]
            other = totals(dict(reversed(list(matrix.items()))), w)
            check(all(other[i] == points[i] for i in matrix), "reverse float replay")
            pick = winners(points)
            if w in WEIGHTS:
                samples.append([w, points, pick])
            counts[tuple(pick)] += 1
    check(sum(counts.values()) == 5151, "full integer sweep")
    return dict(scores=matrix, choices=sorted(counts.items()), samples=samples)


def main():
    cases = load_record("grace-routes")["rows"]
    builds = {}
    summary = []
    for row in cases:
        columns = []
        for i, g in enumerate(row["runs"]):
            check(
                g["build"] == builds.setdefault(i, g["build"]) and g["build"][0] == i,
                "fixed identity",
            )
            x = g["steps"]
            check(len(x) == 17 and [z[0] for z in x] == list(range(1, 18)), "complete prefix")
            check(
                all(z[6][2] == z[6][0] + z[6][1] and z[6][2] == int(z[6][2]) for z in x),
                "unrounded sum",
            )
            check(all(z[5] == row["water"] for z in x), "coating availability")
            check(all(x[j][1] == x[j - 1][12] for j in range(1, 17)), "level carried forward")
            expected = [0] * 17
            if i == 0 and not row["deflect"]:
                expected = [0] + [1 + j // (1 + 180 // row["spacing"]) for j in range(16)]
            if i == 1 and row["deflect"]:
                expected = [min(9, j) for j in range(17)]
                check(all(z[7] == 0 and z[8] == 8 for z in x), "fresh guard response")
            check([z[2] for z in x] == expected, ("stack sequence", i, expected))
            actual = [z[0] for z in x if z[10][3]]
            target = [13 if i == 2 else 15] if row["loc"] == [741, 4] and row["water"] else []
            check(actual == target, "proc timing")
            check(all((z[3] == 1) == bool(target and z[0] > target[0]) for z in x), "next contact")
            columns.append(list(accumulate(int(z[6][2]) for z in x)))
        prefixes = list(map(list, zip(*columns, strict=True)))
        check(
            prefixes[-1] == row["totals"] and winners(prefixes[-1]) == row["ranking"], "full route"
        )
        changes = []
        for ordinal, col in enumerate(prefixes, 1):
            best = winners(col)
            if not changes or changes[-1][1] != best:
                changes.append([ordinal, best, col])
        summary.append(
            dict(
                loc=row["loc"],
                water=row["water"],
                spacing=row["spacing"],
                guarded=row["deflect"],
                totals=row["totals"],
                changes=changes,
            )
        )
    check(
        [r["ranking"] for r in cases] == [[2], [1], [0], [0], [1], [0]] + [[0], [1], [0]] * 2,
        "expected scenario matrix",
    )
    check(
        [r["totals"] for r in cases[:3]]
        == [[13017, 12054, 13926], [12054, 15404, 15324], [14342, 12054, 13926]],
        "reference scores",
    )
    check([x[0] for x in summary[0]["changes"]] == [1, 5, 14], "two reversals")
    sets = [compare(cases[k : k + 3]) for k in range(0, 12, 3)]
    write(
        "grace-compare.json",
        dict(
            scope="Three identities, complete prefixes, four ordered triples of scenarios. Closed-domain maxima only.",
            builds=builds,
            rows=summary,
            weight_columns="short deflect spaced".split(),
            sets=sets,
        ),
    )
    print("PASS", len(summary), [s["choices"] for s in sets], sets[0]["samples"])


if __name__ == "__main__":
    main()
