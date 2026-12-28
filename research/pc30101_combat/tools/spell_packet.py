"""Resolve the projectile prototype and owner through the original hit input writer."""

import json

from attack_packet import WRITER, prepare
from contact_chain import sample
from core_keys import assign, attach, cases, query
from curves import by_key, interp
from familiar_program import FAMILIAR
from familiar_status import ITEMS
from lab import RECORDS, Archive, check, digest, p16, p32, u16, u32, write
from machine import ACTOR, PACKET, STATE, Lab, fl, q, same
from motion_index import motion
from motion_source import source
from packet_filters import TARGET
from player_packet import bind as setup
from status_factory import permit, pointer
from unified import CHAIN

SHOT = 0x42800000
DESC = SHOT + 0x10000
ST = SHOT + 0x20000
KIND = SHOT + 0x22000
KIND2 = KIND + 0x200
SPELLS = (
    (224, 1951, 519),
    (225, 1952, 520),
    (226, 1954, 522),
    (228, 1953, 521),
    (54, 1842, 17),
    (206, 1843, 53),
    (207, 1844, 54),
)


def bind(vm):
    setup(vm)
    for a in (0x3C7AAC, 0x4CE1C0, 0xD0DEC0):
        permit(vm, a)
    vm.buffer(SHOT, 0x40000)
    ar = Archive(1)
    _, _, tab = source(ar)
    vm.global_table = ar[tab["0x5525"]["index"]]
    vm.shots = vm.ar.rows(758, 272)
    vm.shot_items = vm.ar.rows(282, 416)
    vm.motion68 = ar[68]
    vm.held = prepare(vm)
    attach(vm)
    vm.power = by_key(vm.ar, False)
    vm.put(ACTOR + 0xAB94, p32(0))
    vm.put(ACTOR + 0xB0, q(KIND))
    vm.put(TARGET + 0xB0, q(KIND2))
    vm.put(KIND + 0x10, p32(0))
    vm.put(KIND2 + 0x10, p32(1))
    check(vm.weights == {0x6F83: 0.5, 0x690D: 0.5}, "weights")
    vm.hand = vm.run(0xABB50C, rcx=STATE) & 0xFFFF
    check(vm.hand == 2542, ("hand", vm.hand))


def attack_row(vm, k):
    return vm.global_table[192 * k : 192 * (k + 1)]


def strike(vm, proto, idx, row, owner=ACTOR, modifiers=()):
    b = vm.shots[proto]
    item = vm.shot_items[idx] if idx is not None else None
    key = u16(item, 0x152) if item else 0
    if item and proto not in FAMILIAR:
        check(u32(b, 20) == u32(item, 288), "item prototype")
    vm.put(SHOT, bytes(0x1000))
    vm.put(DESC, b)
    vm.put(SHOT, p32((u32(b, 20) << 4) | 4))
    vm.put(SHOT + 0x260, q(owner))
    vm.put(SHOT + 0x5A8, p16(key))
    vm.run(0x3C7AAC, rcx=SHOT + 0x5E0, rdx=DESC)
    vm.put(PACKET, vm.reference)
    vm.put(PACKET + 8, b"\xaa" * 32)
    vm.put(PACKET + 0x28, bytes(24))
    vm.put(CHAIN, row)
    check(pointer(vm, SHOT + 0x10) == 0, "shot links")
    c = vm.val(SHOT + 0x5E4)
    pct = vm.val(SHOT + 0x5F0) or 100
    check(
        c == u32(b, 24) and pct == (u32(b, 36) or 100),
        ("prototype", proto, c, pct, u32(b, 24), u32(b, 36)),
    )
    check(c in (3, 4), ("class", proto, c))
    if c == 4:
        candidate = query(vm, key)
        expected = (candidate[4] + vm.hand) // 2
        curve = 0x9663
        stat = vm.val(STATE + 0x1C4)
        ratio = candidate[5]
    else:
        candidate = None
        expected = vm.hand
        curve = 0x90C5
        stat = vm.val(STATE + 0x1C0)
        ratio = 1.0
    raw = expected * pct // 100
    boost = fl(interp(vm.power[curve], stat, matrix=False) * ratio)
    src = row[152] if row[152] not in (0, 255) else u16(b, 60)
    vm.run(WRITER, rcx=PACKET, rdx=SHOT, r8=0, r9=CHAIN, limit=250000)
    vm.packet = vm.peek(PACKET, 0x400)
    check(pointer(vm, PACKET + 0x28) == SHOT, "owner link")
    check(
        vm.val(PACKET + 8) == raw and u16(vm.packet, 28) == src,
        ("writer", proto, raw, vm.val(PACKET + 8), src, u16(vm.packet, 28)),
    )
    same(vm.fp(PACKET + 36), boost, ("power", proto, boost, vm.fp(PACKET + 36)))
    got = sample(vm, *modifiers)
    vm.run(0x58E78, rcx=PACKET + 0x28)
    check(
        not vm.locked and pointer(vm, SHOT + 0x10) == 0 and pointer(vm, PACKET + 0x28) == 0,
        "release",
    )
    return dict(
        prototype=proto,
        item=idx,
        key=hex(key),
        sha256=digest(row),
        motion=motion(row),
        element=row[32],
        cls=c,
        pct=pct,
        hand=vm.hand,
        selected=candidate,
        curve=hex(curve),
        stat=stat,
        source=src,
        raw=raw,
        power=boost,
        code=got[0],
        hit=got[1],
    )


