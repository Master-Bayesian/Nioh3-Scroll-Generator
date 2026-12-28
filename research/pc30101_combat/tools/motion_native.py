"""Run resource precedence, timed references, projectile selection and MAIN input readers."""

import struct
import sys
from collections import Counter

from arts import FRAME
from lab import check, p16, p32, u16, write
from machine import (
    ACTOR,
    BANK,
    END,
    NODE,
    PACKET,
    PLAYER,
    SCRATCH,
    STATE,
    STORE,
    Lab,
    fl,
    q,
    same,
)
from motion_index import (
    event_slots,
    motion,
    resolve_spawn,
    split_action,
    split_binding,
    trigger_slots,
)
from motion_source import i16

LOADER = 0x3F4CE0
SLOTS = STORE + 0x178
ROOT = 0x35000000
AUTHOR = 0x35200000
EVENTS = 0x35400000
DAMAGE = 0x35600000
LIVE = 0x35800000
POINTERS = 0x35A00000
LOCAL = 0x35C00000
XTRAS = 0x35E00000
ACTIONS = 0x36000000
SPAWN = 0x36200000
SCHEDULE = 0x36400000
OUT = 0x36600000
ALT = 0x36800000
PREF = (13, 14, 12, 20, 21, 26, *range(12), 19, 23, 24, 25)


def init(vm, bank, tab):
    for a in (
        0x3DC598,
        0x3DD980,
        0x3F3A70,
        0x3F4C94,
        LOADER,
        0x70E6D4,
        0x70E5F0,
        0x1099880,
        0x1B7B0CA,
        0x3F490C,
    ):
        vm.allow(a)
    for a, b in (
        (0x3DC5D4, 0x3DC5F4),
        (0x3DD9B8, 0x3DD9D8),
        (0x9D2438, 0x9D2451),
        (0x92C3C8, 0x92C3DD),
        (0x3DBDE4, 0x3DBE41),
        (0x3F4940, 0x3F49AF),
        (0x3F3A54, 0x3F3A6E),
        (0x3F4CD0, 0x3F4CE0),
        (0x32DF78, 0x32DF91),
        (0x4CF3F4, 0x4CF408),
        (0x32B4E0, 0x32B4F1),
        (0x260DA8, 0x260DD4),
        (0x69AECC, 0x69AF1F),
        (0x69B6B2, 0x69B6E8),
    ):
        vm.allow(a, b)
    for a, b in (
        (ROOT, 0x10000),
        (AUTHOR, 0x5000),
        (EVENTS, 0x40000),
        (DAMAGE, 0x40000),
        (LIVE, 0x100000),
        (POINTERS, 0x80000),
        (LOCAL, 0x140000),
        (XTRAS, 0x90000),
        (ACTIONS, 0x100000),
        (SPAWN, 0x4000),
        (SCHEDULE, 0x150000),
        (OUT, 0x10000),
        (ALT, 0x10000),
    ):
        vm.buffer(a, b)
    vm.constant(0x4EADB60, q(ROOT), "bounded resource roots for action events and global hits")
    vm.put(ROOT + 0x5BD0, q(AUTHOR) + q(AUTHOR + 0x1000))
    for k, base, target in (("0x5525", AUTHOR, DAMAGE), ("0x6832", AUTHOR + 0x1000, EVENTS)):
        b = bank[tab[k]["index"]]
        vm.put(target, b)
        vm.put(base + 0x468, q(target) + q(target + len(b)))
    vm.put(ACTOR + 0x3B0, q(PLAYER))
    vm.put(PLAYER + 8, q(STORE))
    vm.put(SLOTS + 0xD8, q(ACTOR))
    vm.put(ACTOR + 0xE8, q(BANK))
    vm.put(ACTOR + 0x3A0, q(STATE))
    vm.put(SPAWN + 0xC0, q(OUT))
    vm.put(SPAWN + 0x260, q(ACTOR))
    vm.put(PACKET + 0x190, q(NODE))
    check(vm.fp(0x3EFB6E0) == fl(0.01), "rate conversion")
    gd = bank[tab["0x5525"]["index"]]
    vm.damage_rows = [gd[i : i + 192] for i in range(0, len(gd), 192)]


