"""Build a PC 3.01.01 objective index from pinned historical scene descriptions and current archives."""

import json
from collections import Counter, defaultdict

from collision import Lab, fixture, gate
from lab import ARCH, check, digest, read, u16, u32, write
from motion_index import (
    compact,
    event_slots,
    motion,
    resolve_spawn,
    route,
    split_action,
    split_binding,
    trigger_slots,
)
from motion_index import hit as brief
from motion_source import i16

LIB = ARCH / "v65-cpu-loadout-accepted" / "portable/worker/runtime/data/loadout"
CAT = "0b1160b98c5ff1c0523f927658afed96ecc578a28ce60cd38988623598aefe68"
SCENES = "f4ee84ba40ee52a07cbf5927ac07ae017bf816c0c7b8482e35b0a56571970cff"


def controls():
    catalog = json.loads(read(LIB / "catalog.json", CAT))["selections"]
    scenes = json.loads(read(LIB / "scenes.json", SCENES))
    ready = [r for r in catalog if r["plan_ready"]]
    lookup = defaultdict(list)
    for v in ready:
        for k in v["scene_ids"]:
            lookup[k].append(v)

    roots = sorted(p.parent for p in LIB.glob("*/bundle.json"))
    check(len(roots) == 144, "installed contracts")
    out = {}
    for folder in roots:
        ident = folder.name
        path = folder / "runtime-contract.json"
        contract = json.loads(path.read_bytes())
        check(contract["scene_id"] == ident, "contract identity")
        docs = []
        for name in ("bundle.json", "event_plan.json"):
            seal = contract["files"][name]
            blob = read(folder / name, seal["sha256"])
            check(len(blob) == seal["bytes"], (ident, name))
            docs.append(json.loads(blob))
        bundle, plan = docs
        check(
            bundle["id"] == ident and plan["schema"] == "nioh3-production-event-plan/v1",
            "sealed plan",
        )
        out[ident] = bundle, plan, digest(path.read_bytes())
    check(
        scenes["scene_count"] == len(out) == len(scenes["scene_ids"])
        and set(scenes["scene_ids"]) == set(out),
        "installed scene index",
    )
    aggregate = digest("".join(h for b, p, h in out.values()).encode())
    check(
        aggregate == "8574f3f9233010fe5457f60e09881c7b9e0949698882fb8b22b886450df3b486",
        "contract seal sequence",
    )
    check(
        len(catalog) == 11885 and len(ready) == 52 and len(lookup) == 153, "catalog cardinalities"
    )
    return ready, sorted(set(lookup) - set(out)), out


def match_rows(plan, template, n, idx):
    k = template["identity"]
    resource = k["resource"]
    action = k["action"]
    sha = k["parameter_sha256"]
    b = plan["provenance"].get("row_bindings", [])
    if b:
        match = b[n]
        check(match["template"] == n and match["identity_determined"], ("template", n))
        choices = match["exact_action_matches"]
        candidates = [
            r
            for r in choices
            if (r["resource"], r["action"], r["parameter_sha256"]) == (resource, action, sha)
        ]
        check(len(candidates) == 1, ("identity", n, k))
        return candidates[0]["row"], match["row_sha256"]
    check(
        plan["mode"]["kind"] == "held_water_sword"
        and resource == "0x60000019f"
        and action == 25329 + n // 2,
        "water",
    )
    check(template["id"] == f"{action}-{n % 2}", "water label")
    check([i for i, r in enumerate(idx[1]) if not u32(r, 72) & 128] == [0, 1], "water receiver")
    return n % 2, digest(idx[1][n % 2])


def delta(row, current):
    check(len(row[0]) == len(current[0]) == 336, "parameter width")
    check(row[2] == current[2], "extension changes need a separate review")
    diff = [[n, a, b] for n, (a, b) in enumerate(zip(row[0], current[0])) if a != b]
    fields = {}
    for n in sorted({x & ~1 for x, a, b in diff}):
        fields[hex(n)] = [u16(r[0], n) for r in (row, current)]
    return fields


def agenda(entry, idx, rows, ids, globals_n, globals_rows):
    local = entry.records(5)
    spawns = entry.records(7)
    p, collisions, ext, trans, refs, pad, action = rows[idx]
    events = []
    for order, cmd, tick, arg in event_slots(p, ext):
        path, i = route(cmd, entry, globals_n)
        check(not path.startswith("out_"), (idx, cmd, path))
        summary = resolve_spawn(spawns[i], ids, rows, globals_rows) if path == "spawn" else None
        sha = (
            digest(local[i]) if path == "local" else digest(spawns[i]) if path == "spawn" else None
        )
        events.append([order, cmd, tick, arg, path, i, sha, summary])
    return dict(
        events=events,
        transition_counts=list(map(len, trans)),
        transition_sha256=[digest(b"".join(section)) for section in trans],
        resource_entry=entry.index,
        parameter_index=idx,
        parameter_sha256=digest(p),
        skill=u32(p, 0xDC),
        trigger=u16(p, 18),
        duration=i16(p, 20),
        base=i16(p, 22),
        action=action,
        hit_count=len(collisions),
    )


