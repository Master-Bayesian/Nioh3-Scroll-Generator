"""Base attribute transform, ordered core attributes and diminishing returns."""

import struct
from collections import Counter
from itertools import permutations, product

import unicorn as u
from groups import add, clear, entries
from lab import check, p32, u16, u32, write
from machine import (
    ACTOR,
    MANAGER,
    SCRATCH,
    STACK,
    STORE,
    Lab,
    fl,
    q,
)
from panel import RECORD, fixture
from panel import bind as prepare
from status_factory import permit, pointer

MELEE = 0x34A00000
RANGED = 0x34C00000
LEVEL = 0x34E00000
MEMORY = 0x35400000
CONTROL = MEMORY + 0x1000
VIRT = MEMORY + 0x2000
FIRST = MEMORY + 0x3000
AV = SCRATCH + 0x800
ALLOC = 0x255384
DROP = 0x2538C0


class ScratchVector:
    """Supply storage for the native 7-entry sort. Preserve the game's growth and moves."""

    def __init__(self, vm):
        self.vm = vm
        self.control = CONTROL
        self.callbacks = (ALLOC, DROP)
        self.live = {}
        self.allocations = Counter()
        self.freed = 0
        vm.buffer(MEMORY, 0x5000)
        vm.buffer(MEMORY + 0x3F95F8, 8)
        vm.constant(0x4E3C630, q(MEMORY), "private seven-entry vector allocation")
        vm.put(MEMORY + 0x3F95F8, q(CONTROL))
        vm.put(CONTROL, q(VIRT))
        for a, off in ((ALLOC, 0x38), (DROP, 0x58)):
            vm.allow(a, label="synthetic vector memory service, intercepted at entry")
            vm.put(VIRT + off, q(a))
            if not hasattr(vm, "arena"):
                vm.uc.hook_add(u.UC_HOOK_CODE, self.handle, begin=a, end=a)

    def handle(self, uc, ip, size, _):
        vm = self.vm
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        arg = vm.reg_get("rdx")
        check(
            vm.reg_get("rcx") == CONTROL and STACK - 0xE000 < sp <= STACK,
            ("vector service", hex(ip), hex(ret), hex(sp)),
        )
        if ip == ALLOC:
            check(
                ret == 0xD5EA6B and 0 < arg <= 128 and arg % 8 == 0 and len(self.live) < 2,
                ("vector capacity", arg, hex(ret)),
            )
            addr = FIRST + int(FIRST in self.live) * 0x200
            check(addr not in self.live, "vector double allocation")
            self.live[addr] = arg
            vm.put(addr - 16, b"\x69" * 16 + bytes(arg) + b"\x96" * 16)
            self.allocations[str(arg)] += 1
            vm.reg_set("rax", addr)
        else:
            check(
                ret in (0xD5EADB, 0x313533) and arg in self.live,
                ("vector free", hex(ret), hex(arg)),
            )
            size = self.live.pop(arg)
            check(
                vm.peek(arg - 16, 16) == b"\x69" * 16 and vm.peek(arg + size, 16) == b"\x96" * 16,
                "damaged vector boundary",
            )
            self.freed += 1
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)


def bind(vm):
    prepare(vm)
    vm.uc.hook_del(vm.read_id)
    for a in (
        0x311AD0,
        0x311B20,
        0x311BB0,
        0x312D10,
        0x312D60,
        0x312DC0,
        0x315F24,
        0x311144,
        0x31341C,
        0x3133A8,
        0x31355C,
        0x6B3D3C,
        0x6B3E10,
        0x6B3E78,
        0x315E80,
        0x1B5CBA6,
        0x1BD76D2,
        0x262EFC,
        0x314820,
        0xD5E9B0,
        0xE9B390,
        0xE9B330,
        0xDF3DF0,
        0xD6D930,
        0xC41860,
        0xE9C2D0,
    ):
        permit(vm, a)
    vm.allow(0x1B5CF86, 0x1B5CFA1, "active family and raw-plus-duplicate")
    vm.allow(0x1B5CE8C, 0x1B5CE99, "high residual contribution")
    check(struct.unpack("<II", vm.image.at(0x3C97F58, 8)) == (0, 1), "weapon family iteration")
    vm.vector = ScratchVector(vm)
    vm.weights = {}
    for addr, mgr, ord_, width, off, fn, col in (
        (MELEE, 0x300, 1178, 128, 0x18, 0x311AD0, 0x28),
        (RANGED, 0x340, 65, 68, 0xC, 0x312D10, 0x1C),
    ):
        data = vm.ar[ord_]
        vm.resource(addr, mgr, data, width, off, 4, 71)
        out = {}
        for j in range(u32(data, 4)):
            r = data[8 + width * j : 8 + width * (j + 1)]
            k = u32(r, off)
            if not k:
                continue
            ptr = vm.run(fn, rcx=addr, rdx=k)
            check(
                ptr == addr + 0x1008 + j * width and vm.peek(ptr, width) == r,
                ("class binding", ord_, j, hex(k), hex(ptr)),
            )
            out[k] = [u32(r, col + 4 * i) for i in range(4)]
        vm.weights[ord_] = out
    vm.attrs = [u16(r, 0x1A) for r in vm.ar.rows(455, 32, 1000)]
    vm.buffer(LEVEL, 0x20000)
    vm.put(LEVEL, q(LEVEL + 0x1000))
    vm.put(LEVEL + 0x1000, vm.ar[455])
    vm.put(MANAGER + 0x90, q(LEVEL))


