"""Assemble one neutral contact control for every historical request, including held modes."""

from collections import Counter

from lab import check, digest, u16, write
from machine import BANK, STATE, fl
from scene_contact import INVENTORY, arm, init, lookup
from scene_weapons import load_record
from water_loadout import FIRST, context, series


def water(vm, request, opening=False):
    templates = request["templates"]
    code = templates[0]["hit"].split("/")[0]
    arm(vm, code)
    context(vm, False, 0.0, True, first=True)
    check(vm.val(STATE + 0x24) > 0 and vm.fp(BANK + 0x38) == 0.0, "neutral active hand")
    data = series(vm, limit=3 if opening else None)
    check(data["finished"] != opening, "duration rule")
    rows = []
    for z in data["packets"]:
        phase, slot = z[:2]
        t = templates[2 * phase + slot]
        r, h = lookup(vm, t["hit"])
        check(
            r[0] == vm.wet[FIRST + phase][0][0] and h == r[1][slot] and u16(h, 8) == z[2],
            "water selector",
        )
        rows.append([t["id"], t["hit"], list(map(int, z[12][:3]))])
    check(sum(r[2][2] for r in rows) == data["sums"][2], "summation")
    return dict(
        inventory=digest(vm.peek(INVENTORY, 0x1EE8)),
        weapon=vm.weapon_info[code]["item"],
        attack=vm.val(STATE + 0x24),
        rows=rows,
        ki=vm.val(STATE + 0x1C),
        ending=data["steps"][-1][10],
        charges=[z[3] for z in data["steps"]],
    )


def main():
    vm = init()
    index = vm.scenes["entries"]
    first = next(e for e in index.values() if e["mode"]["kind"] == "held_water_sword")
    wet = [water(vm, first, v) for v in (False, True)]
    check(wet[0] == water(vm, first), "water repeat")
    check(wet[0]["rows"][:6] == wet[1]["rows"] and len(wet[1]["rows"]) == 6, "water opening")
    print("water", [(len(z["rows"]), sum(r[-1][2] for r in z["rows"])) for z in wet], flush=True)
    stock = load_record("scene-direct")["rows"]
    flights = load_record("scene-shots")
    shots = {(n, idx): (kind, k) for n, idx, kind, k in flights["links"]}
    active = {v["full"]["selector"]: v["full"] for v in load_record("held-scores")["rows"].values()}
    kinds = Counter()
    refs = Counter()
    hand = {}
    all_rows = {}
    for name, request in index.items():
        mode = request["mode"]
        branch = mode["kind"]
        templates = request["templates"]
        check(
            all(t["landed"] and t["scored"] and t["guard"] for t in templates), "template controls"
        )
        if branch == "fixed_contacts":
            kinds.update(["fixed"])
            b = stock[name]
            direct = {r[0]: r for r in b["records"]}
            rows = []
            for j, t in enumerate(templates):
                hit = t["hit"]
                kind = t["packet"]["kind"]
                refs.update([kind])
                if kind == "prepared_actor":
                    check(direct[j][1] == hit and (name, t["id"]) not in shots, "unique direct")
                    channels = direct[j][-1][4][:3]
                else:
                    cls, idx = shots[name, t["id"]]
                    row = flights["rows"][14 * idx]
                    check(
                        cls == kind and row[:3] == [idx, 0, hit] and j not in direct,
                        "unmodified projectile",
                    )
                    channels = row[8][:3]
                rows.append([t["id"], hit, list(map(int, channels))])
        elif branch == "held_water_sword":
            short = mode.get("objective") == "opening_three_actions"
            kinds.update(["water_opening" if short else "water_full"])
            check(
                [{k: v for k, v in t.items() if k != "peak_allows_coating"} for t in templates]
                == first["templates"],
                "shared contacts",
            )
            b = wet[int(short)]
            rows = b["rows"]
        else:
            kinds.update(["other_held"])
            b = active[name]
            rows = [[r[2], r[3], r[6]] for r in b["contacts"]]
        lookup_id = {(t["id"], t["hit"]) for t in templates}
        check(all((tid, h) in lookup_id for tid, h, z in rows), "contact coverage")
        same_hand = (request["school"], request["weapon_class"])
        proof = (b["weapon"], b["inventory"], b["attack"])
        check(
            hand.setdefault(same_hand, proof) == proof,
            ("one neutral inventory per class", name, hand[same_hand], proof),
        )
        total = 0.0
        for tid, h, split in rows:
            check(split[2] == sum(split[:2]) and split[2] >= 0, "packet sum")
            total = fl(total + split[2])
        all_rows[name] = dict(
            requested_mode=mode,
            coating_permission=[i for i, t in enumerate(templates) if t.get("peak_allows_coating")],
            weapon=proof[0],
            inventory=proof[1],
            attack=proof[2],
            template_count=len(templates),
            contact_count=len(rows),
            total=total,
            contacts=rows,
        )
    check(
        len(hand) == 15 and len(all_rows) == 144 and len(shots) == 16 and sum(refs.values()) == 171,
        "full selector inventory",
    )
    write(
        "selector-controls.json",
        dict(
            scope="All historical requests resolved to neutral candidates. One generated primary per style and match class. Buff-specific directions are retained as metadata only. Includes the learned Water Sword continuation. No accumulated receiver loss, buff qualification, action timing, encounter or collision claim.",
            counts=kinds,
            fixed=refs,
            classes=len(hand),
            water=wet,
            contact_columns="template hit split".split(),
            rows=all_rows,
        ),
    )
    write("selector-controls-native.json", vm.receipt())
    print("PASS", kinds, refs)


if __name__ == "__main__":
    main()