def survey():
    ready, gaps, installed = controls()
    bank, tab, binding, _ = split_binding()
    g = bank[tab["0x5525"]["index"]]
    bg = [g[i : i + 192] for i in range(0, len(g), 192)]
    glob = tab["0x6832"]["rows"]
    vm = Lab()
    fixture(vm)
    book = {}
    for k, (meta, before, after) in binding.items():
        old, oi = split_action(before)
        new, ni = split_action(after)
        book[k] = meta, old, oi, new, ni
    index = {}
    details = {}
    hits = {}
    counts = Counter()
    kinds = Counter()
    classes = Counter()
    modes = Counter()
    deltas = Counter()
    for key, (b, p, h) in installed.items():
        mode = p["mode"]["kind"]
        modes[mode] += 1
        classes[str(b["school"]) + "/" + str(b["weapon_class"])] += 1
        samples = []
        for n, t in enumerate(p["templates"]):
            r = t["identity"]
            k, a, sha = r["resource"], r["action"], r["parameter_sha256"]
            meta, old, oi, new, ni = book[k]
            cand = [j for j in oi[a] if digest(old[j][0]) == sha]
            check(len(cand) == 1 and len(ni[a]) == 1, (key, n, "source mapping"))
            previous = old[cand[0]]
            j = ni[a][0]
            current = new[j]
            slot, rhash = match_rows(p, t, n, previous)
            check(
                0 <= slot < min(len(previous[1]), len(current[1]))
                and digest(previous[1][slot]) == rhash,
                (key, n, "historical digest"),
            )
            payload = current[1][slot]
            check(
                digest(payload) == rhash and payload == previous[1][slot] and len(payload) == 192,
                (key, n, "current payload changed"),
            )
            code = f"{k}/{a}"
            if code not in details:
                info = agenda(binding[k][2], j, new, ni, glob, bg)
                changes = delta(previous, current)
                info.update(
                    resource=k,
                    parameter_changes_u16=changes,
                    previous_index=cand[0],
                    previous_parameter_sha256=sha,
                    other_collision_changes=current[1] != previous[1],
                    reference_changes=[
                        i for i, (x, y) in enumerate(zip(previous[3], current[3])) if x != y
                    ],
                )
                check(
                    info["base"] == i16(previous[0], 22)
                    and info["duration"] == i16(previous[0], 20)
                    and info["trigger"] == u16(previous[0], 18),
                    "base debit changed",
                )
                details[code] = info
                deltas.update(changes.keys())
            info = details[code]
            tag = code + "/" + str(slot)
            if tag not in hits:
                ref = current[4][0][slot]
                allowed = [gate(vm, u32(payload, 72), kind) for kind in (0, 1, None)]
                hits[tag] = dict(
                    code=code,
                    slot=slot,
                    direct_ref=ref,
                    sha256=rhash,
                    brief=brief(ref, payload),
                    allowed=allowed,
                    triggers=[list(z) for z in trigger_slots(payload)],
                )
            if mode == "held_water_sword":
                check(
                    hits[tag]["allowed"][0]
                    and [q for q, z in enumerate(current[1]) if gate(vm, u32(z, 72), 0)] == [0, 1],
                    "water receiver rule",
                )
            if "settlement" in t:
                stamp = t["settlement"]
                check(
                    motion(payload)[:2] == [stamp["physical_motion"], stamp["elemental_motion"]],
                    "old settlement motion mismatch",
                )
                counts["explicit_motion"] += 1
            packet = {
                k: v
                for k, v in t["packet"].items()
                if k not in ("object", "incarnation", "owner", "source_tag")
            }
            samples.append(
                dict(
                    **{f: v for f, v in t.items() if f not in ("identity", "packet")},
                    hit=tag,
                    packet=packet,
                )
            )
            kinds[packet["kind"]] += 1
            counts["templates"] += 1
            counts["parameter_changed"] += int(bool(info["parameter_changes_u16"]))
            counts["references_changed"] += int(bool(info["reference_changes"]))
            counts["unselected_hits_changed"] += int(info["other_collision_changes"])
        index[key] = dict(
            seal=h,
            name=b["name"],
            school=b["school"],
            weapon_class=b["weapon_class"],
            selection_class=b.get("selection_weapon_class"),
            scene=b["scene"],
            mode=p["mode"],
            templates=samples,
        )
    checks = [
        len(installed),
        len(gaps),
        len(details),
        len(hits),
        counts["templates"],
        counts["explicit_motion"],
        counts["parameter_changed"],
        counts["references_changed"],
    ]
    print(checks, counts, deltas, classes)
    check(checks == [144, 9, 110, 171, 591, 100, 73, 575], "historical objective review")
    check(
        (
            kinds["prepared_actor"],
            kinds["owner_weapon_projectile"],
            kinds["unimbued_owner_projectile"],
        )
        == (575, 12, 4),
        "packet families",
    )
    print("flags", Counter(tuple(v["allowed"]) for v in hits.values()))
    print(
        "ordinary",
        [
            (q, v["skill"], v["trigger"], v["duration"], v["base"])
            for q, v in details.items()
            if v["parameter_changes_u16"]
        ],
    )
    print(
        "selected",
        [
            (q, v["brief"], v["triggers"])
            for q, v in hits.items()
            if q in ("0x600000184/25517/2", "0x6000000fd/25244/0")
        ],
    )
    print(
        "spawn",
        [
            (q, len(v["events"]))
            for q, v in details.items()
            if any(x[4] == "spawn" for x in v["events"])
        ],
    )
    seal = compact(
        "scenario-index",
        dict(coverage="reference bindings only", entries=index, actions=details, hits=hits),
    )
    results = dict(
        controls=dict(
            catalog=CAT, scenes=SCENES, contracts=144, ready_selections=len(ready), absent_ids=gaps
        ),
        counts=dict(counts),
        actions=len(details),
        distinct_hits=len(hits),
        modes=dict(modes),
        classes=dict(classes),
        packets=dict(kinds),
        fields=dict(deltas),
        changed={
            k: v["parameter_changes_u16"] for k, v in details.items() if v["parameter_changes_u16"]
        },
        seal=seal,
    )
    write("scenario-summary.json", results)


if __name__ == "__main__":
    survey()
