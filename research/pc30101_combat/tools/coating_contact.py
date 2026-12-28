"""Run donor selection, coating command, status tick and contact on a rebuilt owner."""

from coating import CORE_ITEMS, ELEMENTS, IDS, allow, cast, commands, materialize
from core_keys import assign, attach, query
from lab import check, u16, write
from machine import ACTOR, STATE, fl, q, same
from polish import CTRL
from scene_contact import VITAL, arm, init
from scene_direct import direct, select_prepared
from status_factory import permit, pointer
from status_insert import walk

DONORS = (0x9562, 0xBD34, 0x9031, 0xD66C)


def start(vm):
    allow(vm)
    for k in (0xACBD9C, 0xACBDB8, 0x1C5B226):
        permit(vm, k)
    vm.allow(0x1C5B212, 0x1C5B226, "conditional coating limit")
    commands(vm, False)
    attach(vm)
    for addr in (0x230CEC8, 0x1DCF01C, 0x1DCF048, 0x1DD1640):
        permit(vm, addr)
    for addr in (0xDD5F60, 0xDD6010):
        vm.allow(addr, addr + 0xA5, "coating effectiveness table")
    check(all(not u16(r, 80) for r in vm.rates[:121]), "coating enhancement column")
    return vm


def donor(vm, k):
    slot, score, base_level, p, _, _ = query(vm, k)
    ratio = fl(
        fl(0.001)
        * (
            u16(vm.rates[min(base_level, 210)], 78)
            + u16(vm.rates[min(p, vm.ceiling + vm.plus_offset)], 80)
        )
    )
    vm.run(0x230CEC8, rcx=STATE, rdx=k)
    same(vm.xmm(), ratio, ("spell effectiveness", base_level, p))
    return [slot, score, base_level, p, ratio]


def imbue(vm, j, coef):
    h = VITAL + 0x2DC0
    check(pointer(vm, ACTOR + 0x3A0) == VITAL and not pointer(vm, h + 0x398), "separate owner")
    check(vm.val(ACTOR + 0xAB94) == 0, "user controller")
    vm.put(ACTOR + 0x3B0, q(CTRL))
    cast(vm, j, coef)
    x = pointer(vm, h + 0x398)
    stat = vm.val(STATE + 0x1C4)
    check(x and (IDS[j % 4], x) in walk(vm, h), ("registered", j, x))
    vm.external_status[VITAL] = {(IDS[j % 4], x)}
    fields = materialize(vm, VITAL)
    duration = vm.fp(x + 0x20)
    power = int(fl(30 * fl(coef))) + (int(fl(stat * fl(0.01))) if j >= 4 else 0)
    base = fl(int(fl(1800 * fl(coef))) + fl(5 * stat * fl(0.01)))
    check(fields == [ELEMENTS[j % 4]] * 2 + [power] * 2, "coating materialized")
    same(duration, fl(base * vm.fp(STATE + 0x1AC)), ("duration", j, duration, base))
    check(vm.peek(x + 0xCA, 1) == b"\0", "conditional gate")
    return [stat, coef, fields, duration]


def supply(vm):
    result = []
    for k, item in enumerate(CORE_ITEMS):
        check(u16(vm.cores[DONORS[k]], 28) == item, "yin identity")
        for base_level, g, p in ((1, 0, 0), (180, 5, 30), (200, 5, 0), (200, 5, 99), (200, 5, 100)):
            assign(vm, [(2, DONORS[k], base_level, g, p)])
            z = donor(vm, item)
            check(z[0] == 2 and (base_level != 200 or z[-1] == fl(1.312)), "selected supply")
            result.append([k, base_level, g, p, *z])
        assign(vm, [(0, DONORS[k], 200, 5, 100)])
        check(donor(vm, item)[0] < 0, "yang cannot supply coating")
        assign(vm, [(2, DONORS[k], 200, 5, 99), (3, DONORS[k], 197, 5, 100)])
        a = donor(vm, item)
        assign(vm, [(2, DONORS[k], 197, 5, 100), (3, DONORS[k], 200, 5, 99)])
        b = donor(vm, item)
        check(
            a[:3] == [2, 1199, 209] and b[:3] == [2, 1199, 206] and a[-1] != b[-1],
            ("different tied donors", a, b),
        )
        result.extend([[k, 200, 5, 99, *a], [k, 197, 5, 100, *b]])
    return result


def main():
    from collections import Counter

    from scene_weapons import load_record

    vm = start(init())
    data = supply(vm)
    baseline = load_record("scene-direct")["rows"]

    def prepare(vm, code, entry):
        arm(vm, code)
        assign(vm, [(2, DONORS[j % 4], 200, 5, 100)])
        info = donor(vm, CORE_ITEMS[j % 4])
        check(info[:4] == [2, 1202, 209, 100], "supply presence")
        vm.supply_value = imbue(vm, j, info[-1] if j >= 4 else 1.0)

    out = {}
    stats = []
    for j in range(8):
        tally = Counter()
        for name, entry in select_prepared(vm):
            ref = baseline[name]
            if not ref["records"]:
                continue
            v = direct(vm, entry, prepare)
            stat, coef, (el, _, power, _), duration = vm.supply_value
            check(v["inventory"] == ref["inventory"], "matched inventory")
            hits = []
            for a, b in zip(ref["records"], v["records"], strict=True):
                i, k, slot, raw, p, z = b
                check(a[:4] == b[:4], "source identity")
                r, h = __import__("scene_contact").lookup(vm, k)
                flags = int.from_bytes(h[:8], "little")
                excluded = bool(flags & (3 << 38))
                expected = list(a[4])
                if not excluded:
                    expected[1:4] = [el, power, a[4][3] | (1 << 28)]
                check(p == expected, ("coating gate", j, k, hex(flags), a[4], p, expected))
                tally["excluded" if excluded else "accepted"] += 1
                d = z[4][:3]
                if d[0] != a[5][4][0]:
                    tally["physical_change"] += 1
                delta = d[2] - a[5][4][2]
                tally["positive" if delta > 0 else "negative" if delta < 0 else "equal"] += 1
                hits.append([i, k, p, d, delta])
            out.setdefault(name, []).append([j, stat, coef, power, duration, v["subtotal"], hits])
        check(tally["accepted"] + tally["excluded"] == 155, "contact count")
        print(j, tally, out["katana-light"][-1][:6], flush=True)
        stats.append(dict(tally))
    write(
        "coating-contact.json",
        dict(
            scope="Eight item commands applied separately to controlled direct hits. Supply lookup after owner rebuild isolates spell scaling. No claim of ownership, spell costs, donor passives or attack timing.",
            donors=[hex(k) for k in DONORS],
            supplies=data,
            tests=stats,
            rows=out,
            columns="item_slot power_stat scale potency duration direct_total contacts".split(),
            hit_columns="ordinal key packet channels total_delta".split(),
        ),
    )
    write("coating-contact-native.json", vm.receipt())


if __name__ == "__main__":
    main()