def vector(xs):
    return b"".join(p32(int(x) & 0xFFFFFFFF) for x in xs)


def native(vm, b, values, actor=0, slot=0):
    vm.put(RECORD, b)
    vm.put(AV, vector(values))
    out = vm.run(
        0x31341C,
        rcx=vm.by_item[u16(b)],
        rdx=RECORD,
        r8=RECORD,
        r9=AV,
        frame={0x28: q(actor), 0x30: p32(slot)},
    )
    check(not vm.vector.live, "unreleased core sort")
    return out


def convert(vm, values):
    return [vm.attrs[max(1, min(x, 999))] for x in values]


def weights(vm, k):
    row = vm.items[k]
    return vm.weights[1178].get(u32(row, 0x58), vm.weights[65].get(u32(row, 0x5C), [0, 0, 0, 0]))


def mask(vm, b):
    return b[0x33] or weights(vm, u16(b))[-1]


def projected(vm, k, bits, values):
    effective = sorted((v if bits & (1 << j) else 0 for j, v in enumerate(values)), reverse=True)
    coeff = weights(vm, k)[:3]
    return sum(x * c for x, c in zip(effective, coeff)) // 100


def attenuate(base, bonus):
    """Round only at the same binary32 boundaries as the original helper."""
    grant = fl(fl(base) * fl(0.5))
    step = fl(fl(base) * fl(0.1))
    if bonus <= grant:
        return int(bonus)
    rest = fl(fl(bonus) - grant)
    for _ in range(256):
        rest = fl(rest * fl(0.8))
        if rest < 1:
            return int(grant)
        if rest <= step:
            return int(fl(grant + rest))
        grant = fl(grant + step)
        rest = fl(rest - step)
    raise ValueError("residual loop")


def crossover(vm):
    vm.put(ACTOR + 0x2D80, q(STORE))
    items = [k for k in vm.by_item if vm.items[k][0x182] == 1]
    values = [41, 80, 20, 91, 0, 70, 1]
    cases = []
    for fam, g in enumerate((0xD7BF, 0xCB4B)):
        k = next(k for k in items if ((u32(vm.items[k], 0xB0) >> 11) & 3) == fam + 1)
        b = fixture(k)
        b[0x33] = 0x02
        for active, slot, kind, other in product(
            (0, 1),
            (0, 1, 2, 3, 13),
            ("none", "wrong", "zero", "positive", "other_style", "negative"),
            ("empty", "default", "custom", "next_slot"),
        ):
            vm.put(ACTOR + 0x2C, p32(active))
            clear(vm)
            if kind != "none":
                add(
                    vm,
                    g if kind != "wrong" else 0xCB4B if not fam else 0xD7BF,
                    5 if kind == "positive" else 0,
                    active ^ (kind == "other_style"),
                )
            if kind == "negative":
                from groups import SLOT, STEP

                vm.put(SLOT + STEP * active + 4, p32(0xFFFFFFFF))
            c = fixture(0xF49C)
            if other != "default":
                c[0x33] = 0x10
            vm.put(ACTOR + 0x590, bytes(0x1EE0))
            if other != "empty":
                vm.put(
                    ACTOR + 0x590 + (fam ^ 1) * 0xF70 + (slot ^ (other == "next_slot")) * 0xE8, c
                )
            use = kind in ("zero", "positive") and other in ("custom", "default")
            expected = projected(vm, k, mask(vm, c if use else b), values)
            actual = native(vm, b, values, ACTOR, slot)
            check(
                expected == actual,
                (
                    "cross",
                    fam,
                    hex(k),
                    active,
                    slot,
                    kind,
                    entries(vm, active),
                    other,
                    expected,
                    actual,
                ),
            )
            cases.append([fam, hex(k), active, slot, kind, other, use, actual])
    clear(vm)
    return cases


