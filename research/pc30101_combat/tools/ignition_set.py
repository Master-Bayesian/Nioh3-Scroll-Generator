"""Prove the origin of the Spirit Force Ignition source with generated pieces."""

from compatibility import piece
from ignition import REN, WATER
from lab import WORK, check, digest, i32, p32, u16, u32, write
from machine import BANK, PLAYER, STATE
from panel import gate, passes
from scene_contact import INVENTORY, VITAL, bind, context, init
from scene_weapons import load_record
from stat_builder import BASE, build, initialize
from stock import identity
from water_loadout import reset_actor

FIXED = (4, 5, 6, 7, 8, 9, 1)
ROLES = ("head", "torso", "arms", "legs", "feet", "accessory", "melee", "accessory")
ALL = FIXED + (10,)


def sources(vm):
    bundle = load_record("ignition-equipment")
    members = bundle["equipment"]
    check(len(members) == 8 and members[-1]["request"]["item_id"] == 0xA05E, "ninja reduction")
    check(bundle["controls"][0]["matches"] == 0, "empty pool")
    wrong = piece(0x4987, vm.items[0x4987])
    check(
        wrong["slot"] == "accessory" and not int(wrong["school"], 16) & 0x1000,
        "same-name other school",
    )
    vm.resentment = {}
    evidence = []
    for slot, r, role in zip(ALL, members, ROLES, strict=True):
        k = r["request"]["item_id"]
        out = r["result"]
        check(
            out["matches"] > 0 and out["seeds"] == 65536 and len(out["outcomes"]) == 1, "generated"
        )
        b = out["outcomes"][0]
        raw = (WORK / "rolls" / f"{k:04x}-{b['seed']}.bin").read_bytes()
        check(len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == b["seed"], "record")
        effects = [
            (u32(raw, i + 4), i32(raw, i + 8))
            for i in range(0x34, 0xDC, 24)
            if u32(raw, i + 4) != 0xFFFFFFFF
        ]
        check(effects == [(v["effect_id"], v["value"]) for v in b["effects"]], "raw effects")
        check(
            ((0xA7A1, 0) in effects) == (slot != 10)
            and any(x == 0x53D4 for x, y in effects) == (slot == 10),
            "set markers",
        )
        data = piece(k, vm.items[k])
        check(data["slot"] == role and int(data["school"], 16) & 0x1000, ("ninja slot", slot, data))
        rec = identity(raw[:232], slot)
        requirements = gate(vm, rec) if slot >= 4 else []
        check(not requirements or passes(vm, rec, BASE), ("stat gate", slot, requirements))
        vm.resentment[slot] = rec
        evidence.append(
            [slot, hex(k), role, requirements, b["seed"], b["set_bonus_plus"], digest(raw)]
        )
    return evidence


def wear(vm, code, slots=FIXED, *, cast=True, collect_more=None):
    info = vm.weapon_info[code]
    check(info["style"] == 1, "ninja")
    reset_actor(vm)
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    items = {(1, 0): identity(vm.rolled[int(info["item"], 16)], 0)}
    items.update({(1, n): vm.resentment[n] for n in slots})
    check(len({u32(x, 28) for x in items.values()}) == len(items), "unique identity")
    initialize(vm, items, 1, BASE, held=1)
    if collect_more:
        collect_more(vm)
    result = build(vm)
    active = vm.peek(BANK + 0xDE, 1)[0]
    rewards = [(hex(k), v, n) for k, v, n in result[-1] if k in (0xF019, 0x7D73)]
    expected = sum(n in slots for n in FIXED) + (10 in slots) >= 7
    check(
        active == expected and any(k == "0xf019" for k, v, n in rewards) == expected,
        ("reward", slots, active, rewards),
    )
    if cast:
        bind(vm, vm.resources[code][2], 1)
        vm.kind = int(info["token"], 16)
        vm.transition_kind = vm.kind
        vm.code = code
        context(vm, False, 0.0, False, first=True)
        check(
            vm.val(VITAL + 0x2C) == 1
            and vm.peek(VITAL + 0x590, 0x1EE8) == vm.peek(INVENTORY, 0x1EE8),
            "owner",
        )
    return [
        slots,
        active,
        rewards,
        vm.val(STATE + 0x24),
        vm.val(STATE + 0x1C),
        digest(vm.peek(INVENTORY, 0x1EE8)),
    ]


def main():
    vm = init()
    evidence = sources(vm)
    print("fixed", evidence[-2:], flush=True)
    rows = []
    for name in (WATER, REN):
        code = vm.scenes["entries"][name]["templates"][0]["hit"].split("/")[0]
        for bits in range(256):
            slots = [k for i, k in enumerate(ALL) if bits >> i & 1]
            row = wear(vm, code, slots, cast=False)
            rows.append([name, *row])
        print("full", wear(vm, code), flush=True)
    check(sum(r[2] for r in rows) == 18 and len({r[-1] for r in rows}) == 512, "combinations")
    write(
        "ignition-set.json",
        dict(
            scope="A fixed set including a declared skill pool for the earring, an independent reduction accessory and two generated active weapon controls. Distinct synthetic serials. No drop or inventory claims.",
            sources=evidence,
            columns="name slots active rewards attack ki inventory".split(),
            rows=rows,
        ),
    )
    write("ignition-set-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
