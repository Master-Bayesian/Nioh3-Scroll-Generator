"""Join current actor definitions to explicit mission placement resources and area rows."""

from collections import Counter, defaultdict
from math import isfinite

from explore import texts
from lab import MAGIC, Archive, check, f32, u16, u32, write
from motion_index import compact
from motion_source import cstr, i16
from skill_books import master
from targets import rows as templates


def area_names(ar):
    lang = Archive(17)
    zh, en = ({**dict(texts(lang[j])), **dict(texts(lang[i]))} for i, j in ((900, 131), (699, 483)))
    areas = ar.rows(301, 132, 59)
    result = {
        u16(b, 0x54): [
            i,
            zh.get(u32(b, 12)),
            en.get(u32(b, 12)),
            *[u32(b, k) for k in range(20, 36, 4)],
        ]
        for i, b in enumerate(areas)
    }
    check(len(result) == 59 and all(r[-1] == 1000 for r in result.values()), "area candidates")
    check(
        result[0xA282][:2] == [52, "难赎之罪，不灭之灯"] and result[0x15B7][0] == 9,
        "area identities",
    )
    return result


def read_bank(ar):
    missions, zh, en, files = master(ar)
    by_file = defaultdict(list)
    scenes = []
    for i, r in enumerate(missions):
        fid = u32(r, 84)
        if fid:
            by_file[fid].append(i)
        scenes.append(
            [
                i,
                zh.get(u32(r, 112)),
                en.get(u32(r, 112)),
                u16(r, 0x158),
                fid,
                hex(u32(r, 0x40)),
                u16(r, 0x15A),
                *[u16(r, t) for t in range(0x176, 0x17E, 2)],
            ]
        )
    used = {i: by_file[fid] for i, fid in files.items() if fid in by_file}
    check(
        len(used) == 137
        and sum(map(len, used.values())) == 138
        and set(by_file) > {files[i] for i in used},
        "resource identity",
    )
    places = []
    for i in sorted(used):
        b = ar[i]
        n = u32(b, 4)
        if not n:
            check(b == MAGIC + bytes(4), "empty resource")
            continue
        tail = 8 + 312 * n
        check(b.startswith(MAGIC) and 0 < tail < len(b), ("row width", i, n))
        for j in range(n):
            r = b[8 + j * 312 : 8 + (j + 1) * 312]
            label = cstr(b, tail + u32(r, 308))
            check(label and label.isprintable(), ("placement label", i, j))
            places.append((i, j, r, label))
    check(len(places) == len({u32(r) for _, _, r, _ in places}) == 9018, "placement keys")
    return missions, used, scenes, places


def main():
    ar = Archive()
    ms, used, scenes, places = read_bank(ar)
    areas = area_names(ar)
    data = templates(ar)
    by_id = {u32(b, 100): i for i, b in enumerate(data)}
    columns = "ordinal row id prototype template mission_rows offset_d6 area_114 field64 flag9c parameters_84_to_94 position".split()
    m = Counter()
    refs = []
    for i, j, r, label in places:
        key = u32(r, 4)
        a = u16(r, 0x114)
        check(not a or a in areas, ("unknown area", i, j, hex(a)))
        check(key in by_id, ("unknown template", i, j, key))
        values = [f32(r, k) for k in range(132, 152, 4)]
        position = [round(f32(r, k), 4) for k in (64, 68, 72)]
        check(all(map(isfinite, values + position)), "finite placement")
        m[key] += 1
        refs.append(
            [
                i,
                j,
                u32(r),
                key,
                by_id[key],
                used[i],
                i16(r, 214),
                a,
                hex(u32(r, 100)),
                bool(u32(r, 156) & 4),
                values,
                position,
            ]
        )
    offsets = Counter(r[6] for r in refs)
    counts = dict(
        templates=len(data),
        placed=len(m),
        resources=len(used),
        missions=sum(map(len, used.values())),
        sites=len(refs),
        associations=sum(len(r[5]) for r in refs),
        nonzero_offsets=len(refs) - offsets[0],
        area_sites=sum(bool(r[7]) for r in refs),
        area_keys=len(set(r[7] for r in refs) - {0}),
        nonunit=sum(r[10] != [1.0] * 5 for r in refs),
        nonunit_84=sum(r[10][0] != 1.0 for r in refs),
        alternate_builder=sum(bool(u32(b, 0x68) & 2) for b in data),
    )
    print("scopes", counts, "offsets", min(offsets), max(offsets), flush=True)
    named = [r for r in refs if r[3] in (358668, 492278)]
    from motion_source import name_reference

    mapping = name_reference()
    matched = set(j for rows in used.values() for j in rows)
    empty = {i: v for i, v in used.items() if not u32(ar[i], 4)}
    missing = defaultdict(list)
    unkeyed = []
    for j, r in enumerate(ms):
        resource = u32(r, 84)
        if not resource:
            unkeyed.append(j)
        elif j not in matched:
            check(resource not in mapping, ("name map", j))
            missing[resource].append(j)
    shared = {i: v for i, v in used.items() if len(v) > 1}
    check(
        len(missing) == 19 and sum(map(len, missing.values())) == 22 and len(unkeyed) == 1,
        "unresolveds",
    )
    check(
        len(empty) == 12 and sum(map(len, empty.values())) == 13 and shared == {917: [146, 147]},
        "shared",
    )
    status = dict(
        unkeyed=unkeyed,
        missing_name_key=dict(missing),
        empty=empty,
        shared=shared,
        nonempty_resources=len(used) - len(empty),
        total_missions=len(ms),
    )
    check(
        [
            counts[k]
            for k in (
                "placed",
                "nonzero_offsets",
                "area_sites",
                "area_keys",
                "nonunit",
                "nonunit_84",
                "alternate_builder",
            )
        ]
        == [697, 1096, 713, 52, 632, 573, 5],
        "coverage",
    )
    check(len(named) == 15 and m[358668] == 3 and m[492278] == 12, "two bosses")
    sample = next(r for r in named if r[2] == 8057801)
    check(sample[:7] == [1440, 105, 8057801, 358668, 63, [68], 16], "schoolhouse")
    check(len(by_id) == len(data), "keys resolve")
    compact("encounter-rows", refs)
    write(
        "encounters.json",
        dict(
            scope="Mission-linked placements. Rows identify concrete actor templates. Flags, scheduling, random selection, reinforcements and co-op can change what actually appears.",
            counts=counts,
            status=status,
            mission_columns="row zh en key resource flags40 kind15a a176 a178 a17a a17c".split(),
            missions=scenes,
            area_columns="row zh en a14 a18 a1c a20".split(),
            areas={hex(k): v for k, v in areas.items()},
            offsets=sorted(offsets.items()),
            site_columns=columns,
            examples=named,
            readers={str(k): v for k, v in used.items()},
        ),
    )


if __name__ == "__main__":
    main()
