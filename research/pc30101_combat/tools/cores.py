"""Native core gates, eight-slot aggregation and equipment attribute requirements."""

import struct

from curves import by_key, interp
from groups import clear, entries, group_rows, model
from lab import check, f32, i32, p32, u16, u32, write
from machine import ACTOR, MANAGER, PLAYER, SCRATCH, STATE, STORE, Lab, fl, q
from names import labels
from resources import ITEM, option_rows
from sets import setup
from worn import RECORD, equip, record

CORE = 0x33400000
RARITY = 0x33600000
RATES = 0x33800000
RULES = 0x33A00000
LIMITS = {1: 5, 2: 15, 3: 30, 4: 100, 5: 120}
SLOTS = (0, 0, 5, 7, 10, 15, 25, 40)


def configure(vm):
    setup(vm)
    vm.effects = equip(vm)
    vm.core_table = {u16(r, 12): r for r in vm.ar.rows(216, 84, 96)}
    vm.items = {u16(r, 0x152): r for r in vm.ar.rows(282, 416)}
    vm.cores = {
        k: vm.core_table[u16(r, 0x180)]
        for k, r in vm.items.items()
        if r[0x182] == 9 and u16(r, 0x180) and (u16(r, 0x180) != 0x46DA or k == 0x8443)
    }
    check(len(vm.cores) == len(vm.core_table) == len(set(vm.cores.values())) == 96, "core join")
    vm.resource(CORE, 0x118, vm.ar[216], 84, 12, 2, 317)
    vm.resource(RARITY, 0x9B0, vm.ar[66], 248, 12, 1, 23, include_zero=True)
    vm.buffer(RATES, 0x20000)
    vm.put(RATES, q(RATES + 0x1000))
    vm.put(RATES + 0x1000, vm.ar[1359])
    vm.put(MANAGER + 0x70, q(RATES))
    vm.buffer(RULES, 0x3000)
    vm.put(RULES + 8, q(RULES + 0x1000))
    vm.constant(0x4EB9D50, q(RULES), "stage fixture for reinforcement ceiling")
    vm.rates = vm.ar.rows(1359, 148, 502)
    vm.rarity = {r[12]: r for r in vm.ar.rows(66, 248, 6)}
    vm.matrix = by_key(vm.ar, True)
    vm.plus_offset = next(
        int(fl(f32(r, 24) * i32(r, 16))) for r in option_rows(vm.ar) if u32(r, 20) == 0xAEAC
    )
    vm.groups = group_rows(vm.ar)
    for a in (
        0x31604C,
        0x316288,
        0x316BB8,
        0x317C14,
        0x316B7C,
        0x7218A4,
        0x71601C,
        0x716AEC,
        0x7160CC,
        0x716120,
        0x1BE6DAC,
        0x1BE6DCC,
        0x617264,
        0xA57A94,
        0xA57B78,
        0xA57B20,
        0xA57C04,
        0xDD46A0,
        0xDD4750,
        0xDD4960,
        0xDD4A10,
        0x316A4C,
        0x316ABC,
        0x316B14,
        0x315FE4,
    ):
        vm.allow(a)
    for a, b in (
        (0x317CA0, 0x317CBF),
        (0x31633C, 0x316352),
        (0x315F0C, 0x315F23),
        (0x716204, 0x71622B),
        (0x1AF6846, 0x1AF6869),
        (0x716180, 0x71619F),
        (0x617284, 0x6172A9),
        (0xA57B68, 0xA57B77),
        (0xA57C4C, 0xA57C5B),
        (0x314820, 0x314898),
        (0x31602C, 0x316049),
    ):
        vm.allow(a, b)
    for n, r in vm.rarity.items():
        check(vm.run(0x7160CC, rcx=RARITY, rdx=n) == RARITY + 0x1008 + 248 * n, ("rarity", n))
    for k, r in vm.cores.items():
        ptr = vm.run(0x316B7C, rcx=k)
        check(vm.peek(ptr, 84) == r, ("core index", k))
    for n in (*range(7), 255):
        stage(vm, n)
    stage(vm, 3)
    for i, v in enumerate(SLOTS):
        check(vm.run(0x7218A4, rcx=i) == v, ("slot", i))
    print(
        "bound", len(vm.cores), vm.plus_offset, [u32(b, 20) for b in vm.rarity.values()], flush=True
    )


