"""Bind three Grace witnesses and a ninja family to current actor banks and skill classes."""

from itertools import combinations

from compatibility import piece
from curves import by_key
from lab import WORK, check, digest, f32, i32, p32, u16, u32, write
from machine import BANK, PLAYER, STATE, fl
from panel import gate, passes
from resources import option_rows
from scene_contact import INVENTORY, VITAL, bind, context, init
from scene_weapons import load_record
from spell_sets import SLOTS
from stat_builder import BASE, build, initialize
from stock import identity
from water_loadout import reset_actor

MARKERS = (0x4FE4, 0x71F6, 0x47EC, 0xC279)
BONUS = (0x5E16, 0xDD84, 0xAE4B, 0xE71C)
FIELDS = (0x722, 0x723, 0x358, 0xBC8)
NINJA = (4, 5, 6, 7, 8, 0, 1)
ROLE = (
    "melee",
    "melee",
    "ranged",
    "ranged",
    "head",
    "torso",
    "arms",
    "legs",
    "feet",
    "accessory",
    "accessory",
)


def sources(vm):
    members = load_record("combat-equipment")["equipment"]
    check(len(members) == 34, "grace and fixed pieces")
    vm.witness = [{} for _ in MARKERS]
    evidence = []
    for j, r in enumerate(members):
        i = j // 9
        slots = SLOTS if i < 3 else NINJA
        slot = slots[j % 9]
        marker = r["marker"]
        k = r["request"]["item_id"]
        result = r["result"]
        check(
            result["matches"] == (3745 if i < 3 else 65536)
            and result["seeds"] == 65536
            and marker == MARKERS[i],
            "generation",
        )
        b = result["outcomes"][0]
        raw = (WORK / "rolls" / f"{k:04x}-{b['seed']}.bin").read_bytes()
        check(len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == b["seed"], "record")
        effects = [
            (u32(raw, n + 4), i32(raw, n + 8))
            for n in range(0x34, 0xDC, 24)
            if u32(raw, n + 4) != 0xFFFFFFFF
        ]
        check(
            effects == [(v["effect_id"], v["value"]) for v in b["effects"]]
            and (marker, 0) in effects,
            ("raw effects", k, effects),
        )
        check(any(x == 0x53D4 for x, y in effects) == (slot == 9), "reduction item")
        data = piece(k, vm.items[k])
        style = int(i == 3)
        check(
            data["slot"] == ROLE[slot] and int(data["school"], 16) & (0x800 << style),
            ("position", slot, data),
        )
        rec = identity(raw[:232], j)
        req = gate(vm, rec) if slot >= 4 else []
        check(not req or passes(vm, rec, BASE), ("stat gate", slot, req))
        vm.witness[i][slot] = rec
        evidence.append([hex(marker), slot, hex(k), data["slot"], req, b["seed"], digest(raw)])
    vm.options = {u32(b, 20): fl(i32(b, 16) * f32(b, 24)) for b in option_rows(vm.ar)}
    vm.linear = by_key(vm.ar, False)
    return evidence


def wear(vm, i, slots=None, *, cast=True):
    style = int(i == 3)
    reset_actor(vm)
    if slots is None:
        slots = SLOTS[:7] if i < 3 else NINJA
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    items = {(style, n): vm.witness[i][n] for n in slots}
    check(len({u32(b, 28) for b in items.values()}) == len(slots), "no duplicated identity")
    initialize(vm, items, style, BASE, held=1)
    result = build(vm)
    flags = [vm.fp(BANK + k) if k == 0x358 else vm.peek(BANK + k, 1)[0] for k in FIELDS]
    rewards = [(hex(k), v, n) for k, v, n in result[-1] if k in BONUS]
    expected = len(slots) + (9 in slots) >= 7
    check(
        bool(flags[i]) == expected and any(k == hex(BONUS[i]) for k, v, n in rewards) == expected,
        ("reward", i, slots, flags, rewards),
    )
    key = None
    if cast:
        hand = u16(items[style, 0])
        kind = u32(vm.items[hand], 0x58)
        category = vm.items[hand][0x15C]
        choices = [
            (name, v)
            for name, v in vm.scenes["entries"].items()
            if v["school"] == ("samurai", "ninja")[style]
            and v["weapon_class"] == category
            and (len(v["templates"]) == 1 or name == "ninja-dual-swords-water-sword-water-held")
            and v["templates"][0]["packet"]["kind"] == "prepared_actor"
        ]
        check(choices, ("available controls", hex(hand), style, hex(kind), category))
        name, entry = next(
            ((n, e) for n, e in choices if n == "katana-light" or n.endswith("-none-quick")),
            choices[0],
        )
        key = entry["templates"][0]["hit"]
        code = key.split("/")[0]
        check(int(vm.weapon_info[code]["token"], 16) == kind, "active action owner")
        bind(vm, vm.resources[code][2], style)
        vm.kind = kind
        vm.transition_kind = kind
        vm.code = code
        context(vm, False, 0.0, False, first=True)
        check(
            vm.val(VITAL + 0x2C) == style
            and vm.peek(VITAL + 0x590, 0x1EE8) == vm.peek(INVENTORY, 0x1EE8),
            "owner",
        )
    return [
        i,
        list(slots),
        flags,
        rewards,
        vm.val(STATE + 0x24),
        vm.val(STATE + 0x1C),
        digest(vm.peek(INVENTORY, 0x1EE8)),
        key,
    ]


def main():
    vm = init()
    records = sources(vm)
    options = {hex(k): vm.options[k] for k in (0xBDC5, 0xAD40, 0x24B1, 0xC417, 0xF422)}
    curves = {hex(k): vm.linear[k] for k in (0x1822, 0x5B15, 0x7081, 0xDCE6, 0x329)}
    print(options, [(x, [(z[0], z[1][0]) for z in v][:12]) for x, v in curves.items()], flush=True)
    rows = []
    for i in range(4):
        print("items", i, wear(vm, i), flush=True)
        slots = tuple(vm.witness[i])
        for n in range(5, 8):
            for group in combinations(slots, n):
                rows.append(wear(vm, i, group, cast=False))
    write(
        "combat-sets.json",
        dict(
            scope="Independent generated records and all five through seven-piece combinations within each family. Synthetic serials, no ownership inferred.",
            sources=records,
            options=options,
            curves=curves,
            columns="family slots fields rewards attack ki fingerprint selector".split(),
            rows=rows,
        ),
    )
    write("combat-sets-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
