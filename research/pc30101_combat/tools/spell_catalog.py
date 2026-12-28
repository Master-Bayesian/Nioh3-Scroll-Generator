"""Cross-check item, prepared spell and auxiliary consumption-row joins."""

from collections import Counter, defaultdict

from lab import MAGIC, Archive, check, u16, u32, write
from names import labels

SPECIAL = 0xF004
SUPPLIES = (0xCC42, 0x3619, 0x47C2, 0x304E, 0xC389, 0xF481, 0x72BC)
PROBES = (0x10DE, 0xD247, 0xD138, 0x2440, 0x6548, 0xCBC3, 0xF9F, 0xED03, 0xDA70, SPECIAL)


def family(k, b):
    if u32(b, 0x10C) & 2:
        return None
    if k == SPECIAL or b[0x183] == 0x1E:
        return "summon"
    if b[0x183] == 0x13:
        return "onmyo"
    return None


def options(ar):
    items = {u16(r, 0x152): r for r in ar.rows(282, 416)}
    matches = []
    for j, b in enumerate(ar.members):
        if len(b) <= 8 or b[:4] != MAGIC or len(b) != 8 + u32(b, 4) * 16:
            continue
        vals = [u16(b, i + 2) for i in range(8, len(b), 16)]
        if any(k in items and k > 0 for k in vals):
            matches.append(j)
    check(matches == [585], "16 byte auxiliary member selection")
    aux = {u16(r, 2): i for i, r in enumerate(ar.rows(585, 16, 51))}
    check(len(aux) == 51 and all(k and k in items for k in aux), "usage row join")
    by_id = {u16(r, 12): r for r in ar.rows(216, 84, 96)}
    cores = {
        k: by_id[u16(r, 0x180)]
        for k, r in items.items()
        if r[0x182] == 9 and u16(r, 0x180) and (u16(r, 0x180) != 0x46DA or k == 0x8443)
    }
    check(len(cores) == len(set(cores.values())) == 96, "core item join")
    outputs = defaultdict(list)
    for ck, r in sorted(cores.items()):
        for off in (24, 28):
            key = u16(r, off)
            if key:
                base = 64 if off == 24 else 72
                outputs[key].append([hex(ck), off, u16(r, base), u16(r, base + 2)])
    data = []
    zh = labels()["zh"]
    for k, b in sorted(items.items()):
        route = family(k, b)
        if not (route or k in aux or k in outputs or k in SUPPLIES):
            continue
        data.append(
            [
                hex(k),
                zh.get(u32(b, 104)),
                b[0x182],
                b[0x183],
                hex(u32(b, 0x108)),
                hex(u32(b, 0x10C)),
                route,
                aux.get(k),
                outputs.get(k, []),
            ]
        )
    check(set(outputs) <= set(items), "orphan spells")
    print([row for row in data if int(row[0], 16) in PROBES + SUPPLIES])
    print(Counter((r[6], bool(r[8])) for r in data))
    write(
        "spell-catalog.json",
        dict(
            scope="Item gates for notifications when the A80490 common branch is reached. Auxiliary member 585 is the unique matching fixed-row member by shape and reference, with no loader proof. Core grants still require physical eligibility and an inventory event.",
            columns="key zh class category flags108 flags10c notice usage_index grants".split(),
            donor="core output_offset_if_selected count_active count_inactive".split(),
            rows=data,
        ),
    )


if __name__ == "__main__":
    options(Archive())
