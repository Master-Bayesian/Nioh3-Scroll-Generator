"""Water Sword on a fixed receptive target, with signed per-tick Ki and native exits."""

import json
from itertools import product

from collision import ITEM, TRAIT, gate
from curves import by_key
from ki_cast import charge, cost
from ki_cost import options, predict
from ki_debit import state, tick
from ki_routes import (
    DUAL,
    SEQ,
    Agent,
    K,
    bind,
    bump,
    configure_routes,
    controls,
    finished,
    i16,
    select,
    split_binding,
)
from lab import OP, check, digest, f32, p32, u32, write
from machine import BANK, PLAYER, STATE, Lab, f, q, same
from passive_skills import setskill

FIRST = 25329
END = 25338
LEGACY = OP / "crates/nioh3-loadout/tests/fixtures/water_sword_costs_pc202.json"


def prepare(vm):
    configure_routes(vm)
    vm.allow(0x12207F5, 0x1220835, "type at contact")
    vm.ki_low = by_key(vm.ar, True)[0xB3A8]
    vm.ki_history = by_key(vm.ar, False)[0xF36]
    vm.ki_opts = options(vm.ar)
    rows, ids = bind(vm, split_binding()[2][DUAL][2])
    saved = [
        (k, vm.peek(k, n)) for k, n in ((PLAYER + 0xE8, 8), (TRAIT + 0x80, 4), (ITEM + 0x48, 4))
    ]
    vm.empty_cost_bank = vm.peek(BANK, 0xC00)
    vm.wet = {}
    for a in range(FIRST, END + 1):
        check(len(ids[a]) == 1, "unique action")
        row = rows[ids[a][0]]
        chosen = [i for i, h in enumerate(row[1]) if gate(vm, u32(h, 72), 0)]
        check(chosen == [0, 1], "accepted ordinary receiver")
        vm.wet[a] = (row, chosen)
    for addr, b in saved:
        vm.put(addr, b)


def baseline(vm, melee=False, martial=False, upgrade=True, score=20, maximum=1237):
    vm.put(BANK, vm.empty_cost_bank)
    controls(vm, score=score, maximum=maximum)
    vm.put(SEQ + 0x10, f(0.0))
    setskill(vm, 0x2E74 if upgrade else 0)
    vm.put(Agent + 0x258, q(0))
    vm.put(Agent + 0x758, q(0))
    vm.held = True
    for k, v in ((0x30A6, 125 if melee else 0), (0xBF9, 50 if martial else 0), (0xFB2, 36)):
        if v:
            vm.run(0x6FDB28, rcx=STATE, rdx=k, r8=v)
    check(
        [vm.val(BANK + i) for i in (0x1AC, 0x1BC, 0x2F8, 0x844)]
        == [1040187392 if melee else 0, 1028443341 if martial else 0, 4294967295, 1024685245],
        ("versioned transfer", [vm.val(BANK + i) for i in (0x1AC, 0x1BC, 0x2F8, 0x844)]),
    )


def next_phase(phase, upgraded, loops, empty):
    if empty:
        return 9
    if phase == 2 and not upgraded:
        return 1
    if phase == 6:
        return 7 if loops >= 1 else 5
    if phase == 8:
        return 7
    return phase + 1


def replay(vm, upgraded=True, collapse=False, check_latch=True):
    """Direct held input windows in a no-regeneration fixture. No animation speed inference."""
    result = []
    kind = u32(vm.items[0x4167], 0x58)
    phase = 0
    for j in range(256):
        row, indices = vm.wet[FIRST + phase]
        p = row[0]
        prior = vm.fp(K + 0x14)
        ordinal = vm.val(Agent + 0x258)
        latched = cost(vm, p, 0, kind)
        if check_latch:
            same(latched, predict(vm, p), ("latched", j, phase))
        on = i16(p, 18)
        span = i16(p, 20)
        event = charge(vm, p, on)
        check(
            event[0] and not event[1] and span >= 1 and event[-1][2] == -latched, "ordinary trigger"
        )
        debit = [tick(vm, float(span))] if collapse else [tick(vm, 1.0) for _ in range(span)]
        for _ in range(2):
            if state(vm)[2] == 0:
                break
            debit.append(tick(vm, 1.0))
        current = vm.fp(K + 0x14)
        check(state(vm)[2] == 0 and current < prior, "all finite debt paid")
        edge = None
        if phase != 9:
            at = 43.0 if phase == 0 else 15.0 if phase % 2 else 31.0
            check(finished(vm, at, at) == 1, "primary finished")
            edge = select(vm, row, at)
            check(
                edge and edge[1] - FIRST == next_phase(phase, upgraded, ordinal, current <= 0),
                ("transition", j, phase, ordinal, current, edge),
            )
            bump(vm)
        result.append([phase, ordinal, prior, latched, on, span, debit, current, edge, indices])
        if phase == 9:
            return result
        phase = edge[1] - FIRST
    raise ValueError("Water Sword horizon exceeded")


