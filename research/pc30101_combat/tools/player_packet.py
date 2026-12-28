"""Test the player-side 0/3/1 switch with the same staged attributes and contacts."""

from itertools import product

from attack_packet import (
    ACTOR,
    ORDER,
    STATE,
    WRITER,
    Lab,
    lock_pairs,
    make,
    prepare,
    record,
    release,
)
from attack_packet import bind as original
from contact_chain import sample
from equipment import fixture, initialize
from lab import check, p32, u16, u32, write
from stat_builder import BACKPACK, BASE, build
from status_factory import permit
from unified import populate


def bind(vm):
    original(vm)
    for a in (0xABB5C0, 0x7161B4, 0x716204, 0x3137B0):
        permit(vm, a)
    vm.buffer(BACKPACK + 0x240000, 0x7000)
    vm.put(BACKPACK + 0x2461B4, p32(180) + p32(30))
    vm.put(ACTOR + 0x20, p32(1) + p32(0))


def bare(vm, level, upgrade):
    return u16(vm.piece_rates[min(210, level)], 0x22) + u16(
        vm.piece_rates[min(upgrade, vm.ceiling + vm.plus_offset)], 0x24
    )


def level_checks(vm):
    from cores import stage

    out = []
    for n in range(1, 6):
        stage(vm, n)
        for lv, up in product(
            (0, 1, 20, 150, 180, 200, 201, 209, 210, 211, 255),
            (0, 5, 15, 29, 30, 31, 33, 99, 100, 101, 120, 123, 130),
        ):
            result = vm.run(0x3137CC, rcx=lv, rdx=up) & 0xFFFF
            check(result == bare(vm, lv, up), ("profile", n, lv, up, result, bare(vm, lv, up)))
            out.append([n, lv, up, result])
    stage(vm, 3)
    return out


def conditions(vm):
    records = []
    for role in (0, 3, 1):
        vm.put(ACTOR + 0x24, p32(role))
        data = prepare(vm)
        print("role", role, data[2], flush=True)
        for bits in (0, 1 << 39, 1 << 48, 1 << 59, (1 << 59) + (1 << 39)):
            got = make(vm, record(vm, bits))
            records.append([role, hex(bits), *got[:3], *sample(vm)[1][:4]])
            release(vm)
    out = []
    for role, held, case in product((0, 3), (0, 1), range(7)):
        vm.put(ACTOR + 0x24, p32(role))
        arr = {(1, 0): fixture(0x39D9), (1, 1): fixture(0xF49C, 190, 5, 15)}
        pick = 1 - held
        if case == 0:
            del arr[(1, pick)]
        elif case > 1:
            lv, up, flags, fam = [
                (1, 0, 0, 0),
                (180, 120, 0, 0),
                (220, 123, 0, 0),
                (185, 20, 0x200000, 0),
                (185, 20, 0, 999999),
            ][case - 2]
            arr[1, pick] = fixture(0x39D9 if held else 0xF49C, lv, 5, up, fam=fam, flags=flags)
        initialize(vm, arr, 1, BASE, held=held)
        b = build(vm)
        populate(vm, ORDER[:6])
        item = arr.get((1, pick))
        if item:
            lv = 0 if u32(item, 0x18) & 0x200000 else min(u16(item, 6), 200)
            up = min(u16(item, 10), vm.ceiling)
        else:
            lv, up = (180, 30) if not role else (1, 0)
        expected = bare(vm, lv, up)
        alternate = vm.run(0xABB50C, rcx=STATE) & 0xFFFF
        q1 = make(vm, record(vm, 1 << 59))
        check(
            q1[:3] == [pick, b[2][pick][0], expected] and alternate == expected,
            ("replacement", role, case, held, q1, b[2][pick], lv, up, alternate, expected),
        )
        out.append([role, case, held, lv, up, *q1[:3], sample(vm)[1][2]])
        release(vm)
    vm.put(ACTOR + 0x24, p32(0))
    return records, out


