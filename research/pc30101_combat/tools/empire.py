"""Check coexisting set rewards against real ninja weapon and armor slots."""

from compatibility import piece
from ignition_set import BASE, build, identity, initialize, reset_actor, sources
from lab import WORK, check, digest, i32, p32, u16, u32, write
from machine import BANK, PLAYER, STATE
from panel import gate, passes
from scene_contact import bind, context, init
from scene_weapons import load_record

CASTS = ("saber", "tyrant", "dual", "talons")
SLOTS = (4, 5, 6, 7, 8, 0)
ROLES = ("head", "torso", "arms", "legs", "feet", "melee")


def prepare(vm):
    sources(vm)
    vm.empire = {}
    bundle = load_record("empire-equipment")["equipment"]
    rows = []
    for slot, role, row in zip(SLOTS, ROLES, bundle, strict=True):
        k = row["request"]["item_id"]
        result = row["result"]
        check(result["seeds"] == result["matches"] == 65536, "complete domain")
        (out,) = result["outcomes"]
        seed = out["seed"]
        raw = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
        check(len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == seed, "identity")
        entries = [
            (u32(raw, i + 4), i32(raw, i + 8))
            for i in range(0x34, 0xDC, 24)
            if u32(raw, i + 4) != 0xFFFFFFFF
        ]
        check(
            entries == [(e["effect_id"], e["value"]) for e in out["effects"]]
            and (0x497A, 0) in entries,
            "fixed set",
        )
        data = piece(k, vm.items[k])
        check(data["slot"] == role and int(data["school"], 16) & 0x1000, "slot gates")
        vm.empire[slot] = identity(raw[:232], slot)
        check(not slot or passes(vm, vm.empire[slot], BASE), "stat gate")
        rows.append(
            [
                hex(k),
                slot,
                seed,
                digest(raw),
                gate(vm, vm.empire[slot]) if slot else [],
                vm.items[k][0x15C],
            ]
        )
    print(
        "templates",
        [(hex(k), vm.items[k][0x15C], hex(u32(vm.items[k], 0x58))) for k in (0x3451, 0x1A94)],
        flush=True,
    )
    return rows


def equip(vm, hand, mask, reduce=True, *, cast=False):
    slots = {
        n: vm.empire[n] if mask >> i & 1 else vm.resentment[n] for i, n in enumerate(SLOTS[:-1])
    }
    slots[9] = vm.resentment[9]
    if reduce:
        slots[10] = vm.resentment[10]
    slots[0] = vm.empire[0]
    slots[1] = vm.resentment[1]
    if hand == "tyrant":
        slots[0], slots[1] = slots[1], slots[0]
    elif hand in ("dual", "talons"):
        slots[0] = vm.rolled[0xE31B if hand == "dual" else 0x8C65]
    else:
        check(hand == "saber", "active")
    items = {(1, n): identity(v, n) for n, v in slots.items()}
    check(len({u32(x, 28) for x in items.values()}) == len(items), "disjoint inventory")
    reset_actor(vm)
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    initialize(vm, items, 1, BASE, held=1)
    result = build(vm)
    actual = [i32(vm.peek(BANK + 0x6E8, 4)), vm.peek(BANK + 0xDE, 1)[0]]
    rewards = [(hex(k), v, n) for k, v, n in result[-1] if k in (0xAD9C, 0xF019)]
    a = int(hand in ("saber", "tyrant")) + mask.bit_count()
    b = 7 - mask.bit_count()
    estimate = [6 if a and a + reduce >= 3 else -1, int(b + reduce >= 7)]
    check(actual == estimate, ("set join", hand, mask, reduce, actual, estimate, rewards))
    entry = None
    if cast:
        key = u16(items[1, 0])
        kind = u32(vm.items[key], 0x58)
        cat = vm.items[key][0x15C]
        options = [
            (n, e)
            for n, e in vm.scenes["entries"].items()
            if e["school"] == "ninja"
            and e["weapon_class"] == cat
            and e["templates"][0]["packet"]["kind"] == "prepared_actor"
        ]
        entry = min(
            options, key=lambda z: (not z[0].endswith("-none-quick"), len(z[1]["templates"]))
        )[0]
        code = vm.scenes["entries"][entry]["templates"][0]["hit"].split("/")[0]
        check(kind == int(vm.weapon_info[code]["token"], 16), "weapon kind")
        bind(vm, vm.resources[code][2], 1)
        vm.kind = kind
        vm.transition_kind = kind
        vm.code = code
        context(vm, False, 0.0, False, first=True)
    return [hand, mask, reduce, a, b, actual, rewards, vm.val(STATE + 0x24), entry]


def main():
    vm = init()
    pieces = prepare(vm)
    out = []
    for hand in CASTS:
        for mask in range(32):
            for reduced in (False, True):
                row = equip(vm, hand, mask, reduced, cast=mask == 1 and reduced)
                out.append(row)
                if row[-1]:
                    print(row, flush=True)
    both = [x for x in out if x[5] == [6, 1]]
    check(len(both) == 10, "both set rewards with both registered blades")
    write(
        "empire.json",
        dict(
            scope="Five armor positions split in all 32 ways, one fixed earring and optional reduction. Two registered blades in either order or a different primary with the fixed spare. No unbound accessories.",
            pieces=pieces,
            columns="primary armor_mask reduction empire_pieces resentment_pieces bank rewards attack sample_scene".split(),
            rows=out,
        ),
    )
    write("empire-native.json", vm.receipt())
    print("PASS", len(out), len(both))


if __name__ == "__main__":
    main()
