"""Current action payment programming and single-update debit, separate from Ki regeneration."""

from itertools import product

from lab import check, p16, p32, write
from machine import ACTOR, MANAGER, PACKET, Lab, f, fl, q, same
from resource_spend import setup
from status_factory import permit, pointer

K = ACTOR + 0x98
TEMP = PACKET + 0x2A00


def enable(vm):
    for a in (
        0xA75454,
        0xA754C4,
        0xA75550,
        0x1C50AF8,
        0x189F90,
        0x4F0354,
        0xA58470,
        0xC50498,
        0xC9CD8C,
        0x18A254,
        0x18A34C,
        0x18A384,
        0x1748F0,
        0x3F29E8,
        0x6172D4,
    ):
        permit(vm, a)
    vm.allow(0x1B2B34E, 0x1B2B35C, "limited rate clock")
    vm.allow(0x3DA9CB, 0x3DAA03, "action payment dispatch")
    vm.allow(0x1896EF, 0x189753, "continuous and empty debit")
    vm.allow(0x189C62, 0x189CD4, "finite debit")
    vm.allow(0x3DA817, 0x3DA8CB, "normal trigger crossing")
    vm.allow(0x1AFD058, 0x1AFD068, "minimum Ki reduction")
    check(pointer(vm, MANAGER + 0x230), "missing gameplay parameter lookup")
    vm.run(0x18A34C, rcx=K)
    same(vm.xmm(), -1000.0, "native lower cap")


def seed(vm, cur=100.0, cap=100.0, rate=0.0, time=0.0, *, pool=K):
    vm.put(pool + 0x14, f(cur) + f(cap))
    vm.put(pool + 0x24, bytes(16))
    vm.put(pool + 0x88, f(0))
    vm.put(pool + 0x9C, f(rate) + f(time) + p32(0))


def timer(vm, dt):
    vm.run(0x189F90, rcx=K, xmm1=float(dt))
    return [vm.fp(K + 0xA0), vm.peek(K + 0xA4, 1)[0]]


def program(vm, cost, duration, span=None):
    vm.put(TEMP + 0x14, p16(duration & 65535))
    vm.run(
        0x3DA9CB,
        0x3DAA03,
        rdi=TEMP,
        r14=ACTOR,
        xmm6=float(cost),
        xmm7=0.0,
        xmm10=float(duration if span is None else span),
    )
    return state(vm)


def state(vm, pool=K):
    return [
        vm.fp(pool + 0x14),
        vm.peek(pool + 0x24, 1)[0],
        vm.fp(pool + 0x28),
        vm.fp(pool + 0x2C),
        vm.fp(pool + 0x30),
    ]


def tick(vm, dt, pool=K):
    dynamic = not vm.peek(pool + 0x24, 1)[0] and vm.fp(pool + 0x28) != 0
    vm.run(
        0x1896EF,
        0x189CD4 if dynamic else 0x189753,
        rcx=pool,
        rdi=pool,
        r14=0,
        xmm1=float(dt),
        xmm9=float(dt),
    )
    return state(vm, pool)


def predicted(cost, duration, rate):
    ratio = fl(1.0 - fl(rate / 1000))
    if not cost:
        return [0, 0.0, 0.0, 0.0]
    if duration < 0:
        return [1, 0.0, -fl(ratio * fl(cost / abs(duration))), 0.0]
    debt = -fl(ratio * cost)
    return [0, debt, fl(debt / duration) if duration else debt, 0.0]


def reference(before, dt, frozen=False):
    current, ongoing, debt, per, last = before
    if not ongoing and debt == 0:
        return before
    amount = 0.0 if frozen else fl(per * dt)
    if not ongoing:
        if debt >= amount:
            amount = debt
            debt = per = 0.0
        else:
            debt = fl(debt - amount)
        new = min(1000.0, max(-1000.0, fl(current + amount)))
    else:
        new = fl(current + amount)
    return [new, ongoing, debt, per, -amount]


def main():
    from resource_spend import A, C, V

    vm = Lab()
    setup(vm)
    enable(vm)
    schedules = 0
    ticks = 0
    examples = []
    for c, d, r, cur in product(
        (0.0, 30.0, fl(152.25175476), fl(68.417)),
        (-60, -15, -3, -1, 0, 1, 3, 5),
        (0.0, 35.0, 300.0, 1000.0),
        (123.0, 1.0, -999.0),
    ):
        seed(vm, cur, 1000, r, 2.0)
        check(timer(vm, 2.5) == [-0.5, 1], "timer crosses zero with reduction")
        initial = program(vm, c, d)
        want = [cur, *predicted(c, d, r)]
        check(want == initial, ("setup", c, d, r, initial, want))
        check(timer(vm, 0.5) == [0.0, 0], "next update clears timer")
        schedules += 1
        history = []
        for dt in (0.5, 1.5, 2.0, 1.0, 0.25, 60.0):
            actual = tick(vm, dt)
            want = reference(want, dt)
            check(actual == want, ("Ki tick", c, d, r, cur, dt, actual, want))
            history.append(actual)
            ticks += 1
        if c == 30 and cur == 123 and r in (0, 300) and abs(d) == 3:
            examples.append([c, d, r, initial, history])
    check([t[0] for t in examples[0][-1][:3]] == [118.0, 103.0, 83.0], "continuous")
    check([t[0] for t in examples[2][-1][:3]] == [118.0, 103.0, 93.0], "finite")
    controls = []
    for d in (-3, 3):
        seed(vm)
        first = program(vm, 30.0, d)
        vm.put(A + 0x3B0, q(V))
        vm.put(C + 0x1068, p32(1 << 10))
        paused = tick(vm, 1.0)
        vm.put(C + 0x1068, p32(0))
        resumed = tick(vm, 1.0)
        vm.put(A + 0x3B0, q(0))
        reset = program(vm, 0, -1)
        check(
            paused[:4] == first[:4] and resumed[0] == 90.0 and reset[1:] == [0, 0.0, 0.0, 0.0],
            "pause, resume, replace",
        )
        controls.append([d, first, paused, resumed, reset])
    before = []
    for k in (False, True):
        seed(vm)
        program(vm, 30.0, -3)
        if k:
            tick(vm, 1.0)
        program(vm, 12.0, 3)
        before.append(tick(vm, 1.0))
    check([r[0] for r in before] == [96.0, 86.0], "carryover control")
    print("schedules", schedules, "steps", ticks, "controls", len(controls), flush=True)
    write(
        "ki-debit.json",
        dict(
            scope="Action debit only. Continuous drain excludes the subsequent recovery section.",
            schedules=schedules,
            steps=ticks,
            columns="current continuous pending signed_rate last_charge".split(),
            snapshots=examples,
            dt=[0.5, 1.5, 2.0, 1.0, 0.25, 60.0],
            pause=controls,
            old_rate_first=before,
        ),
    )
    write("ki-debit-native.json", vm.receipt())


if __name__ == "__main__":
    main()
