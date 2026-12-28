"""Isolate mode-exclusive effects, data selection, the per-entry saved gate and both group slots."""

import unicorn as u
from groups import clear, entries, group_rows, model
from lab import check, p16, p32, u16, u32, write
from machine import MANAGER, STORE, Lab, q
from status_factory import permit

BASE = 0x4F600000
TREE = BASE + 0x1000
HEAD = BASE + 0x8000
PROFILE = BASE + 0x100
FLAGS = BASE + 0x400


def setup(vm):
    vm.permitted = set()
    vm.groups = group_rows(vm.ar)
    vm.session_effects = {u16(b, 32): b for b in vm.ar.rows(172, 52, 42)}
    check(
        len(vm.session_effects) == 42
        and 0 not in vm.session_effects
        and all(
            u16(r, 42) and u16(r, 42) in vm.groups and (not u16(r, 44) or u16(r, 44) in vm.groups)
            for r in vm.session_effects.values()
        ),
        "session effect join",
    )
    vm.resource(0x39C00000, 0xB38, vm.ar[172], 52, 32, 2, 179)
    vm.buffer(BASE, 0x10000)
    vm.constant(0x4EB9D50, q(PROFILE), "saved entry gates")
    vm.constant(0x48F1640, q(BASE), "mode owner")
    vm.put(BASE, q(TREE))
    vm.put(PROFILE + 8, q(FLAGS))
    vm.allow(0x31941E, 0x3194E6, "conditional two-slot collection")
    for k in (0x1E3431C, 0x1E146EC, 0x1E1F4D0, 0x2400588, 0x1CB7A30, 0x1CB8B68, 0x1CB880C):
        permit(vm, k)
    vm.submitted = []

    def capture(uc, rva, length, user):
        vm.submitted.append((vm.reg_get("r8d") & 65535, vm.reg_get("r9d")))

    vm.uc.hook_add(u.UC_HOOK_CODE, capture, begin=0x317F58, end=0x317F58)
    return vm


def tree(vm, rows):
    def addr(i):
        return HEAD + 128 * (i + 1)

    def assign(a, b, parent):
        if a >= b:
            return HEAD
        i = (a + b) // 2
        pos = addr(i)
        left_child = assign(a, i, pos)
        r = assign(i + 1, b, pos)
        vm.put(pos, q(left_child) + q(parent) + q(r) + b"\0\0")
        vm.put(pos + 0x20, p32(i))
        vm.put(pos + 0x38, p16(rows[i][0]) + p16(rows[i][1]))
        return pos

    root = assign(0, len(rows), HEAD)
    vm.put(HEAD, q(addr(0) if rows else HEAD) + q(root) + q(addr(len(rows) - 1)) + b"\1\1")
    vm.put(TREE + 0x2FE8, q(HEAD) + q(len(rows)))
    for j in range(len(rows) + 1):
        got = vm.run(0x1E3431C, rcx=BASE, rdx=j)
        check(got == (addr(j) + 0x38 if j < len(rows) else 0), "successor order")


def probe(vm, style, mode, mask, rows):
    tree(vm, rows)
    vm.put(TREE + 0x3026, bytes([mode]))
    for i in range(6):
        bit = mask >> i & 1
        vm.put(FLAGS + 0x7E + 19 * i, bytes([bit]))
        check(vm.run(0x2400588, rcx=PROFILE, rdx=i) & 255 == (bit if i < 5 else 0), "saved gate")
    clear(vm)
    vm.submitted.clear()
    vm.run(
        0x31941E,
        0x3194E6,
        rbx=MANAGER,
        rdi=0,
        rsi=STORE,
        r12=BASE,
        frame={0x30: p32(style), 0x50: q(BASE)},
        limit=300000,
    )
    submitted = []
    for i, pair in enumerate(rows[:5]):
        if not mode or not (mask >> i & 1):
            continue
        for k in pair:
            if k not in vm.session_effects:
                continue
            b = vm.session_effects[k]
            for j in range(2):
                g = u16(b, 42 + 2 * j)
                if g:
                    submitted.append((g, u32(b, 8 + 4 * j)))
    actual = entries(vm, style)
    check(
        vm.submitted == submitted
        and actual == model(vm.groups, submitted)
        and not entries(vm, 1 - style),
        ("session", style, mode, mask, vm.submitted, submitted, actual),
    )
    return [style, mode, mask, rows, submitted, actual]


def main():
    vm = setup(Lab())
    keys = list(vm.session_effects)
    pairs = list(zip(keys, keys[1:]))[:6]
    catalog = [
        [k, b[36], u16(b, 38), u16(b, 40), u16(b, 42), u32(b, 8), u16(b, 44), u32(b, 12)]
        for k, b in vm.session_effects.items()
    ]
    singles = [
        probe(vm, j % 2, 1, 1, [(k, 0) if not side else (0, k)])
        for j, k in enumerate(keys)
        for side in range(2)
    ]
    check(
        len([x for x in singles if len(x[4]) == 2]) == 18
        and all(a == b for a, b in [(x[4], y[4]) for x, y in zip(singles[::2], singles[1::2])]),
        "one group or both sides",
    )
    matrix = []
    for style in (0, 1):
        for bit in range(32):
            a, b, c = [
                probe(vm, style, mode, bit | (32 if mode == 2 else 0), pairs) for mode in (0, 1, 2)
            ]
            check(a[4:] == [[], []] and b[4:] == c[4:], "mode gate and unused sixth selector")
            matrix.extend([a, b, c])
    lengths = [probe(vm, 0, 1, 63, pairs[:n]) for n in range(7)]
    check(
        lengths[-2][4:] == lengths[-1][4:] and not lengths[0][-1], "short selector and upper bound"
    )
    write(
        "session-source.json",
        dict(
            scope="Conditional mode effects only. The two keys per entry, their order, mode byte and save gates are explicit synthetic inputs. Missing, short, invalid-key and sixth-entry controls. No natural assembly or active profile assumed.",
            catalog=catalog,
            fields="key kind weight_a weight_b group_a amount_a group_b amount_b",
            singles=singles,
            matrix=matrix,
            lengths=lengths,
            schema="style mode enabled_slots key_pairs submitted resolved",
        ),
    )
    write("session-source-native.json", vm.receipt())
    print("PASS", len(singles), len(matrix), len(lengths))


if __name__ == "__main__":
    main()
