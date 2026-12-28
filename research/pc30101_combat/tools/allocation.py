"""Exact fixed-sum weapon comparison for three chosen attributes, then native case replay."""

from collections import Counter
from itertools import permutations, product

from attributes import convert, mask, weights
from groups import add, clear
from lab import check, p32, u16, u32, write
from machine import ACTOR, STORE, Lab, q
from panel import fixture
from weapon_pass import STATS, bind, confirm

U = 0x9F24
V = 0x39D9


def envelope(vm):
    valid = []
    for k in vm.by_item:
        if vm.items[k][0x182] not in (1, 2):
            continue
        a, b, c, bits = weights(vm, k)
        if bits:
            check((a, b, c) == (45, 20, 10) and bits.bit_count() == 3, ("allocation basis", k))
            valid.append(bits)
    check(len(valid) == 638 and len(set(valid)) == 17, "weights basis")
    points = vm.attrs
    subsets = {}
    for x in range(5, 201):
        for y in range(5, x + 1):
            first = points[x] * 45 + points[y] * 20
            for z in range(5, y + 1):
                budget = x + y + z
                raw = (first + points[z] * 10) // 100
                row = subsets.setdefault(budget, [0, 9999, 0, []])
                row[0] += 1
                row[1] = min(row[1], raw)
                if raw > row[2]:
                    row[2] = raw
                    row[3] = []
                if raw == row[2]:
                    row[3].append((x, y, z))
    check(
        len(subsets) == 586 and sum(r[0] for r in subsets.values()) == 196 * 197 * 198 // 6,
        "budget coverage",
    )
    return subsets, Counter(valid)


def replay(vm, subsets):
    b = fixture(U)
    results = []
    for total, data in sorted(subsets.items()):
        _, _, best, maxima = data
        candidates = [maxima[0]]
        if total in (30, 60, 90, 120, 150, 180, 225, 300, 375, 450, 525, 600):
            candidates = list(dict.fromkeys([*maxima, (total // 3,) * 3]))
        if total == 300:
            candidates.append((200, 65, 35))
        for a in candidates:
            stats = [5, a[0], 5, a[1], 5, a[2], 5]
            got = confirm(vm, {(0, 0): b}, stats)[0]
            check(
                got[3] <= best and (got[3] == best) == (a in maxima) and got[-1] == 2277 + got[3],
                ("budget", total, a, got),
            )
            results.append([total, *a, got[3], got[-1]])
    for a in permutations(subsets[300][3][0]):
        stats = [5, a[0], 5, a[1], 5, a[2], 5]
        check(confirm(vm, {(0, 0): b}, stats)[0][-1] == 2647, "permutation of optimum")
    return results


def borrow(vm):
    out = []
    for style, slot, source, other, trigger in product(
        (0, 1), (0, 1), [0, 0x20], [0, 0x02], ("off", "own", "other", "unrelated", "both")
    ):
        clear(vm)
        for fam, key in enumerate((0xD7BF, 0xCB4B)):
            if (
                trigger == "both"
                or (trigger == "own" and fam == style)
                or (trigger == "unrelated" and fam != style)
            ):
                add(vm, key, 0, style)
            if trigger == "other":
                add(vm, key, 0, style ^ 1)
        a = fixture(V if style else U)
        b = fixture(U if style else V)
        a[0x33] = source
        b[0x33] = other
        transfer = trigger in ("own", "both")
        bits = mask(vm, b if transfer else a)
        arr = {(style, slot): a, (style ^ 1, slot): b}
        rec = confirm(vm, arr, style=style, force={slot: bits})[slot]
        out.append([style, slot, source, other, trigger, hex(u16(a)), hex(u16(b)), *rec])
    clear(vm)
    return out


def family_lookup(vm):
    from attributes import native, projected
    from weapon_pass import INVENTORY

    vm.put(ACTOR + 0x2D80, q(STORE))
    items = [k for k in vm.by_item if vm.items[k][0x182] in (1, 2) and weights(vm, k)[-1]]
    values = [41, 80, 20, 91, 0, 70, 1]
    values[4] = 157
    classes = Counter()
    outcomes = Counter()
    examples = {}
    for k in items:
        family = (u32(vm.items[k], 0xB0) >> 11) & 3
        classes[family] += 1
        b = fixture(k)
        b[0x33] = 2
        for active, triggers, occupied in product((0, 1), range(4), range(4)):
            vm.put(ACTOR + 0x2C, p32(active))
            clear(vm)
            vm.put(INVENTORY, bytes(0x1EE0))
            for j, g in enumerate((0xD7BF, 0xCB4B)):
                if triggers >> j & 1:
                    add(vm, g, 0, active)
                if occupied >> j & 1:
                    c = fixture(U if j == 0 else V)
                    c[0x33] = 1 if j == 0 else 16
                    vm.put(INVENTORY + j * 0xF70, c)
            check_mask = family & triggers
            winner = next(
                (fam ^ 1 for fam in (0, 1) if check_mask >> fam & 1 and occupied >> (fam ^ 1) & 1),
                -1,
            )
            chosen = {0: 1, 1: 16, -1: 2}[winner]
            observed = native(vm, b, values, ACTOR, 0)
            expected = projected(vm, k, chosen, values)
            check(
                observed == expected,
                (
                    "family priority",
                    hex(k),
                    family,
                    active,
                    triggers,
                    occupied,
                    winner,
                    expected,
                    observed,
                ),
            )
            outcomes[(family, winner)] += 1
            examples.setdefault(
                (family, active, triggers, occupied),
                [hex(k), family, active, triggers, occupied, winner, chosen, observed],
            )
    clear(vm)
    check(sum(classes.values()) == 638 and len(examples) == 128, "four eligibility classes")
    return dict(
        probes=sum(outcomes.values()),
        items_by_family=dict(classes),
        values=values,
        columns="key family active triggers occupied borrowed_bank_or_minus_one chosen_mask raw".split(),
        examples=list(examples.values()),
        outcomes=[[f, w, n] for (f, w), n in sorted(outcomes.items())],
    )


def main():
    vm = Lab()
    bind(vm)
    subset, counts = envelope(vm)
    families = family_lookup(vm)
    print("family", families["items_by_family"], flush=True)
    cross = borrow(vm)
    print("crossover", len(cross), cross[:2], flush=True)
    rows = replay(vm, subset)
    print("allocations", sum(x[0] for x in subset.values()), len(rows), flush=True)
    write(
        "allocation.json",
        dict(
            scope="Three relevant attributes, integer range 5 to 200 each, constant sum. All others held at five. Attack only. One synthetic Mino item. Neither class constraints nor a build optimum.",
            family=families,
            example=hex(U),
            item=[200, 5, 30],
            mask_counts=counts,
            grid_count=sum(x[0] for x in subset.values()),
            grid_format=["unordered_count", "min_raw", "max_raw", "maximizers_descending"],
            grid=subset,
            replays=rows,
            replay_columns=["sum", "high", "middle", "low", "raw", "attack"],
            permutation_controls=6,
            borrow=cross,
            borrow_stats=STATS,
            borrow_points=convert(vm, STATS),
            borrow_columns="style slot local_override remote_override key local_id remote_id base_1 base_2 mask raw grant_1 grant_2 attack_1 attack_2".split(),
            calls=vm.totals["0x314f80"],
        ),
    )
    write("allocation-native.json", vm.receipt())


if __name__ == "__main__":
    main()
