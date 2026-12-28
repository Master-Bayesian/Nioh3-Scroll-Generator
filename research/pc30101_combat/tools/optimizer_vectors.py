"""Turn the existing native receipts into strict, joined porting tests."""

import csv
import io
import json
from itertools import permutations, product

from lab import EXE, RECORDS, WORK, check, digest, write
from port_inputs import verify

DOMAIN = set(product(range(2), range(32), range(6)))
PAIRS = tuple(permutations(range(3), 2))
FIRST = ("allocation", "mask", "pair")
WATER = ("hp", "ki", "attack", "defense", "contacts", "first", "six", "total")
FILES = (
    "stock",
    "owned-replay",
    "stock-control",
    "stock-scores",
    "ranking",
    "overall-contacts",
    "compare-stock",
    "grace-routes",
    "scenario-summary",
    "selector-controls",
    "progress-replay",
    "world-replay",
)


def load(name):
    return json.loads((RECORDS / f"{name}.json").read_bytes())


def keyed(table):
    rows = table["rows"]
    index = {tuple(row[:3]): row for row in rows}
    check(len(rows) == len(index) == 384 and index.keys() == DOMAIN, "unique finite inventory")
    return index


def emit(name, columns, rows):
    out = io.StringIO(newline="")
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(columns)
    for row in rows:
        check(len(columns) == len(row), "output shape")
        writer.writerow(row)
    content = out.getvalue().encode("utf-8")
    (RECORDS / name).write_bytes(content)
    return digest(content)


def settled(value):
    check(type(value) in (int, float) and 0 <= value == int(value), "whole loss required")
    return int(value)


def summary(table, row):
    state = dict(zip(table["columns"], row, strict=True))
    hits = [settled(v) for v in state["damage"]]
    checks = (len(hits), hits[0], sum(hits[:6]), sum(hits))
    check(checks == tuple(state[k] for k in WATER[-4:]), "opening and sustained scores")
    return [settled(state[k]) for k in WATER] + [" ".join(map(str, hits))]


def stock():
    bag = load("stock")
    owner = load("owned-replay")
    primary = load("stock-scores")
    control = load("stock-control")
    direct = load("overall-contacts")
    current, baseline, attacks, equipped = map(keyed, (primary, control, direct, owner))
    source = (WORK / "stock-items.bin").read_bytes()
    check(digest(source) == owner["source_sha256"] == bag["bag"], "whole bag identity")
    check(len(source) == 26 * 232 and len(bag["rows"]) == 26, "inventory width")
    for i, item in enumerate(bag["rows"]):
        check(i == item[0] and item[4] == digest(source[232 * i : 232 * (i + 1)]), "item identity")
    check(bag["profiles"] == owner["attributes"], "allocation inputs")
    check(tuple(map(tuple, bag["pairs"])) == PAIRS, "ordered Yang pairs")
    check(bag["guardians"] == primary["roster"] == [[3, 50], [465, 25]], "roster")
    check(control["roster"] == [[1, 1], [1, 1]], "controlled roster")
    totals = [sum(len(r[17]) for r in v.values()) for v in (current, baseline)]
    check(totals == [18768, 18768], "paid contact counts")
    check(len({b[2] for b in owner["baseline"]}) == 1, "locked Yin identity")
    rows = []
    for key in sorted(DOMAIN):
        a, mask, pair = key
        held = [
            *range(3),
            *(j + 8 if mask & (1 << (j - 3)) else j for j in range(3, 8)),
            8,
            9,
            10,
            16,
        ]
        chosen = [*held, *(17 + p for p in PAIRS[pair]), *range(20, 26)]
        check(equipped[key][3] == chosen and len(set(chosen)) == 20, "slot ownership")
        material = b"".join(source[i * 232 : (i + 1) * 232] for i in chosen)
        stamp = digest(material)
        check(
            stamp == equipped[key][4] == current[key][3] == baseline[key][3] == attacks[key][3],
            "joined identity",
        )
        score = summary(primary, current[key])
        other = summary(control, baseline[key])
        katana = [settled(v) for v in attacks[key][7]]
        split = attacks[key][8]
        check(
            len(katana) == 3
            and all(p + e == z == t for (p, e, z), t in zip(split, katana, strict=True)),
            "katana channels",
        )
        rows.append([a, mask, pair, stamp, *score, *other, attacks[key][6], *katana])
    fields = [
        *FIRST,
        "projection",
        *WATER,
        "damage",
        *("control_" + k for k in (*WATER, "damage")),
        "katana_attack",
        "sword_ki",
        "quick",
        "strong",
    ]
    sha = emit("optimizer-answers.csv", fields, rows)
    ids = emit(
        "optimizer-inputs.csv",
        [*FIRST, "projection", "bag_indices", "attributes", "spells"],
        [
            [
                *key,
                equipped[key][4],
                " ".join(map(str, equipped[key][3])),
                " ".join(map(str, bag["profiles"][key[0]])),
                " ".join(map(str, equipped[key][5])),
            ]
            for key in sorted(DOMAIN)
        ],
    )
    return dict(
        slots=bag["rows"],
        slot_columns=bag["columns"],
        profiles=bag["profiles"],
        guardians=bag["guardians"],
        control_guardians=control["roster"],
        paid_contacts=totals,
        katana_contacts=len(rows) * 3,
        pairs=bag["pairs"],
        source_sha256=bag["bag"],
        selectors_sha256=ids,
        answers_sha256=sha,
        negative=owner["negative"],
        scenes=direct["names"],
        rows=len(rows),
        lines=fields,
    )


