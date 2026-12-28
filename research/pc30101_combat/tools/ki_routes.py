"""Test the final action-slot selector independently of the ordinary resource gate."""

from collections import Counter

from ki_cast import (
    ARENA,
    DUAL,
    SEQ,
    Agent,
    K,
    bind,
    configure_cast,
    controls,
    i16,
    mirror,
    permit,
    split_binding,
)
from ki_cost import base
from lab import check, p32, u16, u32, write
from machine import Lab, f, q
from polish import STEP
from status_factory import pointer

ORDER = ARENA + 0x260000
CLOCK = ARENA + 0x320000


def configure_routes(vm):
    configure_cast(vm)
    import unicorn as u

    vm.put(Agent + 0x20, q(CLOCK))
    vm.put(Agent + 8, q(CLOCK + 0x3000))
    vm.constant(0x4EBFA90, p32(0), "external gate off")
    vm.constant(0x4EADB60, q(CLOCK + 0x5000), "empty world link list")
    vm.put(CLOCK + 0xA948, q(CLOCK + 0xAA00))
    vm.put(CLOCK + 0xAA00, q(CLOCK + 0xAA00) * 2)
    vm.put(CLOCK, q(0x3C14920))
    vm.put(CLOCK + 0x4F1, b"\x01")
    for off in (0x78, 0x80, 0x188):
        mirror(vm, 0x3C14920, off)
    vm.allow(0x70CF01, 0x70CF87, "pending transition check")
    vm.allow(0x32C266, 0x32C604, "current action selector after expansion")
    vm.held = True
    vm.queries = []

    def held(uc, ip, size, ctx):
        command = vm.reg_get("edx")
        mode = vm.reg_get("r8d")
        vm.queries.append([command, mode])
        vm.reg_set("rax", int(vm.held and (command, mode) in getattr(vm, "inputs", {(1, 6)})))
        vm.reg_set("rip", 0x32CC16)

    vm.allow(0x32CC10, 0x32CC16, "external command state")
    vm.uc.hook_add(u.UC_HOOK_CODE, held, begin=0x32CC10, end=0x32CC10)
    vm.allow(0x5F9715, 0x5F9740, "repeat count update")
    for a in (
        0x10999C0,
        0x32CA90,
        0x212DC8,
        0x1751F4,
        0x32F3FC,
        0x257734,
        0x6992C8,
        0x699240,
        0x1977D4,
        0x6172AC,
        0x212D9C,
        0x32BA94,
        0x3DB5F4,
        0x31ACD4,
        0x31AF50,
        0x1217610,
        0x95AC34,
        0xAAEC08,
        0x32CCDC,
        0x6991DC,
        0x6992D4,
        0x228BC54,
        0xA9B174,
        0x6FD150,
        0x6E1424,
        0x319F14,
        0x59A40C,
        0x31AE74,
        0x318260,
        0x31AF08,
        0x2631E4,
        0x3DC890,
        0x3DC7A0,
        0x32C65C,
        0x32C884,
        0x32C778,
        0x32CAC8,
    ):
        permit(vm, a)
    vm.allow(0x32C884, 0x32C98D, "end marker alternatives")
    vm.allow(0x32C778, 0x32C881, "start marker alternatives")
    vm.allow(0x32CAC8, 0x32CAED, "boundary crossing")
    for off in (0x120, 0x128, 0x138, 0xD0, 0x208, 0x178, 0xE8, 0xF0):
        mirror(vm, 0x3C14CB8, off)
    vm.allow(0x3DB12F, 0x3DB1D2, "primary end of action")
    vm.allow(0x3D9970, 0x3D9BC8, "ordered action choices after expansion")


def finished(vm, progress, duration):
    vm.put(Agent + 0xA8, q(0))
    vm.put(CLOCK + 0x290, f(progress))
    vm.put(CLOCK + 0x320, f(duration))
    vm.run(0x3DB12F, 0x3DB1D2, rbp=CLOCK, rdi=Agent, rbx=0, r14=0)
    return vm.val(Agent + 0xA8) & 1


