"""Derive per-motion ownership after packet construction before contact resolution."""

from attack_packet import pointer
from lab import check
from machine import ACTOR, PACKET
from packet_filters import TARGET
from status_factory import permit
from unified import CHAIN


def enable(vm):
    for a in (0x9312A8, 0x930490, 0x9324B4, 0x699100, 0x699158, 0x69A094, 0x109B7A0):
        permit(vm, a)


def emit(vm):
    before = vm.peek(PACKET, 0x400)
    check(
        pointer(vm, PACKET + 0x190) == CHAIN
        and pointer(vm, PACKET + 0x198) == ACTOR
        and pointer(vm, PACKET + 0x1C8) == TARGET,
        "packet pointers",
    )
    vm.run(0x931795, 0x931878, rdi=PACKET, r14=1, r12=0xFFFFFFFF)
    vm.packet = vm.peek(PACKET, 0x400)
    vec = [vm.packet[x] for x in (0x287, 0x288, 0x289, 0x296)]
    dif = [hex(j) for j in range(len(before)) if before[j] != vm.packet[j]]
    return vec, dif
