"""Test archive reward references to skill volumes against current mission and enemy controls."""

import json
import struct
from collections import Counter, defaultdict

from lab import MAGIC, WC, Archive, check, digest, u16, u32, write
from names import skills

CAT = WC / "crates/nioh3-protected/data/skill_capacity_catalog_v302.json"
BOOK = 0x959D


def slot(row, k):
    p = 8 + k * 12
    return list(struct.unpack_from("<6H", row, p))


def maps(ar):
    result = []
    for i, b in enumerate(ar.members):
        if not b.startswith(MAGIC) or len(b) < 8:
            continue
        n = u32(b, 4)
        base = 8 + n * 320
        if not n or base > len(b) or n > 20000 or not b[base:].strip(b"\x00"):
            continue
        rows = [b[p : p + 320] for p in range(8, base, 320)]
        offsets = [u32(r, 316) for r in rows]
        if any(x >= len(b) - base for x in offsets):
            continue
        labels = []
        for j, k in enumerate(offsets):
            p = base + k
            if b.find(b"\x00", p) < 0:
                break
            label = b[p : b.find(b"\x00", p)]
            if any(x >= 127 or x < 32 for x in label):
                break
            labels.append(label.decode("ascii"))
        if len(labels) == n and all(x for x in labels):
            result.extend((i, j, r, label) for j, (r, label) in enumerate(zip(rows, labels)))
    return result


def bindings(ar):
    cat = json.loads(CAT.read_bytes())
    items = {u16(b, 0x152): b for b in ar.rows(282, 416, 3785)}
    rules = {u16(b, 24): b for b in ar.rows(351, 196, 1191)}
    books = defaultdict(list)
    for k, r in rules.items():
        if u16(r, 0x20):
            books[u16(r, 0x20)].append(k)
    rows = ar.rows(404, 104, 1672)
    groups = {u16(b, 4): b for b in rows}
    check(
        len(books) == 345 and books.keys() <= items.keys() and len(groups) == 1672,
        "volume and group keys",
    )
    grants = defaultdict(list)
    for j, row in enumerate(rows):
        for k in range(8):
            kind, count, a, d, e, key = slot(row, k)
            if kind == 0 and key and count:
                grants[u16(row, 4)].append([key, count, j, k, a, d, e])
    return cat, items, rules, books, groups, grants


def master(ar):
    from explore import texts
    from motion_source import directory, name_reference

    translation = Archive(17)
    zh = dict(texts(translation[131]))
    en = dict(texts(translation[483]))
    index = {v: k for k, v in name_reference().items()}
    directory_keys = {i: index[name] for i, name in enumerate(directory(ar)) if name in index}
    missions = ar.rows(478, 408, 161)
    return missions, zh, en, directory_keys


def validate(cat, locations, missions, zh, enemy, grants):
    controls = Counter()
    points = {u32(r): (i, j, r, label) for i, j, r, label in locations}

    def check_grant(key, what):
        found = Counter()
        for item_id, n, *_ in grants.get(key, ()):
            found[item_id] += n
        check(found >= Counter(what), ("reward", key, what, found))
        controls["reward_items"] += len(what)

    capacity = {i["name"]: i["item_id"] for i in cat["items"]}
    for x in cat["map_points"]:
        i, j, r, label = points[x["object_id"]]
        check(
            [label, u32(r, 4), u32(r, 8), u32(r, 12), u16(r, 114)]
            == [x[k] for k in ("label", "obj_type", "reward_group", "region_code", "save_key")],
            ("placement", i, j, label),
        )
        check(
            all(abs(v - x[k]) < 0.011 for k, v in zip("xyz", struct.unpack_from("<3f", r, 20))),
            ("point", i, j, label, x),
        )
        check_grant(x["reward_group"], {int(x["item_id"], 16): x["count"]})
        controls["map"] += 1
    ghosts = [x["object_id"] for x in cat["excluded_ghost_map_points"]]
    check(set(ghosts) <= points.keys(), "ghost exclusions")
    for x in cat["missions"]:
        n = x["mission_index"]
        r = missions[n]
        check(
            x["name"] == zh[u32(r, 112)] and x["mission_key"] in (u16(r, 272), u16(r, 344)),
            ("name", n, x["mission_key"], u32(r, 272), u32(r, 344)),
        )
        controls["missions"] += 1
        for s in x["slots"]:
            k = u32(r, 156 + 8 * s["slot"])
            check(k == s["reward_group"], ("mission", n, k))
            check_grant(k, {capacity[v["item_name"]]: v["count"] for v in s["items"]})
            controls["mission_rows"] += 1
    for x in cat["enemies"]:
        k = x["reward_group"]
        check([u32(r, 12) for r in enemy if u32(r, 8) == x["enemy_id"]] == [k], "enemy")
        check_grant(k, {capacity[v["item_name"]]: v["count"] for v in x["items"]})
        controls["enemies"] += 1
    return controls, ghosts


def inventory(ar, grants, groups, books):
    other = ar.rows(936, 104, 674)
    check(not {u16(r, 4) for r in other} & groups.keys(), "alternate overlaps")
    repeated = {u32(r, 4): r for r in other}
    for j, r in enumerate(other):
        for k in range(8):
            kind, n, a, d, e, key = slot(r, k)
            if kind == 0 and key and n:
                grants[u32(r, 4)].append([key, n, j, k, a, d, e])
    active = {k for k, v in grants.items() if any(r[0] in books for r in v)}
    return active, repeated