def priority(vm, flag, style, secondary):
    vm.put(BANK + 0x74, p32(flag << 22))
    vm.put(STATE + 0x2C, p32(style))
    vm.put(STATE + 0x2470, p32(style))
    vm.put(STATE + 0x14F8 + 0xF70 * style, bytes([1 - secondary]))
    m = vm.run(0x70E6D4, rcx=SLOTS)
    check(m == (23 if flag else 26), "rank length")
    result = [vm.run(0x70E5F0, rcx=SLOTS, rdx=i) for i in range(m)]
    expected = (
        [15 + style + 2 * secondary, *[9 - x if x in (4, 5) and style else x for x in PREF]]
        if flag
        else [*PREF, 18, 17, 16, 15]
    )
    check(result == expected, (flag, style, secondary, result, expected))
    return result


def schedule(vm):
    orders = []
    for flag in range(2):
        for style in range(2):
            for secondary in range(2):
                slots = priority(vm, flag, style, secondary)
                vm.put(SLOTS, bytes(27 * 8))
                for n in range(27):
                    holder = LIVE + n * 0x1000
                    cell = holder + 0x900
                    vm.put(SLOTS + 8 * n, q(holder))
                    vm.put(holder + 0x1E8, q(holder + 0x800) + p32(1))
                    vm.put(holder + 0x800, q(cell))
                    vm.put(cell, p32(25358))
                    vm.put(cell + 0x38, b"\1")
                before = vm.run(LOADER, rcx=STORE, rdx=25358)
                check(before == LIVE + slots[0] * 0x1000 + 0x900, ("precedence", before, slots))
                vm.put(before + 0x38, b"\0")
                after = vm.run(LOADER, rcx=STORE, rdx=25358)
                check(after == LIVE + slots[1] * 0x1000 + 0x900, "inactive skip")
                check(vm.run(LOADER, rcx=STORE, rdx=25359) == 0, "absent action")
                orders.append([flag, style, secondary, slots])
    vm.put(SLOTS, bytes(27 * 8))
    priority(vm, 1, 0, 0)
    return orders


def globals_check(vm):
    edge = []
    n = len(vm.damage_rows)
    for k in [*range(n + 2), 0xFFFE, 0xFFFF]:
        vm.put(SCRATCH + 0x128, p16(k))
        val = vm.run(0x92C3C8, rcx=SCRATCH)
        check(val == (k if k < n else 0xFFFFFFFF), ("key ceiling", k))
        got = vm.run(0x3F4940, rcx=k)
        check(got == (DAMAGE + k * 192 if k < n else 0), ("global key", k, got))
        if k in (0, 820, 821, 876, 877, 65535):
            edge.append([k, val if val != 0xFFFFFFFF else None, bool(got)])
    check(vm.run(0x3F4940, rcx=0xFFFFFFFF) == 0, "negative key")
    return edge