def stage(vm, n):
    vm.put(RULES + 0x1045, bytes([n]))
    vm.ceiling = LIMITS.get(n, 5)
    actual = vm.run(0x716204)
    check(actual == vm.ceiling, ("stage", n, actual))


def fixture(k, level=200, rarity=5, plus=30, fam=0, flags=0, lines=(), mask=127):
    data = record(k, level, lines, flags=flags)
    data[0x30] = rarity
    struct.pack_into("<I", data, 0x14, fam)
    struct.pack_into("<H", data, 10, plus)
    for j in range(7):
        data[0x42 + 24 * j] = 32 if mask >> j & 1 else 0
    return data


def coordinate(vm, b):
    g = b[0x30]
    flags = u32(b, 24)
    lv = 0 if flags & 0x200000 else min(u16(b, 6), 200)
    tier = sum(u32(b, 20) >= int(interp(vm.matrix[0x3464], i, g)) * 100 for i in range(5))
    if tier:
        lv += int(interp(vm.matrix[0x78C4], tier - 1, g))
    upgrade = min(u16(b, 10), vm.ceiling)
    lv += i32(vm.rarity[g], 20)
    if g == 5 and not flags & 0x40000:
        upgrade += vm.plus_offset
    return lv, upgrade


def contribution(vm, b):
    r = vm.cores[u16(b)]
    x, y = coordinate(vm, b)

    def value(off, col):
        v = u16(vm.rates[min(x, 210)], col) + u16(
            vm.rates[min(y, vm.ceiling + vm.plus_offset)], col + 2
        )
        return u16(r, off) + u16(r, off + 2) * v // 1000

    return value(0x34, 0x36), value(0x38, 0x3A)


def stat_matrix(vm):
    out = []
    msg = labels()
    total = 0
    for k, r in vm.cores.items():
        t = u32(r, 16)
        bonuses = []
        for level, rarity, plus, fam, flags in (
            (1, 0, 0, 0, 0),
            (150, 3, 5, 0, 0),
            (180, 4, 15, 0, 0),
            (200, 5, 30, 0, 0),
            (200, 5, 30, 0, 0x40000),
            (200, 5, 30, 99900, 0),
            (300, 5, 100, 99900, 0x200000),
        ):
            buf = fixture(k, level, rarity, plus, fam, flags)
            vm.put(RECORD, buf)
            vm.run(0x71601C, rcx=SCRATCH, rdx=RECORD, r8=1)
            coord = coordinate(vm, buf)
            check(
                struct.unpack("<II", vm.peek(SCRATCH, 8)) == coord,
                ("coordinate", k, coord, vm.peek(SCRATCH, 8).hex()),
            )
            item = vm.run(0x3033E4, rcx=ITEM, rdx=k)
            pair = contribution(vm, buf)
            native = [vm.run(fn, rcx=item, rdx=RECORD) for fn in (0xA57B78, 0xA57A94)]
            check(tuple(native) == pair, ("Yang stats", hex(k), pair, native, coord))
            bonuses.append(pair)
            total += 1
        out.append(
            [
                hex(k),
                hex(u16(r, 12)),
                msg["zh"].get(t),
                msg["en"].get(t),
                u16(r, 76),
                u16(r, 78),
                *bonuses,
            ]
        )
    print("stats", total, out[0], flush=True)
    check(all(r[2] and r[3] for r in out), "name join")
    return out


def eligibility(vm):
    num = 0
    for k, r in vm.cores.items():
        for role in (0, 2):
            for mask in (0, 127):
                vm.put(RECORD, fixture(k, mask=mask))
                for line in range(7):
                    threshold = u16(r, 76 + 2 * line) if line < 2 else 0
                    for magic in sorted({max(0, threshold - 1), threshold, threshold + 1}):
                        vm.put(PLAYER + 0xAC, p32(magic))
                        got = vm.run(0x316288, rcx=role, rdx=RECORD, r8=line) & 255
                        check(
                            got == int(magic >= threshold and (role < 2 or mask >> line & 1)),
                            ("line predicate", k, line, role, mask, magic, got),
                        )
                        num += 1
    print("line checks", num, flush=True)
    return num


