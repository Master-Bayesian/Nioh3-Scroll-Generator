"""Exercise interpreter -> shape request -> owner -> attack writer, then one neutral contact."""

import unicorn as u
from contact_chain import sample
from core_keys import assign, cases
from familiar_program import FAMILIAR, nested
from familiar_status import ITEMS
from lab import check, p16, p32, u16, u32, write
from machine import ACTOR, PACKET, STACK, Lab, q
from shot_program import DAMAGE, HDR, OBJ, VM, install
from spell_packet import DESC, attack_row, bind
from status_factory import permit, pointer

LIST = 0x42C00000
SHAPE = LIST + 0x10000
ID = 5


def setup(vm):
    bind(vm)
    nested(vm)
    for addr in (
        0x4EE49C,
        0x4EE374,
        0x5A45C4,
        0x5A3EE8,
        0x5A4540,
        0x5A4440,
        0x4EE9F8,
        0xA3C074,
        0xA3C108,
        0x1C47ED8,
        0x167B28,
        0x167B50,
        0x2287244,
        0x1B99D7E,
    ):
        permit(vm, addr)
    vm.buffer(LIST, 0x20000)
    vm.constant(0x48FEA38, q(LIST), "one collision instance")
    vm.put(LIST + 32 + 8 * ID, q(SHAPE))
    vm.requests = []
    vm.events = []

    def boundary(uc, ip, n, ctx):
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        if ip == 0x5A45C4:
            check(ret == 0x4EE5C4, "shape request")
            vm.requests.append(
                [vm.reg_get("ecx"), *[vm.xmm(i) for i in (1, 2, 3)], vm.val(sp + 40)]
            )
            value = ID if vm.issue else 0xFFFFFFFF
        else:
            check(
                ret == 0x4EE6F8 and vm.reg_get("rcx") == SHAPE and pointer(vm, SHAPE + 8) == OBJ,
                "position",
            )
            vm.events.append(["position", vm.reg_get("edx")])
            value = 0
        vm.reg_set("rax", value)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)

    for a in (0x5A45C4, 0x5A4440):
        vm.uc.hook_add(u.UC_HOOK_CODE, boundary, begin=a, end=a)

    def gate(uc, ip, n, ctx):
        row = vm.reg_get("r8" if ip == 0x4EE49C else "r9")
        vm.events.append([hex(ip), row - DAMAGE])
        if ip == 0x4EEAC8:
            check(vm.reg_get("rcx") == PACKET and vm.reg_get("rdx") == OBJ, "writer")
        else:
            check(vm.reg_get("rcx") == OBJ, "object")

    for a in (0x4EE49C, 0x4EEAC8):
        vm.uc.hook_add(u.UC_HOOK_CODE, gate, begin=a, end=a)