def stage(vm, entry, rows):
    n = len(rows)
    check(n < 1600, "action count")
    vm.put(SLOTS, bytes(27 * 8))
    vm.put(SLOTS + 8 * 15, q(LIVE))
    vm.put(LIVE + 0x1E8, q(POINTERS) + p32(n))
    vm.put(POINTERS, b"".join(q(ACTIONS + 256 * j) for j in range(n)))
    vm.put(SPAWN + 0x7E8, q(LIVE))
    payload = entry.records(2)
    ext = entry.records(15)
    evs = entry.records(5)
    for base, data, width, limit in (
        (LOCAL, payload, 192, 0x140000),
        (XTRAS, ext, 16, 0x90000),
        (SCHEDULE, evs, 208, 0x150000),
    ):
        check(len(data) * width <= limit, "bank width")
        if data:
            vm.put(base, b"".join(data))
    vm.put(LIVE + 0x180, q(POINTERS + 0x50000) + p16(len(evs)))
    if evs:
        vm.put(POINTERS + 0x50000, b"".join(q(SCHEDULE + j * 208) for j in range(len(evs))))
    data_ptr = POINTERS + 0x8000
    row_ptr = POINTERS + 0x30000
    ix = 0
    ex = 0
    for j, (p, h, extensions, trans, g, pad, k) in enumerate(rows):
        cell = ACTIONS + j * 256
        vm.put(cell, p32(k))
        vm.put(cell + 0x20, q(NODE + 0x1000))
        vm.put(cell + 0x30, q(LIVE))
        vm.put(cell + 0x38, b"\1")
        vm.put(cell + 0x40, q(data_ptr) + p16(ix) + p16(len(h)))
        vm.put(cell + 0xB0, q(row_ptr) + p16(ex) + p16(len(extensions)))
        if h:
            vm.put(data_ptr + ix * 8, b"".join(q(LOCAL + r * 192) for r in g[0]))
        if extensions:
            vm.put(row_ptr + ex * 8, b"".join(q(XTRAS + r * 16) for r in g[7]))
        ix += len(h)
        ex += len(extensions)
    check(data_ptr + 8 * ix < row_ptr and row_ptr + 8 * ex < POINTERS + 0x50000, "pointer ranges")
    return payload


def probe_spawn(vm, record, ids, rows, force_foreign=False):
    key = resolve_spawn(record, ids, rows, vm.damage_rows)
    action = u16(record, 18)
    selector = record[21]
    default = vm.run(0x92C3C8, rcx=write_spawn(vm, record))
    vm.put(SPAWN + 0x768, p32(action) + bytes([selector]))
    vm.put(SPAWN + 0x610, p32(default))
    vm.put(SPAWN + 0x7E8, q(ALT if force_foreign else LIVE))
    mode = key[3]
    if mode == "explicit_in_file" and not force_foreign:
        stop, delta, want = 0x3F3B1C, -0x48, LOCAL + key[4] * 192
    elif mode == "default":
        stop, delta, want = 0x3F4933, -0x88, DAMAGE + key[4] * 192
    else:
        stop, delta, want = END, 0, None
    result = vm.run(0x3F3A54, stop, rcx=SPAWN, stop_sp_delta=delta, limit=100000)
    if want is None:
        check(result == 0xFFFFFFFF, ("unexpected fallback", key, force_foreign))
    else:
        actual = vm.reg_get("rdx")
        check(
            actual == want and motion(vm.peek(actual, 192)) == key[5:], ("spawn", key, actual, want)
        )
    vm.put(SPAWN + 0x7E8, q(LIVE))
    return key


def write_spawn(vm, record):
    vm.put(SCRATCH, record)
    return SCRATCH


def scene(vm, payload, control=False):
    vm.put(NODE, payload)
    vm.run(0x69AECC, 0x69AF1F, rbp=FRAME, r14=PACKET, xmm6=fl(0.01))
    for off, dst in ((16, -16), (18, 0x538)):
        same(vm.fp(FRAME + dst), fl(i16(payload, off) * fl(0.01)), "motion rate")
    same(vm.fp(FRAME + 0x15C), float(i16(payload, 0x7A)), "third input")
    for flag in (0, 1):
        vm.put(PACKET + 0x287, bytes([flag]))
        vm.run(0x69B6B2, 0x69B6E8, r14=PACKET, rbx=0)
        o = i16(payload, 90)
        same(vm.xmm(13), float(o if flag and o >= 0 else u16(payload, 30)), "Ki raw")
    return i16(payload, 90) >= 0


