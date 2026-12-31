"""Drive the local action projectile selector, owner link and attack writer together."""

import unicorn as u
from attack_packet import ACQUIRE, WRITER
from contact_chain import MAIN, OFFSETS
from ki_cast import ARENA
from lab import check, digest, i32, p16, p32, u32, write
from machine import ACTOR, MANAGER, PACKET, STATE, f, q
from motion_index import event_slots, resolve_spawn
from packet_filters import DESC, TARGET
from polish import CTRL, natural
from scene_contact import VITAL, arm, init, lookup
from spell_packet import SHOT
from status_factory import permit, pointer
from unified import CHAIN

TBL = 0x4E000000
BLOCK = SHOT + 0x10000
SPAWN = BLOCK + 0x1000
OUT = BLOCK + 0x2000
POINTERS = BLOCK + 0x3000
LOCAL = BLOCK + 0x4000
FAMILIES = (
    (0xFD, 25203, 8, 25244, 0, 207),
    (0xFD, 25204, 9, 25244, 1, 208),
    (0xFD, 25166, 15, 25244, 0, 207),
    (0x184, 25358, 3, 25517, 2, 512),
    (0x184, 25358, 4, 25517, 1, 511),
)


def enable(vm):
    for k in (
        0x3C7D74,
        0x5A3610,
        0x1B647FC,
        0x92CE64,
        0x4AC6A8,
        0x4AC830,
        0x167588,
        0x6B8F4,
        0x4E184,
        0x5A3378,
        0x5A35F0,
        0x3929CC,
        0x5A1E5C,
        0x3581F0,
        0x3C6900,
        0x1C55FA0,
        0x909D58,
        0x121BE70,
        0x909DCC,
        0x3C7E00,
        0x3C7D54,
        0x3C7AAC,
        0x70D378,
        0x70BC28,
        0x70BC3C,
        0x92B924,
        0x92B998,
        0x92C3C8,
        0x92B81C,
        0x4CE1C0,
        0xD0DEC0,
        0x3F3A70,
        0x3F4C94,
        0x3F4CE0,
        0x1B7B0CA,
    ):
        permit(vm, k)
    for a, b in (
        (0x3F4CD0, 0x3F4CE0),
        (0x3F3A54, 0x3F3A6E),
        (0x4CF3F4, 0x4CF408),
        (0x92C3C8, 0x92C3DD),
        (0x13B4979, 0x13B4AF9),
    ):
        vm.allow(a, b, "local shot")
    vm.allow(0xC0EAB8, 0xC0EABF, label="isolated acquire")
    vm.uc.hook_add(
        u.UC_HOOK_CODE,
        lambda uc, addr, size, x: vm.link_service(uc, ACQUIRE, size, x),
        begin=0xC0EAB8,
        end=0xC0EAB8,
    )
    check(not pointer(vm, MANAGER + 0xD8), "no prototype table")
    vm.resource(TBL, 0xD8, vm.ar[758], 272, 20, 4, 8191)
    vm.buffer(SHOT, 0x40000)
    for a in (0x4A0F8F0, 0x4A0F940, 0x4A0F970):
        vm.constant(a, p32(0), "transform defaults bound")
    for a in (0x4A0F900, 0x4A0F910, 0x4A0F920, 0x4A0F930, 0x4A0F950, 0x4A0F960):
        data = b"".join(f(a < 0x4A0F940 and i == (a - 0x4A0F900) // 16) for i in range(4))
        for n in (0, 8):
            vm.constant(a + n, data[n : n + 8], "identity transform and empty vectors")
    return vm


def locate(vm, case, *, setup=None):
    suf, action, idx, aid, which, ref = case
    code = hex(6 << 32 | suf)
    if setup is None:
        arm(vm, code)
    else:
        setup(vm, code)
    root = vm.cast_rows[vm.cast_ids[action][0]]
    triggers = [e for e in event_slots(root[0], root[2]) if e[1] == 20000 + idx]
    check(len(triggers) == 1, ("spawn trigger", case, triggers))
    slot, cmd, tick, arg = triggers[0]
    entry = vm.resources[code][2]
    row = entry.records(7)[idx]
    key = resolve_spawn(row, vm.cast_ids, vm.cast_rows, [])
    check(key[:2] == [aid, which] and key[3:5] == ["explicit_in_file", ref], "current projection")
    hit_id = f"{code}/{aid}/{which}"
    dest, h = lookup(vm, hit_id)
    vm.put(ACTOR + 0x3B0, q(CTRL))
    cell = ARENA + 0x8000 + 256 * vm.cast_ids[aid][0]
    vm.put(cell + 0x40, q(POINTERS) + p16(0) + p16(len(dest[1])))
    vm.put(POINTERS, b"".join(q(LOCAL + 192 * j) for j in range(len(dest[1]))))
    vm.put(LOCAL, b"".join(dest[1]))
    check(entry.records(2)[ref] == h, "local hit")
    proto = TBL + 0x1008 + 1456 * 272
    token = vm.val(proto + 20)
    check(token == u32(row) == 0xBF2B1 and vm.slot_rows[token] == 1456, "prototype selector")
    vm.put(SHOT, bytes(0x2000))
    vm.run(0x3C6956, 0x3C695B)
    vm.run(0x3C6C05, 0x3C6C58, rdi=SHOT, rbx=vm.reg_get("rbx"), rsi=0)
    check(vm.fp(SHOT + 0x5A0) == vm.fp(SHOT + 0x5A4) == 1.0, "constructor scales")
    vm.put(SHOT + 8, vm.peek(ACTOR + 8, 8))
    vm.put(SHOT, p32(token << 4 | 4))
    vm.put(SHOT + 0x5D8, q(proto))
    vm.run(0x3C7AAC, rcx=SHOT + 0x5E0, rdx=proto)
    vm.run(0x13B4979, 0x13B4AF9, r12=SHOT, r14=ACTOR)
    check(
        pointer(vm, SHOT + 0x260) == ACTOR and pointer(vm, ACTOR + 0x10) == SHOT + 0x260,
        "nested owner link",
    )
    vm.put(BLOCK + 0x70, q(SPAWN))
    vm.put(SPAWN, row)
    vm.run(0x70D688, 0x92B950, rsi=SHOT, r15=BLOCK, stop_sp_delta=-0x30)
    check(
        vm.val(SHOT + 0x768) == aid and vm.peek(SHOT + 0x76C, 1) == bytes([which]),
        "selector copied",
    )
    check(
        vm.peek(SHOT + 0x608, 8) == row[0xC0:0xC8] and vm.val(SHOT + 0x5E4) == 0,
        "spawn element routing",
    )
    vm.put(SHOT + 0x7E8, q(ARENA))
    vm.put(SHOT + 0xC0, q(OUT))
    vm.run(0x3F3A54, 0x3F3B1C, rcx=SHOT, stop_sp_delta=-0x48)
    selected = vm.reg_get("rdx")
    check(selected == LOCAL + 192 * which and vm.peek(selected, 192) == h, "original selection")
    return root, h, row, hit_id, triggers[0]


def fire(vm, h):
    raw = BLOCK + 0x7000
    vm.run(0x4AC6A8, rcx=raw)
    vm.put(CHAIN, h)
    vm.run(WRITER, rcx=raw, rdx=SHOT, r8=0, r9=CHAIN, limit=250000)
    check(pointer(vm, raw + 0x28) == SHOT and not pointer(vm, raw + 0x40), "projectile link")
    vm.put(PACKET, bytes(0x400))
    vm.run(0x92CE64, rcx=PACKET, rdx=raw, r8=TARGET, r9=0)
    check(
        [pointer(vm, PACKET + k) for k in (0, 0x28, 0x190, 0x198, 0x1C8)]
        == [CHAIN, SHOT, CHAIN, SHOT, TARGET],
        "native references",
    )
    info = [
        vm.val(PACKET + 8),
        i32(vm.peek(PACKET + 0x14, 4)),
        vm.val(PACKET + 0x18),
        hex(vm.val(PACKET + 0x13C)),
        hex(vm.val(PACKET + 0x148)),
    ]
    vm.put(VITAL + 0x37A8, p32(0))
    vm.put(VITAL + 0x2DF4, f(0.0))
    for p in (ACTOR, SHOT):
        vm.put(p + 0x110, f(0.0) + f(0.0) + f(10.0) + f(0.0))
    vm.put(pointer(vm, TARGET + 0x3B0), q(TARGET))
    vm.put(TARGET + 0x110, bytes(16))
    vm.put(TARGET + 0x120, b"".join(f(i % 5 == 0) for i in range(16)))
    vm.put(DESC + 0x324, p16(90) + p16(0))
    vm.graph = {}
    vm.raw_physical = vm.raw_elemental = None
    vm.run(0x9312A8, rcx=PACKET, limit=500000)
    check(MAIN in vm.history and 0x931E6A in vm.history, "shot contact")
    output = [
        info,
        list(vm.peek(PACKET + 0x296, 7)),
        [vm.fp(PACKET + k) for k in OFFSETS],
        [vm.raw_physical, vm.raw_elemental],
    ]
    for p in (PACKET + 0x1C8, PACKET + 0x198, PACKET + 0x28, raw + 0x28, SHOT + 0x260):
        vm.run(0x58E78, rcx=p)
    check(
        not vm.locked
        and not any(
            pointer(vm, p)
            for p in (
                SHOT + 0x10,
                ACTOR + 0x10,
                TARGET + 0x10,
                SHOT + 0x260,
                PACKET + 0x28,
                PACKET + 0x198,
                PACKET + 0x1C8,
            )
        ),
        "release",
    )
    return output


def main():
    from coating_contact import imbue, start
    from polish import PARAM

    vm = enable(start(init()))
    rows = []
    for j, case in enumerate(FAMILIES):
        for mode in range(14):
            root, h, row, key, trigger = locate(vm, case)
            natural(vm, root[0], None, vm.kind, VITAL)
            if mode in (1, 2, 3, 4, 5, 10, 11):
                vm.put(STATE + 0x3C, p32(2) + p32(61))
            if mode in (2, 3, 9, 10, 11):
                vm.put(PARAM + 24, p32(u32(root[0], 24) ^ (1 << 30)))
            if mode in (3, 4, 5, 9):
                imbue(vm, 1, 1.0)
            if mode in (5, 10):
                vm.put(SHOT + 0x60C, p32(vm.val(SHOT + 0x60C) | 0x40000))
            if mode == 6:
                vm.put(SHOT + 0x5A0, f(0.0))
            if mode == 7:
                vm.put(SHOT + 0x5A0, f(1.5))
            if mode == 8:
                vm.put(SHOT + 0x5A4, f(1.5))
            if mode == 12:
                imbue(vm, 1, 1.0)
            if mode == 13:
                imbue(vm, 0, 1.0)
            gate = vm.run(0x25FBB4, rcx=CTRL, rdx=0x1F) & 255
            a = fire(vm, h)
            check(
                gate == bool((u32(root[0], 24) >> 30 & 1) ^ (mode in (2, 3, 9, 10, 11))),
                "element gate",
            )
            check(
                a[1][:3] == [0, 0, 0] and a[0][0] == vm.val(STATE + 0x24),
                "projectile attack source",
            )
            if mode in (0, 8):
                check(a[2][2] == [953, 1826, 953, 0, 638][j], "neutral controls")
            if mode == 0:
                check(a[0][1:3] == [-1, 100] and a[2][3] > 0, "neutral channels")
            if j < 3:
                expected = (
                    [1, 30]
                    if mode in (3, 4, 5, 9, 12)
                    else [0, 30]
                    if mode == 13
                    else [2, 61]
                    if mode == 1
                    else [-1, 100]
                )
                check(a[0][1:3] == expected, ("owner element", mode, a))
            elif mode not in (5, 10):
                check(a[0][1:3] == [-1, 100], ("fixed mode", mode, a))
            rows.append([j, mode, key, trigger, digest(row), gate, *a])
            if mode in (0, 5, 10, 12, 13):
                print("shot", j, mode, gate, a[0], a[2][:3], flush=True)
    bound = []
    for name, e in vm.scenes["entries"].items():
        for t in e["templates"]:
            kind = t["packet"]["kind"]
            if kind == "prepared_actor":
                continue
            which = (
                2
                if "flying-kick" in name
                else 1
                if "circle-full" in name
                else 0
                if "circle-early" in name
                else 3
                if t["hit"].endswith("/2")
                else 4
            )
            ref = rows[14 * which]
            check(
                t["hit"] == ref[2] and t["packet"]["descriptor_kind"] == 0,
                "template to current hit",
            )
            check(
                kind == ("owner_weapon_projectile" if which < 3 else "unimbued_owner_projectile"),
                "packet type",
            )
            bound.append([name, t["id"], kind, which])
    check(
        len(rows) == 70 and [sum(t[-1] == i for t in bound) for i in range(5)] == [5, 5, 2, 2, 2],
        "historical templates",
    )
    write(
        "scene-shots.json",
        dict(
            scope="Materialized weapon. One local candidate launch and one neutral receiver at a time, owner linked, no trajectory, spawn order or touch-count guarantee. Row lookup and packet writer are separately entered. Shape defaults, collision acceptance and scene tags are controlled inputs. Mode 0 uses rebuilt hand, 12/13 add a temporary water/fire item. Remaining modes isolate gates.",
            families=FAMILIES,
            family_columns="resource_suffix origin_action spawn_index attack_action selector local_row".split(),
            links=bound,
            modes=[
                "raw",
                "hand",
                "hand_invert_event",
                "water_over_hand_invert_event",
                "water_over_hand",
                "water_over_hand_force_flag",
                "zero_scale",
                "boost_scale",
                "other_scale",
                "water_invert_event",
                "hand_invert_event_force_flag",
                "hand_invert_event_repeat",
                "water",
                "fire",
            ],
            columns="family mode hit trigger spawn_sha256 event_1f input flags_296_to_29c channels raw".split(),
            input_columns="attack element power packet_13c weapon_kind".split(),
            rows=rows,
        ),
    )
    write("scene-shots-native.json", vm.receipt())
    print("PASS", len(bound), len(rows))


if __name__ == "__main__":
    main()
