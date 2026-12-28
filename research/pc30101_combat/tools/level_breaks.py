"""Match placed templates to their unmodified builder at exact level breakpoints."""

import json
from collections import Counter
from functools import lru_cache

from enemy_builder import Lab, cell, configure, model, read_actor
from lab import RECORDS, check, u32, write
from motion_index import compact

DELTAS = (0, 1, 2, 3, 4, 25, 1600)
COLUMNS = ("hp", "ki", "attack", "defense")


def main():
    vm = Lab()
    configure(vm)
    places = json.loads((RECORDS / "encounter-rows.json").read_text("utf-8"))
    rows = json.loads((RECORDS / "placement-levels.json").read_text("utf-8"))
    check(len(rows) == len(places) == 9018, "placement rows")

    @lru_cache(None)
    def simulate(j, level, stage):
        v = read_actor(vm, j, level, stage)
        check(v == model(vm, j, level), ("actor", j, level, stage, v, model(vm, j, level)))
        return v[:4]

    table = []
    skip = []
    changes = {d: [0] * 4 for d in DELTAS[1:]}
    counts = Counter()
    varying = set()
    controlled = []
    starts = Counter()
    sizes = Counter()
    for p, z in zip(places, rows):
        i, n, k, raw, j = p[:5]
        check(p[:3] == z[:3] and raw == u32(vm.templates[j], 100), "stable placement identity")
        ls, add = z[5:7]
        if not ls:
            continue
        b = vm.templates[j]
        if u32(b, 104) & 2:
            skip.append([i, n, k, j, ls, add])
            continue
        progress = [simulate(j, lv, t) for t, lv in enumerate(ls, 1)]
        initial_level = ls[3]
        base = progress[3]
        higher = []
        if add:
            varying.add(j)
            starts[initial_level] += 1
            counts["col10" if u32(b, 128) else "col11"] += 1
            counts["attack_no_growth"] += int(u32(b, 32) == 0)
            counts["defense_no_growth"] += int(u32(b, 44) == 0)
            for d in DELTAS[1:]:
                v = simulate(j, initial_level + d, 4)
                check(
                    all(x <= y for x, y in zip(base, v)) and base[1] == v[1],
                    ("monotone", i, n, initial_level, base, v),
                )
                changes[d] = [u + int(x != y) for u, x, y in zip(changes[d], base, v)]
                higher.append(v)
            if initial_level < 1000:
                x = simulate(j, 999, 4)
                y = simulate(j, 1000, 4)
                sizes[tuple(b - a for a, b in zip(x, y))] += 1
                counts["attack_jump"] += int(y[2] != x[2])
                counts["defense_jump"] += int(y[3] != x[3])
                counts["either_jump"] += int(y[2:] != x[2:])
            counts["adjustable"] += 1
        else:
            counts["fixed"] += 1
        record = [i, n, k, j, ls, progress, higher]
        if (i, n) in (
            (34, 9),
            (1408, 199),
            (1440, 105),
            (820, 16),
            (388, 0),
            (1186, 38),
            (1186, 219),
            (498, 0),
        ):
            controlled.append(record)
        table.append(record)
        if len(table) % 1000 == 0:
            print("placements", len(table), simulate.cache_info(), flush=True)
    print(
        "counts",
        counts,
        len(varying),
        len(skip),
        sorted(starts.items())[:5],
        max(starts),
        flush=True,
    )
    print("changed", changes, "sizes", sizes.most_common(6), flush=True)
    sample = next(r for r in controlled if r[:2] == [34, 9])
    print("sample", sample, flush=True)
    check(
        sample[3] == 259
        and sample[5][-1] == [7757, 1950, 6350, 4576]
        and sample[6][0] == [7760, 1950, 6740, 4726],
        "single step",
    )
    check((min(starts), max(starts)) == (996, 1064) and sum(sizes.values()) == 424, "jump coverage")
    check(counts["adjustable"] == 7848 and len(varying) == 635, "active population")
    check(
        all((cell(vm, k, 10), cell(vm, k, 11)) == (1950, 1650) for k in range(950, 3534)),
        "ki plateau",
    )
    check(sum(counts[k] for k in ("fixed", "adjustable")) + len(skip) == 8658, "coverage")
    binding = compact("encounter-stats", table)
    write(
        "level-breaks.json",
        dict(
            scope="Neutral role-zero builder. Raw stats before placement multipliers, Stone, party, state or hit routing.",
            records=len(table),
            adjustable_templates=len(varying),
            counts=dict(counts),
            stages=[1, 2, 3, 4],
            columns=COLUMNS,
            active_deltas=DELTAS[1:],
            site_columns="ordinal row id template levels unmodified_by_stage stage4_adjusted".split(),
            site_binding=binding,
            omitted_alternate=skip,
            examples=controlled,
            levels=sorted(starts.items()),
            changed=changes,
            jump_sites=sum(sizes.values()),
            jumps=sorted([*key, v] for key, v in sizes.items()),
            level_columns="level hp attack defense ki_nonzero_mode ki_zero_mode".split(),
            curve=[
                [k, *[cell(vm, k, c) for c in (2, 3, 4, 10, 11)]]
                for k in (
                    949,
                    950,
                    996,
                    997,
                    998,
                    999,
                    1000,
                    1001,
                    1002,
                    1024,
                    1025,
                    1064,
                    2600,
                    2664,
                    3533,
                )
            ],
            unique_inputs=simulate.cache_info().misses,
            reused_inputs=simulate.cache_info().hits,
        ),
    )
    write("level-breaks-native.json", vm.receipt())


if __name__ == "__main__":
    main()