def stage(vm, row):
    p, h, ex, trans, g, pad, action = row
    ids = g[1]
    base(
        vm, p, getattr(vm, "stance", 0), getattr(vm, "transition_kind", u32(vm.items[0x4167], 0x58))
    )
    check(len(ids) == len(trans[0]) and len(ids) < 4096, "primary expansion")
    vm.put(ORDER, b"".join(q(ORDER + 0x10000 + 128 * i) for i in range(len(ids))))
    if ids:
        vm.put(ORDER + 0x10000, b"".join(trans[0]))
    vm.put(STEP + 0x50, q(ORDER) + p32(len(ids) << 16))
    return len(ids)


def select(vm, row, now, step=1.0, normal=1):
    n = stage(vm, row)
    vm.put(Agent + 0x60, f(now))
    vm.put(Agent + 0x40, f(step))
    vm.run(
        0x3D9970,
        0x3D9BC8,
        r12=normal,
        rsi=Agent,
        r13=0xFFFFFFFF,
        r15=0,
        frame={0x20: q(ORDER) + q(ORDER + 8 * n) + q(ORDER + 8 * n)},
        limit=250000,
    )
    return resolved(vm, n, row)


def window(vm, row, now, step=1.0):
    n = stage(vm, row)
    vm.put(Agent + 0x60, f(now))
    vm.put(Agent + 0x40, f(step))
    vm.put(Agent + 0x758, q(0))
    vm.put(Agent + 0x348, q(0))
    vm.put(Agent + 0xA8, q(0))
    vm.run(
        0x32C266,
        0x32C604,
        rbx=STEP,
        rsi=Agent,
        rdi=0,
        r14=0,
        xmm7=float(now),
        frame={0x20: q(0), 0x28: q(ORDER) + q(ORDER + 8 * n) + q(ORDER + 8 * n), 0x98: q(STEP)},
        limit=250000,
    )
    return resolved(vm, n, row)


def bump(vm, record=None):
    record = record or vm.reg_get("rdi")
    check(ORDER + 0x10000 <= record < ORDER + 0x90000, "chosen edge in buffer")
    vm.put(Agent + 0x260, q(record))
    before = vm.val(Agent + 0x258)
    vm.run(0x5F9715, 0x5F9740, rsi=Agent, r14=0)
    flags = vm.val(record + 0x48)
    expected = min(before + 1, 65535) if flags & 16 else before if flags & 32 else 0
    current = vm.val(Agent + 0x258)
    check(current == expected, "counter delta")
    return current


def resolved(vm, n, row):
    v = vm.reg_get("rdi")
    if not v and 0xABCB04 in vm.history:
        v = pointer(vm, Agent + 0x758)
    if not v:
        return None
    i = (v - ORDER - 0x10000) // 128
    check(0 <= i < n and v == ORDER + 0x10000 + i * 128, "selected record")
    return [row[4][1][i], u16(row[3][0][i]), 0x3D9BC0 in vm.history, 0x70DFDC in vm.history]