def main():
    vm = Lab()
    prepare(vm)
    source = digest(LEGACY.read_bytes())
    check(
        source == "699076f30ca441760ec30ebedce4e1962123a8429bcb02e25e52a8f21f65c1e3",
        "prior fixture",
    )
    ref = json.loads(LEGACY.read_bytes())
    check([i16(vm.wet[j][0][0], 22) for j in range(FIRST, END + 1)] == ref["base"], "base costs")
    controls = []
    divergence = []
    counts = []
    for j, c in enumerate(ref["cases"]):
        paths = []
        for collapse in (False, True):
            baseline(vm, c["melee"], c["martial"])
            seq = replay(vm, collapse=collapse)
            rows = sum(len(t[-1]) for t in seq)
            check(rows == c["contacts"] and len(seq) == len(c["steps"]), "contact tally")
            for i, (t, (ph, raw)) in enumerate(zip(seq, c["steps"])):
                check(ph == t[0], "matched transition")
                expected = f32(p32(raw))
                if f(t[7]) != p32(raw):
                    check(not collapse and ph == 9, "new cost diverges before terminal")
                    delta = abs(u32(f(t[7])) - raw)
                    divergence.append([j, i, t[7], expected, delta])
            paths.append(seq)
        controls.append([c["melee"], c["martial"], rows, paths[0], paths[1][-1]])
        counts.append(rows)
    check(
        counts == [36, 40, 38, 44]
        and len(divergence) == 1
        and divergence[0][:2] == [0, 17]
        and divergence[0][-1] == 1,
        "pinned endpoint",
    )
    check(
        controls[-1][3][-2][2] == 3.7607650756835938
        and controls[-1][3][-2][7] == -57.13993835449219,
        "last paid overdraw",
    )
    variations = []
    for upgraded, maximum, score, low in product((0, 1), (250, 1237), (20, 25, 75), (-1, 0)):
        baseline(vm, True, True, upgraded, score, maximum)
        if low == 0:
            vm.run(0x6FDB28, rcx=STATE, rdx=0x2EB6, r8=0)
        seq = replay(vm, upgraded)
        check(
            seq[-1][0] == 9 and seq[-2][7] <= 0 and all(v[2] > 0 for v in seq[:-1]), "termination"
        )
        check(upgraded or all(v[0] in (0, 1, 2, 9) for v in seq), "locked skill")
        variations.append(
            [
                upgraded,
                maximum,
                score,
                low,
                len(seq) * 2,
                seq[-2][2],
                seq[-2][7],
                seq[-1][7],
                [v[0] for v in seq],
            ]
        )
    edges = []
    for v in (1, 183, 184, 247, 248):
        baseline(vm, False, False, True, 20, v)
        seq = replay(vm)
        edges.append([v, seq[0][7], len(seq) * 2, seq[-2][7], seq[-1][7]])
    check(edges[1][2] == 4 and edges[2][2] == 6, "integer maximum sensitivity")
    print("accepted", counts, "endpoint", divergence, "edges", edges, flush=True)
    write(
        "water-replay.json",
        dict(
            scope="Held command 1/6, no competing input, ordinary end-of-action selection at the first direct threshold, no regen, idle meter. Two eligible rows per phase with target kind 0, no world overlap test. Current code determines each phase, amount and tick. Prior fixture used only to compare matched semantic inputs.",
            baseline_sha256=source,
            raw_costs=ref["base"],
            control_columns="melee martial contacts native_steps collapsed_exit".split(),
            phase_columns="phase counter current latch trigger duration updates after selected accepted".split(),
            debit_columns="current continuous remaining rate last".split(),
            controls=controls,
            counts=counts,
            divergence=divergence,
            trial_columns="upgraded max_Ki score low_grade contacts final_entry before_exit after_exit phases".split(),
            trials=variations,
            edge_columns="maximum after_first contacts before_exit after_exit".split(),
            edges=edges,
        ),
    )
    write("water-replay-native.json", vm.receipt())


if __name__ == "__main__":
    main()