def winner(pairs):
    top = max((settled(v) for k, v in pairs), default=None)
    ties = [list(k) for k, v in sorted(pairs) if v == top]
    return dict(eligible=len(pairs), best=top, ties=ties)


def decisions():
    scores = keyed(load("stock-scores"))
    rank = load("ranking")["rows"]["stock-scores"]
    queries = []
    for case in [rank["score"]["first"], *rank["defense_frontier"]]:
        opening = not queries
        floor = case["min_defense"]
        candidates = [
            (key, row[17][0] if opening else sum(row[17]))
            for key, row in scores.items()
            if row[7] >= floor
        ]
        result = winner(candidates)
        check(all(result[k] == case[k] for k in result), "exact frontier with ties")
        queries.append(dict(column="first" if opening else "total", min_defense=floor, **result))
    matrix = keyed(load("overall-contacts"))
    for case in load("compare-stock")["cases"]:
        weights = case["weights"]
        result = winner(
            [
                (key, sum(w * d for w, d in zip(weights, row[7], strict=True)))
                for key, row in matrix.items()
            ]
        )
        check(
            result["best"] == case["exact"] and result["ties"] == case["ties"], "weighted frontier"
        )
        queries.append(dict(column="katana_weighted", weights=weights, **result))
    refused = [r for r in queries if r["eligible"] == 0]
    check(
        len(queries) == 17
        and len(refused) == 1
        and refused[0]["min_defense"] == 4711
        and refused[0]["best"] is None
        and refused[0]["ties"] == [],
        "empty domain",
    )
    return queries


def contexts():
    experiments = []
    for row in load("grace-routes")["rows"]:
        scores = [sum(hit[6][2] for hit in run["steps"]) for run in row["runs"]]
        check(scores == row["totals"] and len(scores) == 3, "stateful scores")
        winners = [i for i, d in enumerate(scores) if d == max(scores)]
        check(winners == row["ranking"], "stateful winner")
        experiments.append({k: v for k, v in row.items() if k != "runs"})
    check(
        len(experiments) == 12 and sorted(x["ranking"][0] for x in experiments[:3]) == [0, 1, 2],
        "three-way control",
    )
    return experiments


def main():
    tests = stock()
    cases = decisions()
    graces = contexts()
    scenes = load("scenario-summary")
    controls = load("selector-controls")
    check(len(controls["rows"]) == 144 and scenes["counts"]["templates"] == 591, "scene identity")
    data = dict(
        version="PC 3.01.01",
        exe_sha256=EXE,
        scope="Synthetic inputs only. Compare every physical selection, ordered contact total, tie and empty result. Profile and Grace contrasts are separate fixtures. This is not a packaged application run.",
        inventory=tests,
        entry_controls=verify(),
        decisions=cases,
        grace_controls=graces,
        control_counts=controls["counts"],
        scene_counts=scenes["counts"],
        rows_sha256={n: digest((RECORDS / (n + ".json")).read_bytes()) for n in FILES},
    )
    write("optimizer-regression.json", data)
    print("PASS", tests["rows"], len(cases), len(graces), tests["answers_sha256"])


if __name__ == "__main__":
    main()
