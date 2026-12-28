"""Apply installed status sources to the active owner through the fresh-insert path."""

from lab import check, p16, p32
from machine import ACTOR, NODE, SCRATCH, STACK, q
from progress_bonus import bind
from status_domain import MEM
from status_factory import mirror, permit
from status_insert import storage, walk

CTX = SCRATCH + 0x500


def sources(vm):
    storage(vm)
    bind(vm)
    for off in (
        0,
        0x10,
        0x18,
        0x20,
        0x28,
        0x30,
        0x50,
        0x78,
        0xC8,
        0xE0,
        0xE8,
        0xF0,
        0xF8,
        0x100,
        0x108,
    ):
        mirror(vm, 0x3BFBD88, off)
    vm.allow(0x1B3DF8C, 0x1B3DF99)
    vm.allow(0x56EEF7, 0x56F021)
    vm.put(ACTOR + 0xE8, q(NODE + 0x1E000))
    for a in (
        0x251108,
        0x250DD4,
        0x15FECC,
        0x251824,
        0x25286C,
        0x1B3DF9A,
        0x3F1378,
        0x18864C,
        0x1CB9A4C,
        0x315F0C,
        0x71FDDC,
        0xA57B78,
        0x1AE43F4,
        0x24F560,
        0x24F734,
    ):
        permit(vm, a)
    vm.allow(0x251824, 0x2518C4)
    vm.allow(0x89ABC8, 0x89ABE8)
    vm.constant(0x4EADBC8, q(SCRATCH + 0x8000), "empty peer list")


def apply_source(vm, key, scaled=0, opt=0):
    vm.put(MEM + 8, p32(0x1E))
    vm.put(CTX, bytes([scaled, opt]) + bytes(6) + q(15) + bytes(22) + p16(0xFFFF))
    vm.run(
        0x251108,
        0x2523BB,
        stack=STACK - 8,
        stop_sp_delta=-0x1B8,
        rcx=ACTOR,
        rdx=key,
        r8=0,
        r9=CTX,
        limit=110000,
        frame={0x28: q(0), 0x30: q(0)},
    )
    check(
        vm.reg_get("rax") and 0x252DE8 in vm.history and 0x252EB8 in vm.history, "source insertion"
    )
    return walk(vm)
