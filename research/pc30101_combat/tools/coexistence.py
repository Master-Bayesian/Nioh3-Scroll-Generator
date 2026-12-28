"""Assemble two fixed sources and the seven-piece percentage source on one stat block."""

from itertools import product

from compatibility import piece
from lab import check, u16, u32, write
from machine import BANK, Lab
from stat_builder import BASE, build, fixture, initialize
from versatility import setup

ECCENTRIC = (0x6982, (0xEFED, 0xDEF2, 0x9615, 0x8454, 0x9F56, 0x8DAB))
TWIN = (0xF8, (0xF715, 0xDAB9, 0xB1AB, 0x8E29, 0xA2C3, 0x49E1, 0xB330))
GRACE = 0xCE68
MAGATAMA = 0x4987
REDUCE = 0x53D4


def options(vm):
    lookup = {}
    for key in vm.by_item:
        r = vm.items[key]
        if u32(r, 0xB0) & 0x800 and not u16(r, 0x154):
            cat = piece(key, r)["slot"]
            if cat:
                lookup.setdefault(cat, []).append(key)
    return lookup


def load(vm, ids, source, shape=31, plus=True, reduction=True, skip=None, held=1):
    marker, fixed = source
    order = (4, 5, 6, 7, 8, 0, 1)
    items = {}
    display = []
    for j, (slot, k) in enumerate(zip(order, fixed)):
        if not (shape >> j & 1):
            continue
        items[0, slot] = fixture(k, lines=[(marker, 0)], flags=(1 << 19) if plus else 0)
        display.append((slot, hex(k), hex(marker)))
    ids["scroll"] = [0xE604]
    for slot, cat in zip(
        (0, 1, 13, 15, 4, 5, 6, 7, 8, 9, 10),
        (
            "melee",
            "melee",
            "ranged",
            "scroll",
            "head",
            "torso",
            "arms",
            "legs",
            "feet",
            "accessory",
            "accessory",
        ),
    ):
        if (0, slot) in items:
            continue
        candidates = [k for k in ids[cat] if k != MAGATAMA]
        k = GEAR[slot] if slot in (0, 1, 9, 10, 13, 15) else candidates[0]
        lines = [] if skip == slot else [(GRACE, 0)]
        if slot == 9 and reduction:
            lines.append((REDUCE, 1))
        items[0, slot] = (
            fixture(k, 180, 4, 0, lines=lines) if slot == 15 else fixture(k, lines=lines)
        )
        display.append((slot, hex(k), None if skip == slot else hex(GRACE)))
    initialize(vm, items, 0, BASE, held=held)
    built = build(vm)
    return [
        sorted(display),
        [[hex(k), v, n] for k, v, n in built[-1]],
        vm.peek(BANK + 0x6E3, 1)[0],
        vm.fp(BANK + 0xB48),
    ]


GEAR = {
    0: 0x4BF7,
    1: 0x4167,
    13: 0xCC31,
    4: 0xEFED,
    5: 0xDEF2,
    6: 0x9615,
    7: 0x8454,
    8: 0x9F56,
    9: 0x4987,
    10: 0x2B98,
    15: 0xE604,
}


ATAGO = (0xC745, 0x2110, 0x8855, 0xA511, 0x46AA)


def projection(vm, armor=None, profile="previous", direct=False):
    import json

    from lab import RECORDS

    j = json.loads((RECORDS / "generation-candidates.json").read_bytes())
    raw = {a["request"]["item_id"]: a["result"] for a in j[profile]}
    data = {}
    if direct:
        check(profile == "equipment", "require same difficulty index")
    for slot, key in GEAR.items():
        if direct and slot == 15:
            key = 0xDD82
        if armor and 4 <= slot <= 8:
            key = armor[slot - 4]
        template = piece(key, vm.items[key])
        check(u32(vm.items[key], 0xB0) & 0x800, ("school", slot, template))
        fixed = 4 <= slot <= 8 and not armor
        if slot == 15 and direct:
            rows = [c["result"] for c in j["first_clear"]]
            check(len(rows) == 2 and {x["revision"] for x in rows} == {1, 2}, "revision witnesses")
            for c in rows:
                check(
                    c["playthrough"] == 4
                    and c["record_type"] == key
                    and c["mode_mask"] == 1
                    and c["rarity"] == 4
                    and c["seed"] == 2965
                    and c["installable"],
                    "scroll request",
                )
                check(
                    c["stage_one_effects"]
                    == c["effects"]
                    == c["completion"]["effects"]
                    == rows[0]["effects"],
                    "same lines through clear",
                )
                check(
                    c["effects"][4]["effect_id"] == GRACE
                    and not c["completion"]["painting"]["success"],
                    "direct grace",
                )
            template["slots"] = rows[0]["effects"]
            template["challenges"] = rows[0]["initial_challenge_capacity"]
            values = [(e["effect_id"], e["value"]) for e in template["slots"]]
            seed = rows[0]["seed"]
        elif slot == 15:
            c = next(c for c in j["scrolls"] if c["request"]["revision"] == 2 and c["seed"] == 4707)
            check(
                c["grace"] == GRACE
                and c["mode"] == 1
                and c["grade"] == 3
                and c["stage"][-1]["effect_id"] == 1,
                "painting",
            )
            normalization = next(s for s in j["normalized"] if s["level"] == c["request"]["level"])
            check(
                normalization["group"] == 0xA953
                and normalization["effect_id"] == GRACE
                and normalization["value"] == 0,
                "normalized slot",
            )
            values = [(e["effect_id"], e["value"]) for e in c["stage"][:-1]] + [
                (GRACE, normalization["value"])
            ]
            seed = c["seed"]
        else:
            r = raw[key]
            check(
                r["generation_context"] == "reward_zero_flags"
                and r["seeds"] == 65536
                and r["matches"] > 0
                and r["plus"] == 30
                and r["level"] == 200
                and r["rarity"] == 5,
                "current resource search",
            )
            o = r["outcomes"][0]
            values = [(e["effect_id"], e["value"]) for e in o["effects"]]
            seed = o["seed"]
            check(o["set_bonus_plus"] == fixed, ("set flag", slot))
        check(
            (ECCENTRIC[0] if fixed else 0xEDDE if 4 <= slot <= 8 else GRACE, 0) in values
            and ((REDUCE, 1) in values) == (slot == 9),
            ("placement", slot, values),
        )
        data[slot] = (template, seed, values)
    return data


