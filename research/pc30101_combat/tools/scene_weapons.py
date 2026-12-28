"""Join every historical weapon request to a current original roll and rebuilt inventory."""

import json
import struct
from collections import Counter

from equipment import INVENTORY, initialize
from lab import RECORDS, WORK, check, digest, i32, p32, u16, u32, write
from machine import ACTOR, PLAYER, STATE
from motion_index import split_binding
from stat_builder import BASE, build
from water_loadout import build_lab, reset_actor

CURRENT = {
    (0, 0): 0x4BF7,
    (0, 1): 0x4167,
    (0, 3): 0x4007,
    (0, 4): 0xCCBB,
    (0, 5): 0x8A92,
    (0, 6): 0xCEBB,
    (0, 7): 0x1D33,
    (1, 0): 0xB9C8,
    (1, 1): 0xE31B,
    (1, 6): 0x8C65,
    (1, 12): 0xE75F,
    (1, 13): 0x275D,
    (1, 14): 0x4355,
    (1, 15): 0xD2FD,
    (1, 17): 0x3D07,
}
SPARE = 0x93A0


def load_record(name):
    return json.loads((RECORDS / f"{name}.json").read_bytes())


def verify(row):
    k = row["request"]["item_id"]
    source = row["result"]
    check(
        source["seeds"] == 65536 and source["matches"] == 3745 and len(source["outcomes"]) == 1,
        "seed sweep",
    )
    check(
        row["request"]
        == dict(
            item_id=k,
            want=[0xCE68],
            level=200,
            plus=30,
            rarity=5,
            difficulty=4,
            mode_mask=1,
            progress=[9999] * 4,
            limit=1,
        ),
        "reward inputs",
    )
    candidate = source["outcomes"][0]
    seed = candidate["seed"]
    raw = (WORK / "rolls" / f"{k:04x}-{seed}.bin").read_bytes()
    check(
        len(raw) == 240 and u16(raw) == k and u16(raw, 0x22) == seed and u16(raw, 6) == 200,
        ("identity", k),
    )
    lines = [
        (u32(raw, i + 4), i32(raw, i + 8))
        for i in range(0x34, 0xDC, 24)
        if u32(raw, i + 4) != 0xFFFFFFFF
    ]
    check(
        lines == [(r["effect_id"], r["value"]) for r in candidate["effects"]]
        and (0xCE68, 0) in lines
        and not candidate["set_bonus_plus"],
        ("ordered effects", k),
    )
    return raw[:232], dict(
        item=hex(k),
        seed=seed,
        record=digest(raw),
        candidate=candidate["candidate_digest"],
        lines=lines,
    )


def bridge(vm):
    materials = (
        load_record("generation-candidates")["equipment"]
        + load_record("additional-weapons")["equipment"]
    )
    needed = set(CURRENT.values()) | {SPARE}
    target = {
        r["request"]["item_id"]: verify(r) for r in materials if r["request"]["item_id"] in needed
    }
    check(len(target) == 16, "rolls")
    catalog = load_record("scenario-index")
    archive = vm.ar.rows(282, 416)
    entries = vm.resources if hasattr(vm, "resources") else split_binding()[2]
    all_classes = {}
    counter = Counter()
    for name, r in catalog["entries"].items():
        pair = (int(r["school"] == "ninja"), r["weapon_class"])
        codes = {v["hit"].split("/")[0] for v in r["templates"]}
        check(
            len(codes) == 1 and pair in CURRENT and r["selection_class"] in (None, pair[1]),
            ("objective", name, pair, codes),
        )
        code = codes.pop()
        check(all_classes.setdefault(pair, code) == code, "objective mapping")
        counter[pair] += 1
    check(set(all_classes) == set(CURRENT) and sum(counter.values()) == 144, "all requests")
    mapping = {}
    for pair, code in all_classes.items():
        k = CURRENT[pair]
        src = vm.items[k]
        j = archive.index(src)
        kind = u32(src, 0x58)
        style, category = pair
        meta = entries[code][0]
        check(
            u16(src, 0x152) == k
            and src[0x15C] == category
            and u16(src, 0xB0) & 0x1800 == 0x800 << style,
            ("item gates", j, k, category, src[0x15C], hex(u16(src, 0xB0))),
        )
        check(meta["table"] == 559 and int(meta["token"], 16) == kind, "resource token")
        mapping[code] = dict(
            **target[k][1],
            table_index=j,
            style=style,
            category=category,
            resource_entry=meta["index"],
            token=hex(kind),
            requests=counter[pair],
        )
    vm.rolled = {k: v[0] for k, v in target.items()}
    vm.weapon_info = mapping
    vm.scenes = catalog
    return mapping


def identify(data, slot):
    b = bytearray(data)
    struct.pack_into("<I", b, 28, 0x6280 + slot)
    struct.pack_into("<Q", b, 40, 0xDEF000 + slot)
    return bytes(b)


def equip(vm, code):
    info = vm.weapon_info[code]
    style = info["style"]
    k = int(info["item"], 16)
    reset_actor(vm)
    vm.put(PLAYER + 0xAC, p32(BASE[-1]))
    b = identify(vm.rolled[k], 0)
    initialize(vm, {(style, 0): b}, style, BASE, held=1)
    result = build(vm)
    check(vm.peek(INVENTORY + style * 0xF70, 232) == b and vm.val(ACTOR + 0x2C) == style, "worn")
    return result


def main():
    vm = build_lab()
    mapping = bridge(vm)
    results = {}
    for code, m in mapping.items():
        r = equip(vm, code)
        attack = vm.val(STATE + 0x24)
        print(code, m["item"], m["token"], m["requests"], attack, r[1][:3], flush=True)
        check(attack > 0, "held attack")
        results[code] = dict(
            **m, stats=[vm.val(STATE + i) for i in (0x18, 0x1C, 0x24, 0x1C8, 0x79C)]
        )
    write(
        "scene-weapons.json",
        dict(
            scope="One NG4 reward seed per requested weapon and a same-family spare. Synthetic identities and base points. No owned save or equippability outside the supplied context.",
            points=BASE,
            columns="hp ki first_attack defense agility".split(),
            rows=results,
        ),
    )
    write("scene-weapons-native.json", vm.receipt())


if __name__ == "__main__":
    main()
