"""PC 3.01.01 group collection and dispatch by direct, bounded native fixtures."""

import struct
from collections import Counter, defaultdict

from explore import texts
from lab import Archive, check, i32, p32, u16, u32, write
from machine import (
    ACTOR,
    BANK,
    GROUP,
    PLAYER,
    STATE,
    STORE,
    ContextError,
    Lab,
    q,
)

SLOT = STORE + 0x35D4
STEP = 0x1158
COUNT = 0xC00
THRESHOLDS = (0xF8B5, 0xECC5, 0x4329, 0x3711, 0x89DE, 0x35BE, 0xB51B)


def group_rows(ar):
    rows = ar.rows(329, 112, 1260)
    mapping = {u16(b, 12): b for b in rows}
    check(len(mapping) == len(rows), "ambiguous group IDs")
    return mapping


def add(vm, key, raw, style=0):
    vm.run(0x317F58, rcx=STORE, rdx=style, r8=key, r9=raw)


def clear(vm):
    vm.put(SLOT, bytes(STEP * 2))


def entries(vm, style=0):
    where = SLOT + style * STEP
    count = vm.val(where + COUNT)
    check(count <= 256, "style list")
    return [
        (u16(r), u32(r, 4), u16(r, 8)) for r in [vm.peek(where + 12 * i, 12) for i in range(count)]
    ]


def model(groups, items, threshold=None):
    out = {}
    for k, raw in items:
        if not k or k not in groups:
            continue
        row = groups[k]
        if k in THRESHOLDS and raw > (threshold or [0] * 7)[THRESHOLDS.index(k)]:
            continue
        cap = i32(row, 4)
        if k not in out:
            if len(out) < 256:
                out[k] = (raw if cap < 0 else min(raw, cap), 0)
            continue
        base, dupe = out[k]
        if k == 0x38BA:
            out[k] = (max(base + dupe, raw), dupe)
        elif row[80] & 4:
            out[k] = (max(base, raw), dupe + 1)
        else:
            value = base + dupe + raw
            out[k] = (cap if 0 <= cap < value + dupe else value, dupe)
    return [(key, *value) for key, value in out.items()]


def dispatch(vm, style=0):
    vm.tracking = True
    vm.run(0x317719, 0x31775C, r15=STATE, r14=style)
    vm.tracking = False
    return vm.watch


def selected(vm, pairs, style=0):
    vm.put(PLAYER + 0x63B0, bytes(64))
    for j, (k, v) in enumerate(pairs):
        vm.put(PLAYER + 0x63B0 + 16 * j, p32(k) + p32(v) + q(0))
    vm.run(0x319369, 0x3193AD, rsi=STORE, rdi=0, frame={0x30: p32(style)})


def grid(vm, groups):
    totals = Counter()

    def compare(items, threshold=None, style=0, keep=False):
        if not keep:
            clear(vm)
        vm.put(STORE + 0x14, struct.pack("<7i", *(threshold or [0] * 7)))
        for key, raw in items:
            add(vm, key, raw, style)
        target = model(groups, items, threshold)
        got = entries(vm, style)
        check(got == target, f"group mismatch {items[-3:]}, {got[-4:]}, {target[-4:]}")
        totals["cases"] += 1
        totals["contributions"] += len(items)
        return got

    examples = []
    for key, row in groups.items():
        if not key:
            continue
        cap = i32(row, 4)
        if key in THRESHOLDS:
            totals["threshold_groups"] += 1
            for value in (2, 3, 4):
                threshold = [0] * 7
                threshold[THRESHOLDS.index(key)] = 3
                compare([(key, value)], threshold)
        else:
            totals["max_mode" if row[80] & 4 else "non_max"] += 1
            compare([(key, 1), (key, 10), (key, 5)])
        if cap >= 0:
            totals["nonnegative_caps"] += 1
            for values in ([cap + 1], [cap], [0, cap + 1], [max(0, cap - 1), 2]):
                compare([(key, v) for v in values])
    for k, values in [
        (0xEC, [900]),
        (0xEC, [500, 400]),
        (0x5CCE, [900]),
        (0x5CCE, [500, 400]),
        (0xF2CA, [11, 10]),
        (0xF2CA, [10, 11]),
        (0xF2CA, [11, 10, 10]),
        (0x38BA, [1, 1]),
        (0x38BA, [2, 1]),
        (0x62C5, [100, 200]),
    ]:
        out = compare([(k, v) for v in values])
        examples.append(
            dict(
                group=hex(k),
                inputs=values,
                base=out[0][1],
                duplicates=out[0][2],
                to_dispatch=sum(out[0][1:]),
            )
        )
    compare([(0, 123), (0xFFFF, 90)])
    load = [(key, 1) for key in groups if key and key not in THRESHOLDS][:257]
    full = compare(load + [(load[0][0], 9)])
    check(len(full) == 256 and full[0][1] != 1, "full list admission")
    compare([(0xF2CA, 11), (0xF2CA, 3)], style=0)
    compare([(0xEC, 900)], style=1, keep=True)
    check(entries(vm, 0) == [(0xF2CA, 11, 1)], "style separation")
    clear(vm)
    pairs = [(0xF2CA, 11), (0x0, 500), (0x62C5, 200), (0xE890, 8)]
    for style in (1, 0):
        selected(vm, pairs, style)
        check(
            entries(vm, style) == model(groups, pairs[2 * style : 2 * style + 2]), "selected slots"
        )
    clear(vm)
    vm.put(STORE + 0x14, bytes(28))
    print("collection", dict(totals))
    return dict(summary=totals, counterexamples=examples, full_capacity=len(full))