def assemble(data, drop=None, plus=None, reduced=True, minimal=False, revealed=True):
    import struct

    items = {}
    from lab import WORK, i32

    for slot, (template, seed, values) in data.items():
        direct = "slots" in data[15][0]
        key_id = int(template["item"], 16)
        fixed = 4 <= slot <= 8 and key_id == GEAR[slot]
        lines = []
        for key, v in values:
            if minimal and key not in (REDUCE, ECCENTRIC[0], GRACE, 0xEDDE):
                continue
            if (not reduced and key == REDUCE) or (
                slot in (drop if isinstance(drop, tuple) else (drop,))
                and key in (ECCENTRIC[0], GRACE, 0xEDDE)
            ):
                lines.append((0xFFFFFFFF, 0))
            else:
                lines.append((key, v))
        entries = dict(lines=lines, flags=(1 << 19) if fixed and plus != slot else 0)
        if slot == 15 and key_id == 0xDD82:
            entries["flags"] = int(revealed) << 24
            record = fixture(key_id, 200, 4, 0, **entries)
            if not minimal:
                for i, e in enumerate(template["slots"]):
                    if lines[i][0] != 0xFFFFFFFF:
                        struct.pack_into(
                            "<6I",
                            record,
                            0x34 + i * 24,
                            *(
                                e[n]
                                for n in (
                                    "prefix",
                                    "effect_id",
                                    "value",
                                    "metadata",
                                    "tail_0",
                                    "tail_1",
                                )
                            ),
                        )
            record[15] = 2
            struct.pack_into("<HH", record, 2, key_id, 1)
            struct.pack_into("<H", record, 8, 200)
            struct.pack_into("<HH", record, 16, 200, 200)
            struct.pack_into("<I", record, 32, seed)
            record[49] = record[48]
            record[51] = template["challenges"]
            items[0, slot] = record
        elif direct:
            check(not minimal, "complete profiles only")
            original = (WORK / "rolls" / f"{key_id:04x}-{seed}.bin").read_bytes()
            check(
                len(original) == 240 and u16(original) == key_id and u16(original, 0x22) == seed,
                "record identity",
            )
            record = bytearray(original[:232])
            occupied = [k for k in range(0x34, 0xDC, 0x18) if u32(record, k + 4) != 0xFFFFFFFF]
            actual = [(u32(record, k + 4), i32(record, k + 8)) for k in occupied]
            check(actual == values, ("generated list", hex(key_id), actual, values))
            check(bool(u32(record, 24) & 0x80000) == fixed, "generated plus state")
            if plus == slot:
                struct.pack_into("<I", record, 24, u32(record, 24) & ~0x80000)
            for off, new, prior in zip(occupied, lines, values):
                if new != prior:
                    check(new == (0xFFFFFFFF, 0), "only omissions")
                    record[off : off + 24] = bytes(4) + b"\xff" * 4 + bytes(16)
            items[0, slot] = record
        else:
            items[0, slot] = (
                fixture(key_id, 180, 4, 0, **entries) if slot == 15 else fixture(key_id, **entries)
            )
    return items


def apply(
    vm, data, held=1, drop=None, plus=None, reduced=True, minimal=False, passive=None, revealed=True
):
    items = assemble(data, drop, plus, reduced, minimal, revealed)
    return build_items(vm, items, held, passive)


