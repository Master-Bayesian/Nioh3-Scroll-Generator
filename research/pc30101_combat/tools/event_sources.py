"""Trace selected event groups to distinct tables. Record candidates separately from wearability."""

from lab import Archive, check, u16, u32, write
from names import labels
from scene_weapons import load_record

EVENTS = "dcce 33f5 84f9 7f18 c335 c0da 6b5b 8bca 4a3b 579f 2e2e d821 285e bec6 7dc8 c28b 5b53 8010 3a1f c317 1975 7d0b 7a60 2673 8556 72ad f671 f8c9 1ce9 97e5".split()
ITEMS = (
    0xDA70,
    0x47C2,
    0xCC42,
    0x10DE,
    0xD138,
    0xD247,
    0x3619,
    0xED03,
    0xF481,
    0x304E,
    0xC389,
    0x72BC,
    0xD810,
    0xCBC3,
    0xF450,
    0xF36A,
)


def main():
    ar = Archive()
    labels_zh = labels()["zh"]
    data = {u16(b, 0x152): (i, b) for i, b in enumerate(ar.rows(282, 416))}
    src = {u16(r, 40): [hex(u16(r, 42)), u32(r), u32(r, 12)] for r in ar.rows(90, 44)}
    commands = {
        u32(r): [hex(u32(r, 4)), u32(r, 8), u32(r, 12), u32(r, 20), u32(r, 24), u32(r, 32)]
        for r in ar.rows(1112, 44)
    }
    items = {}
    for k in ITEMS:
        j, b = data[k]
        key = u16(b, 0x17E)
        args = [u32(b, t) for t in (0x114, 0x118, 0x11C)]
        items[hex(k)] = dict(
            row=j,
            zh=labels_zh.get(u32(b, 104)),
            key_17e=hex(key),
            fields={hex(o): hex(u16(b, o)) for o in (0x152, 0x154, 0x17E, 0x182)},
            prototype_120=hex(u32(b, 0x120)),
            source=src.get(key) if key else None,
            commands=[[hex(t), commands.get(t)] for t in args if t],
        )
    wanted = {int(t, 16) for t in EVENTS}
    groups = {int(r[0], 16): r for r in load_record("groups")["rows"]}
    sets = load_record("sets")["sets"]
    hits = []
    for s in sets.values():
        for idx, t in s["tiers"]:
            k = t["reward_group_id"]
            if k in wanted:
                parts = []
                for x in s["pieces"]:
                    if not x:
                        continue
                    j, b = data[x]
                    parts.append(
                        [
                            hex(x),
                            j,
                            labels_zh.get(u32(b, 104)),
                            b[0x15C],
                            hex(u16(b, 0xB0)),
                            hex(u32(b, 0x58)),
                            hex(u16(b, 0x154)),
                            hex(u16(b, 0x182)),
                        ]
                    )
                hits.append(
                    [
                        s["index"],
                        s["zh"],
                        s["kind"],
                        hex(s["marker_group"]),
                        idx,
                        hex(k),
                        t["pieces"],
                        t["plus_only"],
                        t["cross_style"],
                        parts,
                    ]
                )
    guards = [
        [r["id"], r["zh"], j, hex(line[0])]
        for r in load_record("guardians")["rows"]
        for j, line in enumerate(r["lines"])
        if line[0] in wanted
    ]
    skills = []
    for j, r in enumerate(ar.rows(1094, 148)):
        for x in (0x40, 0x4C, 0x58, 0x64, 0x70):
            if u16(r, x) in wanted:
                skills.append(
                    [
                        j,
                        hex(u16(r)),
                        labels_zh.get(u32(r, 12)),
                        hex(x),
                        hex(u16(r, x)),
                        u32(r, x + 8),
                    ]
                )
    print(len(hits), guards, skills[:16], items["0xda70"], items["0x47c2"], flush=True)
    check(
        len(hits) == 24 and len(wanted) == 30 and len(guards) == 10 and len(skills) == 4,
        "reward links",
    )
    write(
        "event-sources.json",
        dict(
            scope="Direct table joins and candidate skill fields before rule selection. No natural roll, simultaneous admission or item activation inferred.",
            items=items,
            command_columns="opcode base scaling time time_scale mode".split(),
            source_columns="status base duration".split(),
            events={hex(k): groups[k][1:3] + groups[k][7:10] for k in sorted(wanted)},
            event_columns="en zh clan set effects".split(),
            tiers=hits,
            tier_columns="index name category marker slot group count plus_only cross_style candidates".split(),
            candidate_columns="item ordinal zh type flags token marker_field_154 field_182".split(),
            guardian_lines=guards,
            skill_fields=skills,
        ),
    )


if __name__ == "__main__":
    main()
