"""Check generated Spirit Force grades and their stacking over dual-sword and talon owners."""

from itertools import product

from channel_credit import FIELDS
from ignition_set import (
    ALL,
    BASE,
    REN,
    WATER,
    identity,
    init,
    passes,
    sources,
    wear,
)
from lab import WORK, check, digest, i32, u16, u32, write
from machine import BANK
from scene_weapons import load_record

GROUPS = (0x9554, 0x68A5, 0xA453)
SLOTS = (4, 6, 8, 1)


def grade(vm):
    return [i32(vm.peek(BANK + addr, 4)) for addr in FIELDS]


def records(vm):
    bundle = load_record("credit-equipment")["equipment"]
    refs = {
        int(g[0], 16): {int(v, 16) for v in g[9]}
        for g in load_record("groups")["rows"]
        if int(g[0], 16) in GROUPS
    }
    occupied = {u16(vm.resentment[k]): k for k in ALL}
    vm.variants = {slot: [vm.resentment[slot]] for slot in (*SLOTS, 9)}
    vm.primary = {k: [vm.rolled[k]] for k in (0xE31B, 0x8C65)}
    compact = []
    check(
        len(bundle) == len(set((x["group"], x["request"]["item_id"]) for x in bundle)) == 36,
        "requests",
    )
    for item in bundle:
        r = item["request"]
        k = r["item_id"]
        out = item["result"]
        g = item["group"]
        ids = refs[g]
        check(
            r["want"]
            and set(r["want"][0]) == ids
            and out["seeds"] == 65536
            and r["difficulty"] == 4
            and r["rarity"] == 5,
            "group inputs",
        )
        if not out["matches"]:
            check(k in (0x87C8, 0xFAF9, 0xF1BD) and not out["outcomes"], "negative coverage")
            continue
        (result,) = out["outcomes"]
        seed = result["seed"]
        raw = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
        check(
            len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == seed and u16(raw, 6) == 200,
            "witness identity",
        )
        entries = [
            (u32(raw, i + 4), i32(raw, i + 8))
            for i in range(0x34, 0xDC, 24)
            if u32(raw, i + 4) != 0xFFFFFFFF
        ]
        check(
            entries == [(e["effect_id"], e["value"]) for e in result["effects"]], "effect binding"
        )
        ((key, val),) = [(eid, v) for eid, v in entries if eid in ids]
        slot = occupied.get(k)
        compact.append([hex(g), hex(k), slot, out["matches"], seed, hex(key), val, digest(raw)])
        if k in vm.primary:
            check(val == 4 and len(vm.primary[k]) == 1 + GROUPS.index(g), "held witness")
            vm.primary[k].append(raw[:232])
        if slot in vm.variants:
            check(
                (0xA7A1, 0) in entries and len(vm.variants[slot]) == 1 + GROUPS.index(g),
                "fixed set witness",
            )
            check(val == {1: 4, 9: 3}.get(slot, 2), "grade witness")
            rec = identity(raw[:232], slot)
            check(slot == 1 or passes(vm, rec, BASE), "requirements")
            vm.variants[slot].append(rec)
    check(
        len(compact) == 27 and all(len(v) == 4 for v in vm.variants.values()), "complete controls"
    )
    return compact


def select(vm, choices):
    for slot, pick in zip(SLOTS, choices, strict=True):
        vm.resentment[slot] = vm.variants[slot][pick]
    return expected_grade(choices)


def expected_grade(choices, active=0, accessory=0):
    out = []
    for j in (1, 2, 3):
        contributors = [2 for s, v in zip(SLOTS, choices, strict=True) if s != 1 and v == j]
        if active == j:
            contributors.append(4)
        if accessory == j:
            contributors.append(3)
        out.append(max(contributors) + len(contributors) - 1 if contributors else -1)
    return out


def main():
    vm = init()
    sources(vm)
    data = records(vm)
    output = []
    for name in (WATER, REN):
        code = vm.scenes["entries"][name]["templates"][0]["hit"].split("/")[0]
        for choices in product(range(4), repeat=4):
            expected = select(vm, choices)
            label = wear(vm, code, cast=False)
            observed = grade(vm)
            check(label[1] and observed == expected, ("grade", choices, expected, observed, label))
            output.append([name, choices, observed, *label[-3:], vm.val(BANK + 0x5E4)])
    check(len({z[-2] for z in output}) == 512, "distinct inventories")
    write(
        "credit-gear.json",
        dict(
            scope="Generated independent item rolls, synthetic identities and a seven-piece reward. Only the four declared slots vary.",
            fields=list(map(hex, FIELDS)),
            groups=list(map(hex, GROUPS)),
            positions=SLOTS,
            columns="selector choices grades attack ki inventory capacity_bonus".split(),
            witness_columns="group item slot matches seed effect grade sha256".split(),
            witnesses=data,
            rows=output,
        ),
    )
    write("credit-gear-native.json", vm.receipt())
    print(
        "PASS",
        len(data),
        len(output),
        len({tuple(z[2]) for z in output}),
        set(z[3] for z in output),
        set(z[4] for z in output),
        set(z[-1] for z in output),
    )


if __name__ == "__main__":
    main()
