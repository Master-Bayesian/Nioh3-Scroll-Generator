"""Separate parameter, motion, Ki, timing and dependency differences before planning a migration."""

import json
from collections import Counter

from lab import RECORDS, check, u16, u32, write
from motion_index import motion, split_action, split_binding, trigger_slots
from motion_source import i16


def physical(a):
    return tuple(tuple(motion(x)[:2]) for x in a)


def all_channels(a):
    return tuple(tuple(motion(x) + [i16(x, 90)]) for x in a)


def timing(a):
    return tuple(x[8:16] for x in a)


def route(a):
    return tuple(
        (u32(x, 72), x[165], int.from_bytes(x[:8], "little") & ((1 << 58) | (3 << 17))) for x in a
    )


def activations(a):
    return tuple(trigger_slots(x) for x in a)


def summary(a):
    return [
        [
            *motion(x),
            i16(x, 90),
            u16(x, 8),
            u16(x, 10),
            u16(x, 12),
            x[15],
            x[14],
            hex(u32(x, 72)),
            x[165],
        ]
        for x in a
    ]


def main():
    lookup = {x[0]: x for x in json.loads((RECORDS / "martial.json").read_bytes())["rows"]}
    bank, tab, records, extra = split_binding()
    deltas = []
    cross = Counter()
    param_changes = Counter()
    offsets = Counter()
    changed_refs = Counter()
    collision = []
    fresh = Counter()
    old = Counter()
    critical = []

    for k, (meta, previous, entry) in records.items():
        a, ai = split_action(previous)
        b, bi = split_action(entry)
        for rows, tally in ((a, old), (b, fresh)):
            for prm, *rest in rows:
                key = hex(u16(prm, 0xDC))
                if key != "0xffff":
                    tally[key] += 1
        for action in sorted(set(ai) & set(bi)):
            check(len(ai[action]) == len(bi[action]) == 1, "ambiguous action in comparison")
            x = a[ai[action][0]]
            y = b[bi[action][0]]
            p = x[0] != y[0]
            if p:
                param_changes.update(i for i, (r, s) in enumerate(zip(x[0], y[0])) if r != s)
            changes = set()
            for idx, (before, after) in enumerate(zip(x[3], y[3])):
                if before == after:
                    continue
                if len(before) != len(after):
                    changes.add("count")
                elif any(r[:12] != s[:12] for r, s in zip(before, after)):
                    changes.add("targets")
                else:
                    changes.add("other_bytes")
            if changes:
                changed_refs["+".join(sorted(changes))] += 1
            if x[1] == y[1]:
                continue
            skill = hex(u16(y[0], 220))
            name = lookup.get(skill, [None, None, None])[2]
            diff = []
            for label, f in [
                ("row_count", len),
                ("motion", physical),
                ("motion_or_ki", all_channels),
                ("timing", timing),
                ("route", route),
                ("activation", activations),
            ]:
                if f(x[1]) != f(y[1]):
                    diff.append(label)
                    cross[label] += 1
                    cross[label + "_stable_parameter"] += int(not p)
            if not diff:
                diff = ["other_fields"]
                cross["other_fields"] += 1
            changed = sorted(
                {j for m, n in zip(x[1], y[1]) for j, (u, v) in enumerate(zip(m, n)) if u != v}
            )
            offsets.update(changed)
            if len(x[1]) == len(y[1]) and "motion_or_ki" in diff:
                cross["same_count_motion_or_ki"] += 1
                if not p:
                    cross["same_count_motion_or_ki_stable_parameter"] += 1
                critical.append(
                    [
                        k,
                        action,
                        skill,
                        name,
                        p,
                        [motion(q) for q in x[1]][:4],
                        [motion(q) for q in y[1]][:4],
                    ]
                )
            deltas.append(
                [
                    k,
                    action,
                    skill,
                    name,
                    p,
                    diff,
                    [hex(j) for j in changed],
                    summary(x[1]),
                    summary(y[1]),
                ]
            )
        if k == "0x60000010f":
            for i in (1787, 25334, 25336, 25338, 25340, 25608):
                for tag, arr, ids, er in (("older", a, ai, previous), ("current", b, bi, entry)):
                    if i not in ids:
                        continue
                    r = arr[ids[i][0]]
                    coll = er.records(7)[12]
                    sk = hex(u16(r[0], 220))
                    collision.append(
                        [
                            tag,
                            i,
                            sk,
                            lookup.get(sk, [None, None, None])[2],
                            len(r[1]),
                            u16(coll, 18),
                            coll[21],
                        ]
                    )
    print("changes", cross, "edges", changed_refs, flush=True)
    print("different", critical[:6])
    print("sample", collision[-4:])
    print(
        "skills",
        len(old),
        len(fresh),
        len(fresh.keys() - old.keys()),
        len(old.keys() - fresh.keys()),
    )
    check(len(deltas) == 80 and sum(not r[4] for r in deltas) == 34, "direct change cases")
    write(
        "action-changes.json",
        dict(
            scope="Exact byte comparisons of aligned local records, ordered hit lists, and transition lists. A raw change need not be a balance change. Direct-list projections are compared with their lengths.",
            columns=[
                "resource",
                "action",
                "skill",
                "current_zh",
                "parameter_changed",
                "differences",
                "byte_offsets_on_shared_positions",
                "old",
                "current",
            ],
            projection=[
                "physical",
                "elemental",
                "ki",
                "ki_override",
                "start",
                "explicit_end",
                "duration",
                "repeat",
                "history",
                "route_bits",
                "group",
            ],
            counts=dict(cross),
            transition_difference_kinds=dict(changed_refs),
            changed_direct_bytes={hex(i): v for i, v in sorted(offsets.items())},
            changed_parameter_bytes={hex(i): v for i, v in sorted(param_changes.items())},
            direct_changes=deltas,
            new_skill_keys=[
                [k, lookup.get(k, [None, None, None])[2], fresh[k]]
                for k in sorted(fresh.keys() - old.keys())
            ],
            missing_skill_keys=list(sorted(old.keys() - fresh.keys())),
            exception_control=collision,
        ),
    )


if __name__ == "__main__":
    main()
