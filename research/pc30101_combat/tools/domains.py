"""Characterize option shards and cover current direct call operands."""

from collections import Counter, defaultdict

from lab import MAGIC, Archive, Image, f32, u32
from options import targets


def domains(ar, g):
    found = []
    keys = defaultdict(list)
    for i, b in enumerate(ar.members):
        if not b.startswith(MAGIC) or len(b) < 9 or len(b) != 8 + u32(b, 4) * 32:
            continue
        rows = ar.rows(i, 32)
        n = len(rows)
        vals = [u32(r, 20) for r in rows]
        scale = Counter(f32(r, 24) for r in rows)
        if len(set(vals)) < n - 2 or max(vals) > 65535 or not all(0 <= x <= 100000 for x in scale):
            continue
        print(
            "shape",
            i,
            n,
            list((k, round(v, 6)) for v, k in scale.most_common(4)),
            [u32(r) for r in rows[:3]],
            [u32(r, 4) for r in rows[:3]],
            [u32(r, 8) for r in rows[:3]],
            "zero",
            vals.count(0),
        )
        found.append(i)
        for v in vals:
            if v:
                keys[v].append(i)
    print("key overlaps", Counter(tuple(v) for k, v in keys.items() if len(v) > 1).most_common(14))
    cover = targets(g, 0x69A814)
    c = Counter(tuple(keys[k]) for k in cover)
    print(
        "MAIN coverage",
        c,
        "exceptions",
        [(hex(k), v) for k, v in keys.items() if k in cover and len(v) != 1][:12],
    )
    print(
        "sources zero and collisions",
        [(hex(k), v) for k, v in keys.items() if len(set(v) & {616, 1449, 1473}) > 1][:12],
    )
    for i in [616, 1449, 1473]:
        rows = ar.rows(i, 32)
        print(i, [r.hex(" ", 4) for r in rows[:1] + rows[-1:]])
    return found


if __name__ == "__main__":
    domains(Archive(), Image())