def feed_cores(vm, slots, magic, disabled=False):
    vm.put(STORE + 0x80, b"".join(slots.get(i, bytes(0xE8)) for i in range(8)))
    vm.put(PLAYER + 0xAC, p32(magic))
    vm.put(STATE + 0x24, bytes(0x1B0))
    vm.put(STATE + 0x7D0, bytes([int(disabled)]))
    vm.put(ACTOR + 0x2C, p32(0))
    clear(vm)
    vm.run(0x31604C, rcx=STATE, limit=220000)
    pairs = []
    a = d = 0
    for j, buf in sorted(slots.items()):
        k = u16(buf)
        if j < 2:
            x, y = contribution(vm, buf)
            a += x
            d += y
        if magic < SLOTS[j] or disabled:
            continue
        for i in range(7):
            key = u32(buf, 0x38 + 24 * i)
            if key == 0xFFFFFFFF:
                continue
            gate = u16(vm.cores[k], 76 + 2 * i) if i < 2 else 0
            if magic >= gate and (j < 2 or buf[0x42 + 24 * i] & 32):
                pairs.append((vm.effects[key], u32(buf, 0x3C + 24 * i)))
    observed = [vm.val(STATE + 0x24 + 0x40 * j + p) for j in range(6) for p in (0, 4)]
    check(
        observed == [a] * 12 and vm.val(STATE + 0x1C8) == d,
        ("stats", a, d, observed, vm.val(STATE + 0x1C8)),
    )
    check(
        entries(vm) == model(vm.groups, pairs),
        ("core passives", magic, entries(vm), model(vm.groups, pairs)),
    )
    return [magic, a, d, sum(v for k, v in pairs), entries(vm)]


def mixed(vm):
    keys = sorted(vm.cores)
    # Sentinel aliases intentionally isolate line handling without assuming roll eligibility.
    lines = [(0x4DF6, 1 << j) for j in range(7)]
    result = []
    for i, k in enumerate(keys):
        slot = i % 8
        record_one = fixture(k, lines=lines, mask=(i * 37) & 127)
        for m in sorted(
            {
                0,
                40,
                SLOTS[slot],
                max(0, SLOTS[slot] - 1),
                u16(vm.cores[k], 76),
                u16(vm.cores[k], 78),
            }
        ):
            feed_cores(vm, {slot: record_one}, m)
    entries_all = {
        i: fixture(k, lines=lines, mask=(0 if i == 0 else 127)) for i, k in enumerate(keys[:8])
    }
    for magic in (0, 1, 4, 5, 6, 7, 9, 10, 14, 15, 24, 25, 39, 40, 99):
        result.append(feed_cores(vm, entries_all, magic))
    disabled = feed_cores(vm, entries_all, 99, True)
    print("mixed", result[0], result[-1], disabled, flush=True)
    for n in (1, 2, 3, 4, 5):
        stage(vm, n)
        for plus in (0, vm.ceiling - 1, vm.ceiling, vm.ceiling + 1, 200):
            buf = fixture(keys[0], plus=plus, lines=[])
            feed_cores(vm, {0: buf, 1: buf}, 0)
    stage(vm, 3)
    return dict(
        complete_group_calls=vm.totals["0x31604c"],
        synthetic_items=[hex(k) for k in keys[:8]],
        columns=[
            "magic",
            "each_of_12_attack_positions",
            "defense",
            "sum_of_test_raw_values",
            "group_list",
        ],
        eight_slot_trace=result,
        disabled=disabled,
    )


def main():
    vm = Lab()
    configure(vm)
    matrix = stat_matrix(vm)
    counts = eligibility(vm)
    full = mixed(vm)
    write(
        "soul-cores.json",
        dict(
            scope="All 96 linked core rows. Equipment level and affix fixtures supplied at collection, with an artificial line marker. These are not natural-pool or loadout claims.",
            magic_thresholds=SLOTS,
            stage_ceilings=LIMITS,
            plus_offset=vm.plus_offset,
            columns=[
                "item",
                "subtype",
                "zh",
                "en",
                "first_magic",
                "second_magic",
                "L1_R0",
                "L150_R3_p5",
                "L180_R4_p15",
                "L200_R5_p30",
                "L200_R5_p30_bit18",
                "L200_R5_p30_fam999",
                "zero_level_R5_p100_fam999",
            ],
            raw_pair_order=["value_added_to_attack_pairs", "value_added_to_defense"],
            stage_for_matrix=3,
            line_predicates=counts,
            rows=matrix,
            aggregate=full,
        ),
    )
    write("soul-cores-native.json", vm.receipt())


if __name__ == "__main__":
    main()