def main():
    from itertools import product

    from passive_skills import setskill

    vm = Lab()
    configure_routes(vm)
    controls(vm)
    vm.put(SEQ + 0x10, f(0.0))
    rows, ids = bind(vm, split_binding()[2][DUAL][2])
    outcomes = []
    requests = Counter()
    queued = []
    stages = []
    waiver = [6079, 6084, 6089, 6096, 6099, 6109, 6112, 6121, 6125]
    released = [6079, None, 6089, None, 6099, None, 6112, 6119, 6125]
    defaults = [6082, 6086, 6091, 6098, 6103, 6111, 6118, 6123, 6129]
    for phase in range(9):
        a = 25329 + phase
        row = rows[ids[a][0]]
        lo, mid = (5, 43) if phase == 0 else (0, 15) if phase % 2 else (16, 31)
        n = stage(vm, row)
        check(i16(row[0], 236) == -1, "primary clock")
        check(finished(vm, mid - 1, mid) == 0 and finished(vm, mid, mid) == 1, "end edge")
        stages.append([a, n, lo, mid - 1, mid])
        for ki, upgraded, counter, hold in product(
            (-1.0, 0.0, 1.0), (0, 1), (0, 1, 65535), (False, True)
        ):
            vm.put(K + 0x14, f(ki))
            setskill(vm, 0x2E74 if upgraded else 0)
            vm.put(Agent + 0x258, q(counter))
            vm.held = hold
            vm.queries = []
            finished(vm, mid, mid)
            slot = select(vm, row, mid)
            expected = defaults[phase]
            if phase == 2 and not upgraded:
                expected = 6093
            if phase == 6 and counter:
                expected = 6116
            if ki <= 0:
                expected = waiver[phase]
            elif not hold:
                expected = released[phase]
            actual = slot[0] if slot else None
            check(
                actual == expected, ("primary", phase, ki, upgraded, counter, hold, slot, expected)
            )
            if slot:
                check(
                    slot[2] == (actual in (6079, 6089, 6099, 6112, 6119, 6125)), "fallback source"
                )
                if ki <= 0:
                    check(slot[1] == 25338, "deficit exit")
            requests.update(map(tuple, vm.queries))
            after = bump(vm) if slot else None
            outcomes.append([a, ki, upgraded, counter, hold, slot, after])
        vm.held = True
        setskill(vm, 0x2E74)
        for t, remaining in product((mid - 1, mid), (-1.0, 0.0, 1.0)):
            vm.put(K + 0x14, f(100.0))
            vm.put(Agent + 0x258, q(0))
            record = window(vm, row, mid - 1)
            check(
                record
                and record[0] == defaults[phase] - 1
                and 0xABCB04 in vm.history
                and vm.val(Agent + 0xA8) & 0x8000,
                ("pending", phase, record),
            )
            ref = pointer(vm, Agent + 0x758)
            vm.put(K + 0x14, f(remaining))
            vm.put(Agent + 0x60, f(t))
            ok = remaining > 0 and t < mid
            vm.uc.ctl_flush_tb()
            vm.run(0x70CF01, 0x70CF7C if ok else 0x70CF87, rcx=Agent, rdx=0)
            check((0x70DFDC in vm.history) == (t < mid), "expiry precedes resource test")
            check(not ok or vm.reg_get("rdx") == ref, "same queued row")
            queued.append([a, record[0], mid - 1, t, remaining, ok])
        vm.put(K + 0x14, f(100.0))
        responses = []
        for hold, t in product((0, 1), (mid - 1, mid, mid + 1)):
            vm.held = bool(hold)
            slot = window(vm, row, t)
            found = slot[0] if slot else None
            if t == mid and phase % 2:
                want = (6083, 6095, 6107, 6120)[phase // 2]
            else:
                want = (defaults[phase] - int(t < mid)) if hold else None
            check(found == want, ("normal timing", phase, t, hold, slot, want))
            responses.append([t, hold, found])
        stages[-1].append(responses)
    check(len(outcomes) == 324 and len(queued) == 54, "route trials")
    print("routes", len(outcomes), len(queued), len(requests), flush=True)
    write(
        "ki-routes.json",
        dict(
            scope="One primary slot, no earlier pending branch except in pending trials, ordinary end marker, independent synthetic clocks. Only command 1 in mode 6 returns the supplied value. Empty world links and no other movement, action or controller inputs. Primary transition array in original order. Stop before committing the destination.",
            end_columns="action Ki upgraded counter held choice counter_after".split(),
            choice_fields="edge destination used_fallback any_resource_test".split(),
            end=outcomes,
            pending_columns="action edge last_check now Ki committed_path".split(),
            pending=queued,
            stage_columns="action edges start_probe last_queue direct_start normal_clock_trials".split(),
            clock_columns="time held returned_or_queued_edge".split(),
            stages=stages,
            requests=[[k[0], k[1], v] for k, v in sorted(requests.items())],
        ),
    )
    write("ki-routes-native.json", vm.receipt())


if __name__ == "__main__":
    main()