def main():
    vm = Lab()
    bind(vm)
    k = 0x9F24
    values = [41, 80, 20, 91, 0, 70, 1]
    moves = []
    for x in range(-2, 1003):
        ptr = vm.run(0x315F24, rcx=LEVEL, rdx=x & 0xFFFFFFFF)
        check(
            ptr == LEVEL + 0x1008 + max(1, min(x, 999)) * 32
            and u16(vm.peek(ptr + 0x1A, 2)) == convert(vm, [x])[0],
            ("level", x),
        )
    for key in sorted(vm.by_item):
        original = vm.items[key]
        if original[0x182] not in (1, 2):
            continue
        b = fixture(key)
        bits = vm.run(0x311144, rcx=vm.by_item[key])
        check(bits == mask(vm, b), ("local mask", hex(key), bits, mask(vm, b)))
        got = native(vm, b, values)
        check(got == projected(vm, key, bits, values), ("core", hex(key), bits, got))
        moves.append(
            [hex(key), original[0x182], (u32(original, 0xB0) >> 11) & 3, *weights(vm, key), got]
        )
    print(
        "keys",
        len(moves),
        Counter(x[2] for x in moves),
        Counter(tuple(x[3:6]) for x in moves),
        flush=True,
    )
    b = fixture(k)
    trials = []
    for bits in range(256):
        b[0x33] = bits
        actual = native(vm, b, values)
        expected = projected(vm, k, mask(vm, b), values)
        check(actual == expected, ("specific", bits, actual, expected))
        trials.append(actual)
    cross = crossover(vm)
    print("cross", len(cross), sum(x[-2] for x in cross), flush=True)
    rounded = []
    for base in (0, 1, 2, 3, 5, 10, 20, 23, 37, 50, 100, 200, 501, 750, 950, 971, 972, 1000, 2500):
        result = []
        for a in sorted(
            set(range(0, 501, 5))
            | set(range(max(0, base // 2 - 5), base // 2 + 10))
            | {1, 2, 4, 7, 19, 486, 648, 999, 65535}
        ):
            actual = vm.run(0x314820, rcx=base, rdx=a)
            check(actual == attenuate(base, a), ("decay", base, a, actual, attenuate(base, a)))
            result.append([a, actual])
        rounded.append([base, result])
    print("attenuation", sum(len(x[1]) for x in rounded), flush=True)
    results = Counter()
    for bits in (0, 127):
        b[0x33] = bits
        for perm in permutations(values):
            actual = native(vm, b, perm)
            check(
                actual == projected(vm, k, mask(vm, b), perm), ("permutation", perm, bits, actual)
            )
            results[(bits, actual)] += 1
    n = sum(results.values())
    check(
        n == 10080
        and not vm.vector.live
        and sum(vm.vector.allocations.values()) == vm.vector.freed,
        "permutation or vector closure",
    )
    write(
        "weapon-attributes.json",
        dict(
            scope="Original core helper with synthetic seven-entry input and storage allocation service. Cross-bank flags are inputs. Curve by archive shape, historical match and indexed calls, not loader provenance.",
            level_queries=1005,
            curve_first_201=vm.attrs[:201],
            flat_from_200=len(set(vm.attrs[200:])) == 1,
            key_columns="item category family_bits first second third local_mask contribution".split(),
            keys=moves,
            input_values=values,
            subject=hex(k),
            override_by_byte=trials,
            permutations=n,
            histogram=[[bits, a, b] for (bits, a), b in sorted(results.items())],
            cross_columns="family item active slot group other borrowed bonus".split(),
            cross=cross,
            attenuation=rounded,
            attenuation_probes=sum(len(x[1]) for x in rounded),
            allocations=vm.vector.allocations,
            releases=vm.vector.freed,
        ),
    )
    write("weapon-attributes-native.json", vm.receipt())
    print("permutations", n, vm.vector.freed, flush=True)


if __name__ == "__main__":
    main()
