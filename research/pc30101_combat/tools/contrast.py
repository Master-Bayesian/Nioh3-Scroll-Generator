"""Isolate the three reference clans and the received-hit branch with fixed packet inputs."""

import json

from clans import expectation
from explore import texts
from groups import clear, dispatch, entries, group_rows, selected
from lab import RECORDS, Archive, check, p32, u32, write
from machine import (
    ACTOR,
    BANK,
    PACKET,
    STACK,
    STATE,
    STORE,
    Lab,
    f,
    fl,
    q,
    same,
)
from resources import extras


def main():
    vm = Lab()
    extras(vm)
    vm.put(ACTOR + 0x2D90, q(STATE))
    msg = Archive(17)
    cn, en = [dict(texts(msg[k])) for k in (571, 70)]
    for key in (0xE890, 0x8A17, 0xF2CA):
        mid = u32(group_rows(vm.ar)[key], 48)
        print(hex(key), hex(mid), cn.get(mid), en.get(mid))
    roster = json.loads((RECORDS / "clans.json").read_bytes())["rows"]
    yam = next(row for row in roster if row[0] == 45 and row[3] == 0)
    shin = next(row for row in roster if row[0] == 50 and row[3] == 0)
    check((yam[4], shin[4]) == ("0x8a17", "0xe890"), "clan joins")
    vm.allow(0x69F867, 0x69F8F8, "held-weapon familiarity branch")
    vm.allow(0x69F3AA, 0x69F419, "slot 13 familiarity branch")
    vm.allow(0x69D23B, 0x69D289, "direct attack term after packet 288")
    vm.allow(0x6A2D3B, 0x6A2D8F, "later packet 282 term")
    base = f(1) + f(1)
    vm.put(ACTOR + 0x590 + 0xF68, b"\x01")
    fam = {}
    sh = {}
    for rank in range(8):
        clear(vm)
        group_a, group_b = yam[9][rank], shin[9][rank]
        selected(vm, [(0x8A17, group_a), (0xE890, group_b)])
        check(entries(vm) == [(0x8A17, group_a, 0), (0xE890, group_b, 0)], "input values")
        vm.put(BANK + 0xAFC, p32(0xFFFFFFFF))
        dispatch(vm)
        check(vm.val(BANK + 0xAFC) == group_b, "Shinsengumi grade")
        vm.run(0x69D23B, 0x69D289, rsi=STATE, xmm8=1.0, frame={0x30: base, 0x38: base})
        out = vm.fp(STACK + 0x30)
        same(out, vm.fp(STACK + 0x38), "direct channels")
        sh[group_b] = {"outgoing_add_percent": round(100 * (out - 1), 4)}
        for flag in (0, 1):
            vm.put(PACKET + 0x282, bytes([flag]))
            vm.run(
                0x6A2D3B,
                0x6A2D8F,
                rsi=STATE,
                r14=PACKET,
                rbx=0,
                xmm10=0.001,
                xmm8=1.0,
                frame={0x50: base, 0x48: base},
            )
            extra = vm.fp(STACK + 0x50)
            same(vm.fp(STACK + 0x48), extra, "received hit pair")
            check((extra > 1) == bool(flag), "conditional branch")
            sh[group_b][f"other_term_when_282_{flag}"] = round(100 * (extra - 1), 4)
        fam[group_a] = []
        for raw in (
            0,
            100,
            19999,
            20000,
            40000,
            50000,
            60000,
            70000,
            80000,
            90000,
            99899,
            99900,
            99999,
        ):
            vm.run(0x230E684, rcx=raw, rdx=group_a)
            expected = fl(1 + vm.xmm())
            for alt in (False, True):
                equipment = ACTOR + 0x590 + (13 * 0xE8 if alt else 0)
                vm.put(equipment, p32(1))
                vm.put(equipment + 0x14, p32(raw) + p32(0))
                vm.run(
                    0x69F3AA if alt else 0x69F867,
                    0x69F419 if alt else 0x69F8F8,
                    rcx=STORE,
                    rdi=ACTOR,
                    r14=PACKET,
                    xmm8=1.0,
                    frame={0x30: base, 0x38: base, 0x68: q(ACTOR)},
                )
                for offset in [0x30, 0x38]:
                    same(vm.fp(STACK + offset), expected, ("familiarity", raw, alt))
            fam[group_a].append([raw, round((expected - 1) * 100, 4)])
    for mask, item in [(0x800000, 1), (0, 0)]:
        vm.put(ACTOR + 0x590, p32(item))
        vm.put(ACTOR + 0x590 + 0x14, p32(99900) + p32(mask))
        vm.run(
            0x69F867,
            0x69F8F8,
            rdi=ACTOR,
            r14=PACKET,
            xmm8=1.0,
            frame={0x30: base, 0x38: base, 0x68: q(ACTOR)},
        )
        same(vm.fp(STACK + 0x30), 1, "empty or suppressed familiarity")
    frontier = []
    for rank in range(8):
        left = 4 + rank
        right = 2 + rank
        third = 1 + rank
        a = fam[right][-1][1]
        b = sh[third]["outgoing_add_percent"]
        first = next(n for n in range(1, 16) if expectation(n, left) > max(a, b) + 0.00001)
        frontier.append([rank, left, right, third, round(a, 4), round(b, 4), first])
    print("frontier", frontier, "peak", fam[9], sh[8])
    write(
        "clan-comparison.json",
        dict(
            conditions="Component arithmetic only, equal effective ladder step. Separate selected benefit scenarios. No simultaneous membership, packet reach, combat uptime or final-hit equality implied.",
            yamauchi_by_grade_raw_familiarity_percent=fam,
            shinsengumi_by_grade_percent=sh,
            frontier_columns=[
                "step",
                "Kuroda_grade",
                "Yamauchi_grade",
                "Shinsengumi_grade",
                "Yamauchi_at_999",
                "Shinsengumi_when_288",
                "Kuroda_first_strictly_ahead",
            ],
            frontier=frontier,
        ),
    )
    write("comparison-native.json", vm.receipt())


if __name__ == "__main__":
    main()
