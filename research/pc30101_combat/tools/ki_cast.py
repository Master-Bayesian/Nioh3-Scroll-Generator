"""Pair native resource lookup, admission, cost latch, trigger and payment."""

from collections import Counter
from itertools import product

from ki_cost import (
    DUAL,
    configure_cost,
    controls,
    cost,
    i16,
    permit,
    pointer,
    split_action,
    split_binding,
)
from ki_debit import K, seed, state, tick
from lab import check, digest, p32, u16, u32, write
from machine import ACTOR, Lab, f, fl, q, same
from polish import OBJ, PARAM, SEQ, Agent, arm
from status_factory import mirror

SLOTS = Agent + 0x178
ARENA = 0x4A300000
REFERENCE = ARENA + 0x3F0000
PARAMS = ARENA + 0x180000


def configure_cast(vm):
    configure_cost(vm)
    arm(vm)
    vm.buffer(ARENA, 0x400000)
    import unicorn as u

    vm.constant(0x4EC2130, q(0), "no thread affinity object")
    vm.constant(0x48FB550, p32(1), "single simulation thread")
    vm.constant(0x47FA070, q(ARENA + 0x3F2000), "deterministic local transition selection seed")
    vm.put(ARENA + 0x3F2000, p32(12345))
    vm.allow(0xC0F570, 0xC0F577, "simulation thread identity only")

    def identity(uc, ip, size, ctx):
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        check(ret == 0x5F7F3A, "thread request context")
        vm.reg_set("rax", 1)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)

    vm.uc.hook_add(u.UC_HOOK_CODE, identity, begin=0xC0F570, end=0xC0F570)
    for addr in (
        0x5F7ED8,
        0x5F7F04,
        0x5F7D0C,
        0x5F7DD0,
        0x70DFDC,
        0x70E384,
        0x70E544,
        0x70E6D4,
        0x70E5F0,
        0x1099880,
        0x4EE120,
        0x18BCDC,
        0xAA1280,
        0x210C10,
        0x2307800,
        0x6F9E54,
        0x231378C,
        0x18BC18,
        0x6FC71C,
        0x260BC0,
        0x25FBB4,
        0x32B4E0,
    ):
        permit(vm, addr)
    check(
        mirror(vm, 0x3C14CB8, 0xB0) == 0x3DB64C and mirror(vm, 0x3C14CB8, 0xD8) == 0x70DFDC,
        "admission and clock slot",
    )
    vm.allow(0x70DFC4, 0x70DFDC, "positive Ki or free")
    vm.allow(0x1BE634E, 0x1BE6379, "resolver fallback")
    vm.allow(0x3DA7F8, 0x3DAA03, "normal action charge window")


def bind(vm, entry, style=0, held=0):
    rows, ids = split_action(entry)
    check(len(rows) < 1600, "bounded actor library")
    vm.put(SLOTS, bytes(27 * 8))
    vm.put(SLOTS + 0xD8, q(ACTOR))
    vm.put(SLOTS + 8 * (15 + style + 2 * held), q(ARENA))
    vm.put(ACTOR + 0x2C, p32(style))
    vm.put(ACTOR + 0x2470, p32(style))
    vm.put(ACTOR + 0x14F8 + 0xF70 * style, bytes([1 - held]))
    vm.put(ARENA + 0x1E8, q(ARENA + 0x1000) + p32(len(rows)))
    vm.put(ARENA + 0x1000, b"".join(q(ARENA + 0x8000 + 256 * j) for j in range(len(rows))))
    vm.put(PARAMS, b"".join(r[0] for r in rows))
    cells = bytearray(256 * len(rows))
    for j, r in enumerate(rows):
        offset = j * 256
        cells[offset : offset + 4] = p32(r[-1])
        cells[offset + 32 : offset + 40] = q(PARAMS + 336 * j)
        cells[offset + 48 : offset + 56] = q(ARENA)
        cells[offset + 56] = 1
    vm.put(ARENA + 0x8000, bytes(cells))
    vm.cast_rows = rows
    vm.cast_ids = ids
    return rows, ids


def admit(vm, ref):
    vm.put(REFERENCE, ref)
    vm.run(0x70E384, rcx=Agent, rdx=REFERENCE)
    addr = vm.reg_get("rax")
    check(
        PARAMS <= addr < PARAMS + 336 * len(vm.cast_rows) and (addr - PARAMS) % 336 == 0,
        "resolved action",
    )
    j = (addr - PARAMS) // 336
    value = vm.run(0x70DFDC, rcx=Agent, rdx=REFERENCE, limit=150000) & 255
    return j, value, 0x70DFC4 in vm.history


def charge(vm, p, now, step=1.0, *, owner=ACTOR):
    vm.put(Agent + 0x60, f(now))
    vm.put(Agent + 0x40, f(step))
    vm.run(0x3DA7F8, 0x3DAA03, rbx=Agent, r14=owner, rdi=PARAM, r12=0xFFFF, xmm7=0.0)
    return [
        0x3DA9CB in vm.history,
        0x3DA947 in vm.history or 0x3DA903 in vm.history or 0x3DA9C8 in vm.history,
        state(vm, owner + 0x98),
    ]


