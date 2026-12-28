"""Item combat scalars on installed rows, separated from the actor's final panel."""

from collections import Counter
from itertools import product

import unicorn as u
from cores import RATES, configure, coordinate, fixture, stage
from lab import check, f32, i32, p32, u16, u32, write
from machine import SCRATCH, STACK, STATE, Lab, fl, q
from resources import ITEM
from status_factory import permit
from worn import RECORD


def bind(vm):
    configure(vm)
    vm.permitted = set()
    for a in (
        0x7141A8,
        0x7141F0,
        0x315E28,
        0x714334,
        0x714500,
        0x7142EC,
        0x714568,
        0x7145AC,
        0x7146FC,
        0x314EC4,
        0x314F1C,
        0xDD43E0,
        0xDD45F0,
        0xDD4800,
        0xDD48B0,
        *range(0xDD4B70, 0xDD5671, 0xB0),
    ):
        permit(vm, a)
    vm.allow(0xA6BE34, 0xA6BF74, "weapon dispatch by category")
    vm.allow(0x1DCEE74, 0x1DCEF44, "weapon level branches")
    permit(vm, 0x714744)
    vm.allow(0x316567, 0x31659F, "defense, auxiliary, weight contributions")
    vm.allow(0x71459C, 0x7145AB, "armor level cap")
    vm.allow(0x714288, 0x714297, "ordinary level cap")
    vm.put(RECORD, bytes(0xE8))
    vm.specials = sorted(set(u32(b, 0x58) for b in vm.items.values() if b[0x182] in (1, 2)))
    vm.by_item = {
        k: vm.run(0x3033E4, rcx=ITEM, rdx=k)
        for k, r in vm.items.items()
        if r[0x182] in (1, 2, 3) and k
    }
    for k, p in vm.by_item.items():
        check(p and vm.peek(p, 416) == vm.items[k], ("item pointer", hex(k)))
    print(
        "types",
        Counter(vm.items[k][0x182] for k in vm.by_item),
        list(map(hex, vm.specials)),
        flush=True,
    )
    for a in (0x315D90, 0x315FAC, 0x1BE690C, 0x1DC6444, 0x1DC6478, 0x1DCE570, 0x1DCC4B8, 0x3034C4):
        permit(vm, a)
    vm.ws = {u16(r): r for r in vm.ar.rows(258, 28, 34)}
    vm.ds = {r[0]: r for r in vm.ar.rows(1349, 20, 3)}
    for base, manager, n, key_size, fn, vec in (
        (0x34600000, 0x970, 258, 2, 0x1DC6444, vm.ws),
        (0x34800000, 0x968, 1349, 1, 0x1DC6478, vm.ds),
    ):
        stride = len(next(iter(vec.values())))
        vm.resource(base, manager, vm.ar[n], stride, 0, key_size, 103)
        for k, r in vec.items():
            ptr = vm.run(fn, rcx=base, rdx=k)
            check(ptr and vm.peek(ptr, stride) == r, ("coefficient record", n, hex(k)))
        check(vm.run(fn, rcx=base, rdx=0) == 0, "missing sync key")
    vm.reads = []

    def trace(uc, access, addr, n, value, data):
        if n == 2:
            vm.reads.append(divmod(addr - (RATES + 0x1008), 148))

    vm.read_id = vm.uc.hook_add(
        u.UC_HOOK_MEM_READ, trace, begin=RATES + 0x1008, end=RATES + 0x1007 + 502 * 148
    )


def native(vm, b, secondary=0, mode=1, affix=0):
    k = u16(b)
    armor = vm.items[k][0x182] == 3
    vm.put(RECORD, b)
    vm.reads = []
    ptr = vm.by_item[k]
    f = 0x714568 if armor else (0x7141F0 if secondary else 0x7141A8)
    return vm.run(f, rcx=ptr, rdx=RECORD, r8=affix, r9=mode)


COLUMNS = {
    0: 114,
    0x27C: 130,
    0x4E6: 136,
    0xD2F: 132,
    0x1302: 144,
    0x17D6: 134,
    0x1909: 116,
    0x1C17: 122,
    0x2552: 142,
    0x2D3F: 124,
    0x33C9: 146,
    0x5095: 120,
    0x5455: 140,
    0x5E1B: 128,
    0x5FFF: 138,
    0x6E73: 118,
    0x72B1: 126,
}


def source(vm, b):
    k = u16(b)
    original = vm.items[k]
    alt = u16(original, 0x160)
    source = alt if b[0x30] >= 4 and alt and alt in vm.items else k
    return source, vm.items[source], original