def attack_add(vm):
    rows = []
    for style, weapon in enumerate((0x9F24, 0x39D9)):
        for effect, alias in [(0, 0)] + [
            (g, a) for a, g in vm.effects.items() if g in (0x6A7C, 0x8459)
        ]:
            for value in [0] if not alias else [1, 148]:
                item = fixture(weapon, lines=[(alias, value)] if alias else [])
                initialize(vm, {(style, 0): item}, style, BASE, held=1)
                data = build(vm)
                populate(vm, ORDER[:6])
                start = vm.val(STATE + 0x24)
                extra = [vm.val(STATE + 0x2C + 64 * i) for i in range(6)]
                head = make(vm)
                hit = sample(vm)[1]
                release(vm)
                replace = make(vm, record(vm, 1 << 59))
                after = sample(vm)[1]
                release(vm)
                global_value = value if effect == 0x6A7C else 0
                expected = [2613, 2670][style] + value - global_value
                check(
                    start == expected
                    and extra == [global_value] * 6
                    and head[:3] == [0, start + global_value, start + global_value]
                    and replace[2] == 2542,
                    ("flat", hex(alias), value, style, start, extra, data, head),
                )
                rows.append(
                    [
                        style,
                        hex(weapon),
                        hex(alias),
                        hex(effect),
                        value,
                        start,
                        head[1],
                        head[2],
                        hit[2],
                        replace[2],
                        after[2],
                    ]
                )
    return rows


def weapon_switch(vm):
    rows = []
    for style, held, which, extra, amount in product(
        (0, 1), (1, 0), (0, 1), (0x53BC, 0x1DD4), (0, 148)
    ):
        keys = (0x9F24, 0x39D9)
        items = {
            (style, i): fixture(keys[i], lines=[(extra, amount)] if i == which and amount else [])
            for i in range(2)
        }
        initialize(vm, items, style, BASE, held=held)
        b = build(vm)
        populate(vm, ORDER[:6])
        add = [vm.val(STATE + 0x2C + 64 * i) for i in range(6)]
        base = [r[0] for r in b[2][:2]]
        got = make(vm)
        damage = sample(vm)[1][2]
        gain = amount if extra == 0x53BC and which == 1 - held else 0
        local = [
            v + amount * int(extra == 0x1DD4 and i == which) for i, v in enumerate((2613, 2670))
        ]
        check(
            base == local and add == [gain] * 6 and got[2] == base[1 - held] + gain,
            ("swap", style, held, which, hex(extra), amount, add, b, got),
        )
        release(vm)
        rows.append(
            [
                style,
                held,
                which,
                hex(extra),
                hex(vm.effects[extra]),
                amount,
                *base,
                add,
                got[2],
                damage,
            ]
        )
    return rows


def main():
    vm = Lab()
    bind(vm)
    levels = level_checks(vm)
    print("levels", len(levels), flush=True)
    anchors, alternate = conditions(vm)
    print("roles", anchors[0:5], flush=True)
    flat = attack_add(vm)
    print("flat", len(flat), flat[-1], flush=True)
    test = weapon_switch(vm)
    print("carry", len(test), test[:4], flush=True)
    write(
        "player-packet.json",
        dict(
            scope="Controlled class representatives and shared unarmed anchors. +20/+24 = 1/0 for flat aliases. No story, equipment legality or live hit claim.",
            level_columns="stage level upgrade value".split(),
            levels=levels,
            swap=test,
            swap_columns="style held source line group raw first_base second_base six_additions packet attack".split(),
            role_columns="role bits record getter input physical elemental total ki".split(),
            roles=anchors,
            switch_columns="role case held level upgrade record getter input total".split(),
            switches=alternate,
            flat=flat,
            flat_columns="style weapon alias group value base getter input total alternate alternate_total".split(),
            locks=lock_pairs(vm, vm.totals[hex(WRITER)]),
        ),
    )
    write("player-packet-native.json", vm.receipt())


if __name__ == "__main__":
    main()
