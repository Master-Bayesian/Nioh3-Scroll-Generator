"""Verify the skill-level join, the native learned/enabled gates and their set counterparts."""

from collections import Counter
from itertools import product

from groups import clear, entries
from lab import check, p16, p32, u16, u32, write
from machine import ACTOR, BANK, HANDLE, MANAGER, PLAYER, STACK, STORE, Lab, q
from names import skills
from resources import RULE
from stat_builder import BASE, build, fixture, initialize
from status_factory import permit, pointer
from versatility import KEYS, after, packet_event, prime, setup

LEVELS = 0x3E000000
LOCAL = LEVELS + 0x60000
GLOBAL = LEVELS + 0x70000
VERS = 0x8781
HISTORY_SET = 0x8235
VOLUME = 0x959D


def configure(vm):
    setup(vm)
    for fn in (
        0x319FE4,
        0x3183C0,
        0x319C2C,
        0x318C0C,
        0x318C88,
        0x31A144,
        0x1B5D0A6,
        0x31A5C8,
        0xDD8810,
        0xDD882B,
        0xDD88A2,
        0x3F10E4,
        0x3F1158,
        0x3F1178,
        0x97EE38,
        0x97EEAC,
        0x97EECC,
    ):
        permit(vm, fn)
    vm.allow(0x1B5D1A2, 0x1B5D1D2, "weapon family return blocks")
    vm.allow(0x1B5D082, 0x1B5D0A6, "local skill rank lookup tail")
    vm.allow(0x319784, 0x3199AC, "skill collection loop over complete table")
    vm.buffer(LEVELS, 0x100000)
    vm.put(MANAGER + 0x598, q(LEVELS))
    rows = vm.ar.rows(1094, 148, 1191)
    vm.levels = {u16(r): r for r in rows}
    vm.rules = {u16(r, 24): r for r in vm.ar.rows(351, 196, 1191)}
    check(
        len(rows) == len(vm.levels) == len(vm.rules) and vm.levels.keys() == vm.rules.keys(),
        "unique skill IDs",
    )
    vm.put(LEVELS + 0x1000, vm.ar[1094])
    seq = sorted((u16(r), u32(r, 4), LEVELS + 0x1008 + 148 * i) for i, r in enumerate(rows))
    vm.put(LEVELS + 0x28, q(LEVELS + 0x30000) + q(LEVELS + 0x30000 + 8 * len(seq)))
    vm.put(LEVELS + 0x30000, b"".join(q(addr) for _, _, addr in seq))
    check(
        pointer(vm, MANAGER + 0x130) == RULE and pointer(vm, HANDLE) == PLAYER, "resource bindings"
    )
    for node, base, offset in ((LOCAL, LOCAL, 0x50), (GLOBAL, PLAYER, 0x6098)):
        vm.put(base + offset, q(node + 0x100))
        vm.put(base + offset + 16, q(node + 0x1000))
        vm.put(base + offset + 40, q(0))
        vm.put(node + 0x1000, q(node + 0x100) * 2)


def setskill(vm, key, level=1, enabled=1, local=False):
    block = LOCAL if local else GLOBAL
    node = block + 0x200
    vm.put(node, q(block + 0x100) * 2 + p16(key or 0) + bytes(8) + p16(level) + p16(enabled))
    vm.put(block + 0x1000, q(node if key else block + 0x100) * 2)


def collect(vm, style):
    vm.run(
        0x319784,
        0x3199AC,
        rsi=STORE,
        rdi=0,
        rbp=STACK + 0x100,
        frame={0x30: p32(style), 0x38: q(LOCAL), 0x48: q(ACTOR)},
        limit=950000,
    )
    check(
        vm.history.count(0x3197D0) == 1 and vm.history.count(0x3197D4) == 1190,
        ("iterations", vm.history.count(0x3197D4)),
    )
    return entries(vm, style)


def presented(vm, style, weapon):
    from equipment import INVENTORY
    from lab import u32

    item = fixture(weapon)
    initialize(vm, {(style, 0): item}, style, BASE, held=1)
    vm.put(ACTOR + 0x590, vm.peek(INVENTORY, 0x1EE8))
    vm.run(0x301894, rcx=ACTOR + 0x590)
    key = vm.reg_get("eax")
    family = vm.run(0x31AD98, rcx=key)
    check(
        key == u32(vm.items[weapon], 0x58) and family < 16,
        ("weapon", style, hex(weapon), hex(key), family),
    )
    return family


def pairs(r, mode):
    if mode == 1:
        group_fields = (0x40, 0x4C, 0x58)
    elif mode == 0 and u16(r, 0x64):
        group_fields = (0x64, 0x70)
    else:
        group_fields = ()
    return [(u16(r, x), u32(r, x + 8)) for x in group_fields if u16(r, x)]


