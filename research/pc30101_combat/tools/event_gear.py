"""Prove event gear thresholds from concrete mixed reward records and direct stat rebuilds."""

from itertools import product

from compatibility import piece
from equipment import INVENTORY, initialize
from lab import WORK, check, digest, i32, p32, u16, u32, write
from machine import ACTOR, BANK, PLAYER, STATE
from panel import gate, passes
from scene_contact import init
from scene_weapons import load_record
from stat_builder import BASE, build
from stock import identity
from water_loadout import reset_actor

ROLES = (
    ((4, 0xD1FD), (5, 0xF805), (6, 0xAD3F), (7, 0x19BC), (8, 0xB711), (0, 0xDC25)),
    (
        (5, 0xCCD4),
        (6, 0x6FD6),
        (7, 0x771C),
        (0, 0x603F),
        (9, 0xF1BD),
        (8, 0xF629),
        (10, 0x8C22),
        (1, 0x86B5),
    ),
)
OFFSETS = {0xDCCE: 0x438, 0xC28B: 0x534, 0x6B5B: 0x53B, 0x579F: 0x53E, 0x7F18: 0x43B}


def load_items(vm):
    generated = load_record("event-equipment")
    items = [{}, {}]
    attest = []
    check(
        len(generated["empty_skill_controls"]) == 2
        and all(
            row["matches"] == 0 and row["empty"] == 65536
            for row in generated["empty_skill_controls"]
        ),
        "empty accessory controls",
    )
    for j, row in enumerate(generated["equipment"]):
        k = row["request"]["item_id"]
        style = 0 if j < 6 else 1
        slot = next(p for p, m in ROLES[style] if m == k)
        result = row["result"]
        check(
            result["matches"] == result["seeds"] == 65536 and len(result["outcomes"]) == 1,
            "exhaustive",
        )
        choice = result["outcomes"][0]
        seed = choice["seed"]
        raw = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
        check(len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == seed, "materialization")
        effects = [
            (u32(raw, i + 4), i32(raw, i + 8))
            for i in range(0x34, 0xDC, 24)
            if u32(raw, i + 4) != 0xFFFFFFFF
        ]
        role = piece(k, vm.items[k])
        marker = int(role["marker"], 16)
        check(
            effects == [(v["effect_id"], v["value"]) for v in choice["effects"]]
            and (marker, 0) in effects,
            "set source",
        )
        check(int(role["school"], 16) & (0x800 << style), "style owner")
        record = identity(raw[:232], j)
        req = gate(vm, record) if 4 <= slot <= 10 else []
        check(not req or passes(vm, record, BASE), "equipment prerequisites")
        print(style, slot, hex(k), role["slot"], hex(marker), req, flush=True)
        items[style][slot] = record
        attest.append([style, slot, hex(k), role["slot"], hex(marker), req, seed, digest(raw)])
    vm.event_gear = items
    return attest


def equip(vm, style, skip=(), skill=None):
    reset_actor(vm)
    items = {(style, slot): b for slot, b in vm.event_gear[style].items() if slot not in skip}
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    initialize(vm, items, style, BASE, held=1)
    if skill is not None:
        from passive_skills import collect, setskill

        vm.put(ACTOR + 0x590, vm.peek(INVENTORY, 0x1EE8))
        setskill(vm, 0xE8F6, enabled=int(skill))
        applied = collect(vm, style)
        check(
            applied == ([(0x8556, 60, 0)] if skill else []), ("skill E8F6", style, skill, applied)
        )
    result = build(vm)
    keys = {k: (v, n) for k, v, n in result[-1] if k in OFFSETS}
    a, b = ({4, 5, 6, 7}, {8, 0}) if not style else ({0, 5, 6, 7, 9}, {8, 10, 1})
    n, m = len(a.difference(skip)), len(b.difference(skip))
    expected = {}
    if style == 0:
        if n == 4:
            expected[0xDCCE] = 55
        if m == 2:
            expected[0xC28B] = 0
    else:
        if m == 3:
            expected[0xDCCE] = 100
        if n >= 4:
            expected[0x6B5B] = 0
        if 9 not in skip:
            expected[0x579F] = 22 + 80 * (n == 5)
    if 8 not in skip:
        expected[0x7F18] = 9
    check(
        {k: v for k, (v, d) in keys.items()} == expected,
        ("source identity", style, skip, keys, expected),
    )
    fields = {hex(k): vm.peek(BANK + pos, 1)[0] for k, pos in OFFSETS.items()}
    check(all(fields[hex(k)] == int(k in expected) for k in OFFSETS), ("bank", style, skip, fields))
    return [
        style,
        list(skip),
        vm.val(STATE + 0x24),
        [[hex(k), v, n] for k, (v, n) in keys.items()],
        fields,
        digest(vm.peek(INVENTORY, 0x1EE8)),
    ]


def main():
    vm = init()
    rows = load_items(vm)
    check(
        [r[3] for r in rows]
        == [
            "head",
            "torso",
            "arms",
            "legs",
            "feet",
            "melee",
            "torso",
            "arms",
            "legs",
            "melee",
            "accessory",
            "feet",
            "accessory",
            "melee",
        ],
        "typed positions",
    )
    levels = []
    for style in range(2):
        for bits in product((0, 1), repeat=len(ROLES[style])):
            skip = tuple(s for (s, k), off in zip(ROLES[style], bits, strict=True) if off)
            levels.append(equip(vm, style, skip))
    check(len(levels) == 320 and len({r[-1] for r in levels}) == 320, "all distinct masks")
    check(levels[0] == equip(vm, 0) and levels[64] == equip(vm, 1), "cross-style revisit")
    write(
        "event-gear.json",
        dict(
            scope="Concrete mixed-set reward controls with the five accessory skill keys in the host fixture. All subsets include omissions as threshold controls. These are not candidate loadout recommendations.",
            items=rows,
            item_columns="style slot item role line requirements seed sha256".split(),
            columns="style omitted attack selected_groups enabled inventory_digest".split(),
            rows=levels,
        ),
    )
    write("event-gear-native.json", vm.receipt())
    print("PASS", len(levels), levels[0][:5], levels[64][:5])


if __name__ == "__main__":
    main()
