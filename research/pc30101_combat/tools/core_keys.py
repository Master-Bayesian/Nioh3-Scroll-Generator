"""Replay the eight original core writes and the two-key spell lookup independently of equipment bonuses."""

from collections import Counter, defaultdict
from itertools import product

from cores import fixture, stage
from lab import check, f32, i32, p16, u16, u32, write
from machine import STATE, STORE, Lab, fl, same
from names import labels
from resources import option_rows
from status_factory import permit, pointer

SOURCE = 0x42A00000
RESULT = SOURCE + 0x2000
BASE = STORE + 0x80
SLOTS = BASE + 0x740
WATER = 0xF9F
CLOUD = 0xF450
DUPLICATE = 0xD61C


def attach(vm):
    check(pointer(vm, STATE + 0x7D8) == STORE, "core store")
    vm.buffer(SOURCE, 0x4000)
    for a in (
        0x3482C4,
        0x1CB9A4C,
        0x315F0C,
        0x71FDDC,
        0x2311A8C,
        0x230ED68,
        0x230CE8C,
        0x1DCEFE0,
        0x1DCEF84,
        0x1DCF00C,
        0x1DD15F8,
        0x1DCEFB0,
        0x1DD15B0,
    ):
        permit(vm, a)
    for i, j in ((0x3485E0, 0x348708), (0x346B80, 0x346B94), (0x1BE7E98, 0x1BE7EA8)):
        vm.allow(i, j, "core write or ranking branch")
    for i in (0xDD5B40, 0xDD5BF0, 0xDD5E00, 0xDD5EB0):
        vm.allow(i, i + 0xA5, "spell level component")
    vm.weights = {
        u32(r, 20): fl(i32(r, 16) * f32(r, 24))
        for r in option_rows(vm.ar)
        if u32(r, 20) in (0x6F83, 0x690D)
    }
    check(len(vm.weights) == 2, "spell weights")
    vm.waters = [key for key, row in vm.cores.items() if u16(row, 28) == WATER]
    check(set(vm.waters) == {0xA688, 0x2E00}, "water pair")


def clear(vm):
    vm.put(BASE, bytes(0x750))


def put(vm, slot, core):
    check(0 <= slot < 8 and len(core) == 0xE8, "input bounds")
    key = u16(core)
    row = vm.cores.get(key)
    check(row is not None or key == 0, "core identity")
    want = u16(row, 24 + 4 * (slot >= 2)) if row else 0
    vm.put(SOURCE, bytes(core))
    vm.run(0x3482C4, rcx=BASE, rdx=slot, r8=SOURCE)
    got = u16(vm.peek(SLOTS + 2 * slot, 2))
    addr = BASE + 0xE8 * slot
    copy = vm.peek(addr, 0xE8)
    check(copy[:0x24] == core[:0x24] and copy[0x28:0x34] == core[0x28:0x34], ("copy", slot))
    check(
        got == want == vm.run(0x1CB9A4C, rcx=BASE, rdx=slot),
        ("write", slot, hex(key), hex(want), hex(got)),
    )
    return got


def rank(vm, b):
    x = 0 if u32(b, 24) & 0x200000 else min(u16(b, 6), 200)
    x += u16(vm.rarity[b[0x30]], 24)
    y = min(u16(b, 10), vm.ceiling)
    return x + 10 * min(99, y) + 3 * max(y - 99, 0), x, y


def query(vm, k):
    check(k, "empty keys are not spells")
    best = 0
    x, y, first = 1, 0, -1
    for i in range(8):
        if u16(vm.peek(SLOTS + i * 2, 2)) != k:
            continue
        addr = BASE + 0xE8 * i
        score, base_level, p = rank(vm, vm.peek(addr, 0xE8))
        check(vm.run(0x71FDDC, rcx=addr) == score, ("rank", k, i, score))
        if score > best:
            best, x, y, first = score, base_level, p, i
    vm.put(RESULT, b"\xaa" * 4)
    vm.run(0x2311A8C, rcx=RESULT, rdx=STATE, r8=k)
    got = vm.peek(RESULT, 4)
    check(got == p16(x) + p16(y), ("winner", hex(k), x, y, got.hex()))
    base_level = vm.rates[min(210, x)]
    p = vm.rates[min(vm.ceiling + vm.plus_offset, y)]
    raw = u16(base_level, 70) + u16(p, 72)
    ratio = fl(fl(0.001) * (u16(base_level, 74) + u16(p, 76)))
    check(vm.run(0x230ED68, rcx=STATE, rdx=k) & 0xFFFF == raw, ("raw", x, y, raw))
    vm.run(0x230CE8C, rcx=STATE, rdx=k)
    same(vm.xmm(), ratio, ("ratio", x, y))
    return [first, best, x, y, raw, ratio]


def assign(vm, rows, stage_id=4):
    stage(vm, stage_id)
    clear(vm)
    for slot, key, base_level, g, p in rows:
        put(vm, slot, fixture(key, base_level, g, p))


def cases():
    a, b = 0xA688, 0x2E00
    high = (a, 200, 5, 99)
    tie = (b, 197, 5, 100)
    lower = (b, 196, 5, 100)
    return {
        "no-key": [],
        "yang-only": [(0, a, 180, 5, 30)],
        "yin-first": [(2, a, 180, 5, 30)],
        "yin-last": [(7, b, 180, 5, 30)],
        "normal-max": [(2, a, 180, 5, 30), (3, b, 200, 5, 30)],
        "normal-reversed": [(2, b, 200, 5, 30), (3, a, 180, 5, 30)],
        "plus99": [(2, *high)],
        "tie100": [(2, *tie)],
        "lower100": [(2, *lower)],
        "tie99-first": [(2, *high), (3, *tie)],
        "tie100-first": [(2, *tie), (3, *high)],
        "lower100-first": [(2, *lower), (3, *high)],
        "lower100-last": [(2, *high), (3, *lower)],
        "cap100": [(7, b, 200, 5, 100)],
    }