def trial(vm, j, start, end, proto, idx, k, issue, link=True):
    b = vm.shots[proto]
    vm.put(OBJ, bytes(0x1000))
    vm.put(DESC, b)
    vm.put(OBJ + 0x260, q(ACTOR))
    vm.put(OBJ + 0x5A8, p16(u16(vm.shot_items[idx], 338) if idx else 0))
    vm.run(0x3C7AAC, rcx=OBJ + 0x5E0, rdx=DESC)
    vm.put(SHAPE, bytes(0x1000))
    vm.put(SHAPE + 0xB0, q(PACKET))
    vm.put(PACKET, vm.reference)
    vm.put(PACKET + 8, b"\xaa" * 32)
    vm.put(PACKET + 0x28, bytes(24))
    vm.issue = issue
    vm.requests.clear()
    vm.events.clear()
    install(vm, vm.programs[j], start, u32(b, 20))
    if end is not None:
        vm.put(HDR + 0x7C, p32(end))
    try:
        vm.run(
            0x60DD0,
            0x6150C if k is None else 0x4EE1E6,
            rcx=VM,
            stack=STACK - 8,
            stop_sp_delta=-0x58 if k is None else -0x2A8,
            limit=280000,
        )
    except Exception:
        print("events", vm.requests, vm.events, vm.trace[-3:], vm.val(HDR + 0x80), flush=True)
        raise
    if k is None:
        check(vm.val(HDR + 0x80) == end, ("end", vm.val(HDR + 0x80), end))
    else:
        check(
            vm.reg_get("eax") == (ID if issue else 0xFFFFFFFF) and vm.trace[-1][2] == k,
            "builder result",
        )
    calls = [x for x in vm.events if x[0] != "position"]
    check(
        calls
        == (
            []
            if k is None
            else [["0x4ee49c", 192 * k]] + ([["0x4eeac8", 192 * k]] if issue else [])
        ),
        ("events", calls),
    )
    hit = None
    if k is None:
        check(not vm.requests, "no request")
    else:
        row = attack_row(vm, k)
        check(
            len(vm.requests) == 1
            and vm.requests[0][:4] == [row[55], u16(row, 56), u16(row, 58), u16(row, 60)],
            ("dimensions", vm.requests),
        )
        if issue:
            check(pointer(vm, SHAPE + 8) == pointer(vm, PACKET + 40) == OBJ, "two links")
            selected = pointer(vm, PACKET)
            check(selected == DAMAGE + 192 * k and vm.peek(selected, 192) == row, "writer source")
            if link:
                vm.put(PACKET + 0x190, q(selected))
            check((pointer(vm, PACKET + 0x190) == selected) == link, "receiver row")
            vm.packet = vm.peek(PACKET, 0x400)
            x = sample(vm)
            hit = [u32(vm.packet, 8), u16(vm.packet, 28), vm.fp(PACKET + 36), x[0], x[1]]
            vm.run(0x58E78, rcx=PACKET + 40)
            vm.run(0x58E78, rcx=SHAPE + 8)
    if hit is None:
        check(vm.peek(PACKET + 8, 32) == b"\xaa" * 32 and not pointer(vm, SHAPE + 8), "no payload")
    check(not vm.locked and not pointer(vm, OBJ + 0x10), "released")
    return [j, proto, idx, k, issue, list(vm.requests), list(vm.events), hit]


def main():
    vm = Lab()
    setup(vm)
    assign(vm, [])
    import json

    from lab import RECORDS
    from spell_packet import SPELLS

    base = json.loads((RECORDS / "spell-packet.json").read_bytes())

    def compare(r, expected):
        check(
            r[-1]
            == [
                expected["raw"],
                expected["source"],
                expected["power"],
                expected["code"],
                expected["hit"],
            ],
            ("packet parity", r),
        )

    rows = []
    for (p, i, k), observed in zip(SPELLS, base["spells"], strict=True):
        for issue in (True, False):
            source = (230, 16426, 16948) if p in (224, 225, 226, 228) else (168, 12096, 12202)
            r = trial(vm, *source, p, i, k, issue)
            if issue:
                compare(r, observed)
            rows.append(r)
    mismatch = trial(vm, 230, 16426, 16948, 225, 1952, 520, True, False)
    check(mismatch[-1][-1][:3] == [250, 0, 250], "unlinked control")
    for j, start, end, p in [(230, 16426, 16948, 227), (178, 16384, 16906, 118)]:
        rows.append(trial(vm, j, start, end, p, None, None, True))
    for c, i, _, _, p in ITEMS:
        for start, k in zip((12642, 13658), FAMILIAR[p][:2], strict=True):
            r = trial(vm, 315, start, None, p, i, k, True)
            compare(
                r, next(b for b in base["familiars"] if b["global_row"] == k and b["raw"] == 1307)
            )
            rows.append(r)
    result = {}
    for n, slots in cases().items():
        assign(vm, slots)
        r = trial(vm, 230, 16426, 16948, 225, 1952, 520, True)
        compare(r, base["water"][n])
        result[n] = r
    print("passed", len(rows), len(result), mismatch[-1], flush=True)
    write(
        "shot-bridge.json",
        dict(
            scope="Original script slice through return of the attack builder. Shape allocation and world transform are fixture callbacks. Simulate one contact by explicitly linking the receiver to the row returned by the writer. Reference owner links released after each case.",
            columns="member prototype item global allocation_enabled requests events result".split(),
            request_fields="shape x y z filter".split(),
            result_fields="attack source power code channels".split(),
            rows=rows,
            water=result,
            unlinked_melee_control=mismatch,
        ),
    )
    write("shot-bridge-native.json", vm.receipt())


if __name__ == "__main__":
    main()