def census(vm):
    from groups import group_rows, model

    names = skills(vm.ar, vm.rules)
    lookup = group_rows(vm.ar)
    out = []
    total = 0
    for style in range(2):
        presented(vm, style, 0x39D9 if style else 0x4BF7)
        for i, (k, r) in enumerate(vm.rules.items()):
            level = vm.levels[k]
            mode = r[0xB9]
            tag = r[0xAC]
            flag = u32(r, 28)
            options = pairs(level, mode)
            setskill(vm, k)
            runs = []
            for idx in (*range(16), -1):
                clear(vm)
                vm.run(
                    0x3197D4,
                    0x319998,
                    rdi=0,
                    rsi=STORE,
                    rbx=ACTOR,
                    rbp=STACK + 0x100,
                    r13=idx & 0xFFFFFFFF,
                    r14=RULE + 0x1008 + i * 196 + 0x1C,
                    frame={0x30: p32(style), 0x38: q(LOCAL), 0x48: q(ACTOR)},
                )
                seen = entries(vm, style)
                allowed = mode == 0 or (
                    mode == 1
                    and not flag & 1
                    and (
                        tag == 23
                        or (tag == 21 and not style)
                        or (tag == 22 and style)
                        or tag < 21
                        and (idx == tag or flag & 0x40)
                    )
                )
                expected = model(lookup, options) if allowed and u32(level, 4) == 1 else []
                check(
                    expected == seen,
                    (
                        "passive",
                        style,
                        hex(k),
                        hex(flag),
                        mode,
                        tag,
                        idx,
                        allowed,
                        options,
                        expected,
                        seen,
                        u32(level, 4),
                    ),
                )
                runs.append([idx, seen])
                total += 1
            if not style:
                out.append(
                    [
                        hex(k),
                        names["zh"].get(k),
                        names["en"].get(k),
                        mode,
                        tag,
                        hex(flag),
                        hex(u16(r, 4)),
                        hex(u16(r, 0x20)),
                        u32(level, 4),
                        options,
                        runs,
                    ]
                )
            else:
                out[i].append(runs)
    return out, total


def history(vm):
    sample_keys = (VERS, 0xEE7F)
    out = []
    for style, key, rank, on in product((0, 1), sample_keys, (0, 1, 2), (0, 1, 2)):
        family = presented(vm, style, 0x39D9 if style else 0x4BF7)
        setskill(vm, key, rank, on)
        submitted = collect(vm, style)
        bound = key == VERS
        active = bool(on) and rank == 1
        check(
            submitted == ([(HISTORY_SET if bound else 0x4259, 0, 0)] if active else []),
            ("eligibility", style, key, rank, on, submitted),
        )
        info = build(vm)
        check(info[-1] == submitted and not entries(vm, 1 - style), "mismatched target")
        block = [vm.peek(BANK + off, 1)[0] for off in (0x6E3, 0x782)]
        check(block == [int(active and bound), int(active and not bound)], "distinct groups")
        prime(vm, rebuilt=True)
        base = after(vm)
        _, n, _, _ = packet_event(vm, KEYS[0], KEYS[0], dispatch=bool(block[0]))
        changed = after(vm)
        check(
            n == block[0] and (changed[5] > base[5] if n else changed == base), "passive stack hit"
        )
        out.append([style, family, hex(key), rank, on, submitted, *block, n, base[5], changed[5]])
    return out


def main():
    vm = Lab()
    configure(vm)
    rows, total = census(vm)
    print(
        total,
        len(rows),
        Counter(r[3] for r in rows),
        Counter(r[3] for r in rows if r[9]),
        flush=True,
    )
    result = history(vm)
    check(len(result) == 36, "history")
    print("on", result[4], result[22], flush=True)
    numbers = {}
    for style in range(2):
        numbers[style] = [sum(bool(r[10 + style][i][1]) for r in rows) for i in range(17)]
    print("by weapon", numbers, flush=True)
    print("links", Counter(k[0] for r in rows if r[3] == 0 for k in r[9]), flush=True)
    cover = vm.items[VOLUME]
    skill = vm.rules[VERS]
    check(
        u16(skill, 0x20) == VOLUME
        and u16(skill, 4) == 0x9E78
        and u32(cover, 0x68) == u32(vm.levels[VERS], 0xC),
        "book identity",
    )
    eligibility = Counter(r[3] for r in rows if r[9])
    write(
        "passive-skills.json",
        dict(
            scope="Global learned-node fixture. Level and enabled fields are controlled independently. One skill entry per direct run. Separate entire-table loops consume synthetic singleton enabled maps at the designated section of the original collector. No skill learning, acquisition, loadout capacity or equipped skill proof.",
            level_count=len(vm.levels),
            direct=total,
            kinds=Counter(r[3] for r in rows),
            with_groups=eligibility,
            branch_counts=numbers,
            source_columns="skill zh en branch family flags secondary_key book rank pairs side_0 side_1".split(),
            rows=rows,
            link=dict(skill=hex(VERS), book=hex(VOLUME), message=hex(u32(cover, 0x68))),
            history_columns="style family skill rank enabled submitted damage_enabled summoning_enabled stack prior hit".split(),
            controls=result,
        ),
    )
    write("passive-skills-native.json", vm.receipt())


if __name__ == "__main__":
    main()