def build_items(vm, items, held, passive, stats=BASE, *, collect_more=None):
    initialize(vm, items, 0, stats, held=held)
    if passive is not None:
        from equipment import INVENTORY
        from machine import ACTOR
        from passive_skills import collect, setskill

        vm.put(ACTOR + 0x590, vm.peek(INVENTORY, 0x1EE8))
        setskill(vm, 0x8781, enabled=int(passive))
        check(collect(vm, 0) == ([(0x8235, 0, 0)] if passive else []), "passive collection")
    if collect_more is not None:
        collect_more(vm)
    built = build(vm)
    return [
        built[2][0:2],
        [[hex(k), v, n] for k, v, n in built[-1]],
        vm.peek(BANK + 0x6E3, 1)[0],
        vm.fp(BANK + 0xB48),
    ]


def main():
    from lab import RECORDS, digest
    from status_factory import permit
    from versatility import after, packet_event, prime

    vm = Lab()
    setup(vm)
    for a in (0x230E004, 0x230DFD4):
        permit(vm, a)
    data = projection(vm)
    skills = (0x60C7, 0x454C, 0x17FA, 0xAC06, 0x91B3, 0x5646, 0x375, 0xDF3C, 0x3748)
    out = []
    labels = []
    fixed = {4, 5, 6, 7, 8}
    alternatives = (
        [{}, {"reduced": False}]
        + [{"drop": s} for s in GEAR]
        + [{"plus": s} for s in sorted(fixed)]
    )
    for minimal, held in product((False, True), (1, 0)):
        for mode in alternatives:
            info = apply(vm, data, held=held, minimal=minimal, **mode)
            r = mode.get("reduced", True)
            grant = int(r and mode.get("plus") is None and mode.get("drop") not in fixed)
            boost = bool(r and (mode.get("drop") is None or mode.get("drop") in fixed))
            check(
                info[2] == grant and abs(info[3] - 0.2 * boost) < 1e-6,
                ("set activation", minimal, held, mode, info),
            )
            seen = {int(k, 16): v for k, v, _ in info[1]}
            check(
                [seen.get(k) for k in (0x38BA, 0x8235, 0xE2CD)]
                == [1 if r else None, 80 if grant else None, 200 if boost else None],
                ("benefits", seen),
            )
            labels.append(
                dict(minimal=minimal, held=held, remove=mode, slots=info[0], groups=info[1])
            )
            prime(vm, rebuilt=True)
            before = after(vm)
            hits = [before[5]]
            for i, key in enumerate(skills, 1):
                _, n, m, rows = packet_event(vm, key, key, dispatch=bool(grant))
                check(
                    n == i * grant and not m and len(rows) == grant,
                    ("event count", n, m, mode, grant),
                )
                curr = after(vm)
                check(
                    curr[0] == before[0]
                    and curr[1] == before[1]
                    and curr[2] == 2
                    and curr[6] == before[6]
                    and (curr[5] > before[5] if grant else curr == before),
                    ("contact", i, mode, before, curr),
                )
                hits.append(curr[5])
            out.append(
                [
                    minimal,
                    held,
                    mode.get("drop"),
                    mode.get("plus"),
                    r,
                    grant,
                    info[3],
                    before[0],
                    *hits,
                ]
            )
            if (
                not minimal
                and held
                and mode in ({}, {"drop": 4}, {"drop": 15}, {"plus": 4}, {"reduced": False})
            ):
                print(out[-1], flush=True)
    check(len(out) == 72, "projection matrix")
    # Slot-count controls with deliberately simplified members.
    options_by_type = options(vm)
    other = []
    for source, shapes in ((ECCENTRIC, (31, 63)), (TWIN, (63, 127))):
        for selected, held, reduced in product(shapes, (0, 1), (False, True)):
            case = load(vm, options_by_type, source, selected, reduction=reduced, held=held)
            count = selected.bit_count()
            check(
                case[2] == int(count + reduced >= len(source[1]))
                and abs(case[3] - 0.2 * int(11 - count + reduced >= 7)) < 1e-6,
                ("pieces", source[0], selected, reduced, case),
            )
            other.append([hex(source[0]), count, held, reduced, case[2], case[3]])
    print("full", len(out), "structural", len(other), flush=True)
    write(
        "coexistence.json",
        dict(
            scope="Generated effect-value projection. E604 painting entitlement modeled by replacing slot 5 with the predicted grace on R4. Source selectors, eligibility, gear value labels and stack dispatch are separate. No claim on acquisition, completed save data, payload markers, inventory ownership or timing.",
            input_digest=digest((RECORDS / "generation-candidates.json").read_bytes()),
            slots=data,
            skills=list(map(hex, skills)),
            profile=BASE,
            columns="minimal held omit_marker omit_plus reduction enabled multiplier_delta input zero one two three four five six seven eight nine".split(),
            observations=out,
            builds=labels,
            structural=other,
        ),
    )
    write("coexistence-native.json", vm.receipt())


if __name__ == "__main__":
    main()