def main():
    from attack_packet import prepare
    from player_packet import bind

    vm = Lab()
    bind(vm)
    prepare(vm)
    attach(vm)
    stage(vm, 4)
    print("options", vm.weights, flush=True)
    names = labels()
    items = vm.ar.rows(282, 416)
    lookup = {u16(b, 338): (i, b) for i, b in enumerate(items)}
    data = vm.ar.rows(216, 84, 96)

    def ref(k):
        if not k:
            return None
        i, b = lookup[k]
        return [hex(k), i, *[names[t].get(u32(b, 104)) for t in ("zh", "en")]]

    byside = [defaultdict(list), defaultdict(list)]
    counts = Counter(u16(b, 338) for b in items)
    check(
        all(counts[u16(b, o)] == 1 for b in data for o in (24, 28) if u16(b, o)),
        "unambiguous item join",
    )
    links = []
    total = 0
    for key, r in sorted(vm.cores.items(), key=lambda z: data.index(z[1])):
        keys = [u16(r, 24), u16(r, 28)]
        node = data.index(r)
        for j, k in enumerate(keys):
            if k:
                byside[j][k].append(node)
        item = ref(key)
        item[2:] = [names[t][u32(r, 16)] for t in ("zh", "en")]
        yang = ref(keys[0])
        if yang:
            yang[2:] = [f.format(s) for f, s in zip(yang[2:], item[2:], strict=True)]
        links.append([node, item, yang, ref(keys[1])])
        for i in range(8):
            clear(vm)
            k = put(vm, i, fixture(key, 180, 5, 30))
            check(k == keys[int(i >= 2)], "slot")
            if k:
                v = query(vm, k)
                check(v[:4] == [i, 489, 189, 30], ("slot result", i, v))
            check(put(vm, i, bytes(0xE8)) == 0, "empty")
            total += 1
    yang, yin = byside
    check(
        (len(yang), len(yin), Counter(map(len, yin.values()))) == (95, 82, {1: 69, 2: 13})
        and not yang.keys() & yin.keys(),
        "domains",
    )
    check(
        yin[WATER] == [25, 29]
        and yin[CLOUD] == [23]
        and DUPLICATE not in yin
        and DUPLICATE not in yang,
        "spell identity",
    )
    check(ref(CLOUD)[2] == ref(DUPLICATE)[2] == "召雷符", ("homonym", ref(CLOUD), ref(DUPLICATE)))
    lightning = next(k for k, r in vm.cores.items() if u16(r, 28) == CLOUD)
    assign(vm, [(2, lightning, 200, 5, 100)])
    proof = [[ref(k), query(vm, k)] for k in (CLOUD, DUPLICATE)]
    check(proof[0][1][:4] == [2, 1202, 209, 100] and proof[1][1][:5] == [-1, 0, 1, 0, 73], proof)
    trials = []
    for st in (1, 2, 3, 4, 5):
        stage(vm, st)
        for base_level, g, p, flag in product(
            (1, 180, 200, 201),
            range(6),
            (0, 4, 5, 14, 15, 29, 30, 98, 99, 100, 101, 120, 121),
            (0, 0x200000),
        ):
            clear(vm)
            put(vm, 2, fixture(0xA688, base_level, g, p, flags=flag))
            trials.append([st, base_level, g, p, flag, *query(vm, WATER)])
    outcomes = {}
    for name, slots in cases().items():
        assign(vm, slots)
        outcomes[name] = query(vm, WATER)
    check(
        outcomes["tie99-first"] == [2, 1199, 209, 99, 5007, 1.0]
        and outcomes["tie100-first"] == [2, 1199, 206, 100, 5022, 1.0],
        "order",
    )
    check(
        outcomes["lower100"][4] == 5017
        and outcomes["lower100-first"][2:] == outcomes["plus99"][2:],
        "score inversion",
    )
    check(
        all(u16(r, 74) == 1000 for r in vm.rates[1:211])
        and not any(u16(r, 76) for r in vm.rates[:124]),
        "power ratio",
    )
    check([u16(r, 24) for r in vm.rarity.values()] == [0, 1, 2, 3, 4, 9], "bonuses")
    print("PASS", total, len(trials), outcomes, proof, flush=True)
    from motion_index import compact

    compact(
        "spell-ranking",
        dict(
            columns=[
                "stage",
                "level",
                "rarity",
                "plus",
                "flags",
                "first_slot",
                "score",
                "effective_level",
                "effective_plus",
                "attack",
                "power_multiplier",
            ],
            trials=trials,
        ),
    )
    write(
        "core-keys.json",
        dict(
            slots=total,
            rank_checks=len(trials),
            options={hex(k): v for k, v in vm.weights.items()},
            links=links,
            link_columns=["core_row", "item", "yang", "yin"],
            reference=["key", "item_row", "zh", "en"],
            unique=[len(yang), len(yin)],
            shared_yin={hex(k): v for k, v in yin.items() if len(v) > 1},
            homonyms=proof,
            columns=[
                "first_slot",
                "score",
                "effective_level",
                "effective_plus",
                "attack",
                "power_multiplier",
            ],
            cases=cases(),
            water=outcomes,
        ),
    )
    write("core-keys-native.json", vm.receipt())


if __name__ == "__main__":
    main()
