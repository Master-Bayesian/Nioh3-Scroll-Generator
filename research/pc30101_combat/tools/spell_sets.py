"""Compare ordinary set counts, one-piece reductions and spell grades on generated owners."""

from itertools import product

from compatibility import piece
from equipment import INVENTORY, initialize
from lab import WORK, check, digest, i32, p32, u16, u32, write
from machine import BANK, PLAYER, STATE
from panel import gate, passes
from scene_contact import init
from scene_weapons import load_record
from stat_builder import BASE, build
from status_factory import pointer
from stock import identity
from water_loadout import reset_actor

SLOTS = (0, 1, 4, 5, 6, 7, 8, 9, 10)
SETS = (0xBABD, 0x124)
THRESHOLD = (7, 6)
EFFECT = (0x8505, 0xA180)
FIELD = (0x728, 0xBE4)


def load_items(vm):
    rows = load_record("spell-equipment")["equipment"]
    check(len(rows) == 18, "spell sources")
    data = []
    vm.spell_items = [{}, {}]
    for j, r in enumerate(rows):
        k = r["request"]["item_id"]
        style = j // 9
        slot = SLOTS[j % 9]
        out = r["result"]
        marker = SETS[style]
        check(
            out["matches"] == (3744, 3745)[style]
            and out["seeds"] == 65536
            and len(out["outcomes"]) == 1,
            "seed domain",
        )
        choice = out["outcomes"][0]
        seed = choice["seed"]
        raw = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
        check(len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == seed, "seed record")
        effects = [
            (u32(raw, i + 4), i32(raw, i + 8))
            for i in range(0x34, 0xDC, 24)
            if u32(raw, i + 4) != 0xFFFFFFFF
        ]
        role = piece(k, vm.items[k])
        check(
            effects == [(v["effect_id"], v["value"]) for v in choice["effects"]]
            and (marker, 0) in effects,
            "item source",
        )
        check(any(x == 0x53D4 for x, v in effects) == (slot == 9), "reduction item")
        check(int(role["school"], 16) & 0x800, ("style owner", hex(k), role))
        record = identity(raw[:232], j)
        req = gate(vm, record) if 4 <= slot <= 10 else []
        check(not req or passes(vm, record, BASE), "equipment prerequisites")
        vm.spell_items[style][slot] = record
        data.append([hex(marker), slot, hex(k), role["slot"], req, seed, digest(raw)])
    return data


def equip(vm, j, slots, *, familiarity=None):
    reset_actor(vm)
    items = {(0, key): vm.spell_items[j][key] for key in slots}
    if familiarity is not None:
        w = items[0, 0]
        items[0, 0] = w[:0x14] + p32(familiarity) + w[0x18:]
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    initialize(vm, items, 0, BASE, held=1)
    result = build(vm)
    check(pointer(vm, STATE + 0x7C0) == BANK, "damage bank pointer")
    grades = [i32(vm.peek(BANK + k, 4)) for k in FIELD]
    sources = [[hex(k), v, n] for k, v, n in result[-1] if k in EFFECT]
    qualified = len(slots) + (9 in slots) >= THRESHOLD[j]
    check(
        (grades[j] >= 0) == qualified and grades[1 - j] < 0 and bool(sources) == qualified,
        ("spell trigger grade", j, slots, grades, sources),
    )
    return [
        j,
        slots,
        vm.val(STATE + 0x24),
        vm.val(STATE + 0x1C4),
        grades,
        sources,
        digest(vm.peek(INVENTORY, 0x1EE8)),
    ]


def main():
    vm = init()
    data = load_items(vm)
    print("sources", [r[:4] for r in data[:9]], flush=True)
    rows = []
    for j in (0, 1):
        for n in range(5, 8):
            print("selected", equip(vm, j, list(SLOTS[:n]))[:6], flush=True)
        for bits in product((0, 1), repeat=9):
            slots = [s for s, x in zip(SLOTS, bits, strict=True) if x]
            rows.append(equip(vm, j, slots))
    print(
        "counts", len(rows), len({r[-1] for r in rows}), sum(bool(r[5]) for r in rows), flush=True
    )
    check(len({r[-1] for r in rows}) == 1023, "empty only overlap")
    write(
        "spell-sets.json",
        dict(
            scope="Independent R5 rewards with witnessed item seeds on a synthetic samurai owner. Slot 9 is the only reduction. Does not assert co-acquisition or availability of a cast.",
            item_columns="marker slot item kind requirements seed hash".split(),
            items=data,
            columns="source_index slots attack jutsu grades sources inventory".split(),
            rows=rows,
        ),
    )
    write("spell-sets-native.json", vm.receipt())


if __name__ == "__main__":
    main()
