"""Counterfactual single-clan swaps, fixed loadout, two different actors."""

import json
from itertools import product

from clans import K, expectation
from groups import add, clear, dispatch, selected
from lab import RECORDS, check, p32, write
from machine import ACTOR, BANK, PACKET, STACK, STATE, STORE, Lab, f, fl, q, same
from status_timeline import at, bind, materialize

Y = 0x8A17
S = 0xE890
N = 0x0
VICTIM = 0x39600000
RECEIVER = VICTIM + 0x10000
OTHER = VICTIM + 0x20000


def held(vm, main=True, common=True):
    one = f(1) + f(1)
    vm.put(PACKET + 0x288, bytes([main, common]))
    vm.run(
        0x69D22C,
        0x69D289 if main else 0x69D3E9,
        rsi=STATE,
        r14=PACKET,
        xmm8=1.0,
        frame={0x30: one * 2},
    )
    direct = vm.fp(STACK + 0x30)
    check(vm.fp(STACK + 0x38) == direct, "direct channels")
    vm.run(
        0x69F855,
        0x69F8F8,
        rcx=STORE,
        rdi=0,
        r14=PACKET,
        xmm8=1.0,
        frame={0x30: vm.peek(STACK + 0x30, 16), 0x68: q(ACTOR)},
    )
    value = vm.fp(STACK + 0x30)
    same(vm.fp(STACK + 0x38), value, "familiarity channels")
    return value


def split(vm):
    vm.buffer(VICTIM, 0x30000)
    vm.put(VICTIM + 0x3A0, q(VICTIM))
    vm.put(VICTIM + 0x2D90, q(RECEIVER))
    vm.put(RECEIVER + 0x7C0, q(OTHER))
    out = []
    for attacker, victim, back, gate in product((-1, 1, 8), (-1, 1, 8), (0, 1), (0, 1)):
        vm.put(BANK + 0xAFC, p32(attacker & 0xFFFFFFFF))
        vm.put(OTHER + 0xAFC, p32(victim & 0xFFFFFFFF))
        vm.put(PACKET + 0x282, bytes([back]))
        direct = held(vm, gate, False)
        vm.run(0x6A2ADB, 0x6A2AE6, rsi=VICTIM + 0x3A0)
        target = vm.reg_get("rsi")
        check(target == RECEIVER, "other state")
        vm.run(
            0x6A2D3B,
            0x6A2D8F,
            rsi=target,
            r14=PACKET,
            rbx=0,
            xmm10=0.001,
            xmm8=1.0,
            frame={0x48: (f(1) + f(1)) * 2},
        )
        received = vm.fp(STACK + 0x48)
        same(vm.fp(STACK + 0x50), received, "other channels")
        same(
            direct,
            fl(1 + ({-1: 0, 1: 0.075, 8: 0.102}[attacker] if gate else 0.0)),
            "attacker choice",
        )
        check((received > 1) == (back and victim >= 0), "receiver choice")
        if back and victim == 8:
            same(received, 1.5, "top received")
        out.append(
            [
                attacker,
                victim,
                back,
                gate,
                round(100 * (direct - 1), 4),
                round(100 * (received - 1), 4),
            ]
        )
    for r in out:
        check(len({x[-1] for x in out if x[1:3] == r[1:3]}) == 1, "victim isolation")
    return out


def main():
    vm = Lab()
    bind(vm)
    for start, end in (
        (0x69D22C, 0x69D289),
        (0x69F855, 0x69F8F8),
        (0x6A2ADB, 0x6A2AE6),
        (0x6A2D3B, 0x6A2D8F),
    ):
        vm.allow(start, end)
    split_results = split(vm)
    roster = json.loads((RECORDS / "clans.json").read_bytes())["rows"]
    grades = {int(x[4], 16): x[9] for x in roster if x[3] == 0 and x[0] in (13, 45, 50)}
    order = [
        0x31,
        0x30,
        0x39,
        0x2DF,
        0xFF,
        0x6A,
        0x3DB,
        0x11F,
        0x336,
        0x334,
        0x1C8,
        0xB6,
        0x27D,
        0x134,
    ]
    vm.put(ACTOR + 0x590 + 0xF68, b"\x01")
    vm.put(ACTOR + 0x590, p32(1))
    vm.put(ACTOR + 0x590 + 0x14, p32(99900) + p32(0))
    rows = []
    for n in range(15):
        update = at(vm, order[:n])
        for fixed, step, clan in product((False, True), range(8), (N, K, Y, S)):
            clear(vm)
            raw = grades[clan][step] if clan else 0
            if clan:
                selected(vm, [(clan, raw), (0, 0)])
            if fixed:
                add(vm, K, 10)
            vm.put(BANK + 0x2FC, p32(0xFFFFFFFF))
            vm.put(BANK + 0xAFC, p32(0xFFFFFFFF))
            dispatch(vm)
            kgrade = (
                (max(10, raw) + 1 if clan == K else 10) if fixed else (raw if clan == K else -1)
            )
            check(
                vm.val(BANK + 0x2FC) == kgrade & 0xFFFFFFFF, ("kuroda", clan, step, fixed, kgrade)
            )
            base = held(vm)
            check((base > 1) == (clan in (Y, S)), "direct source")
            result = materialize(vm, kgrade, base, base)
            check(result["count"] == n, "eligible")
            term = fl(base + fl(fl(1 + fl(expectation(n, kgrade) * 0.01)) - 1))
            check(
                abs(result["physical"] - fl(update["coefficient"] * term)) < 0.000001, "two factors"
            )
            rows.append(
                [
                    n,
                    int(fixed),
                    step,
                    hex(clan),
                    kgrade,
                    round((base - 1) * 100, 4),
                    result["clan_points"],
                    round((base - 1) * 100 + result["clan_points"], 4),
                    result["physical"],
                ]
            )
    check(len(rows) == 960 and len(split_results) == 36, "case allocation")
    table = [row for row in rows if row[2] == 7 and row[0] in (6, 14) and row[1] == 1]
    check(
        [x[7] for x in table] == [10.2, 10.6, 20.4, 20.4, 20.2, 20.6, 30.4, 30.4], "counterfactual"
    )
    print(len(rows), len(split_results), table)
    write(
        "clan-switch.json",
        dict(
            scope="One clan slot; eligibility branches true, held weapon at 999, F2CA raw 10 fixed or absent. Other terms neutral. The status list for each n is the prefix of the named synthetic order. No full-build or encounter claim.",
            ordered_sources=list(map(hex, order)),
            columns=[
                "count",
                "fixed_F2CA",
                "step",
                "clan_group",
                "effective_grade",
                "direct_pts",
                "count_pts",
                "sum_pts",
                "first_product",
            ],
            rows=rows,
            split_columns=[
                "attacker_grade",
                "receiver_grade",
                "packet_282",
                "packet_288",
                "outgoing_pts",
                "received_pts",
            ],
            split=split_results,
        ),
    )
    write("clan-switch-native.json", vm.receipt())


if __name__ == "__main__":
    main()