def arm_arts(vm, rows, ids, mode):
    from polish import commit

    if mode.startswith("active"):
        r = rows[ids[25329][0]]
        made = commit(vm, r[0], r[1][0], u32(vm.items[0x4167], 0x58))
        check(made["active"] and made["constructed"] == 1, "arts activation")
        vm.put(OBJ + 0xB8, p32(int(mode[-1])))
    else:
        check(mode in ("paid", "full"), "requested mode")
        vm.put(SEQ + 0x10, f(100.0 if mode == "full" else 0.0))


def gates(vm, entry):
    controls(vm)
    rows, ids = bind(vm, entry)
    summary = {}
    evidence = []
    classes = Counter()
    proof = {}
    for mode in ("paid", "full", "active0", "active1", "active2"):
        controls(vm)
        arm_arts(vm, rows, ids, mode)
        free = mode in ("full", "active0", "active1")
        rate = fl(fl(0.95) * (fl(0.70) if mode.startswith("active") else 1.0))
        edges = Counter()
        charges = []
        for a in range(25329, 25339):
            r = rows[ids[a][0]]
            p = r[0]
            seed(vm, 1237, 1237)
            c = cost(vm, p, kind=u32(vm.items[0x4167], 0x58))
            same(c, fl(i16(p, 22) * rate), "latched cost")
            before = vm.val(OBJ + 0xB8)
            on = i16(p, 18)
            duration = i16(p, 20)
            check(on > 0 and duration > 0, "ordinary trigger")
            left = charge(vm, p, on - 1)
            check(not left[0] and not left[2][2], "exclusive right edge")
            payments = charge(vm, p, on)
            after = vm.val(OBJ + 0xB8)
            check(after == (1 if mode == "active0" else before), "one shot transition")
            check(
                payments[:2] == [True, free] and payments[-1][2] == (0.0 if free else -c),
                "actual payable",
            )
            right = charge(vm, p, on + 0.01)
            check(not right[0] and right[2] == payments[2], "no second charge")
            if mode.startswith("active"):
                vm.put(OBJ + 0xB8, p32(int(mode[-1])))
            due = [tick(vm, 1.0) for _ in range(duration)]
            charges.append([a, on, duration, c, before, after, payments[2], due])
            for cur in (-1.0, 0.0, 1.0):
                vm.put(K + 0x14, f(cur))
                for j, t in zip(r[4][1], r[3][0]):
                    if not 25329 <= u16(t) <= 25338:
                        continue
                    idx, passed, normal = admit(vm, t)
                    bypass = bool(u32(t, 72) & 1 << 23)
                    check(idx == ids[u16(t)][0], "resolved target")
                    check(
                        (bool(passed), normal)
                        == (bypass or free or cur > 0, not bypass and not free),
                        ("resource gate", a, j, cur),
                    )
                    edges["accepted" if passed else "rejected"] += 1
                    edges["base_cost_test" if normal else "exempt"] += 1
                    if mode == "paid":
                        evidence.append([j, a, u16(t), hex(u32(t, 72)), cur, normal, passed])
                        if cur == 0:
                            proof[j] = [a, u16(t), hex(u32(t, 72)), hex(u32(t, 60)), digest(t)]
                            classes[(u16(t) == 25338, bypass)] += 1
        check(
            edges["accepted"] == (153 if free else 67) and edges["rejected"] == (0 if free else 86),
            "edge accounting",
        )
        summary[mode] = dict(tests=153, free=free, counts=dict(edges), schedule=charges)
    exception_ids = sorted(j for j, (a, d, w, k, h) in proof.items() if int(w, 16) & 1 << 23)
    check(exception_ids == [6083, 6084, 6095, 6096, 6107, 6109, 6120, 6121], "waiver references")
    check(all(proof[j][1] == 25338 for j in exception_ids), "exception target")
    check(
        [r[-1] for r in evidence if r[0] == 6126] == [0, 0, 1]
        and [r[-1] for r in evidence if r[0] == 6120] == [1, 1, 1],
        "matched terminal gate contrast",
    )
    small = []
    for cur, c in product((-1.0, 0.0, fl(1e-6), 200.0), (-1.0, 0.0, 1.0, 200.0)):
        vm.put(K + 0x14, f(cur))
        result = vm.run(0x70DFC4, rcx=K, xmm1=c) & 255
        check(result == (cur > 0 or c <= 0), "base test")
        small.append([cur, c, result])
    return dict(
        modes=summary,
        edges=len(proof),
        total_gate_trials=sum(r["tests"] for r in summary.values()),
        positive_leaf=small,
        waivers=exception_ids,
        reference_columns="origin target flags48 field3C sha256".split(),
        references=proof,
        paid_columns="reference origin target flags48 current checked_balance accepted".split(),
        paid=evidence,
        charge_columns="action trigger duration latch stage_in stage_out programmed per_tick".split(),
        scope="Real transition records after the choice of a candidate. This tests payment eligibility, not the complete input selector. No passive recovery.",
    )


def main():
    vm = Lab()
    configure_cast(vm)
    out = gates(vm, split_binding()[2][DUAL][2])
    print("gates", out["total_gate_trials"], "flags", out["waivers"])
    write("ki-cast.json", out)
    write("ki-cast-native.json", vm.receipt())


if __name__ == "__main__":
    main()
