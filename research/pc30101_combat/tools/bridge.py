"""Join equipment, status and contact code in a single disposable actor."""

from contact_chain import sample, trace
from lab import p32
from machine import ACTOR, NODE, PACKET, q
from stat_builder import bind as stats
from unified import CHAIN, scene


def bind(vm):
    scene(vm)
    vm.combat_rates = vm.rates
    stats(vm)
    vm.piece_rates = vm.rates
    vm.put(ACTOR + 0x3B0, q(NODE + 0x5000))
    vm.owner = vm.peek(ACTOR + 0x2DC0, 0x360)
    vm.put(ACTOR + 0x37A8, p32(0))
    trace(vm)


def hit(vm, a):
    vm.rates = vm.combat_rates
    vm.put(ACTOR + 0x37A8, p32(0))
    r = sample(vm, (CHAIN + 0x20, b"\0"), (PACKET + 8, p32(a)))
    vm.rates = vm.piece_rates
    return r[:3]
