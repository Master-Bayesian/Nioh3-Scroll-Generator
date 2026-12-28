"""Recompute historical staged holds through current latch, trigger and debit windows."""

from itertools import chain, cycle

from ki_cast import charge
from ki_debit import tick
from lab import check, digest, u16, write
from machine import ACTOR, Lab, f
from sustain_profile import PLANS, action, i16, prepare, setup
from sustain_refs import source

HITS = (23, 62, 62, 12, 9, 10, 10, 42, 74, 16, 19)
LENGTHS = (9, 62, 30, 28, 25, 23, 20, 20, 19, 19, 18, 18)
CARRY = (0, 0, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1)


def seal(seq):
    return digest(b"".join(f(x) for x in seq))


class Hold:
    def __init__(self, vm, name, rows, *, owner=ACTOR, contact=None, enter=None, at_entry=False):
        self.vm = vm
        self.name = name
        self.rows = rows
        self.owner = owner
        self.pool = owner + 0x98
        self.first = PLANS[name][1]
        self.trace = []
        self.phases = []
        self.hits = []
        self.contact = contact
        self.enter = enter
        self.at_entry = at_entry

    @property
    def current(self):
        return self.vm.fp(self.pool + 0x14)

    def pay(self):
        before = self.current
        value = tick(self.vm, 1.0, pool=self.pool)
        check(
            value[0] < before and len(self.trace) < 20000,
            ("debit stalled", self.name, value, before),
        )
        self.trace.append(value[0])

    def phase(self, offset, ticks=None, count=0, carry=0, early=False):
        key = self.first + offset
        r = self.rows[key]
        p = r[0]
        trigger = i16(p, 18)
        duration = i16(p, 20)
        base = i16(p, 22)
        check(base > 0 and trigger >= 0 and u16(p, 12) == key, "paid phase")
        start = len(self.trace)
        balance = self.current
        c, bonus = action(self.vm, r, owner=self.owner)
        check(c > 0, "latched")
        for _ in range(carry):
            self.pay()
        if self.enter:
            self.enter(key, r)
        if self.at_entry:
            self.group(key, count, r)
        due = charge(self.vm, p, trigger, owner=self.owner)
        check(
            due[:2] == [True, False] and (duration < 0) == bool(due[2][1]),
            ("ordinary charge", key, due),
        )
        per = due[2][3]
        check(per < 0, "debit direction")
        length = max(1, duration) if ticks is None else ticks
        for _ in range(length):
            self.pay()
            if early and self.current <= 0:
                break
        self.phases.append(
            [
                key,
                start,
                len(self.trace),
                balance,
                base,
                duration,
                c,
                bonus,
                carry,
                per,
                self.current,
                count,
            ]
        )
        if not self.at_entry:
            self.group(key, count, r)

    def group(self, key, count, r):
        for j in range(count):
            self.hits.append([key, j, len(self.trace), self.current])
            if self.contact:
                self.contact(key, j, r)

    def run(self):
        name = self.name
        check(self.current > 0, "positive start")
        if name == "reaper":
            j = 0
            while self.current > 0:
                self.phase(j, count=1)
                j = 1 if j != 1 else 2
        elif "moushin" in name:
            while self.current > 0:
                self.phase(int(bool(self.phases)), count=2)
        elif name == "axe_gouatsu":
            self.phase(0, 13, early=True)
            while self.current > 0:
                self.phase(1, 33, 1, early=True)
            self.phase(2, count=1)
        elif "ninja_water" in name:
            for step in chain((0, 1, 2, 3, 4, 5, 6, 5, 6), cycle((7, 8))):
                if self.current <= 0:
                    break
                self.phase(step, count=2)
            self.phase(9, count=2)
        elif "madspinner" in name:
            for step, (n, carry) in enumerate(zip(LENGTHS, CARRY)):
                self.phase(step, n - carry, int(step > 0), carry)
                if self.current <= 0:
                    break
            self.phase(15, count=2, carry=1)
        elif "ranretsu" in name:
            self.phase(0)
            j = 0
            while self.current > 0:
                if name.endswith("ren"):
                    n = (50, 42, 38, 33, 29, 26, 24, 23)[min(j, 7)]
                    m = 4 if j < 7 else 2
                else:
                    n, m = 50, 4
                self.phase(1, n, 4)
                if self.current > 0:
                    self.phase(2, m)
                j += 1
            self.phase(3, count=2)
        elif name == "uzushio":
            self.phase(0, count=3)
            while self.current > 0:
                self.phase(1, count=1)
            self.phase(2, count=2)
        elif name == "soryu":
            while self.current > 0:
                step = len(self.phases) % 2
                self.phase(step, count=3 if step else 1)
            self.phase(2, count=3)
        else:
            raise ValueError(name)
        return self


def replay(vm, name, initial=1220, **kw):
    rows = setup(vm, name, initial, **kw)
    return Hold(vm, name, rows).run()


def main():
    vm = Lab()
    prepare(vm)
    hashes, traces = source()
    check(set(traces) == set(PLANS), "sources")
    out = {}
    for (name, v), hits in zip(traces.items(), HITS):
        h = replay(vm, name)
        errors = [[j, x, y] for j, (x, y) in enumerate(zip(v, h.trace)) if f(x) != f(y)]
        print(
            "test",
            name,
            len(v),
            len(h.trace),
            len(h.hits),
            h.current,
            len(errors),
            errors[:1],
            flush=True,
        )
        out[name] = dict(
            sampling="writes" if name in ("reaper", "ninja_water_sword_water") else "poll",
            observed=seal(v),
            replayed=seal(h.trace),
            count=len(v),
            contacts=len(h.hits),
            ending=h.current,
            phases=h.phases,
            difference=errors[:2],
            error_count=len(errors),
            balances=h.trace,
        )
    check(
        all(
            x["observed"] == x["replayed"] and x["contacts"] == n
            for x, n in zip(out.values(), HITS)
        ),
        "entire balances and template counts",
    )
    write(
        "sustain-runs.json",
        dict(
            scope="Historical PC 2.02 observations, legacy cadence and admission models, current action parameters and native cost execution, no regeneration or landing guarantee. The phase clock is an input.",
            hashes=hashes,
            phase_columns="action start stop balance base duration latched bonus outgoing_ticks rate final templates".split(),
            rows=out,
        ),
    )
    write("sustain-runs-native.json", vm.receipt())


if __name__ == "__main__":
    main()
