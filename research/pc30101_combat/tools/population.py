"""Break down coverage by placement flags and mission label quality."""

from collections import Counter, defaultdict

from geography import Atlas
from lab import Archive, check, f32, u32, write
from targets import rows as templates


def main():
    ar = Archive()
    atlas = Atlas(ar)
    ids = {u32(t, 100): (j, t) for j, t in enumerate(templates(ar))}
    cols = defaultdict(Counter)
    examples = {}
    for i, n, r, _ in atlas.places:
        (m,) = atlas.files[i]
        label = atlas.labels[m]
        src, _, levels, add, _ = atlas.resolve(i, n, r)
        quality = (
            "named"
            if label[1] and label[2] and label[2] != "Dummy"
            else ("dummy" if label[2] == "Dummy" else "missing")
        )
        c = cols[quality]
        c["all"] += 1
        c[src.value] += 1
        if not levels:
            continue
        c["resolved"] += 1
        j, t = ids[u32(r, 4)]
        if u32(t, 104) & 2:
            c["alternate"] += 1
            continue
        c["adjustable"] += int(add)
        c["crossing"] += int(add and levels[-1] < 1000)
        if add and levels[-1] < 1000:
            c["attack_step"] += int(u32(t, 32) > 0)
            c["defense_candidate"] += int(u32(t, 44) > 0)
        if 1 <= r[35] <= 5:
            c["overridden"] += 1
            c["different_class"] += int(u32(t, 132) != r[35])
        c["placement_values"] += int(any(f32(r, k) != 1.0 for k in range(132, 152, 4)))
        c["boss_selector"] += int(bool(r[156] & 4))
        cols["class"][u32(t, 132)] += 1
        cols["typed"][u32(t, 128)] += 1
        cols["flags"][hex(u32(r, 156))] += 1
        cols["extra"][hex(u32(r, 160))] += 1
        cols["type9"][hex(r[9])] += 1
        cols["class23"][r[35]] += 1
        cols["style"][hex(u32(t, 104) & 0x200002)] += 1
        for tag, test in (
            ("needs_saved_state", r[156] & 2 or u32(r, 160) & 0x100),
            (
                "task_status",
                u32(r, 160) & 0x800 or (u32(r, 128) & 0x80000000 and u32(r, 128) & 0x100),
            ),
            ("other_adjustment", r[9] & 8),
            ("class_23", r[35]),
            ("is_default", u32(t, 100) == 100),
        ):
            if test:
                cols["conditions"][tag] += 1
                examples.setdefault(
                    tag, [i, n, j, hex(u32(r, 8)), hex(u32(r, 24)), hex(u32(r, 128))]
                )
    for k, c in cols.items():
        print(k, c.most_common(15), flush=True)
    print(examples, flush=True)
    check(sum(cols[k]["all"] for k in ("named", "dummy", "missing")) == 9018, "classification")
    write(
        "population.json",
        dict(
            scope="Name availability supports filtering. It does not prove scheduling.",
            categories={k: dict(c) for k, c in cols.items()},
            examples=examples,
        ),
    )


if __name__ == "__main__":
    main()
