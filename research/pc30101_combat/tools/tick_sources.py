"""Verify actual source objects, timer fields and periodic virtual functions before timing tests."""

from lab import check, p16, p32, write
from machine import ACTOR, PLAYER, SCRATCH, STACK, STATE, Lab, f, q
from periodic import TICKS
from status_domain import MEM
from status_factory import make, mirror, permit, pointer
from status_insert import reset
from status_source import sources, walk


def sample(vm):
    sources(vm)
    permit(vm, 0x6172AC)
    permit(vm, 0xAF8900)
    for a in (0x251DAC, 0x3549B8, 0x25035C, 0x6F9E54, 0x252A28, 0x252B64, 0x252C04, 0x252C84):
        permit(vm, a)
    vm.put(ACTOR + 0x3A0, q(ACTOR))
    vm.put(MEM + 0x1C, f(1.0))
    vm.put(STATE + 0x1AC, f(1.0))
    vm.allow(0x1B3FADF, 0x1B3FAF4, "existing profile marker")
    vm.put(PLAYER + 0x6930, q(SCRATCH + 0x9000))
    vm.put(PLAYER + 0x6940, q(SCRATCH + 0x9100))
    vm.put(SCRATCH + 0x9100, q(SCRATCH + 0x9200) * 2)
    for a in (
        0x1888CC,
        0x2506D0,
        0x320A18,
        0x250A40,
        0x189304,
        0x6F9D90,
        0x24FC24,
        0xA58364,
        0x6FA2A8,
    ):
        permit(vm, a)
    vm.allow(0x1B3DBBB, 0x1B3DBDC, "Inferno status side path")
    rec = SCRATCH + 0xA000
    controller = SCRATCH + 0xB000
    out = []
    for t in TICKS:
        name, _, key, target, proc = t[:5]
        reset(vm)
        ref = make(vm, target)
        table = ref["table"]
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
            mirror(
                vm,
                table,
                off,
                off in (0x20, 0x28, 0x30, 0x50, 0x78, 0xE0, 0xE8, 0xF0, 0xF8, 0x100, 0x108),
            )
        print("apply", name, hex(table), flush=True)
        vm.put(SCRATCH + 0x9210, p16(target))
        vm.put(SCRATCH + 0x9220, b"\1")
        vm.put(MEM + 8, p32(0x1E))
        vm.put(rec, bytes(192))
        vm.put(rec, p32(0xFFFFFFFF))
        vm.put(rec + 12, f(900.0) + f(900.0))
        vm.put(rec + 0x48, q(MEM) + p32(target) + p32(dict(Fire=0, Poison=3, Inferno=23)[name]))
        vm.put(rec + 0x68, q(15))
        vm.put(ACTOR + 0x3B0, q(controller))
        vm.put(controller, q(ACTOR) + q(controller + 0x100))
        vm.put(rec + 12, f(899.0))
        vm.run(0x1888CC, rcx=rec, xmm1=0.0, limit=180000)
        [(below, p0)] = walk(vm)
        check(
            below == target
            and vm.val(rec) == 0
            and not vm.val(p0 + 0x14) & 1
            and vm.fp(p0 + 0x20) == 899.0,
            "unfilled status",
        )
        reset(vm)
        vm.put(rec, p32(0xFFFFFFFF))
        vm.put(rec + 12, f(900.0))
        vm.run(
            0x1888CC,
            0x24FCDC,
            rcx=rec,
            xmm1=0.0,
            stack=STACK - 8,
            stop_sp_delta=-0x158,
            limit=180000,
        )
        vm.put(ACTOR + 0x3B0, q(0))
        [(k, p)] = walk(vm)
        check(
            k == target and pointer(vm, p) == table and pointer(vm, table + 0xE8) == proc,
            "constructed callback",
        )
        check(vm.fp(p + 0x38) == vm.fp(p + 0x3C) == (90 if name == "Poison" else 45), "period")
        check(
            vm.val(rec) == 1 and vm.val(p + 0x14) & 1 and vm.fp(p + 0x20) == 900.0, ("armed", name)
        )
        row = [
            name,
            hex(table),
            hex(proc),
            vm.val(p + 0x14),
            *[vm.fp(p + i) for i in (0x20, 0x24, 0x38, 0x3C, 0xA4, 0xA8)],
        ]
        print("values", row, flush=True)
        out.append(row)
    return out


def main():
    vm = Lab()
    rows = sample(vm)
    write(
        "tick-sources.json",
        dict(
            scope="A supplied buildup threshold of 900 units. At 899 the tree has an inactive object. At 900 stop after writing the active bit and duration, before follow-up effects.",
            buildup=[899, 900],
            columns="type vtable callback flags remaining duration next period amp weight".split(),
            values=rows,
        ),
    )
    write("tick-sources-native.json", vm.receipt())


if __name__ == "__main__":
    main()