def flat(vm, b, group):
    return sum(i32(b, j + 4) for j in range(0x38, 0xD0, 24) if vm.effects.get(u32(b, j)) == group)


def scalar(vm, b, secondary=0, mode=1, affix=0):
    key, base, original = source(vm, b)
    x, y = coordinate(vm, b)

    remodel = 0
    if original[0x182] == 3:
        group = 0xDA05
        col = 0x26
        start = i32(base, 0x50)
        slope = i32(base, 0xF8)
        if b[0x30] >= 3:
            by = {0x2B2F: 4, 0x403B: 2}.get(u32(base, 0x60), 0)
            rate = vm.rates[min(u16(b, 10), vm.ceiling)]
            remodel = sum(
                b[0x31:0x33].count(i) * u16(rate, off + by) // 2
                for i, off in [(1, 0x64), (2, 0x6C)]
            )
    else:
        group = 0x8459
        token = u32(original, 0x58)
        alt = bool(secondary and token)
        col = COLUMNS[token] if alt else 0x1E
        start = i32(base, 0x14 if alt else 0x10)
        slope = i32(base, 0xD8 if alt else 0xD4)
        if mode in (0, 2):
            off = (0x18 if mode == 0 else 0x30) + 8 * alt
            start += i32(base, off)
            slope += i32(base, off + 4)
        start = max(start, 0)
        slope = max(slope, 0)
    if u32(b, 24) & 0x40000:
        level = 0 if u32(b, 24) & 0x200000 else min(200, u16(b, 6))
        if group == 0xDA05:
            row = vm.ds.get(base[0x183])
            if row:
                c = fl(fl(level * fl(f32(row, 4) * fl(0.01))) + f32(row, 12))
                start = min(start, int(fl(fl(c * u32(base, 0x98)) * fl(0.01))))
        else:
            other = vm.items.get(u16(base, 0x160)) if u16(base, 0x160) else None
            row = vm.ws.get(u16(other or base, 0x152))
            if row:
                c = fl(fl(level * fl(f32(row, 4) * fl(0.01))) + f32(row, 16))
                start = min(start, int(fl(c * (i32(other, 0x10) if other else start))))
    lv = u16(vm.rates[min(x, 210)], col)
    up = u16(vm.rates[min(y, vm.ceiling + vm.plus_offset)], 0x28 if group == 0xDA05 else 0x20)
    plus = flat(vm, b, group) if affix else 0
    amount = start + (lv + up) * slope // 1000 + remodel + plus
    return [amount, hex(key), x, y, col, start, slope, lv, up, remodel, plus]


def checked(vm, b, secondary=0, mode=1, affix=0):
    out = scalar(vm, b, secondary, mode, affix)
    value = native(vm, b, secondary, mode, affix)
    check(
        value == out[0],
        ("scalar", hex(u16(b)), secondary, mode, affix, b[0x30:0x33].hex(), out, value, vm.reads),
    )
    return out


def requirements(vm, b):
    row = vm.items[u16(b)]
    base = 0x18C + int(b[0x30] >= 5 and u32(row, 0x60) != 0x2D32)
    fee = 0
    if b[0x30] >= 3:
        fee = b[0x31:0x33].count(1) * u16(vm.rates[min(u16(b, 10), vm.ceiling)], 0x62) // 2
    return [v + fee if v else 0 for v in row[base : base + 14 : 2]]


def passes(vm, b, attributes):
    vm.put(RECORD, b)
    vm.put(SCRATCH, b"".join(p32(n) for n in attributes))
    return vm.run(0x316A4C, rcx=vm.by_item[u16(b)], rdx=RECORD, r8=SCRATCH) & 255


def gate(vm, b):
    k = u16(b)
    req = requirements(vm, b)
    check(passes(vm, b, req) == 1, ("equal stats", hex(k), req))
    actual = [vm.run(0x316ABC, rcx=vm.by_item[k], rdx=RECORD, r8=n) for n in range(7)]
    check(req == actual, ("requirement", hex(k), b[0x30:0x33].hex(), req, actual))
    for idx, x in enumerate(req):
        if x:
            lower = req.copy()
            lower[idx] -= 1
            check(not passes(vm, b, lower), ("one short", hex(k), lower))
    return req