def main():
    ar = Archive()
    cat, items, rules, books, groups, grants = bindings(ar)
    loc = maps(ar)
    missions, zh, en, files = master(ar)
    by_file = defaultdict(list)
    for i, r in enumerate(missions):
        by_file[u32(r, 88)].append(i)
    members = {i for i, _, _, _ in loc}
    check(
        len(members) == 81
        and len(loc) == 4673 == len({u32(r) for _, _, r, _ in loc})
        and {files[m] for m in members} <= by_file.keys(),
        "placements",
    )
    enemy = ar.rows(1489, 24, 72)
    controls, ghosts = validate(cat, loc, missions, zh, enemy, grants)
    print("controls", controls, flush=True)
    active, repeated = inventory(ar, grants, groups, books)
    check(all(x[0] in items for ary in grants.values() for x in ary), "direct object key")
    links = defaultdict(list)
    for i, j, r, label in loc:
        k = u32(r, 8)
        check(not k or k in groups, ("map key", i, j, k))
        if k in active or u32(r) in ghosts:
            links[k].append(
                dict(
                    source="map",
                    index=[i, j],
                    object=u32(r),
                    kind=u32(r, 4),
                    resource=files[i],
                    missions=by_file[files[i]],
                    label=label,
                    region=u32(r, 12),
                    flags=hex(u32(r, 16)),
                    mask=hex(u32(r, 80)),
                    save_key=u16(r, 114),
                    xyz=[round(n, 3) for n in struct.unpack_from("<3f", r, 20)],
                    excluded=u32(r) in ghosts,
                )
            )
    for i, r in enumerate(missions):
        for n in range(4):
            for shift, bank, role in ((0, groups, "first"), (4, repeated, "repeat")):
                k = u32(r, 156 + 8 * n + shift)
                check(not k or k in bank, ("mission", i, n, shift, k))
                if k in active:
                    links[k].append(dict(source=role, mission=i, slot=n))
            k = u32(r, 192 + 8 * n)
            if k in active:
                links[k].append(dict(source="other_mission_field", mission=i, slot=n))
    for i, r in enumerate(enemy):
        k = u32(r, 12)
        check(not k or k in groups, ("enemy group", i, k))
        if k in active:
            links[k].append(dict(source="enemy", index=i, enemy=u32(r, 8)))
    names = skills(ar, rules)
    result = []
    for k, key_list in books.items():
        possible = []
        for g in sorted(active):
            for item_id, n, j, slot_idx, a, b, c in grants[g]:
                if item_id == k:
                    possible.append(
                        dict(
                            group=g,
                            ordinal=404 if g in groups else 936,
                            row=j,
                            slot=slot_idx,
                            count=n,
                            control=[a, b, c],
                            references=links.get(g, []),
                        )
                    )
        result.append(
            dict(
                item=hex(k),
                skills=[[hex(key), names["zh"].get(key), names["en"].get(key)] for key in key_list],
                outcomes=possible,
            )
        )
    kinds = Counter(t["source"] for v in links.values() for t in v)
    print(
        "linked",
        len(active),
        len(links),
        kinds,
        len([x for x in result if x["outcomes"]]),
        len([x for x in result if any(y["references"] for y in x["outcomes"])]),
    )
    witness = next(x for x in result if x["item"] == hex(BOOK))
    print(witness)
    mission_table = [
        [
            i,
            hex(u32(r, 112)),
            zh.get(u32(r, 112)),
            en.get(u32(r, 112)),
            u32(r, 88),
            u16(r, 272),
            u16(r, 344),
        ]
        for i, r in enumerate(missions)
    ]
    rows = Counter()
    for x in result:
        rows["indexed"] += 1
        if x["outcomes"]:
            rows["reward"] += 1
        use = {r["source"] for y in x["outcomes"] for r in y["references"] if not r.get("excluded")}
        if use:
            rows["referenced"] += 1
        for key in use:
            rows[key] += 1
    check((rows["indexed"], rows["reward"], rows["referenced"]) == (345, 312, 179), rows)
    check(
        len(witness["outcomes"]) == 1
        and witness["outcomes"][0]["group"] == 2049
        and mission_table[36][2] == "海市蜃楼之城塞",
        "book identity",
    )
    site = witness["outcomes"][0]["references"]
    check(
        len(site) == 1
        and site[0]["missions"] == [36]
        and site[0]["object"] == 81224
        and site[0]["kind"] == 7,
        "Futamata object",
    )
    check(
        (len(repeated), len(active), len(links), len(controls)) == (674, 333, 189, 5),
        "reward tables",
    )
    print("summary", rows)
    write(
        "skill-books.json",
        dict(
            scope="Table references for skill-linked items, regardless of acquisition status. Restricted to direct kind-0 rewards with count and key. Unknown events, conditional activation, exhausted objects and unused content remain possible. Coordinates are internal units. No save or menu access.",
            controls=controls,
            control_catalog=digest(CAT.read_bytes()),
            excluded=ghosts,
            excluded_records=[v for values in links.values() for v in values if v.get("excluded")],
            map_count=len(loc),
            members=len(members),
            mission_fields="row message zh en placement field110 field158".split(),
            missions=mission_table,
            active_groups=len(active),
            relation_counts=kinds,
            count=rows,
            rows=result,
        ),
    )


if __name__ == "__main__":
    main()
