"""Verify current native classification of rebuilt toughness and agility values."""

from collections import Counter
from itertools import product

from groups import add
from lab import check, p32, write
from machine import BANK, MANAGER, STATE
from scene_weapons import load_record
from status_factory import permit, pointer
from stock import lab, make, pieces

TOUGH = (0x67E1, 0x915D, 0x40C9)
AGILE = (0x3312, 0x5A3B, 0x4A39)


def setup(vm):
    for k in (0x1C48F2A, 0x617264, 0xA76FC0, 0x1C50D1E, 0x25773C, 0x1B400C6):
        permit(vm, k)
    vm.allow(0xA76FB4, 0xA76FBF, "load final toughness then tail classify")
    vm.budget = load_record("reset-points")
    v = [
        vm.run(0x617264, rcx=pointer(vm, MANAGER + 0x230), rdx=x) & 0xFFFFFFFF
        for x in TOUGH + AGILE
    ]
    print("thresholds", v, flush=True)
    return v


def read(vm):
    return [
        vm.val(STATE + 0x218),
        vm.val(STATE + 0x79C),
        vm.peek(BANK + 0x71D, 1)[0],
        vm.run(0xA76FB4, rcx=STATE),
        vm.run(0x25773C, rcx=STATE),
    ]


def main():
    vm = lab()
    bag = pieces()
    levels = setup(vm)
    check(levels == [320, 260, 130, 85, 75, 25], "current settings")
    data = load_record("stock-scores")
    owned = []
    for s in data["rows"]:
        attr, mask, pair = s[:3]
        x = make(vm, bag, mask, pair, attr)
        a = read(vm)
        check(
            [
                x["payload"],
                vm.val(STATE + 0x18),
                vm.val(STATE + 0x1C),
                vm.val(STATE + 0x64),
                vm.val(STATE + 0x1C8),
                a[1],
            ]
            == s[3:9],
            "same candidate",
        )
        owned.append([*s[:3], *a, s[15]])
    print("owned", Counter(tuple(r[3:8]) for r in owned), flush=True)
    check(len(owned) == 384 and all(x[3:8] == [202, 50, 0, 2, 2] for x in owned), "stock split")
    varied = []
    for mask, change, amount in product(
        (0, 11, 31), (0, 50, 51), (0, 57, 58, 59, 117, 118, 119, 250)
    ):

        def more(v):
            if change:
                add(v, 0x4329, change)
            if amount:
                add(v, 0xECC1, amount)

        s = make(vm, bag, mask, 0, collect_more=more)
        a = read(vm)
        expected = change == 50
        rank = 0 if expected and amount >= 118 else 1 if amount >= 58 else 2
        check(a == [202 + amount, 50, int(expected), rank, 2], ("rebuilt pair", change, amount, a))
        check(any(g[0] == "0x4329" for g in s["groups"]) == expected, "admitted Ultimate Stamina")
        varied.append([mask, change, amount, *a])
    raw = []
    for unlocked in (0, 1):
        vm.put(BANK + 0x71D, bytes([unlocked]))
        for toughness in list(range(1001)) + [0x7FFFFFFF, 0xFFFFFFFF]:
            vm.put(STATE + 0x218, p32(toughness))
            a = vm.run(0xA76FB4, rcx=STATE)
            b = vm.run(0xA76FC0, rcx=STATE, rdx=toughness)
            want = (
                0
                if unlocked and toughness >= 320
                else 1
                if toughness >= 260
                else 2
                if toughness >= 130
                else 3
            )
            check(a == b == want, ("toughness", toughness, unlocked, a, b))
            if toughness in (0, 129, 130, 131, 259, 260, 261, 319, 320, 321):
                raw.append(["toughness", unlocked, toughness, a])
        for value in list(range(1001)) + [0x7FFFFFFF, 0xFFFFFFFF]:
            vm.put(STATE + 0x79C, p32(value))
            a = vm.run(0x25773C, rcx=STATE)
            want = (
                0
                if unlocked and value >= 85
                else 1
                if value >= 75
                else 2
                if value >= 25
                else 3
                if value
                else 4
            )
            check(a == want, ("agility", value, unlocked, a))
            if value in (0, 1, 24, 25, 26, 74, 75, 76, 84, 85, 86):
                raw.append(["agility", unlocked, value, a])
    filters = []
    for t, a in product(range(4), range(5)):
        visible = [r for r in owned if r[6] <= t and r[7] <= a]
        filters.append([t, a, len(visible), max((r[-1] for r in visible), default=None)])
    check(
        len(raw) == 42 and len(varied) == 72 and sum(t[2] > 0 for t in filters) == 6,
        "boundary ledger",
    )
    write(
        "gear-filters.json",
        dict(
            scope="Native unsigned grade codes, lower is better. Top grade requires the shared unlock. Numeric threshold controls test the classifier, not obtainable values. Injections test independent group effects after initialized equipment, not legal rolls.",
            thresholds=[[hex(k), v] for k, v in zip(TOUGH + AGILE, levels, strict=True)],
            ranges="0..1000, 0x7fffffff and 0xffffffff per class and flag",
            classifications=4012,
            boundaries=raw,
            threshold_columns="field unlocked value code".split(),
            varied=varied,
            varied_columns="mask ultimate_requirement added_toughness toughness agility unlock tough_grade agility_grade".split(),
            owned=owned,
            owned_columns="allocation mask pair toughness agility unlock tough_grade agility_grade total".split(),
            filter_results=filters,
            filter_columns="max_tough_code max_agility_code accepted best".split(),
        ),
    )
    write("gear-filters-native.json", vm.receipt())
    print("PASS", len(owned), len(varied), len(raw))


if __name__ == "__main__":
    main()
