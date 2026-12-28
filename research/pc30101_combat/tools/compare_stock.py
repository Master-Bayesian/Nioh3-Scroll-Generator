"""Compare full enumeration with a union of three size-limited lists on identical physical choices."""

from itertools import product
from math import isfinite

from lab import RECORDS, check, digest, write
from scene_weapons import load_record

WEIGHTS = ((100, 0, 0), (0, 100, 0), (0, 0, 100), (60, 40, 0), (45, 35, 20), (0, 15, 85))


def totals(rows, w):
    check(all(isfinite(x) and 0 <= x <= 10000 for x in w) and any(w), "weight")
    return {
        key: sum(float(x) * c for c, x in zip(w, values))
        for key, values in rows.items()
        if len(values) == len(w) and all(v is not None for v in values)
    }


def prepare(rows):
    columns = []
    for i in range(3):
        seq = [k for k, v in rows.items() if v[i] is not None]
        columns.append(sorted(seq, key=lambda k: (-rows[k][i], k))[:128])
    return columns


def union(short, w):
    return list(dict.fromkeys(k for i, x in enumerate(w) if x for k in short[i]))


def order(full, pool):
    return sorted((k for k in pool if k in full), key=lambda k: -full[k])


def choose(rows, short, w):
    values = totals(rows, w)
    a = order(values, sorted(values))
    b = order(values, union(short, w))
    check(a and b, "empty")
    best = values[b[0]]
    ties = [k for k in a if values[k] == values[a[0]]]
    top = [k for k in b if values[k] == best]
    return dict(
        weights=w,
        complete=len(values),
        union=len(b),
        exact=values[a[0]],
        shortlist=best,
        ties=ties,
        retained=top,
        models=[rows[k] for k in top],
        display_per_100=best / 100,
        top_twenty_match=sorted(values[k] for k in a[:20]) == sorted(values[k] for k in b[:20]),
    )


def counterexample():
    rows = {}
    for i in range(128):
        rows[0, i, 0] = (100.0, 1.0, 1.0)
        rows[1, i, 0] = (1.0, 100.0, 1.0)
    rows[2, 0, 0] = (90.0, 90.0, 1.0)
    rows[3, 0, 0] = (200.0, 0.0, None)
    w = (60, 40, 0)
    s = prepare(rows)
    r = choose(rows, s, w)
    check(
        len(totals(rows, w)) == 257 and r["exact"] == 9000 and r["shortlist"] == 6040,
        "outside both lists",
    )
    del rows[3, 0, 0]
    clean = choose(rows, prepare(rows), w)
    check(clean["exact"] == 9000 and clean["shortlist"] == 6040, "no missing labels")
    return dict(
        complete_case={k: clean[k] for k in ("complete", "union", "exact", "shortlist", "ties")},
        zero_weight_exclusion=[r["complete"], r["union"]],
    )


def main():
    direct = load_record("overall-contacts")
    stock = load_record("stock-scores")["rows"]
    bykey = {tuple(r[:3]): r for r in stock}
    domain = set(product(range(2), range(32), range(6)))
    rows = {}
    identity = set()
    for r in direct["rows"]:
        k = tuple(r[:3])
        v = bykey[k]
        check(r[3:6] == v[3:6], "allocation, physical projection, HP and Ki")
        check([p + e for p, e, t in r[8]] == r[7] == [t for p, e, t in r[8]], "channels")
        check(all(x > 0 and int(x) == x for x in r[7]), "damage")
        rows[k] = tuple(r[7])
        identity.add((k[0], r[3]))
    check(
        set(rows) == domain and len(identity) == len(direct["rows"]) == 384, "physical uniqueness"
    )
    short = prepare(rows)
    summary = [choose(rows, short, w) for w in WEIGHTS]
    check(
        [s["exact"] for s in summary[:5]] == [130300, 141100, 231600, 133620, 149605], "objectives"
    )
    check([s["ties"][0] for s in summary[:5]] == [(0, m, 1) for m in (27, 31, 0, 27, 27)], "winner")
    check(
        all(len(s["ties"]) == 2 and set(s["ties"]) == set(s["retained"]) for s in summary),
        "frontier ties",
    )
    check(
        [rows[0, m, 1] for m in (0, 31)] == [(1096, 1254, 2316), (1214, 1411, 1966)],
        "one-axis control",
    )
    check({r[6] for r in direct["rows"] if r[0] == 0 and r[2] == 1} == {3307}, "shared attack")
    cuts = [
        [i, v[j], sum(t[j] == v[j] for t in rows.values())]
        for j, seq in enumerate(short)
        for i in (j,)
        for v in [rows[seq[-1]]]
    ]
    gaps = []
    allweights = 0
    winners = set()
    masks = {}
    for x in range(101):
        for y in range(101 - x):
            w = (x, y, 100 - x - y)
            mask = tuple(v > 0 for v in w)
            if mask not in masks:
                masks[mask] = set(union(short, w))
            pool = masks[mask]
            full = [(x * a + y * b + w[2] * c, k) for k, (a, b, c) in rows.items()]
            best = max(score for score, k in full)
            keep = {k for score, k in full if score == best}
            if not keep <= pool:
                gaps.append([w, best, len(keep), len(keep & pool)])
            winners.update(k[1] for k in keep)
            allweights += 1
    print(
        [
            (t["weights"], t["union"], t["display_per_100"], t["ties"], t["top_twenty_match"])
            for t in summary
        ],
        flush=True,
    )
    print(sorted(winners), cuts, allweights, len(gaps), gaps[:2], flush=True)
    check(allweights == 5151 and not gaps, "frontier coverage in this finite case")
    write(
        "compare-stock.json",
        dict(
            scope="Illustrative three katana rows. Positive-column lists capped at 128 with a deterministic local tie policy. The weighted total is unnormalized. No claim of default UI selection or general completeness.",
            source=digest((RECORDS / "overall-contacts.json").read_bytes()),
            scenes=direct["names"],
            distinct_vectors=len(set(rows.values())),
            cases=summary,
            cut_ties=cuts,
            sweep=allweights,
            missing_best_ties=gaps,
            winning_masks=sorted(winners),
            control=counterexample(),
        ),
    )


if __name__ == "__main__":
    main()
