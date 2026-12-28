"""Replay controlled loadout changes for the complete set of current direct and global input rows."""

import json
import sys
from collections import Counter, defaultdict

from attack_packet import WRITER, lock_pairs
from contact_chain import MAIN
from equipment import fixture, initialize
from full_rows import rows
from lab import RECORDS, check, digest, p32, write
from machine import ACTOR, BANK, NODE, STATE, STORE, Lab, f, fl
from motion_index import compact
from packet_filters import TARGET
from player_packet import BACKPACK, BASE, bare, bind, make, release, sample
from stat_builder import build, special
from unified import ORDER, populate

PROFILES = [
    ("reference", 200, 30, 0, 180, 30, 1, BASE),
    ("attack", 200, 30, 0x53BC, 180, 30, 1, BASE),
    ("base_attack", 200, 30, 0x1DD4, 180, 30, 1, BASE),
    ("level_180", 180, 30, 0, 180, 30, 1, BASE),
    ("plus_zero", 200, 0, 0, 180, 30, 1, BASE),
    ("unarmed_1", 200, 30, 0, 1, 0, 1, BASE),
    ("attributes_5", 200, 30, 0, 180, 30, 1, [5] * 7),
    ("owner_ratio", 200, 30, 0, 180, 30, 1.25, BASE),
]


def load(key):
    return json.loads((RECORDS / (key + ".json")).read_bytes())