def curves(vm):
    result = []
    for token in vm.specials:
        col = COLUMNS[token]
        for level in list(range(211)) + [211, 212, 501]:
            vm.reads = []
            actual = vm.run(0xA6BE34, rcx=level, rdx=token)
            check(vm.reads == [(min(210, level), col)], ("column", hex(token), vm.reads))
            check(actual == u16(vm.rates[min(210, level)], col), "per-type column")
        different = [i for i, r in enumerate(vm.rates[:211]) if u16(r, 0x1E) != u16(r, col)]
        result.append(
            [
                hex(token),
                hex(col),
                len(different),
                [u16(vm.rates[j], col) for j in (0, 1, 100, 150, 200, 209, 210)],
            ]
        )
    return result


def categories(vm):
    from names import labels

    msg = labels()
    out = []
    summary = Counter()
    for k in vm.by_item:
        r = vm.items[k]
        armor = r[0x182] == 3
        title = u32(r, 0x68)
        cat = {1: "melee", 2: "ranged", 3: "accessory" if u32(r, 0x60) == 0x2D32 else "armor"}[
            r[0x182]
        ]
        summary[cat] += 1
        profiles = []
        for rarity in (3, 4, 5):
            b = fixture(k, rarity=rarity)
            req = gate(vm, b)
            vals = [
                checked(vm, b, channel, mode)
                for channel, mode in ([(0, 1)] if armor else product(range(2), range(3)))
            ]
            profiles.append([vals[0][1], req, [v[0] for v in vals]])
        if profiles[0][0] != profiles[-1][0]:
            summary[cat + "_substitution"] += 1
        if profiles[1][1] != profiles[2][1]:
            summary[cat + "_R5_gate"] += 1
        if profiles[2][1] != [0] * 7:
            summary[cat + "_requires"] += 1
        if not armor and profiles[2][2][1] != profiles[2][2][4]:
            summary[cat + "_channels"] += 1
        flags = []
        for sync in (0, 0x40000):
            b = fixture(k, level=43, rarity=5, flags=sync)
            flags.append(checked(vm, b, int(not armor), 1)[0])
        if flags[0] != flags[1]:
            summary[cat + "_bit18"] += 1
        out.append(
            [
                hex(k),
                msg["zh"].get(title),
                msg["en"].get(title),
                cat,
                hex(u32(r, 0x58)),
                hex(u32(r, 0x60)),
                *profiles,
                flags,
            ]
        )
    check(sum(summary[c] for c in ("melee", "ranged", "armor", "accessory")) == 1721, "item count")
    return out, summary


def sensitivity(vm):
    out = []
    seen = set()
    for k in vm.by_item:
        r = vm.items[k]
        armor = r[0x182] == 3
        category = (r[0x182], u32(r, 0x60) if armor else u32(r, 0x58))
        if category in seen:
            continue
        seen.add(category)
        for stage_id, lv, rank, plus, fam, flags in (
            (1, 1, 0, 0, 0, 0),
            (1, 50, 2, 5, 0, 0),
            (2, 150, 3, 15, 0, 0),
            (3, 170, 4, 20, 0, 0),
            (3, 170, 4, 22, 0, 0),
            (3, 200, 5, 0, 0, 0),
            (3, 199, 5, 30, 0, 0),
            (3, 200, 5, 30, 0, 0),
            (3, 200, 5, 31, 0, 0),
            (3, 200, 5, 30, 99900, 0),
            (3, 200, 5, 30, 0, 0x40000),
            (3, 200, 5, 30, 0, 0x200000),
            (3, 200, 5, 30, 0, 0x240000),
            (4, 200, 5, 101, 99900, 0),
            (5, 300, 5, 121, 99900, 0),
        ):
            stage(vm, stage_id)
            b = fixture(k, lv, rank, plus, fam, flags)
            for ch in range(1) if armor else range(2):
                out.append(
                    [hex(k), stage_id, lv, rank, plus, fam, hex(flags), ch, *checked(vm, b, ch, 1)]
                )
    stage(vm, 3)
    return out


