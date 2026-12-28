"""Read the ordinary Spirit Force ceiling from the owner and unmodified stat components."""

from itertools import product

from ignition import BALANCE, GAUGE, REN, WATER, enable, mount, status
from ignition_set import init, sources, wear
from lab import check, i32, p32, write
from machine import BANK, HANDLE, PLAYER, STATE, STORE, f, fl
from stat_builder import SHARED
from status_factory import permit, pointer


def support(vm):
    for k in (
        0x257820,
        0x257A74,
        0x1EBCE8,
        0x1C70058,
        0x256F20,
        0x31A0B8,
        0xA757F0,
        0x319F28,
        0x70DC30,
        0x69A0D4,
    ):
        permit(vm, k)
    check(pointer(vm, 0x4EB9DB0) == SHARED and pointer(vm, 0x4EBA0E0) == HANDLE, "owner globals")
    check(pointer(vm, HANDLE) == PLAYER and pointer(vm, STATE + 0x7D8) == STORE, "player")
    return vm


def capacity(vm, source=None):
    if source is not None:
        check(0 <= source <= 20000, "test input")
        vm.put(STORE + 0x5888, p32(source))
    stored = i32(vm.peek(STORE + 0x5888, 4))
    value = vm.val(BANK + 0x5E4)
    check(vm.run(0x1C70058, rcx=STATE) == value, "capacity bank")
    result = fl(fl(vm.cfg[0xFD20] + fl(10 * value)) + stored)
    check(pointer(vm, GAUGE + 8) != 0, "mounted gauge")
    previous = status(vm)
    vm.run(0x257820, rcx=GAUGE, limit=100000)
    final = status(vm)
    check(
        final == [min(result, previous[0]), result, *previous[2:]],
        ("recompute", previous, value, stored, result, final),
    )
    return [value, stored, previous[0], previous[1], final[0], final[1]]


def main():
    vm = support(enable(init()))
    sources(vm)
    rows = []
    for key in (WATER, REN):
        code = vm.scenes["entries"][key]["templates"][0]["hit"].split("/")[0]
        wear(vm, code)
        mount(vm, 500.0, True)
        print(key, capacity(vm), vm.cfg[0xFD20], vm.val(PLAYER + 0x100), flush=True)
        for x, y, z in product((0, 1, 5, 77), (0, 500, 1180, 1400), (0.0, 451.0, 1000.0, 3000.0)):
            vm.put(BANK + 0x5E4, p32(x))
            vm.put(BALANCE, f(z) + f(3000.0) + bytes(16))
            rows.append([key, capacity(vm, y)])
        vm.put(BANK + 0x5E4, p32(0))
        vm.put(STORE + 0x5888, p32(0))
    write(
        "sf-capacity.json",
        dict(
            scope="Ordinary owner. No active transformed slots. Bank and source values are independent boundary inputs. No ownership inferred.",
            base=vm.cfg[0xFD20],
            columns="bonus source prior previous_ceiling current new_ceiling".split(),
            rows=rows,
        ),
    )
    write("sf-capacity-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
