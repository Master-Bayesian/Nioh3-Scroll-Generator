"""Cross-version resource binding and collision/event inventory. No player setup assumed."""

import json
import struct
from collections import Counter, defaultdict

from lab import RECORDS, Archive, check, digest, u16, u32, write
from motion_source import TRANSITIONS, Entry, i16, old_pins, source
from selection import FAMILIES

SLOT_GROUPS = {0: 4, 20: 5, **{i: i + 8 for i in range(1, 8)}}
DIRECT = ("0x600000184", 25358)
SAMPLES = (
    DIRECT,
    ("0x600000184", 25517),
    ("0x60000019f", 25330),
    ("0x600000158", 25299),
    ("0x6000000fd", 25203),
    ("0x6000000fd", 25204),
)
RECORD_COLUMNS = [
    "parameter_index",
    "action",
    "skill",
    "base_cost_i16",
    "hits",
    "events",
    "transition_counts",
    "first16_parameter_digest",
    "resource_id_duplicate",
]
HIT_COLUMNS = [
    "ref",
    "start",
    "explicit_end",
    "duration",
    "repeat",
    "history_byte",
    "physical",
    "elemental",
    "ki",
    "override",
    "route",
    "collision_byte",
    "triggers",
]
EVENT_COLUMNS = ["slot", "command", "tick", "argument", "route", "definition_index", "spawn_target"]
SPAWN_COLUMNS = [
    "target_action",
    "selector",
    "default_key",
    "result",
    "source_hit_ref",
    "physical",
    "elemental",
    "ki",
]


def nullable(value):
    return None if value == 65535 else value


def split_binding():
    bank = Archive(1)
    param = Archive()
    names, ref, tab = source(bank)
    lookup = {s: i for i, s in enumerate(names)}
    keys = {}
    for j, b in enumerate(param.rows(559, 28, 19)):
        if int(u32(b, 24)) >> 31:
            k = hex(6 << 32 | (u32(b, 24) & 0x7FFFFFFF))
            group = u32(b, 0)
            fam = FAMILIES.index(group) if group in FAMILIES else None
            keys[k] = (559, j, group, u32(b, 8), fam)
    check(
        len(keys) == 17 and {r[4] for r in keys.values()} == {None, *range(16)},
        "weapon resource bridge",
    )
    common = param.rows(717, 52, 25)
    for key, n in SLOT_GROUPS.items():
        keys["common." + str(key)] = (717, n, u32(common[n]), u32(common[n], 24), None)
    check(
        {i for i, b in enumerate(common) if u32(b, 24)} == {*SLOT_GROUPS.values(), 17},
        "extra common mapping",
    )
    rows = {}
    indices = set()
    for k, record, previous in old_pins():
        t, row, token, key, fam = keys[k]
        label = ref[key]
        if t == 559:
            check(record["name"] == label, (k, "name changed"))
        i = lookup[label]
        check(i not in indices, ("duplicate binding", i))
        indices.add(i)
        now = Entry.parse(i, bank[i])
        before = previous.records(1)
        after = now.records(1)
        affinity = sum((Counter(before) & Counter(after)).values())
        if t == 717:
            check(
                affinity >= 30 and set(previous.identifiers()) <= set(now.identifiers()),
                ("common continuity", k),
            )
        rows[k] = (
            dict(
                table=t,
                row=row,
                token=hex(token),
                directory=hex(key),
                index=i,
                family=fam,
                sha256=digest(now.body),
                previous_index=previous.index,
                previous_sha256=digest(previous.body),
                previous_actions=previous.count,
                actions=now.count,
                identical_parameter_multiset=affinity,
            ),
            previous,
            now,
        )
    check(len(rows) == 26, "resource count")
    extra = u32(common[17], 24)
    index = lookup[ref[extra]]
    return (
        bank,
        tab,
        rows,
        dict(
            table=717,
            row=17,
            directory=hex(extra),
            index=index,
            actions=Entry.parse(index, bank[index]).count,
        ),
    )


def split_action(entry):
    params = entry.records(1)
    direct = entry.records(2)
    ext = entry.records(15)
    refs = {s: entry.records(s) for s in TRANSITIONS}
    ids = defaultdict(list)
    for j, b in enumerate(params):
        ids[u16(b, 12)].append(j)
    out = []
    for j, (g, padding) in enumerate(entry.groups()):
        row = params[j]
        action = u16(row, 12)
        links = list(g[0])
        check(all(k < len(direct) for k in links), (entry.index, "hit bounds"))
        records = tuple(direct[k] for k in links)
        extensions = tuple(ext[k] for k in g[7])
        trans = tuple(tuple(refs[s][q] for q in g[n + 1]) for n, s in enumerate(TRANSITIONS))
        out.append((row, records, extensions, trans, g, len(padding), action))
    return out, ids


