"""Constrained one-style slot upper bounds. Condition on active fixed members, not inventory ownership."""

import json
from collections import Counter, defaultdict

from lab import RECORDS, Archive, check, u16, u32, write
from names import labels

ARMOR = {
    0xDF9: "head",
    0x2B2F: "torso",
    0x7B7: "arms",
    0x403B: "legs",
    0x9A9: "feet",
    0x2D32: "accessory",
}


def piece(k, r):
    typ = r[0x182]
    category = (
        {1: "melee", 2: "ranged"}.get(typ) or ARMOR.get(u32(r, 0x60)) if typ in (1, 2, 3) else None
    )
    mid = u32(r, 0x68)
    return dict(
        item=hex(k),
        zh=labels()["zh"].get(mid),
        en=labels()["en"].get(mid),
        slot=category,
        school=hex(u32(r, 0xB0) & 0x1800),
        marker=hex(u16(r, 0x154)),
    )


def calc():
    sets = json.loads((RECORDS / "sets.json").read_bytes())["sets"]
    ar = Archive()
    aliases = ar.rows(901, 216)
    items = {u16(b, 0x152): b for b in ar.rows(282, 416)}
    inventory = {k: piece(k, r) for k, r in items.items() if k and r[0x182] in (1, 2, 3)}
    magatama = [
        z
        for z in inventory.values()
        if z["slot"] == "accessory" and "yasakani" in (z["en"] or "").lower()
    ]
    print("Yasakani", magatama)
    print(
        "effects",
        [(hex(u16(b)), hex(u16(b, 2)), hex(u32(b, 36))) for b in aliases if u16(b, 2) == 0x38BA],
    )
    direct = {}
    fixed = defaultdict(list)
    for z in inventory.values():
        if z["marker"] != "0x0":
            fixed[z["marker"]].append(z)
    for key, s in sets.items():
        if s["kind"] != "set":
            continue
        rows = [inventory[k] for k in s["pieces"] if k]
        for a in rows:
            check(a["slot"] and a["marker"] == key, ("member", key, a))
        direct[key] = rows
    declared = [a for v in fixed.values() for a in v]
    listed = [a for v in direct.values() for a in v]
    extra = [a for a in declared if a not in listed]
    check(
        len(declared) == 415
        and len(listed) == len({a["item"] for a in listed}) == 407
        and len(extra) == 8,
        "declared split",
    )
    print("extra", [(a["item"], a["zh"], a["marker"], a["slot"]) for a in extra])
    print("counts", Counter(a["slot"] for a in declared), Counter(a["slot"] for a in listed))
    left, right = direct["0x4cc3"], direct["0xc43e"]
    for a in (left, right):
        print("list", [(z["zh"], z["slot"], z["school"]) for z in a])
    mismatch = {
        k: dict(defined=[x["item"] for x in v], declared=[x["item"] for x in fixed[k]])
        for k, v in direct.items()
        if {x["item"] for x in v} != {x["item"] for x in fixed[k]}
    }
    print(
        "fixed",
        len(fixed),
        len(direct),
        sum(len(v) for v in direct.values()),
        len(mismatch),
        list(mismatch.items())[:3],
    )
    # Deliberately over-allow the two weapon slots. Each set only has one melee or none here.
    legal = []
    for mask in range(1 << (len(left) + len(right))):
        chosen = [z for i, z in enumerate(left + right) if mask >> i & 1]
        counts = Counter(z["slot"] for z in chosen)
        if all(n <= (2 if k == "melee" else 1) for k, n in counts.items()):
            legal.append((sum(z in left for z in chosen), sum(z in right for z in chosen)))
    front = sorted(
        (a, b)
        for a, b in set(legal)
        if not any(x >= a and y >= b and x + y > a + b for x, y in legal)
    )
    print("relaxation", len(legal), max(sum(x) for x in legal), front)
    check(not any(a >= 4 and b >= 4 for a, b in legal), "joint five-piece threshold")
    check(
        all(
            not t["cross_style"]
            for s in sets.values()
            for _, t in s["tiers"]
            if t["reward_group_id"] == 0xF2CA
        ),
        "foreign style rewards",
    )
    write(
        "slot-bounds.json",
        dict(
            scope="Single-style, ordinary matching fixed members. Includes two melee slots, ignores school, ownership and ability requirements. Impossible in this relaxation also rules out a stricter subset.",
            declared_counts=Counter(a["slot"] for a in declared),
            listed_counts=Counter(a["slot"] for a in listed),
            unmatched_declarations=extra,
            yasakani=magatama,
            active_fixed_members=direct,
            declared_membership_differences=mismatch,
            pair=["0x4cc3", "0xc43e"],
            considered=1 << (len(left) + len(right)),
            pass_capacity=len(legal),
            max_combined=max(sum(x) for x in legal),
            frontier=front,
            simultaneous_reduced_fives=False,
        ),
    )


if __name__ == "__main__":
    calc()
