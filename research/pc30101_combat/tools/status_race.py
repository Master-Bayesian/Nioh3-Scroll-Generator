"""The owner pass, rewrite test, displayed-sign predicate, and damage-pair merge."""

from lab import check, p16, p32, u16
from machine import ACTOR, NODE, SCRATCH, f, q
from status_atlas import bank, count
from status_domain import MEM
from status_factory import init, make, mirror, permit

POS = 0x312
DOWN = 0x9F
RANGE = 0x3DD2608
VP = SCRATCH + 0x800


def setup(vm):
    init(vm)
    for x in (
        0x210440,
        0x355FE4,
        0x211024,
        0x18779C,
        0x187F78,
        0x24F510,
        0x24F90C,
        0x1B3DB0A,
        0xA583A8,
        0xA58444,
        0x23081C4,
        0x230CD6C,
        0x355514,
        0x3549B8,
        0x24F498,
        0x230D6C4,
        0x2324344,
    ):
        permit(vm, x)
    vm.allow(0x355FA8, 0x355FCF)
    vm.allow(0x355FD0, 0x355FE2)
    vm.allow(0x25207F, 0x2520BD)
    vm.allow(0x2526DA, 0x25275D)
    vm.allow(0x25278F, 0x2527A1)
    vm.allow(0x69CBD8, 0x69CC4F)
    vm.constant(0x48F1640, q(0), "no global duration effects")
    empty = NODE + 0x1D100
    vm.put(empty, q(empty) * 3 + b"\0\1")
    vm.put(MEM + 0x3B0, q(empty))
    vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
    vm.put(ACTOR + 0x3B0, q(0))
    for offset in (0x10, 0x20, 0x28, 0x30, 0x50, 0x78, 0xC8, 0xE0, 0xE8, 0xF0, 0xF8, 0x108):
        mirror(vm, RANGE, offset)


def prepare(vm, k, value=0.1, comparison=0.0, duration=300.0, source=0, tag=-1, extra=0.0):
    obj = make(vm, k, value, comparison, duration, source)
    check(obj and obj["table"] == RANGE, ("family", hex(k)))
    p = obj["ptr"]
    check(u16(vm.peek(p + 0xA0, 2)) == 0xFFFF and vm.fp(p + 0x28) == 0, "default status identity")
    vm.put(p + 0x16, b"\x01")
    if tag != -1:
        vm.put(p + 0xA0, p16(tag))
    if extra:
        vm.put(p + 0x28, f(extra))
    return k, p


def fields(vm, p):
    return [vm.fp(p + o) for o in (0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0xA8, 0xAC)] + [
        vm.peek(p + 0x14, 2).hex()
    ]


def apply(vm, items, dt=0.0):
    bank(vm, items)
    vm.put(MEM + 0x80, f(1))
    vm.run(0x210440, rcx=MEM, xmm1=float(dt), limit=90000)
    value = vm.fp(MEM + 0x80)
    tags = [vm.peek(p + 0x14, 2) for k, p in items]
    return dict(
        aggregate=value,
        count=count(vm),
        suppressed=[bool(t[1] & 8) for t in tags],
        active=[bool(t[0] & 1) for t in tags],
        remaining=[vm.fp(p + 0x20) for k, p in items],
    )