def direction(previous, current):
    old, oi = split_action(previous)
    new, ni = split_action(current)
    stats = Counter()
    delta = []
    for k in sorted(set(ni) | set(oi)):
        prev, now = oi.get(k, []), ni.get(k, [])
        if not prev:
            tag = "added"
            stats[tag] += len(now)
        elif not now:
            tag = "removed"
            stats[tag] += len(prev)
        elif len(prev) != 1 or len(now) != 1:
            tag = "ambiguous"
            stats[tag + "_before"] += len(prev)
            stats[tag + "_after"] += len(now)
        else:
            p = old[prev[0]]
            a = new[now[0]]
            diff = [n for n, (x, y) in enumerate(zip(p[:4], a[:4])) if x != y]
            names = ["parameter", "direct_rows", "extensions", "transitions"]
            tag = "+".join(names[n] for n in diff) or "stable_local"
            stats["unique_shared"] += 1
            stats["changed_local" if diff else "stable_local"] += 1
            for n in diff:
                stats[names[n]] += 1
            if p[0] == a[0] and p[1] != a[1]:
                stats["unchanged_parameter_changed_direct"] += 1
            if p[0] == a[0] and p[1] == a[1] and p[2:4] != a[2:4]:
                stats["unchanged_parameter_and_direct_changed_context"] += 1
        if tag != "stable_local":
            delta.append([k, tag, prev, now])
    check(
        stats["unique_shared"] + stats["added"] + stats["ambiguous_after"] == len(new),
        "new diff accounting",
    )
    check(
        stats["unique_shared"] + stats["removed"] + stats["ambiguous_before"] == len(old),
        "old diff accounting",
    )
    return stats, delta, new, ni


def event_slots(row, ext):
    for n, b in enumerate([row[o : o + 6] for o in range(64, 160, 6)] + list(ext)):
        cmd, tick, arg = struct.unpack_from("<HHH", b)
        if cmd < 32768:
            yield n, cmd, tick, arg


def trigger_slots(row):
    return [
        [j, u16(row, 96 + 4 * j), nullable(u16(row, 98 + 4 * j))]
        for j in range(4)
        if u16(row, 96 + 4 * j) < 32768
    ]


def motion(r):
    return [i16(r, 16), i16(r, 18), u16(r, 30)]


def hit(k, r):
    return [
        k,
        nullable(u16(r, 8)),
        nullable(u16(r, 10)),
        u16(r, 12),
        r[15],
        r[14],
        *motion(r),
        i16(r, 90),
        hex(u32(r, 72)),
        r[0xA5],
        trigger_slots(r),
    ]


