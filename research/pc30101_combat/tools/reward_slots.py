"""Check both indexed reward selectors through the original branch to the grant handler."""

import struct
from collections import Counter

from lab import check, p32, u32, write
from machine import ACTOR, SCRATCH, STACK, STATE, Lab
from skill_books import slot
from status_factory import permit

TYPES = (0x596F54, 0x596F06, 0x596F8D)
BANKS = (
    (404, 1672, 0x6C0, 0x59E2DC, 0x59E270, 0x596E90),
    (936, 674, 0x6C8, 0x59748C, 0x59E3E4, 0x1DCABC4),
)


def bench(vm):
    vm.permitted = set()
    vm.allow(0x148A20, 0x148AB1, "seven element initializer and return continuations")
    for a in (
        0x596EC4,
        0x596FA8,
        0x3488EC,
        0x1C75ECC,
        0x3489A8,
        0x348948,
        0x3489D0,
        0x596E90,
        0x59E270,
        0x59E2DC,
        0x59E32C,
        0x59E3B0,
        0x1DCABC4,
        0x59E3E4,
        0x59748C,
        0x5974DC,
        0x597560,
        0x597140,
        0x5971A8,
        0x5971F8,
        0x597280,
    ):
        permit(vm, a)
    vm.resource(0x3E000000, 0x1F0, vm.ar[1457], 24, 0, 4, 131)
    rates = {}
    for i, b in enumerate(vm.ar.rows(1457, 24, 31)):
        key = u32(b)
        vals = [u32(b, j) for j in range(4, 24, 4)]
        ret = vm.run(0x5971A8, rcx=0x3E000000, rdx=key)
        check(
            ret == 0x3E001008 + 24 * i and sum(vals) == 10000, ("profile", i, key, vals, hex(ret))
        )
        vm.run(0x597140, rcx=SCRATCH, rdx=key)
        check(vm.peek(SCRATCH, 12) == struct.pack("<6H", *vals, 0), "profile vector")
        rates[key] = vals
    rates[0] = [10000, 0, 0, 0, 0]
    vm.rates = rates
    for n, (member, count, off, *_) in enumerate(BANKS):
        vm.resource(0x3E200000 + 0x200000 * n, off, vm.ar[member], 104, 4, 4, 4099)


def scan(vm, n, limit=None):
    member, count, off, get, select, send = BANKS[n]
    table = 0x3E200000 + n * 0x200000
    found = Counter()
    summary = []
    checked = 0
    keys = set()
    for i, r in enumerate(vm.ar.rows(member, 104, count)[:limit]):
        key = u32(r, 4)
        keys.add(key)
        base = table + 0x1008 + 104 * i
        check(vm.run(get, rcx=table, rdx=key) == base, ("reward table", member, i, key))
        vm.put(SCRATCH + 8 + n * 4, p32(key))
        for j in range(8):
            expected = base + 8 + j * 12
            addr = vm.run(select, rcx=SCRATCH, rdx=8 + j)
            check(
                expected == addr and vm.peek(addr, 12) == r[8 + j * 12 : 20 + j * 12],
                ("slot", member, i, j, hex(addr)),
            )
            checked += 1
            kind, num, a, b, profile, value = slot(r, j)
            if not value:
                continue
            check(
                kind in (0, 1, 2) and profile in vm.rates, ("branch", member, i, j, kind, profile)
            )
            vm.run(
                send, TYPES[kind], rcx=SCRATCH, rdx=STATE, r8=8 + j, r9=ACTOR, stop_sp_delta=-0x88
            )
            check(
                vm.reg_get("r8d") == value
                and vm.reg_get("rbx") == addr
                and vm.reg_get("rcx") == ACTOR
                and vm.reg_get("rdx") == STATE,
                ("grant", member, i, j),
            )
            if kind == 0:
                check(
                    vm.reg_get("r9d") == max(1, num) and vm.val(STACK - 0x88 + 0x28) == a,
                    "direct arguments",
                )
            if kind == 2:
                check(vm.val(STACK - 0x88 + 0x20) == a, "group arguments")
            if kind != 1:
                vec = (
                    vm.reg_get("r9")
                    if kind == 2
                    else int.from_bytes(vm.peek(STACK - 0x88 + 0x20, 8), "little")
                )
                check(
                    list(struct.unpack("<6H", vm.peek(vec, 12))) == vm.rates[profile] + [0],
                    "parameter vector",
                )
            found[str(kind)] += 1
            if value == 0x959D or (len(summary) < 3 and kind == 0):
                summary.append([i, key, j, kind, hex(value), num, profile, vm.rates[profile]])
    check(65535 not in keys and not vm.run(get, rcx=table, rdx=65535), "table miss")
    print("slot", member, len(keys), checked, found, summary[-1], flush=True)
    return dict(member=member, groups=len(keys), checked=checked, nonempty=found, examples=summary)


def main():
    import sys

    vm = Lab()
    bench(vm)
    full = "full" in sys.argv
    out = [scan(vm, n, None if full else 12) for n in range(2)]
    if full:
        check(
            sum(q["checked"] for q in out) == 18768
            and out[0]["examples"][-1][:6] == [898, 2049, 0, 0, "0x959d", 1],
            "book selection",
        )
        write(
            "reward-dispatch.json",
            dict(
                scope="Fixture keys at reward context +8 and +C. Slots 8 through 15 enter the indexed path. The stops are calls to the three handlers. Zero item IDs are never submitted. No construction or grant is attempted.",
                profiles=vm.rates,
                stops=list(map(hex, TYPES)),
                tables=out,
            ),
        )
        write("reward-dispatch-native.json", vm.receipt())


if __name__ == "__main__":
    main()