def main():
    vm = Lab()
    bind(vm)
    assign(vm, [])
    refs = set()
    for n, proto, idx in (("shot-program", 3, 8), ("familiar-program", 0, 6)):
        obj = json.loads((RECORDS / (n + ".json")).read_bytes())
        refs.update((r[proto], r[idx], r[-1]) for r in obj["rows"] if r[idx] is not None)

    def observed(p, i, k):
        r = strike(vm, p, i, attack_row(vm, k))
        check((p, k, r["sha256"]) in refs and r["code"] == 2, ("script to strike", p, k))
        r["global_row"] = k
        return r

    base = [observed(*t) for t in SPELLS]
    print("base", [[r["raw"], r["hit"][2]] for r in base], flush=True)
    check([r["hit"][2] for r in base] == [862] * 4 + [1916, 898, 898], "projectiles")
    water = {}
    for name, slots in cases().items():
        assign(vm, slots)
        water[name] = observed(225, 1952, 520)
    print("water", [(n, r["raw"], r["hit"][2]) for n, r in water.items()], flush=True)
    check(
        water["no-key"]["raw"] == water["yang-only"]["raw"] == 1307
        and water["yin-first"]["raw"] == 2514,
        "yin input",
    )
    check(
        water["tie99-first"]["raw"] == 3774
        and water["tie100-first"]["raw"] == 3782
        and water["lower100"]["raw"] == 3779,
        "order",
    )
    check(len({r["power"] for r in water.values()}) == 1, "scale")
    assign(vm, [])
    ninja = [strike(vm, 1466, None, vm.motion68[off : off + 192]) for off in (62628, 62244)]
    check(
        [(r["raw"], r["source"], r["motion"], r["hit"][2]) for r in ninja]
        == [(2542, 28, [0, 0, 0], 0), (2542, 28, [0, 190, 25], 5318)],
        "front and rear projectile input",
    )
    famil = []
    for core, i, _, _, p in ITEMS:
        for lv in (0, 180):
            key = next(k for k, r in vm.cores.items() if u16(r, 28) == u16(vm.shot_items[i], 338))
            assign(vm, [(2, key, lv, 5, 30)] if lv else [])
            for k in FAMILIAR[p][:2]:
                famil.append(observed(p, i, k))
    check(
        [r["hit"][2] for r in famil] == [20, 557, 70, 1197] * 4, "supplied familiar owner and key"
    )
    check(
        [water[k]["hit"][2] for k in ("tie99-first", "tie100-first", "lower100", "lower100-first")]
        == [3520, 3528, 3525, 3520],
        "hit inversion",
    )
    write(
        "spell-packet.json",
        dict(
            scope="Fixed hand and status build, controlled slot writes, neutral receiver. Row-hash join to script slices. Prototype descriptors are copied by original code. A scheduled, populated projectile with this owner is an input. Each result covers one collision.",
            spells=base,
            water=water,
            familiars=famil,
            lightning=ninja,
        ),
    )
    write("spell-packet-native.json", vm.receipt())


if __name__ == "__main__":
    main()