def run(full):
    bank, tab, binding, _ = split_binding()
    vm = Lab()
    init(vm, bank, tab)
    orders = schedule(vm)
    edge = globals_check(vm)
    print("ready", orders[-1], edge, flush=True)
    probes = Counter()

    samples = []
    failures = []
    controls = []
    for k, (meta, old, entry) in binding.items():
        if not full and k != "0x600000184":
            continue
        rows, ids = split_action(entry)
        stage(vm, entry, rows)
        spawns = entry.records(7)
        if k == "0x600000184":
            example = bytearray(spawns[3])
            struct.pack_into("<H", example, 0x128, 821)
            for target, selector, other in (
                (25517, 2, True),
                (25517, 2, False),
                (25517, 75, False),
                (65534, 2, False),
                (65535, 2, False),
                (25517, 255, False),
            ):
                struct.pack_into("<H", example, 18, target)
                example[21] = selector
                qrow = probe_spawn(vm, example, ids, rows, other)
                controls.append(
                    [
                        target,
                        selector,
                        other,
                        qrow[3],
                        "rejected"
                        if other or qrow[3] not in ("explicit_in_file", "default")
                        else "passed",
                    ]
                )
            print("controls", controls, flush=True)
        for j, (p, hs, exts, tx, g, pad, a) in enumerate(rows):
            if not full and a not in (25358, 25517, 25243, 25247, 25283, 25248, 25336):
                continue
            action = ACTIONS + 256 * j
            vm.put(NODE + 0x1000, p)
            probes["parameters"] += 1
            for slot, cmd, tick, arg in event_slots(p, exts):
                check(vm.run(0x3DC598, rcx=action, rdx=slot) == cmd, ("command", a, slot))
                vm.run(0x3DD980, rcx=action, rdx=slot)
                same(vm.xmm(), float(tick), ("tick", a, slot))
                probes["timed"] += 1
                probes["extensions"] += int(slot >= 16)
                want = (
                    SCHEDULE + cmd * 208
                    if cmd < 10000
                    else EVENTS + max(0, cmd - 10000 if cmd < 20000 else 0) * 208
                )
                got = vm.run(0x3DBDE4, rcx=LIVE, rdx=cmd)
                check(got == want, ("event", k, a, cmd, got, want))
                if cmd >= 20000:
                    info = probe_spawn(vm, spawns[cmd - 20000], ids, rows)
                    probes["spawn_" + info[3]] += 1
                    if info[3] not in ("explicit_in_file", "default", "no_default"):
                        failures.append([k, a, slot, cmd, info])
                    if a in (25358, 25203, 25204) and k in ("0x600000184", "0x6000000fd"):
                        samples.append([k, a, slot, tick, cmd, info])
            for idx, b in zip(g[0], hs):
                check(vm.peek(LOCAL + 192 * idx, 192) == b, "physical binding")
                probes["direct"] += 1
                probes["override"] += int(scene(vm, b))
                for n, cmd, _ in trigger_slots(b):
                    ptr = vm.run(0x3DBDE4, rcx=LIVE, rdx=cmd)
                    check(
                        ptr
                        == (
                            SCHEDULE + 208 * cmd
                            if cmd < 10000
                            else EVENTS + (cmd - 10000 if cmd < 20000 else 0) * 208
                        ),
                        "trigger lookup",
                    )
                    probes["activation_definitions"] += 1
            if j < 2:
                vm.put(NODE + 0x1000, b"\xff" * 336)
                check(vm.run(0x3DC598, rcx=action, rdx=15) == 0xFFFFFFFF, "inactive command")
                probes["negative_events"] += 1
        print(k, probes["timed"], probes["direct"], flush=True)
    for b in vm.damage_rows:
        probes["global"] += 1
        scene(vm, b)
    print("done", probes, failures[:1], flush=True)
    if full:
        check(
            (
                probes["direct"],
                probes["timed"],
                probes["extensions"],
                probes["activation_definitions"],
            )
            == (12505, 44811, 2062, 83),
            "motion probes",
        )
        check(len(failures) == 5 and probes["spawn_explicit_in_file"] == 1001, "explicit routes")
        write(
            "motion-probes.json",
            dict(
                scope="Original lookups over reconstructed index objects. Active single-file candidate. Static acceptance, timings and conditional rows are not confirmed landed hits.",
                precedence_columns=["actor_flag_0x76", "style", "alternate", "slot_order"],
                precedence=orders,
                global_key_edges=edge,
                probes=dict(probes),
                samples=samples,
                unresolved_single_file=failures,
                explicit_controls_with_default_821=controls,
            ),
        )
        write("motion-native.json", vm.receipt())


if __name__ == "__main__":
    run("full" in sys.argv)
