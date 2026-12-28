"""Resolve periodic damage at the native dispatch boundary, including Stone selectors."""

from itertools import product

from lab import check, f32, i32, p32, u16, u32, write
from machine import BANK, STACK, STATE, Lab, f, fl, q
from placed_enemy import CASES, OPPONENT, A, prepare
from resource_spend import C, V
from resource_spend import setup as setup_resources
from resources import option_rows
from status_factory import permit
from vitals import limits

S = A + 0x1B000
MEM = A + 0x1C000
META = A + 0x10000
TICKS = (
    ("Fire", 186, 0x27B, 0x39, 0x231BFB0, 0x231C1A6, 0x58, 0x7869, 0x7BEE, 0xF99C, 0xA3FB, 0x2A4),
    ("Poison", 191, 0x75, 0x3C, 0x231CDA4, 0x231CFE5, 0x58, 0x2C5E, 0x5460, 0xBD4C, 0x969E, 0x2A0),
    ("Inferno", 194, 0xA9, 0x370, 0x231C608, 0x231C7E1, 0x48, 0x220B, 0x433E, 0xCF3D, 0xA5EC, None),
)


def setup(vm):
    setup_resources(vm)
    for a in (
        0x231BFB0,
        0x231CDA4,
        0x231C608,
        0x2421F9C,
        0x617264,
        0x617284,
        0x18779C,
        0x187F78,
        0x355B70,
        0x355FE4,
        0x355FD0,
        0x3DB5F4,
    ):
        permit(vm, a)
    vm.put(A + 0x3B0, q(V))
    vm.put(A + 0xB0, q(META))
    vm.put(META + 0x10, p32(1))
    vm.put(C + 0xE8, q(0))
    vm.put(S + 8, q(A))
    vm.put(MEM, q(A))
    head = MEM + 0x800
    vm.put(OPPONENT + 0x2DC0 + 0x3B0, q(head))
    vm.put(head, q(head) * 3 + b"\1\1")
    vm.put(S + 0xA8, f(1))
    vm.options = {u32(r, 20): fl(i32(r, 16) * f32(r, 24)) for r in option_rows(vm.ar)}
    vm.sources = vm.ar.rows(90, 44, 477)
    vm.skeys = {(u16(r, 292), r[0]): i for i, r in enumerate(vm.stones)}


def pulse(vm, t, dt):
    vm.run(0x355B70, 0x355D19, rcx=S, rdx=MEM, xmm2=float(dt), r9=0, stop_sp_delta=-0x68)
    return [dt, vm.fp(S + 0x38), int(bool(vm.val(S + 0x14) & 8))]


def tick(vm, t, hp, prototype, stone, amp=0.0, weight=1.0, local=0.0, common=0.0):
    name, idx, key, target, proc, end, size, base, min_key, max_key, period, lane = t
    vm.put(S + 0x14, p32(11))
    vm.put(S + 0xA4, f(amp) + f(weight))
    vm.put(BANK + 0x2A0, f(local) + f(local))
    vm.put(BANK + 0x2C8, f(common))
    vm.run(proc, end, rcx=S, rdx=MEM, xmm2=1.0, stop_sp_delta=-size)
    amount = vm.reg_get("edx")
    check(
        vm.reg_get("rcx") == V
        and vm.reg_get("r8") == S
        and vm.reg_get("r9") == 1 + int(name == "Poison")
        and vm.val(STACK - size + 32) == 4 + int(name == "Poison"),
        "dispatch",
    )
    percent = fl(0.01)
    raw = fl(fl(vm.options[base] * percent) * fl(hp))
    mul = fl(fl(prototype * percent) * stone)
    first = int(fl(raw * mul))
    second = fl(fl(1.0 - fl(local if lane else 0.0)) * fl(1.0 - fl(common)))
    second = fl(fl(second * fl(weight)) * fl(1.0 + fl(amp)))
    adj = int(fl(fl(first) * second))
    predicted = int(max(vm.options[min_key], min(vm.options[max_key], adj)))
    check(
        amount == predicted,
        (
            "periodic",
            name,
            hp,
            prototype,
            stone,
            first,
            adj,
            predicted,
            amount,
            vm.val(STATE + 0x7C0),
            vm.val(STATE + 0x2A0),
        ),
    )
    return [first, adj, amount]


def main():
    vm = Lab()
    setup(vm)
    flags = []
    terms = []
    for t in TICKS:
        name, i, key, target, proc, end, size, base, low, high, interval, lane = t
        src = vm.sources[i]
        check((u16(src, 40), u16(src, 42)) == (key, target), ("source", i))
        v = [vm.options[x] for x in (base, low, high, interval)]
        terms.append([name, hex(key), hex(target), hex(proc), *v])
        p = v[-1]
        vm.put(S + 0x14, p32(3))
        vm.put(S + 0x38, f(p) + f(p))
        events = [pulse(vm, t, d) for d in (p - 1, 1, 2 * p + 10, 1)]
        check(
            events == [[p - 1, 1, 0], [1, p, 1], [2 * p + 10, -10, 1], [1, p - 11, 1]],
            ("time", events),
        )
        flags.append(events)
    print("timer", terms, flags, flush=True)
    result = []
    mod = []
    for loc, grade in product(CASES, [None, *range(10)]):
        vm.put(A + 0x3B0, q(0))
        vm.put(A + 0xB0, q(0))
        j, m, resolved_level, r, marker, v, s = prepare(vm, loc, grade=grade)
        hp = limits(vm)[0]
        vm.put(A + 0x3B0, q(V))
        vm.put(A + 0xB0, q(META))
        proto = u16(vm.templates[j], 0x37E)
        row = None if grade is None else vm.skeys[0xA33F if marker[5] else 0x21CB, grade]
        scale = 1.0 if row is None else fl(1.0 + fl(f32(vm.stones[row], 28) / 10000))
        vm.put(STATE + 0x7C0, q(BANK))
        outputs = [tick(vm, t, hp, proto, scale) for t in TICKS]
        result.append([*loc, j, resolved_level, grade, hp, proto, row, scale, outputs])
        if loc in ((1440, 105), (820, 16)) and grade in (None, 5, 9):
            print("site", result[-1], flush=True)
            for args in product((0.0, 0.15), (1.0, 1.5), (0.0, 0.25), (0.0, 0.2)):
                mod.append(
                    [*loc, grade, *args, [tick(vm, t, hp, proto, scale, *args) for t in TICKS]]
                )
        vm.put(BANK + 0x2A0, bytes(8))
        vm.put(BANK + 0x2C8, bytes(4))
    write(
        "periodic.json",
        dict(
            scope="Dispatch before HP handling. Only accepted callbacks. Update units remain unconverted.",
            term_fields="tag source target callback percent min max period".split(),
            terms=terms,
            timer=flags,
            timer_fields="dt next fired".split(),
            columns="ordinal row template level stone limit prototype_pct stone_row factor ticks".split(),
            tick_fields="first adjusted dispatched".split(),
            values=result,
            modifier_columns="ordinal row stone amp weight local common ticks".split(),
            modifiers=mod,
        ),
    )
    write("periodic-native.json", vm.receipt())


if __name__ == "__main__":
    main()