def survey(vm):
    from resources import extras

    extras(vm)
    groups = group_rows(vm.ar)
    strings = Archive(17)
    cn = dict(texts(strings[571]))
    en = dict(texts(strings[70]))
    aliases = defaultdict(list)
    for row in vm.ar.rows(901, 216, 3997):
        if u16(row):
            aliases[u16(row, 2)].append(u16(row))
    selected_groups = set()
    for i in range(1, 51):
        for off in (0x30, 0x3C):
            selected_groups.add(u16(vm.ar[1365], 8 + i * 152 + off))
    sets = {
        u16(row, j + 8)
        for row in vm.ar.rows(273, 220, 106)
        for j in range(0x34, 220, 24)
        if u32(row, 12) == 1 and u16(row, j + 8)
    }
    print("groups", len(groups), len(aliases), len(sets), len(selected_groups), flush=True)
    log = grid(vm, groups)
    check(all(k in groups for k in selected_groups | sets), "unresolved reward group")
    writes = Counter()
    stops = Counter()
    idx = []
    for n, (k, b) in enumerate(groups.items()):
        msg = u32(b, 44)
        addr = vm.run(0x203164, rcx=GROUP, rdx=k) if k else 0
        check(not k or addr == GROUP + 0x1008 + n * 112, f"group resolver {k}")
        res = []
        for v in [1, 200]:
            vm.put(BANK, bytes(0x4000))
            vm.put(ACTOR + 0x590, bytes(0x4000))
            vm.tracking = True
            try:
                vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=v, limit=4096)
            except ContextError as e:
                stops[hex(vm.reg_get("rip"))] += 1
                res.append({"stop": hex(vm.reg_get("rip")), "reason": str(e).split(";")[0]})
            else:
                res.append(
                    {
                        "writes": [
                            [z, hex(o), s, hex(value), hex(ip)] for z, o, s, value, ip in vm.watch
                        ]
                    }
                )
            finally:
                vm.tracking = False
        outcome = (
            "outside_fixture"
            if any("stop" in x for x in res)
            else "write"
            if any(x.get("writes") for x in res)
            else "no_observed_write"
        )
        writes[outcome] += 1
        idx.append(
            [
                hex(k),
                en.get(msg),
                cn.get(msg),
                n,
                i32(b, 4),
                bool(b[80] & 4),
                THRESHOLDS.index(k) if k in THRESHOLDS else None,
                k in selected_groups,
                k in sets,
                [hex(t) for t in aliases[k]],
                outcome,
                *res,
            ]
        )
    print("observed", writes, "context stops", stops.most_common(20))

    def counts(i):
        return dict(Counter(r[10] for r in idx if r[i]))

    write(
        "groups.json",
        dict(
            scope="Raw group dispatch only. Two synthetic raw values. No trigger, gear eligibility or hit implied.",
            collection=log,
            results=writes,
            stops=stops,
            clan=counts(7),
            set_rewards=counts(8),
            gear=counts(9),
            unresolved_alias_groups={hex(k): len(v) for k, v in aliases.items() if k not in groups},
            columns=[
                "group",
                "en",
                "zh",
                "ordinal_329_index",
                "signed_cap",
                "maximum_flag",
                "threshold_index",
                "clan",
                "set",
                "effect_ids",
                "outcome",
                "raw_1",
                "raw_200",
            ],
            write_columns=["bank_D_or_actor_A", "offset", "width", "bits", "store_rva"],
            rows=idx,
        ),
    )
    write("groups-native.json", vm.receipt())


if __name__ == "__main__":
    survey(Lab())