def run(full, owned=False):
    vm = Lab()
    bind(vm)
    prefix = "owned" if owned else "packet"
    ownership = {}
    if owned:
        from ownership import emit, enable

        enable(vm)
        fixed_data = load("packet-responses")
        fixed_rows = {r[0]: r for r in load("packet-response-rows")}
        check(
            fixed_data["detail"]["sha256"]
            == digest((RECORDS / "packet-response-rows.json").read_bytes()),
            "fixed reference",
        )
    previous = load("packet-rows")
    meta = load("packet-catalog")
    check(
        meta["detail"]["sha256"] == digest((RECORDS / "packet-rows.json").read_bytes()),
        "preceding run",
    )
    dataset = []
    for i, (tag, r) in enumerate(rows()):
        kind, key, idx, action, _, _ = tag
        if kind == "previous":
            continue
        if (
            full
            or (key == "common.7" and action in (17007, 17221, 17168, 17169, 17194, 17027))
            or (key == "0x600000158" and action == 25296)
            or (key == "0x6000000fd" and action in (25050, 1098))
        ):
            check(
                previous[i][:6] == list(tag) and previous[i][10] == digest(r)[:16],
                ("index", i, tag),
            )
            dataset.append((i, r))
    traces = {}
    outcomes = []
    columns = ["row_index"]
    for j, (label, lv, up, affix, ul, uu, ratio, points) in enumerate(PROFILES):
        vm.put(BACKPACK + 0x2461B4, p32(ul) + p32(uu))
        pending = special(4, False)
        pending[1, 0] = fixture(0x39D9, lv, 5, up, lines=[(affix, 148)] if affix else [])
        initialize(vm, pending, 1, points, held=1)
        data = build(vm)
        active = populate(vm, ORDER[:6])
        check(active["count"] == 6, "fixed statuses")
        vm.put(ACTOR + 0x2DF8, f(ratio))
        flat = 148 if affix == 0x53BC else 0
        main = data[2][0][0] + flat
        other = data[2][5][0] + flat
        alternate = bare(vm, lv, up)
        check(
            0 < main
            and other == bare(vm, ul, uu) + flat
            and main == vm.val(STATE + 0x24) + vm.val(STATE + 0x2C),
            "profile",
        )
        fixed = [
            (p, vm.peek(p, n))
            for p, n in (
                (STATE, 0x10000),
                (ACTOR, 0x10000),
                (BANK, 0x4000),
                (STORE, 0x10000),
                (NODE, 0x14000),
                (TARGET, 0x10000),
                (0x3D001000, len(vm.ar[1346])),
            )
        ]
        counts = defaultdict(Counter)
        columns.extend(
            (
                label + "_input",
                label + "_physical",
                label + "_elemental",
                label + "_ki",
                label + "_return",
            )
        )
        for ix, (i, r) in enumerate(dataset):
            old = previous[i]
            a = make(vm, r)
            if owned:
                masks, changes = emit(vm)
                check(
                    masks == [0, 1 - old[13], 1, old[13]]
                    and changes == (["0x288", "0x296"] if old[13] else []),
                    ("ownership flags", i, masks, changes),
                )
            index = 5 if old[11] else 0
            getter = other if old[11] else main
            expected = int(fl((alternate if old[13] else getter) * (1.0 if old[15] else ratio)))
            check(
                a[:3] == [index, getter, expected], ("prediction", label, i, old[:6], a, expected)
            )
            ret, result, _, _ = sample(vm)
            release(vm)
            check(ret in (0, 2) and result[2] == sum(result[:2]), ("status", label, i))
            baseline = [old[18], old[21], old[22], old[24], old[25]]
            final = [a[2], result[0], result[1], result[3], ret]
            if j == 0:
                if not owned:
                    check(final == baseline, ("baseline", i, baseline, final))
                outcomes.append([i])
            check(outcomes[ix][0] == i, "record index")
            outcomes[ix].extend(final)
            if owned:
                control = fixed_rows[i][1 + 5 * j : 6 + 5 * j]
                check(
                    control[0] == final[0] and (old[13] or control == final),
                    ("unaffected control", i, control, final),
                )
                baseline = outcomes[ix][1:6]
                slot = ownership.setdefault(label, {}).setdefault(old[0], Counter())
                slot["flagged"] += old[13]
                slot["changed_hp"] += sum(control[1:3]) != sum(final[1:3])
                slot["changed_ki"] += control[3] != final[3]
                slot["changed_return"] += control[4] != final[4]
            for group in [
                old[0],
                old[0] + ("_alternate" if old[13] else "_unarmed" if old[11] else "_held"),
            ]:
                line = counts[group]
                line["rows"] += 1
                line["different_input"] += baseline[0] != final[0]
                line["different_hp"] += sum(baseline[1:3]) != sum(final[1:3])
                line["different_ki"] += baseline[3] != final[3]
                line["different_return"] += baseline[-1] != final[-1]
            if not full and old[3] == 17168 and old[4] in (0, 7, 8, 9):
                print(label, old[4], old[6], final[:3], flush=True)
        for p, b in fixed:
            check(vm.peek(p, len(b)) == b, ("surviving mutation", label, hex(p)))
        print(
            "completed",
            label,
            len(outcomes),
            main,
            other,
            alternate,
            dict(counts["direct"]),
            flush=True,
        )
        traces[label] = dict(
            level=lv,
            upgrade=up,
            effect=hex(affix),
            unarmed=[ul, uu],
            attributes=points,
            scale=ratio,
            held=main,
            slot5=other,
            override=alternate,
            counts=counts,
        )
    count = len(dataset) * len(PROFILES)
    locks = lock_pairs(vm, count)
    check(vm.totals[hex(MAIN)] == vm.totals[hex(WRITER)] == count, "endpoint counts")
    samples = [
        [*previous[r[0]][:7], r]
        for r in outcomes
        if (previous[r[0]][1] == "common.7" and previous[r[0]][3] in (17168, 17221, 17169, 17194))
        or (previous[r[0]][1] == "0x6000000fd" and previous[r[0]][3] == 25050)
    ]
    if full:
        check(count == 107056 and len(samples) >= 17, "response coverage")
        detail = compact(prefix + "-response-rows", outcomes)
        if owned:
            check(vm.totals["0x931795"] == count, "ownership coverage")
        write(
            prefix + "-responses.json",
            dict(
                ownership=ownership,
                conditional_on=(
                    "0x931795 to 0x931878 before every hit, direct source, both AB94 absent"
                    if owned
                    else "Fixed +287,288,289,296 at 0,1,1,0"
                ),
                scope="Synthetic player +20/24/2C=1/0/1, six source statuses, held slot 0, 39D9. Each point runs its own input writer and full front hit. No action timing or natural-affix claim.",
                calls=count,
                columns=columns,
                profiles=traces,
                packet_index_sha256=meta["detail"]["sha256"],
                samples=samples,
                detail=detail,
                locks=locks,
            ),
        )
        write(prefix + "-responses-native.json", vm.receipt())


if __name__ == "__main__":
    run("full" in sys.argv, "owned" in sys.argv)