def remodel(vm):
    tested = []
    reps = {}
    for k in vm.by_item:
        r = vm.items[k]
        if r[0x182] == 3 and any(requirements(vm, fixture(k))):
            reps.setdefault(u32(r, 0x60), k)
    for k in reps.values():
        for rarity, plus, left, right in product((2, 3, 5), (0, 7, 29, 30, 31), range(3), range(3)):
            b = fixture(k, plus=plus, rarity=rarity)
            b[0x31:0x33] = bytes((left, right))
            v = checked(vm, b)
            req = gate(vm, b)
            base = source(vm, b)[1]
            raw = u32(base, 0x98)
            gain = (
                (u16(vm.rates[min(plus, vm.ceiling)], 0x6A) * b[0x31:0x33].count(2) // 2)
                if rarity >= 3
                else 0
            )
            measured = vm.run(0x315D90, rcx=vm.by_item[k], rdx=RECORD)
            check(raw + gain == measured, ("secondary cost", hex(k), raw, gain, measured))
            before = [57, 33, 99]
            for offset, amount in zip((0x1C8, 0x218, 0x7B8), before):
                vm.put(STATE + offset, p32(amount))
            ptr = vm.by_item[k]
            vm.run(
                0x316567,
                0x31659F,
                rcx=ptr,
                r15=ptr,
                rdx=STACK + 0x60,
                rbx=STATE,
                r8=0,
                frame={0x38: q(SCRATCH + 0x80), 0x60: b},
            )
            after = [
                vm.val(STATE + offset) - amount
                for offset, amount in zip((0x1C8, 0x218, 0x7B8), before)
            ]
            check(
                vm.val(SCRATCH + 0x80) == v[0] and after == [v[0], u32(base, 0xFC), measured],
                ("armor caller", hex(k), after),
            )
            tested.append(
                [hex(k), rarity, plus, left, right, v[0], v[-2], req, raw, gain, measured]
            )
    return tested


def direct(vm):
    cases = []
    for k, e in [(0x9F24, 0x1DD4), (0xE990, 0x40D3)]:
        for line, mask, include in product(range(7), (0, 127), (0, 1)):
            b = fixture(
                k, lines=[(e if j == line else 0xFFFFFFFF, 19) for j in range(7)], mask=mask
            )
            v = checked(vm, b, 0, 1, include)
            check(v[-1] == 19 * include, "local line")
            cases.append([hex(k), hex(e), line, mask, include, v[0], v[-1]])
        b = fixture(k, lines=[(e, 19), (e, 3)])
        check(checked(vm, b, 0, 1, 1)[-1] == 22, "two local contributions")
    return cases


def main():
    from motion_index import compact

    vm = Lab()
    bind(vm)
    columns = curves(vm)
    vm.uc.hook_del(vm.read_id)
    cases = direct(vm)
    points = sensitivity(vm)
    changes = remodel(vm)
    print("scalars", len(points), len(changes), len(cases), flush=True)
    rows, stats = categories(vm)
    print("checks", stats, flush=True)
    detail = compact("item-scalar-rows", rows)
    totals = vm.totals
    by = totals["0x7141a8"] + totals["0x7141f0"] + totals["0x714568"]
    print("validated", by, totals["0x316a4c"], totals["0x316abc"], flush=True)
    write(
        "item-scalars.json",
        dict(
            scope="Per-piece scalars at the public computation wrappers. Synthetic records and stage. Includes templates, paired base records and accessories. No claim of legal equipability or actual displayed attack.",
            summary=stats,
            checks=dict(
                scalar=by,
                threshold=totals["0x316abc"],
                seven=totals["0x316a4c"],
                lookup=totals["0xa6be34"],
                defense_accumulation=totals["0x316567"],
            ),
            item_columns=[
                "item",
                "zh",
                "en",
                "category",
                "weapon_class",
                "armor_class",
                "R3",
                "R4",
                "R5",
                "L43_bit18_pair",
            ],
            detail=detail,
            profiles="Stage 3, level 200 +30, zero familiarity. Each rank gives [effective identity, seven required stats, values]. Weapon values run channel 0 modes 0/1/2 then channel 1 modes 0/1/2. One value for armor. The L43 pair uses rarity 5, stage 3 +30, zero familiarity and channel 1 for weapons.",
            curve_columns=[
                "token",
                "rate_offset",
                "divergent_positions_from_primary",
                "values_at_0_1_100_150_200_209_210",
            ],
            columns=columns,
            point_columns=[
                "item",
                "stage",
                "level",
                "rarity",
                "plus",
                "familiarity_raw",
                "flags",
                "secondary",
                "amount",
                "base_item",
                "level_index",
                "plus_index",
                "rate_offset",
                "start",
                "slope",
                "level_rate",
                "plus_rate",
                "remodel",
                "local",
            ],
            points=points,
            remodel_columns=[
                "item",
                "rarity",
                "plus",
                "option_A",
                "option_B",
                "value",
                "extra_defense",
                "requirements",
                "field_98",
                "extra_cost",
                "cost",
            ],
            remodel=changes,
            direct_columns=["item", "line_key", "index", "mask", "include", "result", "local"],
            direct=cases,
        ),
    )
    write("item-scalars-native.json", vm.receipt())


if __name__ == "__main__":
    main()