def route(key, entry, global_events):
    if key < 10000:
        return ("local" if key < entry.sections[5][1] // 208 else "out_of_local"), key
    if key < 20000:
        return ("global" if key - 10000 < global_events else "out_of_global"), key - 10000
    return ("spawn" if key - 20000 < entry.sections[7][1] // 336 else "out_of_spawn"), key - 20000


def resolve_spawn(r, ids, rows, global_damage):
    action = u16(r, 18)
    selector = struct.unpack_from("<b", r, 21)[0]
    default = u16(r, 0x128)
    target = None
    selected = None
    if action != 65535 and selector >= 0:
        choices = ids.get(action, [])
        if len(choices) != 1:
            case = "unresolved_explicit" if not choices else "ambiguous_explicit"
        elif selector >= len(rows[choices[0]][1]):
            case = "selector_bounds"
        else:
            case = "explicit_in_file"
            selected = rows[choices[0]][1][selector]
            target = rows[choices[0]][4][0][selector]
    elif default >= len(global_damage):
        case = "no_default"
    else:
        case = "default"
        target = default
        selected = global_damage[default]
    return [
        nullable(action),
        selector,
        nullable(default),
        case,
        target,
        *(motion(selected) if selected is not None else (None, None, None)),
    ]


def action_sheet(entry, new, ids, bg, valid_skills):
    spawns = entry.records(7)
    stats = Counter()
    actions = []
    edge = []
    defects = []
    for i, (p, hits, ex, tx, groups, pad, action) in enumerate(new):
        skill = u32(p, 0xDC)
        kid = skill & 65535
        occurrence = len(ids[action]) > 1
        stats["actions"] += 1
        stats["ambiguous_id_records"] += int(occurrence)
        stats["linked_skill"] += int(kid in valid_skills)
        stats["high_word"] += int(skill != 0xFFFFFFFF and skill >> 16 != 0)
        stats["zero_direct"] += int(not hits)
        stats["direct"] += len(hits)
        stats["multi_direct"] += int(len(hits) > 1)
        stats["extension_slots"] += len(ex)
        stats["reference_groups_nonempty"] += sum(bool(x) for x in tx)
        stats["references"] += sum(map(len, tx))
        stats["padding_bytes"] += pad
        for s, g in enumerate(tx):
            for n, b in enumerate(g):
                targets = [nullable(v) for v in struct.unpack_from("<6H", b)]
                edge.append([i, s, n, groups[s + 1][n], *targets])
        hd = [hit(ref, r) for ref, r in zip(groups[0], hits)]
        for r, brief in zip(hits, hd):
            stats["direct_start_present"] += int(brief[1] is not None)
            stats["unscheduled_nonzero"] += int(brief[1] is None and any(brief[6:9]))
            stats["ki_without_hp"] += int(brief[6] == brief[7] == 0 and brief[8] > 0)
            stats["finite_repeat"] += int(
                brief[1] is not None and brief[2] is not None and 0 < brief[4] < 255
            )
            stats["activation_events"] += len(brief[-1])
            for slot, cmd, _ in brief[-1]:
                path, idx = route(cmd, entry, bg[0])
                stats["activation_" + path] += 1
                if path.startswith("out_"):
                    defects.append([i, "activation", slot, cmd, path])
        ev = []
        for slot, cmd, tick, arg in event_slots(p, ex):
            path, idx = route(cmd, entry, bg[0])
            stats["timed_events"] += 1
            stats["timed_extensions"] += int(slot >= 16)
            stats["timed_" + path] += 1
            if path.startswith("out_"):
                defects.append([i, "clock", slot, cmd, path])
            info = resolve_spawn(spawns[idx], ids, new, bg[1]) if path == "spawn" else None
            if info is not None:
                stats[info[3]] += 1
                stats["new_default_range"] += int(info[3] == "default" and info[4] >= 821)
            ev.append([slot, cmd, tick, nullable(arg), path, idx, info])
        stats["spawn_no_direct"] += int(not hits and any(b[6] is not None for b in ev))
        actions.append(
            [
                i,
                action,
                hex(kid) if skill != 0xFFFFFFFF else None,
                i16(p, 22),
                hd,
                ev,
                list(map(len, tx)),
                digest(p)[:16],
                occurrence,
            ]
        )
    return dict(stats=dict(stats), records=actions), edge, defects


def compact(name, data):
    path = RECORDS / (name + ".json")
    path.write_text(
        json.dumps(data, separators=(",", ":"), ensure_ascii=False, allow_nan=False) + "\n",
        "utf-8",
        newline="\n",
    )
    return dict(bytes=path.stat().st_size, sha256=digest(path.read_bytes()))


def main():
    bank, tab, binding, extra = split_binding()
    valid = {u16(x, 24) for x in Archive().rows(351, 196)} - {0}
    global_rows = bank[tab["0x5525"]["index"]]
    bg = (
        tab["0x6832"]["rows"],
        [global_rows[j : j + 192] for j in range(0, len(global_rows), 192)],
    )
    stats = Counter()
    diffs = Counter()
    books = {}
    catalogs = {}
    changes = {}
    refs = {}
    invalid = {}
    samples = {}
    print("additional row", extra, flush=True)
    for k, (meta, previous, entry) in binding.items():
        ds, details, new, ids = direction(previous, entry)
        diffs.update(ds)
        sheet, edges, failed = action_sheet(entry, new, ids, bg, valid)
        stats.update(sheet["stats"])
        books[k] = dict(**meta, comparison=dict(ds), counts=sheet["stats"])
        changes[k] = details
        refs[k] = edges
        if failed:
            invalid[k] = failed
        catalogs[k] = sheet["records"]
        use = [
            x
            for x in sheet["records"]
            if (k, x[1]) in SAMPLES or (k == DIRECT[0] and x[2] == "0x91b3")
        ]
        if use:
            samples[k] = use
        print(
            k,
            "diff",
            len(details),
            "records",
            len(sheet["records"]),
            "bad",
            len(failed),
            flush=True,
        )
    print("diff", dict(diffs), flush=True)
    print("counts", dict(stats), flush=True)
    print("failed", [(k, v[:2]) for k, v in invalid.items()][:5])
    check(
        stats["actions"] == 12210 and sum(r["previous_actions"] for r in books.values()) == 11885,
        "historical counts",
    )
    hashes = {}
    for name, doc in (
        ("action-rows", catalogs),
        ("action-delta", changes),
        ("action-references", refs),
    ):
        hashes[name] = compact(name, doc)
    write(
        "actions.json",
        dict(
            scope="File records joined to the 26 historical resources. The high-level weapon keys are comparison labels. No runtime precedence, collision acceptance or action playback is inferred.",
            global_tables=tab,
            binding=books,
            other_directory_entry=extra,
            comparison=dict(diffs),
            totals=dict(stats),
            unresolved_event_references=invalid,
            columns=dict(
                actions=RECORD_COLUMNS,
                hits=HIT_COLUMNS,
                events=EVENT_COLUMNS,
                spawn=SPAWN_COLUMNS,
                delta=["id", "changed_component", "indices_old", "indices_current"],
                transitions=["index", "group", "occurrence", "reference_index", "target_0_to_5"],
            ),
            files=hashes,
            samples=samples,
        ),
    )


if __name__ == "__main__":
    main()
